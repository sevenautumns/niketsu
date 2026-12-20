//! Where one of two peers is a browser, they meet over WebRTC: a browser
//! can neither listen nor open a NAT. Whoever introduces them (see
//! [`super::punch`]) tells the one that asked to offer; the offer goes to
//! the other through whoever introduces them, the answer comes back the same
//! way, and the offerer dials what the answer leads to. Both go as their
//! fields ([`Description`]).
//!
//! An offer and an answer take up to a second, so they are made beside the
//! session's loop and handed back to it.

use std::collections::{HashMap, HashSet};

use futures::future::BoxFuture;
use futures::stream::FuturesUnordered;
use futures::{FutureExt, StreamExt};
use libp2p::swarm::ConnectionId;
use libp2p::swarm::dial_opts::{DialOpts, PeerCondition};
use libp2p::{Multiaddr, PeerId};
pub(crate) use niketsu_protocol::punch::BROWSER_AGENT as BROWSER;
use niketsu_protocol::punch::{Description, ToIntroducer};
use niketsu_webrtc::{Control, PendingOffer};
use tracing::{debug, info, warn};

use super::Session;
use super::punch::Via;

/// An offer or an answer that is ready, or what the offerer dials.
pub(crate) enum Made {
    /// Boxed, as natively it holds all of WebRTC's state.
    Offer(
        PeerId,
        Via,
        Result<(Description, Box<PendingOffer>), niketsu_webrtc::Error>,
    ),
    Answer(PeerId, Via, Result<Description, niketsu_webrtc::Error>),
    Dial(PeerId, Result<Multiaddr, niketsu_webrtc::Error>),
}

/// An attempt to meet `peer` that came to nothing before or with its dial.
#[derive(Debug)]
pub(crate) struct Missed {
    pub peer: PeerId,
}

pub(crate) struct Meetings {
    control: Control,
    browser: bool,
    /// The peers an attempt of this one's is under way to.
    under_way: HashSet<PeerId>,
    /// The offers that wait for their answers.
    offers: HashMap<PeerId, Box<PendingOffer>>,
    /// Dials of offers, until the swarm tells how they ended.
    dials: HashMap<ConnectionId, PeerId>,
    making: FuturesUnordered<BoxFuture<'static, Made>>,
}

impl Meetings {
    pub(crate) fn new(control: Control, browser: bool) -> Self {
        Self {
            control,
            browser,
            under_way: HashSet::new(),
            offers: HashMap::new(),
            dials: HashMap::new(),
            making: FuturesUnordered::new(),
        }
    }

    /// For a role whose swarm has no WebRTC transport, which meets no
    /// browser and answers no offer.
    #[cfg(test)]
    pub(crate) fn none() -> Self {
        let (_, control) = niketsu_webrtc::new(niketsu_webrtc::Config::default());
        Self::new(control, false)
    }

    pub(crate) fn browser(&self) -> bool {
        self.browser
    }

    /// The STUN server of the relay, known once it let this peer in.
    pub(crate) fn set_stun(&mut self, stun: Option<niketsu_webrtc::StunServer>) {
        self.control.set_stun(stun);
    }

    /// The next offer or answer that is ready; never while none is made.
    pub(crate) async fn next(&mut self) -> Made {
        match self.making.next().await {
            Some(made) => made,
            None => std::future::pending().await,
        }
    }
}

impl Session {
    /// Once the offer's dial opens, the attempt is over.
    pub(super) fn meet_on_opened(&mut self, peer: PeerId, connection: ConnectionId) {
        if self.meetings.dials.remove(&connection).is_some() {
            self.meetings.under_way.remove(&peer);
        }
    }

    /// A dial over WebRTC that failed is a meeting missed.
    pub(super) fn meet_on_dial_error(&mut self, connection: ConnectionId) -> Option<Missed> {
        let peer = self.meetings.dials.remove(&connection)?;
        warn!(%peer, "Failed to meet over WebRTC");
        self.meetings.under_way.remove(&peer);
        Some(Missed { peer })
    }

    /// Offers to meet `peer`, as whoever introduces the two told this peer.
    pub(super) fn meet_offer(&mut self, peer: PeerId, via: Via) {
        let meetings = &mut self.meetings;
        if self.links.is_linked(&peer) || !meetings.under_way.insert(peer) {
            return;
        }
        info!(%peer, "Offering to meet over WebRTC");
        let control = meetings.control.clone();
        let offer = async move {
            let offer = control.offer_description().await;
            Made::Offer(
                peer,
                via,
                offer.map(|(desc, pending)| (desc, Box::new(pending))),
            )
        };
        meetings.making.push(offer.boxed());
    }

    /// Answers the offer of `peer`, which came through whoever introduces
    /// the two.
    pub(super) fn meet_offered(&mut self, peer: PeerId, offer: Description, via: Via) {
        debug!(%peer, "Answering an offer to meet over WebRTC");
        let control = self.meetings.control.clone();
        let answer =
            async move { Made::Answer(peer, via, control.answer_description(&offer).await) };
        self.meetings.making.push(answer.boxed());
    }

    /// The answer of `peer` to this peer's offer: what to dial.
    pub(super) fn meet_answered(&mut self, peer: PeerId, answer: Description) {
        let Some(pending) = self.meetings.offers.remove(&peer) else {
            return debug!(%peer, "An answer to no offer");
        };
        let dial = async move { Made::Dial(peer, (*pending).accept_description(&answer).await) };
        self.meetings.making.push(dial.boxed());
    }

    pub(super) fn meet_made(&mut self, made: Made) -> Option<Missed> {
        let (peer, error) = match made {
            Made::Offer(peer, via, Ok((offer, pending))) => {
                self.meetings.offers.insert(peer, pending);
                self.say(via, ToIntroducer::Offer { peer, offer });
                return None;
            }
            Made::Answer(peer, via, Ok(answer)) => {
                self.say(via, ToIntroducer::Answer { peer, answer });
                return None;
            }
            // the offerer gives up in its own time
            Made::Answer(peer, _, Err(error)) => {
                warn!(%peer, %error, "No answer to an offer");
                return None;
            }
            Made::Dial(peer, Ok(addr)) => {
                let dial = DialOpts::peer_id(peer)
                    .addresses(vec![addr])
                    // a punch or the local network may be on their way too
                    .condition(PeerCondition::Always)
                    .build();
                let connection = dial.connection_id();
                match self.net.swarm.dial(dial) {
                    Ok(()) => {
                        self.meetings.dials.insert(connection, peer);
                        return None;
                    }
                    Err(e) => (peer, e.to_string()),
                }
            }
            Made::Offer(peer, _, Err(e)) | Made::Dial(peer, Err(e)) => (peer, e.to_string()),
        };
        warn!(%peer, %error, "Failed to meet over WebRTC");
        self.meetings.under_way.remove(&peer);
        self.meetings.offers.remove(&peer);
        Some(Missed { peer })
    }
}

//! Where one of two peers that a circuit leads between is a browser, they
//! meet over WebRTC: a browser can neither listen nor punch a hole. The one
//! who dialed the circuit offers, the other answers, both over the circuit,
//! and the offerer dials what the answer leads to. A browser knows itself,
//! and a desktop learns from identify that the other is one; two desktops
//! punch holes as they always did.
//!
//! An offer and an answer take up to a second, so they are made beside the
//! session's loop and handed back to it.

use std::collections::{HashMap, HashSet};

use futures::future::BoxFuture;
use futures::stream::FuturesUnordered;
use futures::{FutureExt, StreamExt};
use libp2p::core::ConnectedPoint;
use libp2p::request_response::{
    self, OutboundFailure, OutboundRequestId, ProtocolSupport, ResponseChannel,
};
use libp2p::swarm::ConnectionId;
use libp2p::swarm::dial_opts::{DialOpts, PeerCondition};
use libp2p::{Multiaddr, PeerId, StreamProtocol, identify};
use niketsu_webrtc::{Control, PendingOffer};
use tracing::{debug, info, warn};

use super::Session;
use super::member::Tagged;

const PROTOCOL: &str = "/niketsu-webrtc/1";

/// What a browser calls itself in identify.
pub(crate) const BROWSER: &str = "niketsu-browser";

/// The longest description taken. One names every address of its peer,
/// which is a few hundred bytes each.
const DESCRIPTION_MAXIMUM: u64 = 64 * 1024;

/// The answer to an offer, or why there is none.
pub(crate) type Answer = Result<String, String>;

type Codec = request_response::cbor::codec::Codec<Tagged<String>, Answer>;

pub(crate) type MeetBehaviour = request_response::Behaviour<Codec>;

pub(crate) fn behaviour() -> MeetBehaviour {
    let codec = Codec::default()
        .set_request_size_maximum(DESCRIPTION_MAXIMUM)
        .set_response_size_maximum(DESCRIPTION_MAXIMUM);
    let protocols = [(StreamProtocol::new(PROTOCOL), ProtocolSupport::Full)];
    request_response::Behaviour::with_codec(codec, protocols, request_response::Config::default())
}

/// An offer or an answer that is ready, or what the offerer dials.
pub(crate) enum Made {
    /// Boxed, as natively it holds all of WebRTC's state.
    Offer(
        PeerId,
        Result<(String, Box<PendingOffer>), niketsu_webrtc::Error>,
    ),
    Answer(
        ResponseChannel<Answer>,
        Result<String, niketsu_webrtc::Error>,
    ),
    Dial(PeerId, Result<Multiaddr, niketsu_webrtc::Error>),
}

/// An attempt to meet `peer` that came to nothing before its dial. A
/// failed dial is the swarm's to tell.
#[derive(Debug)]
pub(crate) struct Missed {
    pub peer: PeerId,
    /// The other speaks no WebRTC: an older niketsu.
    pub outdated: bool,
}

pub(crate) struct Meetings {
    control: Control,
    browser: bool,
    /// The circuits this peer dialed, on which it offers to a browser.
    dialed: HashMap<ConnectionId, PeerId>,
    /// The peers an attempt of this one's is under way to.
    under_way: HashSet<PeerId>,
    offers: HashMap<OutboundRequestId, (PeerId, Box<PendingOffer>)>,
    /// Dials of offers, until the swarm tells how they ended.
    dials: HashMap<ConnectionId, PeerId>,
    making: FuturesUnordered<BoxFuture<'static, Made>>,
}

impl Meetings {
    pub(crate) fn new(control: Control, browser: bool) -> Self {
        Self {
            control,
            browser,
            dialed: HashMap::new(),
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
    /// A circuit this peer dialed is where it offers, at once if it is a
    /// browser. Once the offer's dial opens, the attempt is over.
    pub(super) fn meet_on_opened(
        &mut self,
        peer: PeerId,
        connection: ConnectionId,
        endpoint: &ConnectedPoint,
    ) {
        let meetings = &mut self.meetings;
        if endpoint.is_relayed() && endpoint.is_dialer() {
            meetings.dialed.insert(connection, peer);
            if meetings.browser {
                self.offer(peer);
            }
        } else if meetings.dials.remove(&connection).is_some() {
            meetings.under_way.remove(&peer);
        }
    }

    pub(super) fn meet_on_closed(&mut self, connection: ConnectionId) {
        self.meetings.dialed.remove(&connection);
    }

    /// The other end of a circuit this peer dialed is a browser.
    pub(super) fn meet_on_identify(
        &mut self,
        peer: PeerId,
        connection: ConnectionId,
        info: &identify::Info,
    ) {
        if info.agent_version == BROWSER && self.meetings.dialed.contains_key(&connection) {
            self.offer(peer);
        }
    }

    /// A dial over WebRTC that failed is a meeting missed, although the
    /// circuit is still there: it is not what the room goes over.
    pub(super) fn meet_on_dial_error(&mut self, connection: ConnectionId) -> Option<Missed> {
        let peer = self.meetings.dials.remove(&connection)?;
        warn!(%peer, "Failed to meet over WebRTC");
        self.meetings.under_way.remove(&peer);
        Some(Missed {
            peer,
            outdated: false,
        })
    }

    fn offer(&mut self, peer: PeerId) {
        let meetings = &mut self.meetings;
        if self.links.is_linked(&peer) || !meetings.under_way.insert(peer) {
            return;
        }
        info!(%peer, "Offering to meet over WebRTC");
        let control = meetings.control.clone();
        let offer = async move {
            let offer = control.offer().await;
            Made::Offer(peer, offer.map(|(sdp, pending)| (sdp, Box::new(pending))))
        };
        meetings.making.push(offer.boxed());
    }

    pub(super) fn meet_made(&mut self, made: Made) -> Option<Missed> {
        let meetings = &mut self.meetings;
        let net = &mut self.net;
        let (peer, error) = match made {
            Made::Offer(peer, Ok((offer, pending))) => {
                let offer = net.membership.tag(offer);
                let meet = &mut net.swarm.behaviour_mut().transport.meet;
                let request = meet.send_request(&peer, offer);
                meetings.offers.insert(request, (peer, pending));
                return None;
            }
            Made::Answer(channel, answer) => {
                let answer = answer.map_err(|e| {
                    warn!(%e, "No answer to an offer");
                    e.to_string()
                });
                let meet = &mut net.swarm.behaviour_mut().transport.meet;
                if meet.send_response(channel, answer).is_err() {
                    debug!("An offer was given up before its answer");
                }
                return None;
            }
            Made::Dial(peer, Ok(addr)) => {
                let dial = DialOpts::peer_id(peer)
                    .addresses(vec![addr])
                    // the circuit is a connection already
                    .condition(PeerCondition::Always)
                    .build();
                let connection = dial.connection_id();
                match net.swarm.dial(dial) {
                    Ok(()) => {
                        meetings.dials.insert(connection, peer);
                        return None;
                    }
                    Err(e) => (peer, e.to_string()),
                }
            }
            Made::Offer(peer, Err(e)) | Made::Dial(peer, Err(e)) => (peer, e.to_string()),
        };
        warn!(%peer, %error, "Failed to meet over WebRTC");
        meetings.under_way.remove(&peer);
        Some(Missed {
            peer,
            outdated: false,
        })
    }

    pub(super) fn meet_event(
        &mut self,
        event: request_response::Event<Tagged<String>, Answer>,
    ) -> Option<Missed> {
        let meetings = &mut self.meetings;
        let net = &mut self.net;
        let (peer, request, outdated) = match event {
            request_response::Event::Message { peer, message, .. } => match message {
                request_response::Message::Request {
                    request: Tagged { tag, msg: offer },
                    channel,
                    ..
                } => {
                    let meet = &mut net.swarm.behaviour_mut().transport.meet;
                    if !net.membership.admits(&peer, &tag) {
                        warn!(%peer, "Refusing an offer of a peer outside the room");
                        let refusal = Err(String::from("Not a member of the room"));
                        meet.send_response(channel, refusal).ok();
                        return None;
                    }
                    debug!(%peer, "Answering an offer to meet over WebRTC");
                    let control = meetings.control.clone();
                    let answer = async move { Made::Answer(channel, control.answer(&offer).await) };
                    meetings.making.push(answer.boxed());
                    return None;
                }
                request_response::Message::Response {
                    request_id,
                    response,
                } => {
                    let (peer, pending) = meetings.offers.remove(&request_id)?;
                    match response {
                        Ok(answer) => {
                            let dial =
                                async move { Made::Dial(peer, (*pending).accept(&answer).await) };
                            meetings.making.push(dial.boxed());
                            return None;
                        }
                        Err(refusal) => {
                            warn!(%peer, %refusal, "An offer was refused");
                            (peer, request_id, false)
                        }
                    }
                }
            },
            request_response::Event::OutboundFailure {
                peer,
                request_id,
                error,
                ..
            } => {
                warn!(%peer, %error, "An offer went unanswered");
                let outdated = matches!(error, OutboundFailure::UnsupportedProtocols);
                (peer, request_id, outdated)
            }
            request_response::Event::InboundFailure { peer, error, .. } => {
                debug!(%peer, %error, "An offer was not answered");
                return None;
            }
            request_response::Event::ResponseSent { .. } => return None,
        };
        meetings.offers.remove(&request);
        meetings.under_way.remove(&peer);
        Some(Missed { peer, outdated })
    }
}

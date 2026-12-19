//! Users of niketsu as a test meets them: a whole core each, with a fake
//! player, library and storage, a real relay, and the network between them.
//! A scenario places them, has them do what a person does, and reads what
//! each is shown. The scenarios are in `tests/`.

use std::sync::Mutex;

use tracing::Level;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod net;
mod peer;
mod relay;
mod scenario;
mod stand_in;
mod wait;

pub use net::{Forwarder, Home, Net};
#[cfg(target_os = "linux")]
pub use net::{Link, Nat, enter_user_namespace};
pub use peer::{Peer, PlayerHandle, PlayerState, Shown, UiHandle, by_name};
pub use relay::Relay;
pub use scenario::{Joiner, all_see, two_peers_meet_in_a_room};
pub use stand_in::{MisleadingHost, OlderHost};
pub use wait::{eventually, within};

/// Counts the offers to meet over WebRTC by what the communicator logs, and
/// with `E2E_LOG` set, every peer of the scenario logs to stderr, which the
/// test runner shows for a failing scenario.
fn log() {
    let stderr = std::env::var_os("E2E_LOG").is_some().then(|| {
        let filter = Targets::new()
            .with_target("niketsu", Level::DEBUG)
            .with_target("libp2p_swarm", Level::DEBUG);
        tracing_subscriber::fmt::layer()
            .with_writer(std::io::stderr)
            .with_filter(filter)
    });
    let offers = Offers.with_filter(Targets::new().with_target(MEET, Level::INFO));
    tracing_subscriber::registry()
        .with(stderr)
        .with(offers)
        .try_init()
        .ok();
}

/// Where the communicator meets peers over WebRTC, and what it logs as it
/// makes an offer.
const MEET: &str = "niketsu_communicator::p2p::meet";
const OFFERING: &str = "Offering to meet over WebRTC";

/// The peers offers were made to, by every peer of the process.
static OFFERED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// How many offers to meet over WebRTC `peer` was made.
pub fn offers_to(peer: &Peer) -> usize {
    let offered = OFFERED.lock().unwrap();
    offered.iter().filter(|to| **to == peer.id).count()
}

struct Offers;

impl<S: tracing::Subscriber> Layer<S> for Offers {
    fn on_event(&self, event: &tracing::Event<'_>, _: tracing_subscriber::layer::Context<'_, S>) {
        #[derive(Default)]
        struct Fields {
            message: String,
            peer: String,
        }
        impl tracing::field::Visit for Fields {
            fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
                match field.name() {
                    "message" => self.message = format!("{value:?}"),
                    "peer" => self.peer = format!("{value:?}"),
                    _ => {}
                }
            }
        }
        let mut fields = Fields::default();
        event.record(&mut fields);
        if fields.message == OFFERING {
            OFFERED.lock().unwrap().push(fields.peer);
        }
    }
}

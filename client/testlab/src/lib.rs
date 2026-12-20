//! Users of niketsu as a test meets them: a whole core each, with a fake
//! player, library and storage, a real relay, and the network between them.
//! A scenario places them, has them do what a person does, and reads what
//! each is shown. The scenarios are in `tests/`.

use std::cell::RefCell;
use std::sync::Mutex;

use tracing::Level;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::Targets;
use tracing_subscriber::fmt::format::{Format, Writer};
use tracing_subscriber::fmt::{FmtContext, FormatEvent, FormatFields};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;

mod episode;
mod net;
mod peer;
mod relay;
mod scenario;
mod stand_in;
mod wait;

pub use episode::Episode;
pub use net::{Forwarder, Home, Net};
#[cfg(target_os = "linux")]
pub use net::{Link, Nat, enter_user_namespace};
pub use peer::{Peer, PlayerHandle, PlayerState, Shown, UiHandle, by_name};
pub use relay::Relay;
pub use scenario::{
    HOST_LOST, Joiner, RELAY_LOST, UNREACHABLE, all_see, playback_control_reaches_the_other_peer,
    select, two_peers_meet_in_a_room,
};
pub use stand_in::{MisleadingHost, OlderHost};
pub use wait::{eventually, within};

/// Counts the offers to meet over WebRTC by what the communicator logs.
/// With `to_stderr`, as in the lab, every peer of the scenario logs to
/// stderr what niketsu says at INFO, which the test runner shows for a
/// failing scenario: enough to read where it stopped. With `TESTLAB_LOG`
/// set, on either network, it logs everything, libp2p's swarm too. With
/// `TESTLAB_LOG=late` everything is kept in memory and written only when
/// the scenario fails: a failure that comes of how peers happen to be timed
/// may not come while each line is written as it is logged. The first call
/// decides, for the whole process.
fn log(to_stderr: bool) {
    let asked = std::env::var_os("TESTLAB_LOG");
    let late = asked.as_deref().is_some_and(|asked| asked == "late");
    let everything = asked.is_some() && !late;
    let kept = late.then(|| {
        let before = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| {
            let kept = std::mem::take(&mut *KEPT.lock().unwrap());
            std::io::Write::write_all(&mut std::io::stderr(), &kept).ok();
            before(panic);
        }));
        let filter = Targets::new()
            .with_target("niketsu", Level::DEBUG)
            .with_target("libp2p_swarm", Level::DEBUG);
        tracing_subscriber::fmt::layer()
            .with_ansi(false)
            .with_writer(|| Kept)
            .with_filter(filter)
    });
    let stderr = (to_stderr || everything).then(|| {
        let filter = match everything {
            true => Targets::new()
                .with_target("niketsu", Level::DEBUG)
                .with_target("libp2p_swarm", Level::DEBUG),
            false => Targets::new().with_target("niketsu", Level::INFO),
        };
        tracing_subscriber::fmt::layer()
            .event_format(Whose(Format::default()))
            .with_writer(std::io::stderr)
            .with_filter(filter)
    });
    let offers = Offers.with_filter(Targets::new().with_target(MEET, Level::INFO));
    tracing_subscriber::registry()
        .with(stderr)
        .with(kept)
        .with(offers)
        .try_init()
        .ok();
}

/// What was logged and is written only if the scenario fails.
static KEPT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

struct Kept;

impl std::io::Write for Kept {
    fn write(&mut self, line: &[u8]) -> std::io::Result<usize> {
        KEPT.lock().unwrap().extend_from_slice(line);
        Ok(line.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

thread_local! {
    /// Whose thread this is. In the lab every task of a peer runs on the
    /// one thread of its device, which is named after the peer as it starts.
    static WHOSE: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Puts the name of whose thread it is before each line, see [`WHOSE`].
struct Whose(Format);

impl<S, N> FormatEvent<S, N> for Whose
where
    S: tracing::Subscriber + for<'a> LookupSpan<'a>,
    N: for<'a> FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &FmtContext<'_, S, N>,
        mut writer: Writer<'_>,
        event: &tracing::Event<'_>,
    ) -> std::fmt::Result {
        WHOSE.with_borrow(|whose| match whose {
            Some(name) => write!(writer, "{name}: "),
            None => Ok(()),
        })?;
        self.0.format_event(ctx, writer, event)
    }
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

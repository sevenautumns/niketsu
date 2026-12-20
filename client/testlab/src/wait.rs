//! A scenario waits for what must eventually hold, never for a fixed time.

use std::time::{Duration, Instant};

/// How long a scenario waits for the network to deliver. Generous, because
/// joining a room takes a relay round trip and a hole punch; a passing
/// scenario never waits this long.
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);

/// Waits until `holds`, panicking with `what` if the network never gets
/// there.
pub async fn eventually(what: &str, holds: impl Fn() -> bool) {
    within(PATIENCE, what, holds).await
}

/// Like [`eventually`], for what has to come about before `patience` is up.
pub async fn within(patience: Duration, what: &str, holds: impl Fn() -> bool) {
    let deadline = Instant::now() + patience;
    while !holds() {
        assert!(Instant::now() < deadline, "never happened: {what}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

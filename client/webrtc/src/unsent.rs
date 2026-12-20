//! How much that is written may not have reached the other end yet: a
//! short time of what the link takes. What is unsent delays all that is
//! written after it, a ping as well. Natively what is under way counts
//! too, so the link is filled only if as much as a round trip carries may
//! be unsent; a browser counts only what waits in front of its own SCTP,
//! which keeps what is under way itself. Both sides use this one rule.

use std::time::Duration;

use n0_future::time::Instant;

/// What may be unsent from the start, and at least: on a link of 2 Mbit/s
/// with a router's queue of 200 ms it keeps a ping under 1.6 s while a
/// video streams; 128 KiB made it 3.1 s, of the 3 s a ping has.
const LEAST: usize = 64 * 1024;

/// What may be unsent at most: what str0m takes in before it acknowledges.
/// More cannot be under way to it, and would only wait.
pub(crate) const MOST: usize = 1024 * 1024;

/// How much of the link's time may be unsent. Half a second overran a
/// router's queue of 200 ms on 10 Mbit/s: datagrams were lost, and a ping
/// waited 0.9 s instead of 0.4.
const AHEAD: Duration = Duration::from_millis(200);

/// How long the rate is measured over at least: longer than most round
/// trips, so that it is the link that is seen and not one burst of
/// acknowledgements.
const WINDOW: Duration = Duration::from_millis(250);

#[derive(Debug)]
pub(crate) struct Unsent {
    limit: usize,
    /// All that was written.
    written: u64,
    /// Since when the limit has held the writer back.
    held: Option<Held>,
}

#[derive(Debug)]
struct Held {
    since: Instant,
    written: u64,
    buffered: usize,
    /// Whether the buffer never ran empty since.
    busy: bool,
}

impl Default for Unsent {
    fn default() -> Self {
        Self {
            limit: LEAST,
            written: 0,
            held: None,
        }
    }
}

impl Unsent {
    pub(crate) fn limit(&self) -> usize {
        self.limit
    }

    /// Whether `n` bytes may be written at `now`, with `buffered` unsent;
    /// if so, they count as written. A refusal holds the writer back, and
    /// what leaves the buffer from then on is what the link takes: the
    /// limit follows it. It only grows if the buffer ran empty meanwhile,
    /// as a writer that has little to say makes the link seem slow.
    pub(crate) fn allows(&mut self, now: Instant, buffered: usize, n: usize) -> bool {
        if let Some(held) = &mut self.held {
            // nothing is written between two calls: empty now, the buffer
            // may have been for a while
            held.busy &= buffered > 0;
            let elapsed = now.saturating_duration_since(held.since);
            if elapsed >= WINDOW {
                let drained = (self.written - held.written + held.buffered as u64)
                    .saturating_sub(buffered as u64);
                let ahead = drained as f64 * AHEAD.as_secs_f64() / elapsed.as_secs_f64();
                let fits = (ahead as usize).clamp(LEAST, MOST);
                self.limit = match held.busy {
                    true => fits,
                    false => self.limit.max(fits),
                };
                self.held = None;
            }
        }
        if buffered + n <= self.limit {
            self.written += n as u64;
            return true;
        }
        let written = self.written;
        self.held.get_or_insert(Held {
            since: now,
            written,
            buffered,
            busy: true,
        });
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    /// What a writer writes at a time.
    const MESSAGE: usize = 16 * 1024;

    /// A writer that always has more, for `ms` from `start`, on a link
    /// that takes `per_ms` bytes a millisecond: the limit then.
    fn saturate(unsent: &mut Unsent, start: Instant, per_ms: usize, ms: u32) -> usize {
        let mut buffered: usize = 0;
        for t in 0..ms {
            buffered = buffered.saturating_sub(per_ms);
            while unsent.allows(start + MS * t, buffered, MESSAGE) {
                buffered += MESSAGE;
            }
        }
        unsent.limit()
    }

    fn saturated(per_ms: usize, ms: u32) -> usize {
        saturate(&mut Unsent::default(), Instant::now(), per_ms, ms)
    }

    #[test]
    fn the_limit_grows_to_a_fifth_of_a_second_of_the_link() {
        // 4 Mbit/s: 500 bytes a millisecond
        let limit = saturated(500, 2_000);
        assert!((95_000..=100_000).contains(&limit), "{limit}");
        // 50 Mbit/s, of which more than str0m takes at once
        assert_eq!(saturated(6_250, 2_000), MOST);
    }

    #[test]
    fn a_link_that_slows_down_shrinks_it() {
        let mut unsent = Unsent::default();
        let start = Instant::now();
        assert_eq!(saturate(&mut unsent, start, 6_250, 2_000), MOST);
        let limit = saturate(&mut unsent, start + MS * 2_000, 500, 3_000);
        assert!((95_000..=100_000).contains(&limit), "{limit}");
    }

    #[test]
    fn a_slow_link_keeps_the_least() {
        // 2 Mbit/s
        assert_eq!(saturated(250, 3_000), LEAST);
    }

    #[test]
    fn a_writer_with_little_to_say_does_not_shrink_it() {
        let mut unsent = Unsent::default();
        let start = Instant::now();
        let grown = saturate(&mut unsent, start, 1_000, 1_000);
        assert!(grown > LEAST, "{grown}");
        // quiet for a second, while the buffer runs empty, then a little
        assert!(unsent.allows(start + MS * 2_000, 0, 1));
        assert!(unsent.allows(start + MS * 2_500, 0, 1));
        assert_eq!(unsent.limit(), grown);
    }

    #[test]
    fn a_writer_never_held_back_keeps_the_least() {
        let mut unsent = Unsent::default();
        let start = Instant::now();
        for t in 0..1_000 {
            assert!(unsent.allows(start + MS * t, 0, MESSAGE));
        }
        assert_eq!(unsent.limit(), LEAST);
    }
}

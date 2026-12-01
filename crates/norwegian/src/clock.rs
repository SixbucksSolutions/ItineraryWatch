//! The clock the adapter's deadline is measured on (D89).
//!
//! RFC 2119 keywords; the capitals are load-bearing.
//!
//! - A [`Clock`] MUST be monotonic: a later call MUST NOT return less than an earlier one. The
//!   adapter measures the time a read has spent as the difference of two of its readings.
//! - [`MonotonicClock`] is the real one, from [`std::time::Instant`]. A test MAY give the adapter
//!   its own [`Clock`], so that the deadline is tested without waiting.

use std::time::{Duration, Instant};

/// A monotonic clock: the time since a fixed origin.
pub trait Clock {
    /// The time since the clock's origin.
    fn now(&self) -> Duration;
}

/// The real clock, from [`std::time::Instant`]: its origin is when it was made.
#[derive(Clone, Copy, Debug)]
pub struct MonotonicClock {
    /// When the clock was made.
    origin: Instant,
}

impl MonotonicClock {
    /// A clock whose origin is now.
    #[must_use]
    pub fn new() -> Self {
        Self {
            origin: Instant::now(),
        }
    }
}

impl Default for MonotonicClock {
    fn default() -> Self {
        Self::new()
    }
}

impl Clock for MonotonicClock {
    fn now(&self) -> Duration {
        self.origin.elapsed()
    }
}

#[cfg(test)]
mod tests {
    use super::{Clock, MonotonicClock};

    #[test]
    fn the_real_clock_does_not_go_back() {
        let clock = MonotonicClock::default();
        let first = clock.now();
        assert!(clock.now() >= first);
    }
}

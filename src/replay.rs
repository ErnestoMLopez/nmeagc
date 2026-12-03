use std::ops::ControlFlow;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// Minimum playback speed.
///
/// Callers must not go below this value: it keeps scaled timestamp deltas within a safe range for
/// the sleep clock.
pub const MIN_REPLAY_SPEED: f64 = 0.01;

/// Trait for timestamp types so they can pace a replayed stream.
///
/// Implementations define the protocol's delta semantics, including how to handle out-of-order
/// timestamps, rollover, and the maximum accepted gap.
pub trait ReplayTimestamp: Copy {
    /// Returns the elapsed time from `earlier` to `self`, or `None` if the pair does not form a
    /// valid replay interval.
    ///
    /// Implementations should bound the returned duration so it can be scaled by
    /// [`MIN_REPLAY_SPEED`] without overflowing [`Duration`].
    fn delta_since(self, earlier: Self) -> Option<Duration>;
}

/// Controls the speed of a replayed stream using the timestamps of its records.
#[derive(Debug)]
pub struct ReplayThrottle<T: ReplayTimestamp> {
    /// Playback speed multiplier.
    speed: f64,
    /// Last timestamp used to schedule the stream.
    last_time: Option<T>,
}

impl<T: ReplayTimestamp> ReplayThrottle<T> {
    /// Creates a throttle that scales timestamp deltas by `speed`.
    pub fn new(speed: f64) -> Self {
        Self {
            speed,
            last_time: None,
        }
    }

    /// Returns the timestamp delta since the previous epoch, if any.
    ///
    /// Sentences sharing the same timestamp belong to the same epoch and do not produce a delta.
    /// The timestamp becomes the new baseline even when the delta is rejected, so an out-of-order
    /// timestamp resynchronizes the replay.
    pub fn delta_time(&mut self, time: Option<T>) -> Option<Duration> {
        let time = time?;
        let last = self.last_time.replace(time)?;

        time.delta_since(last).filter(|delta| !delta.is_zero())
    }

    /// Sleeps for the playback delay corresponding to the timestamp delta.
    ///
    /// Returns `ControlFlow::Break` if the application stopped while waiting.
    pub fn sleep_delay(
        &self,
        delta: Option<Duration>,
        app_running: &AtomicBool,
    ) -> ControlFlow<()> {
        const CHECK_INTERVAL: Duration = Duration::from_millis(50);

        // Timestamp implementations bound their deltas and callers respect the speed floor,
        // so this division stays within the range of `Duration`.
        let delay = delta.map_or(Duration::ZERO, |d| d.div_f64(self.speed));
        let finish_time = Instant::now() + delay;

        loop {
            if !app_running.load(Ordering::Relaxed) {
                return ControlFlow::Break(());
            }

            let remaining = finish_time.saturating_duration_since(Instant::now());

            if remaining.is_zero() {
                return ControlFlow::Continue(());
            }

            thread::sleep(remaining.min(CHECK_INTERVAL));
        }
    }
}

/// Parses and validates a playback speed.
///
/// The speed must be a finite number of at least [`MIN_REPLAY_SPEED`].
pub fn parse_replay_speed(value: &str) -> Result<f64, String> {
    let speed = value
        .parse::<f64>()
        .map_err(|_| "replay speed must be a number".to_string())?;

    if speed.is_finite() && speed >= MIN_REPLAY_SPEED {
        Ok(speed)
    } else {
        Err(format!(
            "replay speed must be a finite number of at least {MIN_REPLAY_SPEED}"
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, Instant};

    use super::*;

    #[derive(Clone, Copy, Debug)]
    struct TestTime(u64);

    impl ReplayTimestamp for TestTime {
        fn delta_since(self, earlier: Self) -> Option<Duration> {
            Some(Duration::from_secs(self.0.checked_sub(earlier.0)?))
        }
    }

    #[test]
    fn delta_time_starts_without_delay() {
        let mut throttle = ReplayThrottle::<TestTime>::new(1.0);

        assert_eq!(throttle.delta_time(Some(TestTime(10))), None);
    }

    #[test]
    fn delta_time_ignores_the_same_timestamp() {
        let mut throttle = ReplayThrottle::<TestTime>::new(1.0);
        throttle.delta_time(Some(TestTime(10)));

        assert_eq!(throttle.delta_time(Some(TestTime(10))), None);
    }

    #[test]
    fn delta_time_returns_the_timestamp_delta() {
        let mut throttle = ReplayThrottle::<TestTime>::new(1.0);
        throttle.delta_time(Some(TestTime(10)));

        assert_eq!(
            throttle.delta_time(Some(TestTime(11))),
            Some(Duration::from_secs(1))
        );
    }

    #[test]
    fn rejected_timestamp_resynchronizes_the_baseline() {
        let mut throttle = ReplayThrottle::<TestTime>::new(1.0);
        throttle.delta_time(Some(TestTime(10)));

        assert_eq!(throttle.delta_time(Some(TestTime(5))), None);
        assert_eq!(
            throttle.delta_time(Some(TestTime(6))),
            Some(Duration::from_secs(1))
        );
    }

    #[test]
    fn replay_speed_scales_the_delay() {
        let throttle = ReplayThrottle::<TestTime>::new(1000.0);
        let running = AtomicBool::new(true);
        let start = Instant::now();

        assert_eq!(
            throttle.sleep_delay(Some(Duration::from_secs(1)), &running),
            ControlFlow::Continue(())
        );

        // At 1000x, a one-second delta is replayed in about one millisecond.
        assert!(start.elapsed() < Duration::from_millis(500));
    }

    #[test]
    fn replay_delay_ignores_missing_delta() {
        let throttle = ReplayThrottle::<TestTime>::new(1.0);
        let running = AtomicBool::new(true);

        assert_eq!(
            throttle.sleep_delay(None, &running),
            ControlFlow::Continue(())
        );
    }

    #[test]
    fn replay_delay_stops_when_shutdown_is_requested() {
        let throttle = ReplayThrottle::<TestTime>::new(1.0);
        let running = AtomicBool::new(false);

        assert_eq!(
            throttle.sleep_delay(Some(Duration::from_secs(60)), &running),
            ControlFlow::Break(())
        );
    }
}

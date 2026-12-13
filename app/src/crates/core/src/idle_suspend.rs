//! Opt-in silence timer for a single A2DP loopback stream.
use std::time::{Duration, Instant};

pub(crate) struct IdleSuspend {
    delay: Duration,
    previous: Option<(u64, u64)>,
    since: Option<Instant>,
    pub suspended: bool,
}

impl IdleSuspend {
    pub fn from_env() -> Option<Self> {
        Self::new(std::env::var("BLUECASTER_IDLE_SUSPEND_SECS").ok()?.trim().parse().ok()?)
    }

    fn new(seconds: u32) -> Option<Self> {
        (seconds > 0).then_some(Self {
            delay: Duration::from_secs(seconds.into()),
            previous: None,
            since: None,
            suspended: false,
        })
    }

    /// Require fresh silence, not a stalled capture or a low volume level.
    pub fn due(&mut self, now: Instant, counts: Option<(u64, u64)>) -> bool {
        let previous = std::mem::replace(&mut self.previous, counts);
        if let (Some((audio, silence)), Some((a, s))) = (previous, counts)
            && a == audio
            && s > silence
        {
            return now.duration_since(*self.since.get_or_insert(now)) >= self.delay;
        }
        self.since = None;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_continuous_silence() {
        assert!(IdleSuspend::new(0).is_none());
        let mut timer = IdleSuspend::new(3).unwrap();
        let t = Instant::now();
        let mut tick = |n, c| timer.due(t + Duration::from_secs(n), c);
        assert!(!tick(0, Some((0, 0))));
        assert!(!tick(1, Some((0, 1))));
        assert!(!tick(3, Some((0, 3))));
        assert!(!tick(4, Some((1, 4)))); // a short notification
        assert!(!tick(5, Some((1, 5))));
        assert!(!tick(8, Some((1, 5)))); // stalled
        assert!(!tick(9, Some((1, 6))));
        assert!(!tick(12, None)); // call or lost connection
        assert!(!tick(13, Some((0, 0))));
        assert!(!tick(14, Some((0, 1))));
        assert!(tick(17, Some((0, 4))));
    }
}

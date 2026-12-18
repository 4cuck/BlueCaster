//! Opt-in silence timer for a single A2DP loopback stream.
use std::time::{Duration, Instant};

/// How long to wait before asking again after three refused Starts
pub(crate) const GIVE_UP_PAUSE: Duration = Duration::from_secs(5);

pub(crate) struct IdleSuspend {
    delay: Duration,
    previous: Option<(u64, u64)>,
    since: Option<Instant>,
    suspended: bool,
    failures: u8,
    retry_at: Option<Instant>,
    stale: bool,
}

impl IdleSuspend {
    pub fn new(seconds: u32) -> Option<Self> {
        (seconds > 0).then_some(Self {
            delay: Duration::from_secs(seconds.into()),
            previous: None,
            since: None,
            suspended: false,
            failures: 0,
            retry_at: None,
            stale: false,
        })
    }

    pub fn reset(&mut self) {
        self.previous = None;
        self.since = None;
        self.suspended = false;
        self.failures = 0;
        self.retry_at = None;
        self.stale = false;
    }

    pub fn suspend(&mut self) {
        self.reset();
        self.suspended = true;
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// A late Start, including one from the peer, releases the hold even
    /// during backoff. Keep polling the rest of the session between tries.
    pub fn resume(&self, now: Instant, streaming: bool, waiting: bool) -> Resume {
        if streaming {
            Resume::Release
        } else if waiting || self.retry_at.is_some_and(|at| now < at) {
            Resume::Wait
        } else {
            Resume::Start
        }
    }

    /// Two retries after the initial Start, measured from its completion.
    /// After the third refusal (headphones busy with another source, such as
    /// a phone playing), stay suspended and try again after [`GIVE_UP_PAUSE`]
    /// with fresh audio: false then, and the caller drops the audio held.
    pub fn retry(&mut self, now: Instant) -> bool {
        self.failures += 1;
        if self.failures >= 3 {
            self.failures = 0;
            self.retry_at = Some(now + GIVE_UP_PAUSE);
            self.stale = true;
            return false;
        }
        self.retry_at = Some(now + Duration::from_millis(100 * u64::from(self.failures)));
        true
    }

    /// The audio held is from before a pause after refusals: drop it
    /// before the next Start (once)
    pub fn take_stale(&mut self) -> bool {
        std::mem::take(&mut self.stale)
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

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Resume {
    Wait,
    Release,
    Start,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejected_and_late_start() {
        let mut timer = IdleSuspend::new(3).unwrap();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        timer.suspend();
        assert_eq!(timer.resume(t, false, true), Resume::Wait);
        assert_eq!(timer.resume(t, false, false), Resume::Start);
        assert!(timer.retry(t));
        assert_eq!(timer.resume(at(99), false, false), Resume::Wait);
        assert_eq!(timer.resume(at(99), true, false), Resume::Release);
        assert_eq!(timer.resume(at(100), false, false), Resume::Start);
        assert!(timer.retry(at(100)));
        assert_eq!(timer.resume(at(299), false, false), Resume::Wait);
        assert_eq!(timer.resume(at(300), false, false), Resume::Start);
        // A third refusal: still suspended, a pause, then fresh audio
        assert!(!timer.retry(at(300)));
        assert!(timer.suspended());
        let after = at(300) + GIVE_UP_PAUSE;
        assert_eq!(timer.resume(after - Duration::from_millis(1), false, false), Resume::Wait);
        assert_eq!(timer.resume(after - Duration::from_millis(1), true, false), Resume::Release);
        assert_eq!(timer.resume(after, false, true), Resume::Wait);
        assert_eq!(timer.resume(after, false, false), Resume::Start);
        assert!(timer.take_stale());
        assert!(!timer.take_stale());
        // The count starts again: two more retries
        assert!(timer.retry(after));
        assert!(timer.retry(after + Duration::from_millis(100)));
        assert!(!timer.retry(after + Duration::from_millis(300)));
        timer.reset();
        assert!(!timer.take_stale());
        assert!(!timer.suspended());
        timer.suspend();
        assert_eq!(timer.resume(t, false, false), Resume::Start);
        assert!(timer.retry(t));
    }

    #[test]
    fn a_call_discards_elapsed_silence() {
        let mut timer = IdleSuspend::new(3).unwrap();
        let start_of_test = Instant::now();
        let at = |n| start_of_test + Duration::from_secs(n);
        assert!(!timer.due(at(0), Some((0, 0))));
        assert!(!timer.due(at(1), Some((0, 1))));
        timer.reset();
        assert!(!timer.due(at(30), Some((0, 30))));
        assert!(!timer.due(at(31), Some((0, 31))));
        assert!(!timer.due(at(33), Some((0, 33))));
        assert!(timer.due(at(34), Some((0, 34))));
    }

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

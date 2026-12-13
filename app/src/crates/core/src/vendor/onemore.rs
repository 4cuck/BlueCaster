//! 1MORE SonoFlow headphones: noise control over their serial port service
//! ([`super::control`]).
//!
//! Only fixed requests are sent, byte for byte as 1MORE's app sends them: the
//! framing is not understood well enough to build others. A request starts
//! `11 01 00 | command`; an answer starts `01 01 00 | command` and carries its
//! value in byte 9 of 10. The noise control is read with 0x5F and written
//! with 0x5E; its values are 00 off, 01 noise cancelling, 03 transparency.
//!
//! The read is sent when the channel opens, and again when no answer comes.
//! A read answer with one of those values offers the three modes; no answer,
//! no noise control. Whether a write is answered is not known, so the mode is
//! read back after it: shown once the read-back gives it, and dropped from
//! the modes offered when two read-backs give another one. Nothing else is
//! ever written. The battery is the headphones' own, not per bud: not shown.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode shown comes from the headphones' read answers alone. The app's
//! requests carry nothing needed, and a write is not taken as done.
//!
//! No Device ID record or service of 1MORE's own is known: only developer
//! mode's "Always" uses the protocol. Not tried with real headphones yet
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::NoiseMode;

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 1] = [Place::Service(SERIAL_PORT)];

/// The noise control of [`super::Vendor::control`]
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(SonoFlow::default())
}

const NOISE_READ: [u8; 9] = [0x11, 0x01, 0x00, 0x5F, 0x00, 0x00, 0x00, 0x0C, 0x43];
/// Followed by the value
const NOISE_WRITE: [u8; 9] = [0x11, 0x01, 0x00, 0x5E, 0x00, 0x01, 0x00, 0x13, 0x5C];
const ANSWER: [u8; 3] = [0x01, 0x01, 0x00];
const CMD_NOISE_READ: u8 = 0x5F;
const ANSWER_LEN: usize = 10;
/// More held than this without an answer: not theirs, dropped
const MAX_HELD: usize = 256;

const MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

/// How long a read's answer is waited for
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// Reads sent per answer wanted
const MAX_READS: u32 = 3;
/// From a write to its read-back
const SETTLE: Duration = Duration::from_millis(700);
/// Read-backs giving another mode before the one asked for counts as refused
const MAX_CHECKS: u32 = 2;

fn noise_write(mode: NoiseMode) -> Vec<u8> {
    let value = match mode {
        NoiseMode::Off => 0x00,
        NoiseMode::NoiseCancellation => 0x01,
        NoiseMode::Transparency => 0x03,
        // Never offered
        NoiseMode::Adaptive => 0x00,
    };
    let mut f = NOISE_WRITE.to_vec();
    f.push(value);
    f
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0x00 => Some(NoiseMode::Off),
        0x01 => Some(NoiseMode::NoiseCancellation),
        0x03 => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// The values of noise control read answers in `buf`, the rest kept for
/// more bytes. Other answers are skipped (their length is not known).
fn noise_values(buf: &mut Vec<u8>) -> Vec<u8> {
    let mut got = Vec::new();
    loop {
        let Some(i) = buf.windows(ANSWER.len()).position(|w| w == ANSWER) else {
            // Keep what may be the start of an answer
            let keep = buf.len().min(ANSWER.len() - 1);
            buf.drain(..buf.len() - keep);
            break;
        };
        buf.drain(..i);
        if buf.len() < 4 {
            break;
        }
        if buf[3] != CMD_NOISE_READ {
            buf.drain(..ANSWER.len());
            continue;
        }
        if buf.len() < ANSWER_LEN {
            break;
        }
        got.push(buf[ANSWER_LEN - 1]);
        buf.drain(..ANSWER_LEN);
    }
    if buf.len() > MAX_HELD {
        buf.clear();
    }
    got
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    /// A read's answer
    Answer,
    /// A read-back after a write
    ReadBack,
}

#[derive(Default)]
struct SonoFlow {
    buf: Vec<u8>,
    /// Reads sent since the last answer
    reads: u32,
    due: Option<(Due, Instant)>,
    /// The mode asked for, and its read-backs that gave another one
    asked: Option<(NoiseMode, u32)>,
    /// Modes the headphones turned down
    refused: Vec<NoiseMode>,
    answered: bool,
}

impl SonoFlow {
    fn read(&mut self, now: Instant, out: &mut Out) {
        out.send(NOISE_READ.to_vec());
        self.reads += 1;
        self.due = Some((Due::Answer, now + ANSWER_WAIT));
    }

    fn offer(&self, out: &mut Out) {
        out.status.noise_modes = MODES.iter().copied().filter(|m| !self.refused.contains(m)).collect();
    }

    fn answer(&mut self, value: u8, now: Instant, out: &mut Out) {
        let mode = noise_mode(value);
        if !self.answered {
            self.answered = true;
            tracing::info!("1MORE: noise control answers ({mode:?})");
            self.offer(out);
        }
        self.reads = 0;
        self.due = None;
        out.status.noise = mode;
        if let Some(m) = mode
            && self.refused.contains(&m)
        {
            self.refused.retain(|&r| r != m);
            self.offer(out);
        }
        let Some((asked, checks)) = self.asked else { return };
        if mode == Some(asked) {
            self.asked = None;
        } else if checks + 1 < MAX_CHECKS {
            self.asked = Some((asked, checks + 1));
            self.due = Some((Due::ReadBack, now + SETTLE));
        } else {
            tracing::info!("1MORE: {asked:?} not taken, no longer offered");
            self.asked = None;
            self.refused.push(asked);
            self.offer(out);
        }
    }
}

impl Protocol for SonoFlow {
    fn name(&self) -> &'static str {
        "1MORE"
    }

    fn start(&mut self, out: &mut Out) {
        self.read(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.buf.extend_from_slice(data);
        for value in noise_values(&mut self.buf) {
            self.answer(value, Instant::now(), out);
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        out.send(noise_write(mode));
        self.asked = Some((mode, 0));
        self.reads = 0;
        self.due = Some((Due::ReadBack, Instant::now() + SETTLE));
    }

    fn deadline(&self) -> Option<Instant> {
        self.due.map(|(_, at)| at)
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        let Some((due, at)) = self.due else { return };
        if at > now {
            return;
        }
        match due {
            Due::ReadBack => {
                self.reads = 0;
                self.read(now, out);
            }
            Due::Answer if self.reads < MAX_READS => self.read(now, out),
            Due::Answer => {
                tracing::info!("1MORE: no answer to {} noise control reads", self.reads);
                self.due = None;
                self.asked = None;
            }
        }
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        // The app's requests: nothing in them is needed
        if !from_earbuds {
            return;
        }
        self.buf.extend_from_slice(data);
        for value in noise_values(&mut self.buf) {
            // A value not known: no mode rather than a wrong one
            out.status.noise = noise_mode(value);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoiseMode::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// A noise control read answer with `value`
    fn answer(value: u8) -> Vec<u8> {
        vec![0x01, 0x01, 0x00, CMD_NOISE_READ, 0x00, 0x00, 0x00, 0x00, 0x00, value]
    }

    fn started() -> (SonoFlow, Out) {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.start(&mut out);
        (s, out)
    }

    #[test]
    fn requests_are_the_apps() {
        assert_eq!(NOISE_READ.to_vec(), hex("11 01 00 5f 00 00 00 0c 43"));
        assert_eq!(noise_write(Off), hex("11 01 00 5e 00 01 00 13 5c 00"));
        assert_eq!(noise_write(NoiseCancellation), hex("11 01 00 5e 00 01 00 13 5c 01"));
        assert_eq!(noise_write(Transparency), hex("11 01 00 5e 00 01 00 13 5c 03"));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        let mut buf = Vec::new();
        let a = answer(3);
        let mut got = Vec::new();
        for b in &a {
            buf.push(*b);
            got.extend(noise_values(&mut buf));
        }
        assert_eq!(got, vec![3]);
        // Noise, another answer (device info, 19 bytes), then two noise answers
        let mut bytes = hex("AA 01 01 00 4E 00 00 00 00 00 01 02 03 50 00 00 00 00 00");
        bytes.extend(answer(1));
        bytes.extend(answer(0));
        assert_eq!(noise_values(&mut bytes), vec![1, 0]);
        assert!(bytes.is_empty());
    }

    #[test]
    fn read_answer_offers_the_modes() {
        let (mut s, mut out) = started();
        assert!(out.status.noise_modes.is_empty());
        s.received(&answer(1), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(s.deadline().is_none());
    }

    #[test]
    fn no_answer_no_noise_control() {
        let (mut s, mut out) = started();
        for _ in 0..MAX_READS {
            let due = s.deadline().unwrap();
            s.timer(due, &mut out);
        }
        assert!(s.deadline().is_none());
        assert_eq!(s.reads, MAX_READS);
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn write_confirmed_by_read_back() {
        let (mut s, mut out) = started();
        s.received(&answer(0), &mut out);
        s.set_noise(Transparency, &mut out);
        // Not shown before the read-back
        assert_eq!(out.status.noise, Some(Off));
        let due = s.deadline().unwrap();
        s.timer(due, &mut out);
        assert_eq!(s.due.map(|d| d.0), Some(Due::Answer));
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(s.asked.is_none());
        assert!(s.deadline().is_none());
    }

    #[test]
    fn watched_answers_in_pieces_and_interleaved() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        let a = answer(3);
        let read = NOISE_READ;
        s.observe(&read[..4], false, &mut out);
        s.observe(&a[..5], true, &mut out);
        s.observe(&read[4..], false, &mut out);
        assert_eq!(out.status.noise, None);
        s.observe(&a[5..], true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.status.noise_modes.is_empty());
        // A write alone shows nothing; the read answer after it does
        s.observe(&noise_write(Off), false, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        let mut two = answer(1);
        two.extend(answer(0));
        s.observe(&two, true, &mut out);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn watched_unknown_value_shows_no_mode() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.observe(&answer(1), true, &mut out);
        s.observe(&answer(2), true, &mut out);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn watched_garbage_changes_nothing() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.observe(&answer(1), true, &mut out);
        // Other answers, the app's requests, a read answer sent by the app
        let mut junk = hex("01 01 00 4E 00 00 00 00 00 01 02 03 50 00 00 00 00 00 FF 01 01");
        junk.extend(hex("00 6C 00 00 00 00 00 02"));
        s.observe(&junk, true, &mut out);
        s.observe(&answer(3), false, &mut out);
        s.observe(&noise_write(Transparency), false, &mut out);
        for n in 0..=255u8 {
            s.observe(&[n, 0x01, n], n % 3 == 0, &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn refused_write_is_dropped() {
        let (mut s, mut out) = started();
        s.received(&answer(1), &mut out);
        s.set_noise(Transparency, &mut out);
        for _ in 0..MAX_CHECKS {
            let due = s.deadline().unwrap();
            s.timer(due, &mut out);
            s.received(&answer(1), &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation]);
        // Not offered: not written
        s.set_noise(Transparency, &mut out);
        assert!(s.asked.is_none());
    }
}

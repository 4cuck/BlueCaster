//! 1MORE SonoFlow headphones: noise control and multipoint over their serial
//! port service ([`super::control`]).
//!
//! Only fixed requests are sent, byte for byte as 1MORE's app sends them: the
//! framing is not understood well enough to build others. A request starts
//! `11 01 00 | command`; an answer starts `01 01 00 | command` and carries its
//! value in byte 9 of 10. The noise control is read with 0x5F and written
//! with 0x5E; its values are 00 off, 01 noise cancelling, 03 transparency.
//! Multipoint ("dual device") is read with 0x77 and written with 0x76; 01 is
//! on, 00 off.
//!
//! The noise control is read when the channel opens, and again when no
//! answer comes. A read answer with one of those values offers the three
//! modes; no answer, no noise control. Once the noise control answered,
//! multipoint is read the same way (one read in flight at a time), and offered
//! once its answer gives on or off. Whether a write is answered is not known,
//! so the value is read back after it: shown once the read-back gives it. A
//! noise mode is dropped from the modes offered when two read-backs give
//! another one. Nothing but the noise control and multipoint is ever written.
//! The battery is the headphones' own, not per bud: not shown.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode and multipoint shown come from the headphones' read answers
//! alone. The app's requests carry nothing needed, and a write is not taken
//! as done.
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
const DUAL_READ: [u8; 9] = [0x11, 0x01, 0x00, 0x77, 0x00, 0x00, 0x00, 0x0C, 0x6B];
/// Followed by the value
const DUAL_WRITE: [u8; 9] = [0x11, 0x01, 0x00, 0x76, 0x00, 0x01, 0x00, 0x0D, 0x6A];
const ANSWER: [u8; 3] = [0x01, 0x01, 0x00];
const CMD_NOISE_READ: u8 = 0x5F;
const CMD_DUAL_READ: u8 = 0x77;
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
/// Read-backs giving another value before the one asked for counts as
/// refused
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

fn dual_write(on: bool) -> Vec<u8> {
    let mut f = DUAL_WRITE.to_vec();
    f.push(u8::from(on));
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

fn dual(value: u8) -> Option<bool> {
    match value {
        0x00 => Some(false),
        0x01 => Some(true),
        _ => None,
    }
}

/// What a read asks for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Noise,
    Dual,
}

impl Read {
    fn frame(self) -> [u8; 9] {
        match self {
            Read::Noise => NOISE_READ,
            Read::Dual => DUAL_READ,
        }
    }

    fn of(command: u8) -> Option<Read> {
        match command {
            CMD_NOISE_READ => Some(Read::Noise),
            CMD_DUAL_READ => Some(Read::Dual),
            _ => None,
        }
    }
}

/// The read answers in `buf` as (what was read, value), the rest kept for
/// more bytes. Other answers are skipped (their length is not known).
fn answers(buf: &mut Vec<u8>) -> Vec<(Read, u8)> {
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
        let Some(read) = Read::of(buf[3]) else {
            buf.drain(..ANSWER.len());
            continue;
        };
        if buf.len() < ANSWER_LEN {
            break;
        }
        got.push((read, buf[ANSWER_LEN - 1]));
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
    ReadBack(Read),
}

#[derive(Default)]
struct SonoFlow {
    buf: Vec<u8>,
    /// The read waiting for its answer
    waiting: Option<Read>,
    /// Reads of it sent since the last answer
    reads: u32,
    due: Option<(Due, Instant)>,
    /// Reads to send once nothing is in flight
    queued: Vec<Read>,
    /// The mode asked for, and its read-backs that gave another one
    asked: Option<(NoiseMode, u32)>,
    /// Multipoint asked for, and its read-backs that gave another value
    asked_dual: Option<(bool, u32)>,
    /// Modes the headphones turned down
    refused: Vec<NoiseMode>,
    answered: bool,
}

impl SonoFlow {
    fn read(&mut self, read: Read, now: Instant, out: &mut Out) {
        out.send(read.frame().to_vec());
        self.waiting = Some(read);
        self.reads += 1;
        self.due = Some((Due::Answer, now + ANSWER_WAIT));
    }

    /// Sends the next read queued, while nothing is in flight or due
    fn next(&mut self, now: Instant, out: &mut Out) {
        if self.due.is_none() && !self.queued.is_empty() {
            let read = self.queued.remove(0);
            self.reads = 0;
            self.read(read, now, out);
        }
    }

    /// A read-back of `read` after a write: after a moment, or after the
    /// read in flight
    fn read_back(&mut self, read: Read, now: Instant) {
        match self.due {
            None => self.due = Some((Due::ReadBack(read), now + SETTLE)),
            Some((Due::ReadBack(r), _)) if r == read => {}
            Some(_) if !self.queued.contains(&read) => self.queued.push(read),
            Some(_) => {}
        }
    }

    /// An answer to `read` arrived
    fn answered_read(&mut self, read: Read) {
        if self.waiting == Some(read) {
            self.waiting = None;
            self.reads = 0;
            self.due = None;
        }
    }

    fn offer(&self, out: &mut Out) {
        out.status.noise_modes = MODES.iter().copied().filter(|m| !self.refused.contains(m)).collect();
    }

    fn noise_answer(&mut self, value: u8, now: Instant, out: &mut Out) {
        self.answered_read(Read::Noise);
        let mode = noise_mode(value);
        if !self.answered {
            self.answered = true;
            tracing::info!("1MORE: noise control answers ({mode:?})");
            self.offer(out);
            self.queued.push(Read::Dual);
        }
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
            self.read_back(Read::Noise, now);
        } else {
            tracing::info!("1MORE: {asked:?} not taken, no longer offered");
            self.asked = None;
            self.refused.push(asked);
            self.offer(out);
        }
    }

    fn dual_answer(&mut self, value: u8, now: Instant, out: &mut Out) {
        self.answered_read(Read::Dual);
        let Some(on) = dual(value) else { return };
        if out.status.multipoint.is_none() {
            tracing::info!("1MORE: multipoint answers ({})", if on { "on" } else { "off" });
        }
        out.status.multipoint = Some(on);
        let Some((asked, checks)) = self.asked_dual else { return };
        if on == asked {
            self.asked_dual = None;
        } else if checks + 1 < MAX_CHECKS {
            self.asked_dual = Some((asked, checks + 1));
            self.read_back(Read::Dual, now);
        } else {
            tracing::info!("1MORE: multipoint {} not taken", if asked { "on" } else { "off" });
            self.asked_dual = None;
        }
    }
}

impl Protocol for SonoFlow {
    fn name(&self) -> &'static str {
        "1MORE"
    }

    fn start(&mut self, out: &mut Out) {
        self.read(Read::Noise, Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.buf.extend_from_slice(data);
        let now = Instant::now();
        for (read, value) in answers(&mut self.buf) {
            match read {
                Read::Noise => self.noise_answer(value, now, out),
                Read::Dual => self.dual_answer(value, now, out),
            }
        }
        self.next(now, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        out.send(noise_write(mode));
        self.asked = Some((mode, 0));
        self.read_back(Read::Noise, Instant::now());
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if out.status.multipoint.is_none() {
            return;
        }
        out.send(dual_write(on));
        self.asked_dual = Some((on, 0));
        self.read_back(Read::Dual, Instant::now());
    }

    fn deadline(&self) -> Option<Instant> {
        self.due.map(|(_, at)| at)
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        let Some((due, at)) = self.due else { return };
        if at > now {
            return;
        }
        match (due, self.waiting) {
            (Due::ReadBack(read), _) => {
                self.reads = 0;
                self.read(read, now, out);
            }
            (Due::Answer, Some(read)) if self.reads < MAX_READS => self.read(read, now, out),
            (Due::Answer, waiting) => {
                tracing::info!("1MORE: no answer to {} {:?} reads", self.reads, waiting);
                self.due = None;
                self.waiting = None;
                match waiting {
                    Some(Read::Dual) => self.asked_dual = None,
                    _ => self.asked = None,
                }
                self.next(now, out);
            }
        }
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        // The app's requests: nothing in them is needed
        if !from_earbuds {
            return;
        }
        self.buf.extend_from_slice(data);
        for (read, value) in answers(&mut self.buf) {
            match read {
                // A value not known: no mode rather than a wrong one
                Read::Noise => out.status.noise = noise_mode(value),
                Read::Dual => {
                    if let Some(on) = dual(value) {
                        out.status.multipoint = Some(on);
                    }
                }
            }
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

    /// A multipoint read answer with `value`
    fn dual_answer(value: u8) -> Vec<u8> {
        vec![0x01, 0x01, 0x00, CMD_DUAL_READ, 0x00, 0x00, 0x00, 0x00, 0x00, value]
    }

    fn started() -> (SonoFlow, Out) {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.start(&mut out);
        (s, out)
    }

    /// Started, both reads answered
    fn ready(noise: u8, dual: u8) -> (SonoFlow, Out) {
        let (mut s, mut out) = started();
        s.received(&answer(noise), &mut out);
        s.received(&dual_answer(dual), &mut out);
        out.take_sent();
        (s, out)
    }

    #[test]
    fn requests_are_the_apps() {
        assert_eq!(NOISE_READ.to_vec(), hex("11 01 00 5f 00 00 00 0c 43"));
        assert_eq!(noise_write(Off), hex("11 01 00 5e 00 01 00 13 5c 00"));
        assert_eq!(noise_write(NoiseCancellation), hex("11 01 00 5e 00 01 00 13 5c 01"));
        assert_eq!(noise_write(Transparency), hex("11 01 00 5e 00 01 00 13 5c 03"));
        assert_eq!(DUAL_READ.to_vec(), hex("11 01 00 77 00 00 00 0c 6b"));
        assert_eq!(dual_write(true), hex("11 01 00 76 00 01 00 0d 6a 01"));
        assert_eq!(dual_write(false), hex("11 01 00 76 00 01 00 0d 6a 00"));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        let mut buf = Vec::new();
        let a = answer(3);
        let mut got = Vec::new();
        for b in &a {
            buf.push(*b);
            got.extend(answers(&mut buf));
        }
        assert_eq!(got, vec![(Read::Noise, 3)]);
        // Noise, another answer (device info, 19 bytes), then three answers
        let mut bytes = hex("AA 01 01 00 4E 00 00 00 00 00 01 02 03 50 00 00 00 00 00");
        bytes.extend(answer(1));
        bytes.extend(dual_answer(1));
        bytes.extend(answer(0));
        assert_eq!(answers(&mut bytes), vec![(Read::Noise, 1), (Read::Dual, 1), (Read::Noise, 0)]);
        assert!(bytes.is_empty());
    }

    #[test]
    fn read_answer_offers_the_modes() {
        let (mut s, mut out) = started();
        assert!(out.status.noise_modes.is_empty());
        s.received(&answer(1), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Then multipoint is read
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec(), DUAL_READ.to_vec()]);
        assert_eq!(out.status.multipoint, None);
        s.received(&dual_answer(1), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(s.deadline().is_none());
        assert!(out.take_sent().is_empty());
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
        // Multipoint not read either
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec(); MAX_READS as usize]);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn write_confirmed_by_read_back() {
        let (mut s, mut out) = ready(0, 0);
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
        let (mut s, mut out) = ready(1, 0);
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

    #[test]
    fn multipoint_not_answered_not_offered() {
        let (mut s, mut out) = started();
        s.received(&answer(1), &mut out);
        for _ in 0..MAX_READS {
            let due = s.deadline().unwrap();
            s.timer(due, &mut out);
        }
        assert!(s.deadline().is_none());
        assert_eq!(out.status.multipoint, None);
        // A value not known offers nothing either
        let (mut s, mut out) = started();
        s.received(&answer(1), &mut out);
        s.received(&dual_answer(7), &mut out);
        assert_eq!(out.status.multipoint, None);
        assert!(s.deadline().is_none());
        // Not offered: not written
        out.take_sent();
        s.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn multipoint_write_confirmed_by_read_back() {
        let (mut s, mut out) = ready(1, 0);
        s.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), vec![dual_write(true)]);
        // Not shown before the read-back
        assert_eq!(out.status.multipoint, Some(false));
        let due = s.deadline().unwrap();
        s.timer(due, &mut out);
        assert_eq!(out.take_sent(), vec![DUAL_READ.to_vec()]);
        s.received(&dual_answer(1), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(s.asked_dual.is_none());
        assert!(s.deadline().is_none());
        // The noise control is untouched
        assert_eq!(out.status.noise, Some(NoiseCancellation));
    }

    #[test]
    fn multipoint_write_not_taken() {
        let (mut s, mut out) = ready(1, 1);
        s.set_multipoint(false, &mut out);
        for _ in 0..MAX_CHECKS {
            let due = s.deadline().unwrap();
            s.timer(due, &mut out);
            s.received(&dual_answer(1), &mut out);
        }
        assert!(s.asked_dual.is_none());
        assert!(s.deadline().is_none());
        // Still offered, as read
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.take_sent(), vec![dual_write(false), DUAL_READ.to_vec(), DUAL_READ.to_vec()]);
    }

    #[test]
    fn one_read_in_flight() {
        let (mut s, mut out) = started();
        s.received(&answer(0), &mut out);
        out.take_sent();
        // A noise write while multipoint's read waits: read back after it
        s.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), vec![noise_write(Transparency)]);
        assert_eq!(s.waiting, Some(Read::Dual));
        s.received(&dual_answer(0), &mut out);
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec()]);
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.multipoint, Some(false));
        assert!(s.deadline().is_none());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn watched_multipoint() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        // The app's write alone shows nothing
        s.observe(&dual_write(true), false, &mut out);
        assert_eq!(out.status.multipoint, None);
        let a = dual_answer(1);
        s.observe(&a[..6], true, &mut out);
        s.observe(&DUAL_READ, false, &mut out);
        s.observe(&a[6..], true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // A value not known leaves it; an answer sent by the app is not read
        s.observe(&dual_answer(9), true, &mut out);
        s.observe(&dual_answer(0), false, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        s.observe(&dual_answer(0), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(out.take_sent().is_empty());
    }
}

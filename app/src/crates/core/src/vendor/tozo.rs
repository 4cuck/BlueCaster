//! TOZO headphones: noise control over their control channel, RFCOMM
//! channel 1 ([`super::control`]).
//!
//! A frame is `op | id | length | payload | check`, the same both ways:
//! op 00 reads the parameter `id`, op 10 writes it, and the check byte is
//! the sum of the payload bytes. A read is answered with the value under
//! the same op and id; a write may be answered with a status (00: taken).
//!
//! Parameters used, and nothing else:
//!
//! - 0x30 reads the noise mode in force (0 off, 1 noise cancellation,
//!   2 transparency, 6 adaptive; others are modes not offered here);
//! - 0x04 turns noise cancellation on (01) or off (00);
//! - 0x05 turns transparency on (01).
//!
//! The three are read one after the other. Once the mode read answers,
//! Off and noise cancellation are offered if 0x04 answers too (or the mode
//! is noise cancellation), transparency if 0x05 does (or it is in force).
//! Adaptive is shown when in force but never offered: there is no write for
//! it. A refused write's mode is no longer offered. Writes are confirmed by
//! reading the mode back, twice at most, as a read right after a write may
//! still give the old mode. A mode changed on the headphones themselves is
//! not reported.
//!
//! While another app controls the headphones, its frames are only watched:
//! the mode shown comes from the headphones' answer to the app's mode read.
//! A write's answer is a status, not the mode: not used.
//!
//! No Device ID record or service of TOZO's own is known: only developer
//! mode's "Always" uses the protocol. Not tried with real headphones yet
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::NoiseMode;

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// What the generic noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol: |_| Box::new(Tozo::new()) };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    vec![Place::Channel(1)]
}

const NAME: &str = "TOZO";

const READ: u8 = 0x00;
const WRITE: u8 = 0x10;

const NOISE_MODE: u8 = 0x30;
const NOISE_CANCELLING: u8 = 0x04;
const TRANSPARENCY: u8 = 0x05;

const OFF: u8 = 0x00;
const ON: u8 = 0x01;
const TAKEN: u8 = 0x00;

/// A longer payload: not a frame of ours (the channel also carries other
/// packets)
const MAX_PAYLOAD: usize = 64;
const MAX_BUFFER: usize = 1024;

/// How long one read's answer is waited for
const READ_TIMEOUT: Duration = Duration::from_millis(800);
/// How often the mode read is sent when no answer comes
const READ_TRIES: u32 = 2;
/// From a write to reading the mode back
const READ_BACK_DELAY: Duration = Duration::from_millis(500);
/// Read-backs per write
const READ_BACKS: u32 = 2;

fn sum(payload: &[u8]) -> u8 {
    payload.iter().fold(0u8, |s, &b| s.wrapping_add(b))
}

fn frame(op: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![op, id, payload.len() as u8];
    out.extend_from_slice(payload);
    out.push(sum(payload));
    out
}

fn read(id: u8) -> Vec<u8> {
    frame(READ, id, &[])
}

/// The write for a mode; None: none known
fn write(mode: NoiseMode) -> Option<Vec<u8>> {
    match mode {
        NoiseMode::Off => Some(frame(WRITE, NOISE_CANCELLING, &[OFF])),
        NoiseMode::NoiseCancellation => Some(frame(WRITE, NOISE_CANCELLING, &[ON])),
        NoiseMode::Transparency => Some(frame(WRITE, TRANSPARENCY, &[ON])),
        NoiseMode::Adaptive => None,
    }
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0 => Some(NoiseMode::Off),
        1 => Some(NoiseMode::NoiseCancellation),
        2 => Some(NoiseMode::Transparency),
        6 => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Reply {
    op: u8,
    id: u8,
    payload: Vec<u8>,
}

/// Frames out of a byte stream that may come in pieces. Bytes that start
/// no valid frame are skipped one at a time.
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Reply> {
        self.buf.extend_from_slice(data);
        let mut replies = Vec::new();
        while self.buf.len() >= 3 {
            let (op, id, len) = (self.buf[0], self.buf[1], usize::from(self.buf[2]));
            if !matches!(op, READ | WRITE) || len > MAX_PAYLOAD {
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < 4 + len {
                if self.buf.len() > MAX_BUFFER {
                    self.buf.clear();
                }
                break;
            }
            let payload = &self.buf[3..3 + len];
            if sum(payload) != self.buf[3 + len] {
                self.buf.remove(0);
                continue;
            }
            replies.push(Reply { op, id, payload: payload.to_vec() });
            self.buf.drain(..4 + len);
        }
        replies
    }
}

/// A mode asked for and not yet read back
#[derive(Debug, Clone, Copy)]
struct Asked {
    mode: NoiseMode,
    read_backs: u32,
    /// When the next read-back is due; None: one is on its way
    at: Option<Instant>,
}

/// TOZO's side of [`super::control`]
struct Tozo {
    frames: Frames,
    /// Reads still to send, one at a time
    queue: VecDeque<u8>,
    /// The read sent, and until when its answer is waited for
    waiting: Option<(u8, Instant)>,
    mode_reads: u32,
    /// The mode read answered
    mode_known: bool,
    cancelling: bool,
    transparency: bool,
    refused: Vec<NoiseMode>,
    asked: Option<Asked>,
    /// Watching another app: its frames to the headphones (theirs go
    /// through `frames`), and the parameters it read, not yet answered
    app_frames: Frames,
    app_reads: Vec<u8>,
}

impl Tozo {
    fn new() -> Tozo {
        Tozo {
            frames: Frames::default(),
            queue: VecDeque::new(),
            waiting: None,
            mode_reads: 0,
            mode_known: false,
            cancelling: false,
            transparency: false,
            refused: Vec::new(),
            asked: None,
            app_frames: Frames::default(),
            app_reads: Vec::new(),
        }
    }

    /// Sends the next read unless one is waiting
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        if let Some(id) = self.queue.pop_front() {
            if id == NOISE_MODE {
                self.mode_reads += 1;
            }
            self.waiting = Some((id, now + READ_TIMEOUT));
            out.send(read(id));
        }
    }

    fn modes(&self, out: &mut Out) {
        let mut modes = Vec::new();
        if self.mode_known {
            if self.cancelling {
                modes.extend([NoiseMode::Off, NoiseMode::NoiseCancellation]);
            }
            if self.transparency {
                modes.push(NoiseMode::Transparency);
            }
            modes.retain(|m| !self.refused.contains(m));
        }
        out.status.noise_modes = modes;
    }

    fn reply(&mut self, r: Reply, now: Instant, out: &mut Out) {
        if r.op == WRITE {
            if let [status] = r.payload[..]
                && status != TAKEN
                && let Some(a) = self.asked.filter(|a| write(a.mode).is_some_and(|w| w[1] == r.id))
            {
                tracing::info!("{NAME}: {:?} refused (status {status})", a.mode);
                self.asked = None;
                self.refused.push(a.mode);
                self.modes(out);
            }
            return;
        }
        if self.waiting.is_some_and(|w| w.0 == r.id) {
            self.waiting = None;
        }
        match (r.id, &r.payload[..]) {
            (NOISE_MODE, &[value]) => {
                self.mode_known = true;
                let mode = noise_mode(value);
                out.status.noise = mode;
                match mode {
                    Some(NoiseMode::NoiseCancellation) => self.cancelling = true,
                    Some(NoiseMode::Transparency) => self.transparency = true,
                    _ => {}
                }
                if let Some(a) = self.asked.as_mut() {
                    if Some(a.mode) == mode {
                        self.asked = None;
                    } else if a.read_backs < READ_BACKS {
                        a.at = Some(now + READ_BACK_DELAY);
                    } else {
                        tracing::info!("{NAME}: {:?} not confirmed", a.mode);
                        self.asked = None;
                    }
                }
                self.modes(out);
            }
            (NOISE_CANCELLING, &[_]) => {
                self.cancelling = true;
                self.modes(out);
            }
            (TRANSPARENCY, &[_]) => {
                self.transparency = true;
                self.modes(out);
            }
            _ => {}
        }
        self.pump(now, out);
    }
}

impl Protocol for Tozo {
    fn name(&self) -> &'static str {
        NAME
    }

    fn start(&mut self, out: &mut Out) {
        self.queue.extend([NOISE_MODE, NOISE_CANCELLING, TRANSPARENCY]);
        self.pump(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for r in self.frames.feed(data) {
            self.reply(r, now, out);
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        let Some(w) = write(mode) else { return };
        out.send(w);
        self.asked = Some(Asked { mode, read_backs: 0, at: Some(Instant::now() + READ_BACK_DELAY) });
    }

    fn deadline(&self) -> Option<Instant> {
        [self.waiting.map(|w| w.1), self.asked.and_then(|a| a.at)].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((id, _)) = self.waiting.filter(|w| w.1 <= now) {
            self.waiting = None;
            if id == NOISE_MODE {
                if let Some(a) = self.asked.take() {
                    tracing::info!("{NAME}: {:?} not confirmed", a.mode);
                } else if !self.mode_known && self.mode_reads < READ_TRIES {
                    self.queue.push_front(NOISE_MODE);
                } else if !self.mode_known {
                    tracing::info!("{NAME}: noise mode never read, no noise control");
                }
            }
        }
        if let Some(a) = self.asked.as_mut()
            && a.at.is_some_and(|t| t <= now)
        {
            a.at = None;
            a.read_backs += 1;
            self.queue.push_front(NOISE_MODE);
        }
        self.pump(now, out);
    }

    /// The mode from the headphones' answer to the app's mode read; a
    /// read answer with no read of that parameter seen is not used
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            for r in self.app_frames.feed(data) {
                if r.op == READ && r.payload.is_empty() && !self.app_reads.contains(&r.id) {
                    self.app_reads.push(r.id);
                }
            }
            return;
        }
        for r in self.frames.feed(data) {
            if r.op != READ {
                continue;
            }
            let Some(i) = self.app_reads.iter().position(|&id| id == r.id) else { continue };
            self.app_reads.remove(i);
            if let (NOISE_MODE, &[value]) = (r.id, &r.payload[..]) {
                out.status.noise = noise_mode(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn frames_sent() {
        assert_eq!(read(NOISE_MODE), hex("00 30 00 00"));
        assert_eq!(write(NoiseMode::NoiseCancellation), Some(hex("10 04 01 01 01")));
        assert_eq!(write(NoiseMode::Off), Some(hex("10 04 01 00 00")));
        assert_eq!(write(NoiseMode::Transparency), Some(hex("10 05 01 01 01")));
        assert_eq!(write(NoiseMode::Adaptive), None);
    }

    #[test]
    fn frames_received() {
        let mut f = Frames::default();
        let mode = Reply { op: READ, id: NOISE_MODE, payload: vec![2] };
        assert!(f.feed(&hex("00 30")).is_empty());
        assert_eq!(f.feed(&hex("01 02 02")), std::slice::from_ref(&mode));
        // Two at once, after bytes of another packet
        let got = f.feed(&hex("AA 55 00 30 01 02 02 10 04 01 01 01"));
        assert_eq!(got, [mode, Reply { op: WRITE, id: NOISE_CANCELLING, payload: vec![1] }]);
        // A wrong check byte is skipped
        assert_eq!(f.feed(&hex("00 30 01 02 03 00 02 01 59 59")).len(), 1);
    }

    fn sent(out: &mut Out) -> Vec<Vec<u8>> {
        out.take_sent()
    }

    #[test]
    fn run_by_hand() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // Nothing to write yet
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(sent(&mut out), [read(NOISE_CANCELLING)]);
        t.received(&hex("00 04 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(sent(&mut out), [read(TRANSPARENCY)]);
        t.received(&hex("00 05 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert!(t.deadline().is_none());

        // Written, taken, then read back: the old mode first, then the new
        t.set_noise(Anc, &mut out);
        assert_eq!(sent(&mut out), [hex("10 04 01 01 01")]);
        t.received(&hex("10 04 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        let due = t.deadline().unwrap();
        t.timer(due, &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        let due = t.deadline().unwrap();
        t.timer(due, &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(t.asked.is_none());

        // Refused: no longer offered
        t.set_noise(Transparency, &mut out);
        sent(&mut out);
        t.received(&hex("10 05 01 01 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert!(t.deadline().is_none());

        // Adaptive in force: shown, not offered
        t.timer(Instant::now(), &mut out);
        t.queue.push_back(NOISE_MODE);
        t.pump(Instant::now(), &mut out);
        t.received(&hex("00 30 01 06 06"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert!(!out.status.noise_modes.contains(&NoiseMode::Adaptive));
    }

    /// Feeds the app's and the headphones' bytes in small, interleaved
    /// pieces; the app's go faster, as a read leaves before its answer comes
    fn watch(t: &mut Tozo, out: &mut Out, app: &str, phones: &str) {
        let (app, phones) = (hex(app), hex(phones));
        let (mut a, mut p) = (app.chunks(2), phones.chunks(1));
        loop {
            let (x, y) = (a.next(), p.next());
            if x.is_none() && y.is_none() {
                break;
            }
            if let Some(x) = x {
                t.observe(x, false, out);
            }
            if let Some(y) = y {
                t.observe(y, true, out);
            }
        }
        assert!(sent(out).is_empty());
    }

    #[test]
    fn observe_another_app() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let mut t = Tozo::new();
        let mut out = Out::default();
        // Battery and mode read; only the mode is used
        watch(&mut t, &mut out, "00 02 00 00 00 30 00 00", "00 02 01 59 59 00 30 01 02 02");
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.status.noise_modes.is_empty());

        // A write and its status: not enough; the read-back is
        watch(&mut t, &mut out, "10 04 01 01 01", "10 04 01 00 00");
        assert_eq!(out.status.noise, Some(Transparency));
        watch(&mut t, &mut out, "00 30 00 00", "00 30 01 01 01");
        assert_eq!(out.status.noise, Some(Anc));
        watch(&mut t, &mut out, "10 04 01 00 00 00 30 00 00", "10 04 01 00 00 00 30 01 00 00");
        assert_eq!(out.status.noise, Some(Off));
        watch(&mut t, &mut out, "00 30 00 00", "00 30 01 06 06");
        assert_eq!(out.status.noise, Some(Adaptive));
        // A mode not offered here (wind) shows none
        watch(&mut t, &mut out, "00 30 00 00", "00 30 01 03 03");
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn observe_without_context() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        // A mode answer with no read of it seen
        t.observe(&hex("00 30 01 02 02"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // The app's write alone, its taken status, and the noise
        // cancelling parameter's answer: none of them is the mode
        t.observe(&hex("10 05 01 01 01 00 04 00 00"), false, &mut out);
        t.observe(&hex("10 05 01 00 00 00 04 01 01 01"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // One read, one answer: a second answer is not used
        t.observe(&hex("00 30 00 00"), false, &mut out);
        t.observe(&hex("00 30 01 01 01 00 30 01 02 02"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn observe_garbage() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.observe(&hex("00 30 00 00"), false, &mut out);
        // Another packet's bytes, a wrong check byte, an over-long length
        t.observe(&hex("AA 55 FF 00 30 01 02 03 00 30 FF 01"), true, &mut out);
        let mut x = 0x2468_ACE1u32;
        let noise: Vec<u8> = (0..3000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                // Never a frame that could carry the mode
                (x as u8) | 0x80
            })
            .collect();
        for piece in noise.chunks(61) {
            t.observe(piece, true, &mut out);
            t.observe(piece, false, &mut out);
        }
        assert_eq!(out.status, ipc::BudsStatus::default());
        assert!(sent(&mut out).is_empty());
        // Any bytes at all, both ways: no panic
        let any: Vec<u8> = noise.iter().map(|b| b.rotate_left(3) ^ 0x5A).collect();
        for piece in any.chunks(7) {
            t.observe(piece, true, &mut out);
            t.observe(piece, false, &mut out);
        }
    }

    #[test]
    fn watcher_shows_read_only() {
        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        assert_eq!(w.feed(&hex("00 30 00 00"), false), None);
        let status = w.feed(&hex("00 30 01 01 01"), true).unwrap();
        assert_eq!(status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(status.noise_read_only && status.noise_modes.is_empty());
    }

    #[test]
    fn unanswered() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        sent(&mut out);
        // The mode read is sent twice, then the other reads; nothing offered
        let mut now = Instant::now();
        let mut reads = Vec::new();
        while let Some(due) = t.deadline() {
            now = now.max(due);
            t.timer(now, &mut out);
            reads.extend(sent(&mut out));
        }
        assert_eq!(reads, [read(NOISE_MODE), read(NOISE_CANCELLING), read(TRANSPARENCY)]);
        // Only the parameter reads answer: still nothing without the mode
        t.received(&hex("00 04 01 01 01"), &mut out);
        assert!(out.status.noise_modes.is_empty());
    }
}

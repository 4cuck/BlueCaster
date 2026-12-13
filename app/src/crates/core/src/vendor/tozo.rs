//! TOZO headphones: noise control and the custom equalizer over their
//! control channel, RFCOMM channel 1 ([`super::control`]).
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
//! - 0x05 turns transparency on (01);
//! - 0x0B reads and writes the custom equalizer.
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
//! The equalizer has 10 bands, 20 Hz to 12.8 kHz, one octave apart. Its
//! read answers 20 bytes: each band's gain in tenths of a dB (a signed
//! byte), then 10 more bytes per band whose meaning is not settled. A write
//! carries all 10 gains, those 10 bytes exactly as read, and a last byte:
//! 00 applies the curve at once without saving it, 01 would also replace
//! the curve the headphones keep. Only 00 is sent, so the headphones' own
//! curve comes back when they power off. As a read may lag a write, or not
//! show an unsaved one at all, the write's status (00: taken) confirms it;
//! without a status the curve is read back, twice at most. Gains are offered
//! within +-5 dB, the range seen taken on every model. No preset can be
//! chosen: the maker's app writes its presets as curves, and their names
//! and gains are not known. Multipoint can be read but its write is not
//! known: not offered.
//!
//! While another app controls the headphones, its frames are only watched:
//! the mode and the curve shown come from the headphones' answers to the
//! app's reads. A write's answer is a status, not the value: not used.
//!
//! No Device ID record or service of TOZO's own is known: only developer
//! mode's "Always" uses the protocol. Not tried with real headphones yet
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{EqBand, EqStatus, NoiseMode};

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
const EQ: u8 = 0x0B;

const OFF: u8 = 0x00;
const ON: u8 = 0x01;
const TAKEN: u8 = 0x00;

/// The equalizer's bands
const EQ_HZ: [u32; 10] = [20, 50, 100, 200, 400, 800, 1600, 3200, 6400, 12800];
/// Gains offered, tenths of a dB
const EQ_MIN: i16 = -50;
const EQ_MAX: i16 = 50;
/// The write's last byte: apply now, do not save. 01 (save, replacing the
/// headphones' own curve) is never sent.
const EQ_LIVE: u8 = 0x00;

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

/// The curve of an equalizer read's answer: the gains (tenths of a dB) and
/// the 10 bytes kept for the write
fn eq_curve(payload: &[u8]) -> Option<(Vec<i16>, [u8; 10])> {
    if payload.len() != 2 * EQ_HZ.len() {
        return None;
    }
    let gains = payload[..10].iter().map(|&b| i16::from(b as i8)).collect();
    Some((gains, payload[10..].try_into().ok()?))
}

/// The equalizer write: `gains` (tenths of a dB) and `kept`, as read
fn eq_write(gains: &[i16], kept: &[u8; 10]) -> Option<Vec<u8>> {
    if gains.len() != EQ_HZ.len() {
        return None;
    }
    let mut payload: Vec<u8> = gains.iter().map(|&g| g.clamp(i8::MIN.into(), i8::MAX.into()) as i8 as u8).collect();
    payload.extend(kept);
    payload.push(EQ_LIVE);
    Some(frame(WRITE, EQ, &payload))
}

/// Shows `gains` as the custom curve
fn show_eq(status: &mut ipc::BudsStatus, gains: Vec<i16>) {
    let bands = EQ_HZ.iter().map(|&hz| EqBand { hz, min: EQ_MIN, max: EQ_MAX, step: 1 }).collect();
    status.eq = Some(EqStatus { presets: Vec::new(), preset: None, bands, gains });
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

/// A curve written and not yet confirmed
#[derive(Debug, Clone)]
struct EqAsked {
    gains: Vec<i16>,
    read_backs: u32,
    /// When the status is given up on, or the next read-back is due; None:
    /// a read-back is on its way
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
    /// The 10 bytes after the gains, as read: sent back as they are
    eq_kept: Option<[u8; 10]>,
    eq_asked: Option<EqAsked>,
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
            eq_kept: None,
            eq_asked: None,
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

    /// An equalizer read's answer
    fn eq_read(&mut self, payload: &[u8], now: Instant, out: &mut Out) {
        let Some((gains, kept)) = eq_curve(payload) else {
            tracing::info!("{NAME}: equalizer answer of {} bytes not known", payload.len());
            return;
        };
        if self.eq_kept.is_none() {
            tracing::info!("{NAME}: custom equalizer, 10 bands");
        }
        self.eq_kept = Some(kept);
        if let Some(a) = self.eq_asked.as_mut() {
            if a.gains == gains {
                self.eq_asked = None;
            } else if a.read_backs < READ_BACKS {
                a.at = Some(now + READ_BACK_DELAY);
            } else {
                tracing::info!("{NAME}: custom equalizer not confirmed");
                self.eq_asked = None;
            }
        }
        show_eq(&mut out.status, gains);
    }

    fn reply(&mut self, r: Reply, now: Instant, out: &mut Out) {
        if r.op == WRITE && r.id == EQ {
            // The status confirms the curve: a read may not show it
            if let ([status], Some(a)) = (&r.payload[..], self.eq_asked.take()) {
                if *status == TAKEN {
                    show_eq(&mut out.status, a.gains);
                } else {
                    tracing::info!("{NAME}: custom equalizer refused (status {status})");
                }
            }
            return;
        }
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
            (EQ, payload) => self.eq_read(payload, now, out),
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
        self.queue.extend([NOISE_MODE, NOISE_CANCELLING, TRANSPARENCY, EQ]);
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

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let offered = out.status.eq.as_ref().is_some_and(|e| e.bands.len() == gains.len());
        let gains: Vec<i16> = gains.iter().map(|g| g.clamp(&EQ_MIN, &EQ_MAX)).copied().collect();
        let Some(w) = self.eq_kept.as_ref().filter(|_| offered).and_then(|k| eq_write(&gains, k)) else { return };
        out.send(w);
        self.eq_asked = Some(EqAsked { gains, read_backs: 0, at: Some(Instant::now() + READ_TIMEOUT) });
    }

    fn deadline(&self) -> Option<Instant> {
        [self.waiting.map(|w| w.1), self.asked.and_then(|a| a.at), self.eq_asked.as_ref().and_then(|a| a.at)]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((id, _)) = self.waiting.filter(|w| w.1 <= now) {
            self.waiting = None;
            if id == EQ && self.eq_asked.as_ref().is_some_and(|a| a.at.is_none()) {
                tracing::info!("{NAME}: custom equalizer not confirmed");
                self.eq_asked = None;
            }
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
        // No status, or a read-back that did not show the curve: read again
        if let Some(a) = self.eq_asked.as_mut()
            && a.at.is_some_and(|t| t <= now)
        {
            a.at = None;
            a.read_backs += 1;
            if !self.queue.contains(&EQ) {
                self.queue.push_back(EQ);
            }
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
            match (r.id, &r.payload[..]) {
                (NOISE_MODE, &[value]) => out.status.noise = noise_mode(value),
                (EQ, payload) => {
                    if let Some((gains, _)) = eq_curve(payload) {
                        show_eq(&mut out.status, gains);
                    }
                }
                _ => {}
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
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&eq_answer(&[0; 10]), &mut out);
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
        assert!(status.read_only && status.noise_modes.is_empty());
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
        assert_eq!(reads, [read(NOISE_MODE), read(NOISE_CANCELLING), read(TRANSPARENCY), read(EQ)]);
        // Only the parameter reads answer: still nothing without the mode
        t.received(&hex("00 04 01 01 01"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.eq, None);
        t.set_eq_gains(&[0; 10], &mut out);
        assert!(sent(&mut out).is_empty());
    }

    const KEPT: &str = "05 06 07 08 0A 0C 0E 10 12 14";

    /// An equalizer read's answer with `gains` (tenths of a dB)
    fn eq_answer(gains: &[i16; 10]) -> Vec<u8> {
        let mut payload: Vec<u8> = gains.iter().map(|&g| g as i8 as u8).collect();
        payload.extend(hex(KEPT));
        frame(READ, EQ, &payload)
    }

    /// A run up to the equalizer read, answered with `gains`
    fn eq_run(gains: &[i16; 10]) -> (Tozo, Out) {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        for answer in ["00 30 01 01 01", "00 04 01 01 01", "00 05 01 00 00"] {
            sent(&mut out);
            t.received(&hex(answer), &mut out);
        }
        assert_eq!(sent(&mut out), [hex("00 0B 00 00")]);
        t.received(&eq_answer(gains), &mut out);
        (t, out)
    }

    #[test]
    fn eq_frames() {
        let kept: [u8; 10] = hex(KEPT).try_into().unwrap();
        // Flat, and a curve the headphones took, both applied without saving
        assert_eq!(
            eq_write(&[0; 10], &kept),
            Some(hex("10 0B 15 00 00 00 00 00 00 00 00 00 00 05 06 07 08 0A 0C 0E 10 12 14 00 74"))
        );
        assert_eq!(
            eq_write(&[60, 50, 40, 20, 0, 0, 0, 0, 10, 20], &kept),
            Some(hex("10 0B 15 3C 32 28 14 00 00 00 00 0A 14 05 06 07 08 0A 0C 0E 10 12 14 00 3C"))
        );
        // Never the save flag; a byte's range at most; not 10 gains: none
        let w = eq_write(&[-10, 0, 0, 0, 0, 0, 0, 0, 0, 900], &kept).unwrap();
        assert_eq!(w[3], 0xF6);
        assert_eq!(w[12], 127);
        assert_eq!(w[23], EQ_LIVE);
        assert_eq!(eq_write(&[0; 9], &kept), None);
        // The read's answer
        let (gains, k) = eq_curve(&frame_payload(&eq_answer(&[-10, 5, 0, 0, 0, 0, 0, 0, 0, 50]))).unwrap();
        assert_eq!(gains, [-10, 5, 0, 0, 0, 0, 0, 0, 0, 50]);
        assert_eq!(k, kept);
        assert_eq!(eq_curve(&[0; 21]), None);
        assert_eq!(eq_curve(&[0; 10]), None);
    }

    fn frame_payload(f: &[u8]) -> Vec<u8> {
        f[3..f.len() - 1].to_vec()
    }

    #[test]
    fn eq_run_by_hand() {
        let (mut t, mut out) = eq_run(&[10, 0, 0, 0, 0, 0, 0, 0, 0, -20]);
        let eq = out.status.eq.clone().unwrap();
        assert!(eq.presets.is_empty() && eq.preset.is_none());
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), EQ_HZ);
        assert!(eq.bands.iter().all(|b| (b.min, b.max, b.step) == (-50, 50, 1)));
        assert_eq!(eq.gains, [10, 0, 0, 0, 0, 0, 0, 0, 0, -20]);
        assert_eq!(out.status.multipoint, None);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Written, taken: shown
        let curve = [-10, 0, 0, 0, 0, 0, 0, 0, 0, 30];
        t.set_eq_gains(&curve, &mut out);
        let kept: [u8; 10] = hex(KEPT).try_into().unwrap();
        assert_eq!(sent(&mut out), [eq_write(&curve, &kept).unwrap()]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains[0], 10);
        t.received(&hex("10 0B 01 00 00"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, curve);
        assert!(t.deadline().is_none());
        // Refused: as it was
        t.set_eq_gains(&[50; 10], &mut out);
        sent(&mut out);
        t.received(&hex("10 0B 01 01 01"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, curve);
        assert!(t.deadline().is_none());
        // No status: read back; the first read still has the old curve
        t.set_eq_gains(&[20; 10], &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&eq_answer(&curve), &mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&eq_answer(&[20; 10]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [20; 10]);
        assert!(t.deadline().is_none());
        // Not one gain per band: not sent; beyond the range: clamped
        t.set_eq_gains(&[0; 3], &mut out);
        assert!(sent(&mut out).is_empty());
        t.set_eq_gains(&[90, -90, 0, 0, 0, 0, 0, 0, 0, 0], &mut out);
        assert_eq!(sent(&mut out)[0][3..5], [50, (-50i8) as u8]);
    }

    #[test]
    fn eq_not_confirmed() {
        let (mut t, mut out) = eq_run(&[0; 10]);
        t.set_eq_gains(&[10; 10], &mut out);
        sent(&mut out);
        // No status, two read-backs with the old curve: the curve read shows
        for _ in 0..2 {
            t.timer(t.deadline().unwrap(), &mut out);
            assert_eq!(sent(&mut out), [read(EQ)]);
            t.received(&eq_answer(&[0; 10]), &mut out);
        }
        assert!(t.deadline().is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0; 10]);
        // A read-back never answered
        t.set_eq_gains(&[10; 10], &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert!(t.deadline().is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0; 10]);
        // An answer of another length: no equalizer
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.waiting = Some((EQ, Instant::now() + READ_TIMEOUT));
        t.received(&frame(READ, EQ, &[0; 20][..19]), &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn eq_watched() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        let answer = eq_answer(&[-5, 0, 0, 0, 0, 0, 0, 0, 0, 5]);
        // An answer with no read of it seen
        t.observe(&answer, true, &mut out);
        assert_eq!(out.status.eq, None);
        t.observe(&read(EQ), false, &mut out);
        for piece in answer.chunks(3) {
            t.observe(piece, true, &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-5, 0, 0, 0, 0, 0, 0, 0, 0, 5]);
        // The app's write and its status alone change nothing
        let kept: [u8; 10] = hex(KEPT).try_into().unwrap();
        t.observe(&eq_write(&[0; 10], &kept).unwrap(), false, &mut out);
        t.observe(&hex("10 0B 01 00 00"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains[0], -5);
        assert!(sent(&mut out).is_empty());
    }
}

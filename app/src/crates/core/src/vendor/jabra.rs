//! Noise cancelling of Jabra headsets (the Evolve2 55), over their serial
//! port service, while a stream runs ([`CONTROL`]): on or off, and
//! hear-through once the headset reports it in force. Their battery is not
//! used.
//!
//! A request is `04 09 | sequence | command | feature (2 bytes) | params`,
//! an answer `09 04 | sequence | result | feature | data`. The sequence
//! counts up per request. The command byte is its kind plus the number of
//! bytes after the feature: 46 a read, 47 a read with one parameter, 87 a
//! write of a value, 88 of a parameter and a value. A result of C6 or more carries
//! `result - C6` data bytes; CB is an error; below C6 there is no data.
//!
//! The serial port service is common to many makers, and the model numbers
//! of the headsets known to work are not known: noise control is offered
//! only after the headset answered the product id read and the noise
//! cancelling read in this format, the latter with its one byte. The
//! product id goes to the log. A value not known leaves the mode in force
//! unset. A read that goes unanswered is sent again after growing pauses
//! (about 40 seconds in all); then the place is given up. Sequence 00 is
//! never used: the headset sends its notifications with it. A mode is shown
//! once a read-back reports it; a mode the headset refuses twice is no
//! longer offered. The headset gets a read every 15 seconds, which also
//! picks up a change made with its button.
//!
//! The music equalizer is offered as the maker's app's presets. The headset
//! keeps no preset, only a curve: choosing a preset turns the equalizer on
//! and writes the preset's curve whole. The preset in force is the one
//! whose curve the headset reports (the flat one while the equalizer is
//! off); a curve of no preset shows none. Custom bands are not offered, as
//! the gains' unit is not known. It is read after the noise cancelling read
//! and shown once both reads are answered in their format; a preset is
//! shown once a read-back reports its curve. Multipoint cannot be switched.
//!
//! While another app controls the headset ([`control::Protocol::observe`]),
//! the mode and the equalizer are taken from the headset's answers to that
//! app's reads, told by their sequence. A write's bare acknowledgement shows
//! nothing: only the next read does.
//!
//! Not tried with real headsets yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{self, Control, Out};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 1] = [Place::Service(SERIAL_PORT)];

/// What the stream's control session uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn protocol(_: &[super::Place]) -> Box<dyn control::Protocol> {
    Box::new(Jabra::default())
}

const REQUEST: [u8; 2] = [0x04, 0x09];
const ANSWER: [u8; 2] = [0x09, 0x04];
const READ: u8 = 0x46;
const READ_PARAM: u8 = 0x47;
const WRITE_PARAM: u8 = 0x88;
/// A write of one value
const WRITE: u8 = 0x87;
const PRODUCT_ID: [u8; 2] = [0x02, 0x11];
const NOISE: [u8; 2] = [0x13, 0xBE];
/// The parameter of the noise cancelling mode
const NOISE_MODE: u8 = 0x01;
const NOISE_OFF: u8 = 0x01;
/// Hear-through: offered only once the headset reports it in force
const NOISE_HEAR_THROUGH: u8 = 0x02;
const NOISE_ON: u8 = 0x04;
/// Pushed by the headset (only after a subscription, which is never sent)
const NOTIFICATION: [u8; 2] = [0x0D, 0x4C];
/// The music equalizer: off (flat) or the curve
const EQ_MODE: [u8; 2] = [0x13, 0x7E];
const EQ_OFF: u8 = 0x00;
const EQ_ON: u8 = 0x01;
/// The music equalizer's curve, parameter 00
const EQ_CURVE: [u8; 2] = [0x13, 0x7D];
const EQ_CURVE_PARAM: u8 = 0x00;
/// A write of the curve: its 34 bytes
const EQ_CURVE_WRITE: u8 = 0xA8;
/// The curve's bytes before the first gain, the same in every curve
const CURVE_HEAD: [u8; 6] = [0x05, 0x00, 0x00, 0x00, 0x00, 0xB4];
/// The bytes after each band's gain, the same in every curve: written as
/// the maker's app writes them
const BAND_TAILS: [&[u8]; 5] = [
    &[0x06, 0xC2, 0x02, 0xEE],
    &[0x06, 0x76, 0x0B, 0xB8],
    &[0x06, 0x29, 0x2E, 0xE0],
    &[0x06, 0x3D, 0x59, 0x10],
    &[0x08, 0x28],
];
/// The maker's app's presets: their names and gains, low band to high
/// (16-bit, two's complement). The first is flat, also in force while the
/// equalizer is off.
const PRESETS: [(&str, [u16; 5]); 6] = [
    ("Neutral", [0x0000, 0x0000, 0x0000, 0x0000, 0x0000]),
    ("Speech", [0xFEF2, 0x0000, 0x0000, 0x003D, 0xFF88]),
    ("Bass boost", [0x010E, 0xFF8A, 0x0000, 0x0000, 0x0000]),
    ("Treble boost", [0xFFA6, 0xFF8A, 0x0000, 0x0076, 0x00F0]),
    ("Smooth", [0x0000, 0x0076, 0x0000, 0xFF8A, 0x0000]),
    ("Energize", [0x00B4, 0x0000, 0xFF8A, 0xFFC3, 0x00B4]),
];
const WITH_DATA: u8 = 0xC6;
const ERROR: u8 = 0xCB;
const HEADER: usize = 6;

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// When the product id or the noise cancelling read went unanswered: the
/// pauses before it is sent again, as a headset may take a while to settle
/// once connected (about 40 seconds in all). Then the place is given up.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// Between reads while nothing else is asked: keeps the link in use and
/// picks up the button
const POLL_GAP: Duration = Duration::from_secs(15);
/// Bytes kept while a frame is not whole (more: not this protocol)
const MAX_BUFFER: usize = 1024;

/// An answer received
#[derive(Debug, Clone, PartialEq, Eq)]
struct Answer {
    seq: u8,
    result: u8,
    feature: [u8; 2],
    data: Vec<u8>,
}

impl Answer {
    fn error(&self) -> bool {
        self.result == ERROR
    }
}

/// The whole length of a frame from its header
fn frame_len(result: u8, feature: [u8; 2]) -> usize {
    if feature == NOTIFICATION {
        usize::from(result).max(HEADER)
    } else if result == ERROR || result < WITH_DATA {
        HEADER
    } else {
        HEADER + usize::from(result - WITH_DATA)
    }
}

/// Cuts the bytes received into answers: one may come in pieces, one piece
/// may hold several. Bytes before an answer's start are dropped.
#[derive(Default)]
struct Answers {
    buf: Vec<u8>,
}

impl Answers {
    fn feed(&mut self, data: &[u8]) -> Vec<Answer> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match self.buf.windows(2).position(|w| w == ANSWER) {
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
                None => {
                    // Keeps a last byte that may start the next answer
                    let keep = usize::from(self.buf.last() == Some(&ANSWER[0]));
                    self.buf.drain(..self.buf.len() - keep);
                    break;
                }
            }
            let [_, _, seq, result, f0, f1, ..] = self.buf[..] else { break };
            let len = frame_len(result, [f0, f1]);
            if self.buf.len() < len {
                break;
            }
            let data = self.buf[HEADER..len].to_vec();
            self.buf.drain(..len);
            out.push(Answer { seq, result, feature: [f0, f1], data });
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// A request another app sent
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    seq: u8,
    command: u8,
    feature: [u8; 2],
    params: Vec<u8>,
}

impl Request {
    /// A read of the noise cancelling mode
    fn reads_noise(&self) -> bool {
        self.command == READ_PARAM && self.feature == NOISE && self.params == [NOISE_MODE]
    }

    /// What it reads, when it is a read shown
    fn read(&self) -> Option<Read> {
        match (self.command, self.feature, self.params.as_slice()) {
            _ if self.reads_noise() => Some(Read::Noise),
            (READ, EQ_MODE, []) => Some(Read::EqMode),
            (READ_PARAM, EQ_CURVE, [EQ_CURVE_PARAM]) => Some(Read::EqCurve),
            _ => None,
        }
    }
}

/// The bytes after a request's feature, by its command: a read or a write
/// kind plus their number; None: not a command
fn params_len(command: u8) -> Option<usize> {
    match command {
        0x46..=0x7F => Some(usize::from(command - 0x46)),
        0x86..=0xBF => Some(usize::from(command - 0x86)),
        _ => None,
    }
}

/// Cuts the bytes another app sends into requests, as [`Answers`] does
#[derive(Default)]
struct Requests {
    buf: Vec<u8>,
}

impl Requests {
    fn feed(&mut self, data: &[u8]) -> Vec<Request> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match self.buf.windows(2).position(|w| w == REQUEST) {
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
                None => {
                    let keep = usize::from(self.buf.last() == Some(&REQUEST[0]));
                    self.buf.drain(..self.buf.len() - keep);
                    break;
                }
            }
            let [_, _, seq, command, f0, f1, ..] = self.buf[..] else { break };
            let Some(params) = params_len(command) else {
                // Not a request's start: look for the next one
                self.buf.drain(..1);
                continue;
            };
            let len = HEADER + params;
            if self.buf.len() < len {
                break;
            }
            let params = self.buf[HEADER..len].to_vec();
            self.buf.drain(..len);
            out.push(Request { seq, command, feature: [f0, f1], params });
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// A request's frame
fn request(seq: u8, command: u8, feature: [u8; 2], params: &[u8]) -> Vec<u8> {
    let mut out = vec![REQUEST[0], REQUEST[1], seq, command, feature[0], feature[1]];
    out.extend_from_slice(params);
    out
}

/// The noise cancelling mode in a read's answer: exactly one byte, on, off
/// or hear-through. A longer answer is that of another parameter (the
/// supported modes), not the mode.
fn noise_mode(a: &Answer) -> Option<NoiseMode> {
    match noise_value(a)? {
        NOISE_OFF => Some(NoiseMode::Off),
        NOISE_HEAR_THROUGH => Some(NoiseMode::Transparency),
        NOISE_ON => Some(NoiseMode::NoiseCancellation),
        _ => None,
    }
}

/// The one byte of a noise cancelling read's answer, whatever its value
fn noise_value(a: &Answer) -> Option<u8> {
    match (a.feature, a.error(), a.data.as_slice()) {
        (NOISE, false, &[value]) => Some(value),
        _ => None,
    }
}

/// The product id in its answer (little endian)
fn product_id(a: &Answer) -> Option<u16> {
    match (a.feature, a.error(), a.data.as_slice()) {
        (PRODUCT_ID, false, &[lo, hi]) => Some(u16::from_le_bytes([lo, hi])),
        _ => None,
    }
}

/// What the headset pushes by itself (seq 00, an event's type): never the
/// answer to a request, whose sequence may be the same
fn unasked(a: &Answer) -> bool {
    a.feature == NOTIFICATION || a.result < 0x40
}

/// The equalizer on (the curve) or off (flat) in a read's answer
fn eq_mode(a: &Answer) -> Option<bool> {
    match (a.feature, a.error(), a.data.as_slice()) {
        (EQ_MODE, false, [EQ_OFF]) => Some(false),
        (EQ_MODE, false, [EQ_ON]) => Some(true),
        _ => None,
    }
}

/// The gains of a curve read: after the constant head, each band's gain
/// is followed by its constant bytes
fn curve(a: &Answer) -> Option<[u16; 5]> {
    if a.feature != EQ_CURVE || a.error() {
        return None;
    }
    let head = &CURVE_HEAD[1..];
    // The head, whether or not its first byte comes back
    let start = (0..3).find(|&i| a.data.get(i..i + head.len()) == Some(head))? + head.len();
    let mut gains = [0u16; 5];
    for (i, g) in gains.iter_mut().enumerate() {
        let at = start + i * 6;
        *g = u16::from_be_bytes([*a.data.get(at)?, *a.data.get(at + 1)?]);
    }
    Some(gains)
}

/// The bytes of a curve's write after its feature
fn curve_write(gains: &[u16; 5]) -> Vec<u8> {
    let mut out = CURVE_HEAD.to_vec();
    for (g, tail) in gains.iter().zip(BAND_TAILS) {
        out.extend(g.to_be_bytes());
        out.extend(tail);
    }
    out
}

/// The preset whose curve is in force: the flat one while the equalizer
/// is off; None: a curve of no preset (made in the maker's app)
fn preset_in_force(on: Option<bool>, gains: &[u16; 5]) -> Option<usize> {
    if on == Some(false) {
        return Some(0);
    }
    PRESETS.iter().position(|p| p.1 == *gains)
}

fn eq_status(preset: Option<usize>) -> EqStatus {
    EqStatus {
        presets: PRESETS.iter().map(|p| p.0.to_string()).collect(),
        preset: preset.map(|i| i as u32),
        ..EqStatus::default()
    }
}

/// What a request was for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    ProductId,
    /// A read of the mode
    Noise,
    Write(NoiseMode),
    /// Reads of the equalizer: on or off, the curve
    EqMode,
    EqCurve,
    /// A preset's writes: the equalizer on, then the curve
    EqOn(usize),
    EqCurveWrite(usize),
}

/// What another app's read is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Noise,
    EqMode,
    EqCurve,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    ProductId,
    Noise,
    Ready,
    /// No noise control on this channel
    Done,
}

#[derive(Default)]
struct Jabra {
    answers: Answers,
    seq: u8,
    /// Requests out: sequence, what for, given up at
    out: VecDeque<(u8, Asked, Instant)>,
    phase: Phase,
    /// A mode written and not read back yet
    asking: Option<NoiseMode>,
    next_poll: Option<Instant>,
    /// Another app's requests, while it controls the headset
    requests: Requests,
    /// The sequences of that app's reads not answered yet
    reads: VecDeque<(u8, Read)>,
    /// The equalizer on or off, as read last
    eq_on: Option<bool>,
    /// The curve read last
    eq_curve: Option<[u16; 5]>,
    /// A preset written and not read back yet
    eq_asking: Option<usize>,
    /// Pauses taken after the product id or noise read went unanswered
    /// ([`SETTLE_AGAIN`])
    rounds: u8,
    /// When that read is sent again
    again: Option<Instant>,
    /// Nothing answered through every pause: the session moves on
    wrong_place: bool,
    /// Modes the headset refused once (a second refusal hides the mode)
    refused_once: Vec<NoiseMode>,
}

/// Mode reads of another app remembered at most
const MAX_READS: usize = 8;

impl Jabra {
    fn ask(&mut self, asked: Asked, now: Instant, out: &mut Out) {
        // 00 is the sequence of what the headset sends by itself
        if self.seq == 0 {
            self.seq = 1;
        }
        let frame = match asked {
            Asked::ProductId => request(self.seq, READ, PRODUCT_ID, &[]),
            Asked::Noise => request(self.seq, READ_PARAM, NOISE, &[NOISE_MODE]),
            Asked::Write(mode) => {
                let value = match mode {
                    NoiseMode::Off => NOISE_OFF,
                    NoiseMode::Transparency => NOISE_HEAR_THROUGH,
                    _ => NOISE_ON,
                };
                request(self.seq, WRITE_PARAM, NOISE, &[NOISE_MODE, value])
            }
            Asked::EqMode => request(self.seq, READ, EQ_MODE, &[]),
            Asked::EqCurve => request(self.seq, READ_PARAM, EQ_CURVE, &[EQ_CURVE_PARAM]),
            Asked::EqOn(_) => request(self.seq, WRITE, EQ_MODE, &[EQ_ON]),
            Asked::EqCurveWrite(i) => request(self.seq, EQ_CURVE_WRITE, EQ_CURVE, &curve_write(&PRESETS[i].1)),
        };
        out.send(frame);
        self.out.push_back((self.seq, asked, now + ANSWER_TIMEOUT));
        self.seq = self.seq.wrapping_add(1);
        self.next_poll = None;
    }

    fn give_up(&mut self, why: &str) {
        tracing::info!("Jabra: {why}, no noise control");
        self.phase = Phase::Done;
        self.out.clear();
        self.next_poll = None;
        self.again = None;
    }

    /// The mode read answered with the headset's one byte: the modes known
    /// are offered (hear-through once reported), the mode in force shown
    /// when it is one of them
    fn noise_read(&mut self, value: u8, out: &mut Out) {
        let mode = noise_mode(&Answer { seq: 0, result: 0, feature: NOISE, data: vec![value] });
        if out.status.noise_modes.is_empty() {
            out.status.noise_modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation];
        }
        if mode == Some(NoiseMode::Transparency) && !out.status.noise_modes.contains(&NoiseMode::Transparency) {
            out.status.noise_modes.push(NoiseMode::Transparency);
        }
        if mode.is_none() {
            tracing::info!("Jabra: noise cancelling value {value:#04X} is not one of ours");
        }
        out.status.noise = mode;
    }

    /// The product id or noise read went unanswered: a pause before it is
    /// sent again, or once the pauses ran out, the place is given up
    fn unanswered(&mut self, now: Instant) {
        match SETTLE_AGAIN.get(usize::from(self.rounds)) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("Jabra: no answer yet ({:?}), asking again in {} s", self.phase, pause.as_secs());
                self.again = Some(now + pause);
            }
            None => {
                self.give_up("no answer");
                // Kept open only while the equalizer is shown
                self.wrong_place = self.eq_curve.is_none();
            }
        }
    }

    /// Reads again after a while, once nothing else is out
    fn idle(&mut self, now: Instant) {
        if self.phase == Phase::Ready && self.out.is_empty() {
            self.next_poll = Some(now + POLL_GAP);
        }
    }

    /// The equalizer read into the status: offered once both reads were
    /// answered in their format
    fn show_eq(&mut self, out: &mut Out) {
        let Some(gains) = self.eq_curve else { return };
        let preset = preset_in_force(self.eq_on, &gains);
        if let Some(asked) = self.eq_asking.take() {
            if preset == Some(asked) {
                tracing::info!("Jabra: equalizer preset {asked} set");
            } else {
                tracing::info!("Jabra: the headset did not take preset {asked} (it reports {preset:?})");
            }
        }
        out.status.eq = Some(eq_status(preset));
    }

    /// An equalizer answer; false: not for an equalizer request
    fn handle_eq(&mut self, asked: Asked, a: &Answer, now: Instant, out: &mut Out) -> bool {
        match asked {
            Asked::EqMode => match eq_mode(a) {
                Some(on) => {
                    self.eq_on = Some(on);
                    self.ask(Asked::EqCurve, now, out);
                }
                None => {
                    tracing::info!("Jabra: the equalizer read is not answered with on or off");
                    self.eq_asking = None;
                }
            },
            Asked::EqCurve => match curve(a) {
                Some(gains) => {
                    self.eq_curve = Some(gains);
                    self.show_eq(out);
                }
                None => {
                    tracing::info!("Jabra: the equalizer curve is not in the format known");
                    self.eq_asking = None;
                }
            },
            // The headset takes the curve with the equalizer on: the mode
            // first, then the curve, as the maker's app writes them
            Asked::EqOn(i) | Asked::EqCurveWrite(i) if a.error() => {
                tracing::info!("Jabra: the headset refused preset {i}");
                self.eq_asking = None;
            }
            Asked::EqOn(i) => self.ask(Asked::EqCurveWrite(i), now, out),
            // Confirmed by a read-back
            Asked::EqCurveWrite(_) => self.ask(Asked::EqMode, now, out),
            _ => return false,
        }
        true
    }

    fn handle(&mut self, a: &Answer, now: Instant, out: &mut Out) {
        // A notification's sequence says nothing of a request
        if unasked(a) {
            return;
        }
        let asked = match self.out.iter().position(|o| o.0 == a.seq) {
            Some(i) => self.out.remove(i).map(|o| o.1),
            // A late answer to a read given up on: still taken while that
            // read's step waits (no write is out then)
            None => match (self.phase, a.feature) {
                (Phase::ProductId, PRODUCT_ID) => Some(Asked::ProductId),
                (Phase::Noise, NOISE) if noise_value(a).is_some() => Some(Asked::Noise),
                _ => None,
            },
        };
        let Some(asked) = asked else { return };
        if self.handle_eq(asked, a, now, out) {
            self.idle(now);
            return;
        }
        match (asked, self.phase) {
            // Any answer in this format will do: the id is only logged
            (Asked::ProductId, Phase::ProductId) => {
                match product_id(a) {
                    Some(id) => tracing::info!("Jabra: product id {id:#06X}"),
                    None if a.error() => tracing::info!("Jabra: the product id read refused"),
                    None => tracing::info!("Jabra: product id answer of {} bytes", a.data.len()),
                }
                self.phase = Phase::Noise;
                self.again = None;
                self.ask(Asked::Noise, now, out);
            }
            (Asked::Noise, Phase::Noise) => match noise_value(a) {
                Some(value) => {
                    tracing::info!("Jabra: noise cancelling is {:?}", noise_mode(a));
                    self.phase = Phase::Ready;
                    self.again = None;
                    self.noise_read(value, out);
                    self.ask(Asked::EqMode, now, out);
                }
                None => {
                    self.give_up("the noise cancelling read is not answered with its one byte");
                    // The headset answers in this format: its equalizer may
                    // still be there
                    self.ask(Asked::EqMode, now, out);
                }
            },
            (Asked::Noise, Phase::Ready) => {
                let mode = noise_mode(a);
                if let Some(asked) = self.asking.take() {
                    if mode == Some(asked) {
                        tracing::info!("Jabra: noise control set to {asked:?}");
                    } else {
                        tracing::info!("Jabra: {asked:?} not confirmed (the headset reports {mode:?})");
                    }
                }
                if let Some(value) = noise_value(a) {
                    self.noise_read(value, out);
                }
            }
            (Asked::Write(mode), Phase::Ready) => {
                if a.error() {
                    self.asking = None;
                    if !self.refused_once.contains(&mode) {
                        // A refusal may be of the moment: still offered
                        tracing::info!("Jabra: the headset refused {mode:?}");
                        self.refused_once.push(mode);
                        self.idle(now);
                        return;
                    }
                    tracing::info!("Jabra: the headset refused {mode:?} again, no longer offered");
                    out.status.noise_modes.retain(|&m| m != mode);
                    // Off alone is no control
                    if out.status.noise_modes.len() < 2 {
                        out.status.noise_modes.clear();
                        out.status.noise = None;
                        self.give_up("a write refused");
                    }
                } else {
                    // Confirmed by a read-back
                    self.ask(Asked::Noise, now, out);
                }
            }
            _ => {}
        }
        self.idle(now);
    }
}

impl control::Protocol for Jabra {
    fn name(&self) -> &'static str {
        "Jabra"
    }

    fn start(&mut self, out: &mut Out) {
        self.ask(Asked::ProductId, Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for a in self.answers.feed(data) {
            self.handle(&a, now, out);
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.phase != Phase::Ready || !out.status.noise_modes.contains(&mode) {
            return;
        }
        self.asking = Some(mode);
        self.ask(Asked::Write(mode), Instant::now(), out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if out.status.eq.is_none() || preset >= PRESETS.len() {
            return;
        }
        self.eq_asking = Some(preset);
        self.ask(Asked::EqOn(preset), Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        self.out.iter().map(|o| o.2).chain(self.next_poll).chain(self.again).min()
    }

    /// Nothing answered the product id or noise read through every pause,
    /// and nothing else is shown
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.again.is_some_and(|t| t <= now) {
            self.again = None;
            // A read again, never a write
            match self.phase {
                Phase::ProductId => self.ask(Asked::ProductId, now, out),
                Phase::Noise => self.ask(Asked::Noise, now, out),
                Phase::Ready | Phase::Done => {}
            }
        }
        while let Some(&(_, asked, until)) = self.out.front()
            && until <= now
        {
            self.out.pop_front();
            match (asked, self.phase) {
                (Asked::ProductId, Phase::ProductId) | (Asked::Noise, Phase::Noise) => {
                    self.unanswered(now);
                    return;
                }
                // No answer to the write: read back what is in force
                (Asked::Write(_), Phase::Ready) => self.ask(Asked::Noise, now, out),
                (Asked::EqOn(_) | Asked::EqCurveWrite(_), _) => self.ask(Asked::EqMode, now, out),
                (Asked::EqMode | Asked::EqCurve, _) => {
                    if let Some(i) = self.eq_asking.take() {
                        tracing::info!("Jabra: preset {i} not confirmed");
                    }
                }
                (Asked::Noise, Phase::Ready) => {
                    if let Some(m) = self.asking.take() {
                        tracing::info!("Jabra: {m:?} not confirmed");
                    }
                }
                _ => {}
            }
        }
        if self.next_poll.is_some_and(|t| t <= now) {
            self.ask(Asked::Noise, now, out);
        }
        self.idle(now);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            for r in self.requests.feed(data) {
                // A sequence used again is for this request only
                self.reads.retain(|&(s, _)| s != r.seq);
                if let Some(read) = r.read() {
                    if self.reads.len() == MAX_READS {
                        self.reads.pop_front();
                    }
                    self.reads.push_back((r.seq, read));
                }
            }
            return;
        }
        for a in self.answers.feed(data) {
            if unasked(&a) {
                continue;
            }
            let Some(i) = self.reads.iter().position(|&(s, _)| s == a.seq) else { continue };
            let Some((_, read)) = self.reads.remove(i) else { continue };
            match read {
                Read::Noise => {
                    // A value not of ours: the mode is not known
                    if noise_value(&a).is_some() {
                        out.status.noise = noise_mode(&a);
                    }
                }
                Read::EqMode => {
                    if let Some(on) = eq_mode(&a) {
                        self.eq_on = Some(on);
                        self.show_eq(out);
                    }
                }
                Read::EqCurve => {
                    if let Some(gains) = curve(&a) {
                        self.eq_curve = Some(gains);
                        self.show_eq(out);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
    use control::Protocol as _;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn request_frames() {
        assert_eq!(request(0x05, READ, PRODUCT_ID, &[]), hex("04 09 05 46 02 11"));
        assert_eq!(request(0x06, READ_PARAM, NOISE, &[NOISE_MODE]), hex("04 09 06 47 13 BE 01"));
        assert_eq!(request(0x07, WRITE_PARAM, NOISE, &[NOISE_MODE, NOISE_ON]), hex("04 09 07 88 13 BE 01 04"));
        assert_eq!(request(0x08, WRITE_PARAM, NOISE, &[NOISE_MODE, NOISE_OFF]), hex("04 09 08 88 13 BE 01 01"));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        // A product id, a mode, an error, an ACK of a write; noise before
        let stream = hex("00 09 09 04 01 C8 02 11 34 12 09 04 02 C7 13 BE 04 09 04 03 CB 13 BE 09 04 04 80 13 BE");
        let whole = Answers::default().feed(&stream);
        let mut answers = Answers::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(answers.feed(piece));
        }
        assert_eq!(got, whole);
        assert_eq!(got.len(), 4);
        assert_eq!(product_id(&got[0]), Some(0x1234));
        assert_eq!(noise_mode(&got[1]), Some(Anc));
        assert!(got[2].error() && got[2].data.is_empty());
        assert_eq!(got[3], Answer { seq: 4, result: 0x80, feature: NOISE, data: vec![] });
        // Off; a longer blob or an error is no mode
        let off = Answers::default().feed(&hex("09 04 05 C7 13 BE 01"));
        assert_eq!(noise_mode(&off[0]), Some(Off));
        let blob = Answers::default().feed(&hex("09 04 05 CA 13 BE 00 00 00 04"));
        assert_eq!(noise_mode(&blob[0]), None);
        assert_eq!(product_id(&blob[0]), None);
    }

    /// Up to the modes offered: product id, then the read
    fn ready() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [hex("04 09 01 46 02 11")]);
        p.received(&hex("09 04 01 C8 02 11 4B 25"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 02 47 13 BE 01")]);
        assert!(out.status.noise_modes.is_empty());
        p.received(&hex("09 04 02 C7 13"), &mut out);
        p.received(&hex("BE 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, Some(Off));
        // The equalizer read, refused: none
        assert_eq!(out.take_sent(), [hex("04 09 03 46 13 7E")]);
        p.received(&hex("09 04 03 CB 13 7E"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq, None);
        (p, out)
    }

    #[test]
    fn a_run_by_hand() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 04 88 13 BE 01 04")]);
        assert_eq!(out.status.noise, Some(Off));
        // Acknowledged: read back, then shown
        p.received(&hex("09 04 04 80 13 BE"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 05 47 13 BE 01")]);
        p.received(&hex("09 04 05 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // A read later picks up the button
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 06 47 13 BE 01")]);
        p.received(&hex("09 04 06 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // An answer to no request is ignored
        p.received(&hex("09 04 34 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn an_unanswered_write_is_read_back() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 05 47 13 BE 01")]);
        // Still off: not taken
        p.received(&hex("09 04 05 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert!(p.asking.is_none());
    }

    #[test]
    fn a_refused_write_takes_noise_control_away() {
        // Was: taken away at the first refusal. Now the second.
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        out.take_sent();
        p.received(&hex("09 04 04 CB 13 BE"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, Some(Off));
        // Not sent again by itself
        assert!(out.take_sent().is_empty());
        p.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 05 88 13 BE 01 04")]);
        p.received(&hex("09 04 05 CB 13 BE"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        assert!(p.deadline().is_none());
        p.set_noise(Anc, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_device_gets_nothing() {
        // No answer at all (was: given up after one try): asked again
        // after each pause, then the place is given up
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        let mut seq = 1;
        for pause in SETTLE_AGAIN {
            let t = p.deadline().unwrap();
            p.timer(t, &mut out);
            assert!(out.take_sent().is_empty());
            assert_eq!(p.deadline(), Some(t + pause));
            assert!(!p.wrong_place());
            p.timer(t + pause, &mut out);
            seq += 1;
            assert_eq!(out.take_sent(), [request(seq, READ, PRODUCT_ID, &[])]);
        }
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(p.deadline().is_none());
        assert!(p.wrong_place());
        // Answers in the format, but not the mode's one byte
        let mut p = Jabra::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25"), &mut out);
        p.received(&hex("09 04 02 C8 13 BE 00 04"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(p.phase, Phase::Done);
        // Other bytes: nothing
        let mut p = Jabra::default();
        p.start(&mut out);
        p.received(b"AT+BRSF=0\r\nOK\r\n", &mut out);
        assert_eq!(p.phase, Phase::ProductId);
    }

    #[test]
    fn any_product_id_answer_leads_on() {
        // Was: only a 2-byte id went on. A longer one, an empty one, a
        // refusal: the noise read follows
        for answer in ["09 04 01 C9 02 11 4B 25 00", "09 04 01 C6 02 11", "09 04 01 CB 02 11"] {
            let mut p = Jabra::default();
            let mut out = Out::default();
            p.start(&mut out);
            out.take_sent();
            p.received(&hex(answer), &mut out);
            assert_eq!(out.take_sent(), [hex("04 09 02 47 13 BE 01")], "{answer}");
            assert_eq!(p.phase, Phase::Noise);
        }
    }

    #[test]
    fn a_late_answer_after_a_pause_is_taken() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25"), &mut out);
        out.take_sent();
        // The noise read times out; its answer comes in the pause
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert!(p.again.is_some());
        p.received(&hex("09 04 02 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(p.phase, Phase::Ready);
        assert!(p.again.is_none());
        assert_eq!(out.take_sent(), [hex("04 09 03 46 13 7E")]);
    }

    #[test]
    fn unknown_values_and_hear_through() {
        let (mut p, mut out) = ready();
        // A value not known: the modes stay, the mode is unset
        p.set_noise(Anc, &mut out);
        p.received(&hex("09 04 04 80 13 BE"), &mut out);
        out.take_sent();
        p.received(&hex("09 04 05 C7 13 BE 80"), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        // Hear-through reported: offered, and written with its value
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 06 47 13 BE 01")]);
        p.received(&hex("09 04 06 C7 13 BE 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        p.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 07 88 13 BE 01 01")]);
        p.received(&hex("09 04 07 80 13 BE"), &mut out);
        out.take_sent();
        p.received(&hex("09 04 08 C7 13 BE 01"), &mut out);
        p.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 09 88 13 BE 01 02")]);
        // A first noise read with a value not known still offers the modes
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25 09 04 02 C7 13 BE 07"), &mut out);
        assert_eq!(p.phase, Phase::Ready);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn notifications_answer_no_request() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        // Sequence 00 is never used: the first request is 01
        assert_eq!(out.take_sent(), [hex("04 09 01 46 02 11")]);
        p.received(&hex("09 04 01 C8 02 11 4B 25"), &mut out);
        out.take_sent();
        // A notification, and an event of another feature, with the noise
        // read's sequence: neither answers it
        p.received(&hex("09 04 02 09 0D 4C 09 01 04"), &mut out);
        p.received(&hex("09 04 02 08 13 BE"), &mut out);
        assert_eq!(p.phase, Phase::Noise);
        assert!(out.status.noise_modes.is_empty());
        p.received(&hex("09 04 02 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // The sequence wraps past 00
        p.seq = 0xFF;
        p.set_noise(Anc, &mut out);
        out.take_sent();
        p.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 01 88 13 BE 01 01")]);
    }

    #[test]
    fn requests_in_pieces_and_together() {
        // A product id read, a mode read, a write, a subscription; noise before
        let stream =
            hex("00 04 04 09 00 46 02 11 04 09 01 47 13 BE 01 04 09 02 88 13 BE 01 04 04 09 03 8A 0D 4C 00 00 01 00");
        let whole = Requests::default().feed(&stream);
        let mut requests = Requests::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(requests.feed(piece));
        }
        assert_eq!(got, whole);
        assert_eq!(got.len(), 4);
        assert_eq!(got[0], Request { seq: 0, command: READ, feature: PRODUCT_ID, params: vec![] });
        assert!(got[1].reads_noise());
        assert_eq!(got[2].params, [NOISE_MODE, NOISE_ON]);
        assert!(!got[2].reads_noise());
        assert_eq!(got[3].params.len(), 4);
        // A read of another parameter of the feature is not the mode's
        let level = Requests::default().feed(&hex("04 09 05 47 13 BE 03"));
        assert!(!level[0].reads_noise());
    }

    /// Another app's traffic, as the watcher feeds it
    fn watch(p: &mut Jabra, out: &mut Out, app: &str, headset: &str) {
        p.observe(&hex(app), false, out);
        p.observe(&hex(headset), true, out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_reads_show_the_mode() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        watch(&mut p, &mut out, "04 09 10 46 02 11", "09 04 10 C8 02 11 4B 25");
        assert_eq!(out.status.noise, None);
        // A mode read, its answer in pieces with the app's next request between
        p.observe(&hex("04 09 11 47 13 BE 01"), false, &mut out);
        p.observe(&hex("09 04 11 C7"), true, &mut out);
        p.observe(&hex("04 09 12 88 13"), false, &mut out);
        p.observe(&hex("13 BE 04"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // The write's bare acknowledgement shows nothing; the read after it does
        p.observe(&hex("BE 01 01"), false, &mut out);
        p.observe(&hex("09 04 12 80 13 BE"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        watch(&mut p, &mut out, "04 09 13 47 13 BE 01", "09 04 13 C7 13 BE 01");
        assert_eq!(out.status.noise, Some(Off));
        assert!(out.status.noise_modes.is_empty());
        assert!(p.reads.is_empty());
    }

    #[test]
    fn what_cannot_be_placed_leaves_the_mode() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        // An answer to a read not seen: no mode
        p.observe(&hex("09 04 20 C7 13 BE 04"), true, &mut out);
        assert_eq!(out.status.noise, None);
        watch(&mut p, &mut out, "04 09 21 47 13 BE 01", "09 04 21 C7 13 BE 04");
        assert_eq!(out.status.noise, Some(Anc));
        // The level parameter's answer, an error, a blob, a notification, garbage
        watch(&mut p, &mut out, "04 09 22 47 13 BE 03", "09 04 22 C7 13 BE 01");
        watch(&mut p, &mut out, "04 09 23 47 13 BE 01", "09 04 23 CB 13 BE");
        watch(&mut p, &mut out, "04 09 24 47 13 BE 01", "09 04 24 CA 13 BE 00 00 00 01");
        watch(&mut p, &mut out, "", "09 04 00 08 0D 4C 09 00");
        p.observe(&[0xFF; 64], false, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // A sequence used again by another request: its answer is not the mode's
        p.observe(&hex("04 09 25 47 13 BE 01 04 09 25 46 02 11"), false, &mut out);
        p.observe(&hex("09 04 25 C7 13 BE 01"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        p.observe(b"AT+BRSF=0\r\nOK\r\n", true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus { noise: Some(Anc), ..Default::default() });
    }

    // Equalizer

    /// Bass boost's write, as the maker's app sends it
    const BASS_BOOST: &str =
        "05 00 00 00 00 B4 01 0E 06 C2 02 EE FF 8A 06 76 0B B8 00 00 06 29 2E E0 00 00 06 3D 59 10 00 00 08 28";

    /// A curve's answer: its 34 bytes
    fn curve_answer(seq: u8, curve: &str) -> Vec<u8> {
        let mut a = hex(&format!("09 04 {seq:02X} E8 13 7D"));
        a.extend(hex(curve));
        a
    }

    #[test]
    fn eq_frames() {
        assert_eq!(request(0x10, READ, EQ_MODE, &[]), hex("04 09 10 46 13 7E"));
        assert_eq!(request(0x11, READ_PARAM, EQ_CURVE, &[EQ_CURVE_PARAM]), hex("04 09 11 47 13 7D 00"));
        assert_eq!(request(0x12, WRITE, EQ_MODE, &[EQ_ON]), hex("04 09 12 87 13 7E 01"));
        let mut bass = hex("04 09 13 A8 13 7D");
        bass.extend(hex(BASS_BOOST));
        assert_eq!(request(0x13, EQ_CURVE_WRITE, EQ_CURVE, &curve_write(&PRESETS[2].1)), bass);
        assert_eq!(curve_write(&PRESETS[0].1).len(), 34);
        // A curve read back, with or without the head's first byte
        let a = &Answers::default().feed(&curve_answer(1, BASS_BOOST))[0];
        assert_eq!(curve(a), Some(PRESETS[2].1));
        let short =
            Answers::default().feed(&curve_answer(1, &BASS_BOOST[3..]).iter().copied().chain([0]).collect::<Vec<u8>>());
        assert_eq!(curve(&short[0]), Some(PRESETS[2].1));
        // Cut short, an error, another feature: no curve
        let cut = Answers::default().feed(&hex("09 04 01 CB 13 7D"));
        assert_eq!(curve(&cut[0]), None);
        let cut = Answers::default().feed(&hex("09 04 01 CC 13 7D 05 00 00 00 00 B4"));
        assert_eq!(curve(&cut[0]), None);
        // Presets told by their curves; off is flat
        assert_eq!(preset_in_force(Some(true), &PRESETS[5].1), Some(5));
        assert_eq!(preset_in_force(None, &PRESETS[1].1), Some(1));
        assert_eq!(preset_in_force(Some(false), &PRESETS[3].1), Some(0));
        assert_eq!(preset_in_force(Some(true), &[0x0001, 0, 0, 0, 0]), None);
        let a = Answers::default().feed(&hex("09 04 01 C7 13 7E 01 09 04 02 C7 13 7E 00 09 04 03 C7 13 7E 02"));
        assert_eq!(a.iter().map(eq_mode).collect::<Vec<_>>(), [Some(true), Some(false), None]);
    }

    /// Up to the equalizer offered: on, Bass boost
    fn eq_ready() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25"), &mut out);
        p.received(&hex("09 04 02 C7 13 BE 04"), &mut out);
        let sent = [hex("04 09 01 46 02 11"), hex("04 09 02 47 13 BE 01"), hex("04 09 03 46 13 7E")];
        assert_eq!(out.take_sent(), sent);
        p.received(&hex("09 04 03 C7 13 7E 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 04 47 13 7D 00")]);
        assert_eq!(out.status.eq, None);
        let answer = curve_answer(4, BASS_BOOST);
        p.received(&answer[..10], &mut out);
        p.received(&answer[10..], &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Neutral", "Speech", "Bass boost", "Treble boost", "Smooth", "Energize"]);
        assert_eq!(eq.preset, Some(2));
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        assert_eq!(out.status.multipoint, None);
        (p, out)
    }

    #[test]
    fn eq_run() {
        let (mut p, mut out) = eq_ready();
        // Smooth: on, then the curve, then read back
        p.set_eq_preset(4, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 05 87 13 7E 01")]);
        p.received(&hex("09 04 05 80 13 7E"), &mut out);
        let mut smooth = hex("04 09 06 A8 13 7D");
        smooth.extend(curve_write(&PRESETS[4].1));
        assert_eq!(out.take_sent(), [smooth]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.received(&hex("09 04 06 80 13 7D"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 07 46 13 7E")]);
        p.received(&hex("09 04 07 C7 13 7E 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 08 47 13 7D 00")]);
        let mut answer = hex("09 04 08 E8 13 7D");
        answer.extend(curve_write(&PRESETS[4].1));
        p.received(&answer, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        assert!(p.eq_asking.is_none());
        // A preset not offered: nothing
        p.set_eq_preset(6, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn eq_refused_or_not_answered() {
        let (mut p, mut out) = eq_ready();
        p.set_eq_preset(1, &mut out);
        out.take_sent();
        // Refused: no curve written, nothing changes
        p.received(&hex("09 04 05 CB 13 7E"), &mut out);
        assert!(out.take_sent().is_empty());
        assert!(p.eq_asking.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // No answer to the curve's write: read back, still Bass boost
        p.set_eq_preset(0, &mut out);
        p.received(&hex("09 04 06 80 13 7E"), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 08 46 13 7E")]);
        p.received(&hex("09 04 08 C7 13 7E 01"), &mut out);
        p.received(&curve_answer(9, BASS_BOOST), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert!(p.eq_asking.is_none());
        // The equalizer off: the flat preset
        let (mut p, mut out) = eq_ready();
        p.set_eq_preset(3, &mut out);
        p.received(&hex("09 04 05 80 13 7E 09 04 06 80 13 7D 09 04 07 C7 13 7E 00"), &mut out);
        p.received(&curve_answer(8, BASS_BOOST), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn no_eq_without_both_reads() {
        // The curve in another format: no equalizer
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25 09 04 02 C7 13 BE 01 09 04 03 C7 13 7E 01"), &mut out);
        p.received(&hex("09 04 04 C9 13 7D 00 00 00"), &mut out);
        assert_eq!(out.status.eq, None);
        p.set_eq_preset(0, &mut out);
        out.take_sent();
        assert!(p.eq_asking.is_none());
        // No noise control, the equalizer still read
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25 09 04 02 C8 13 BE 00 04"), &mut out);
        assert_eq!(out.take_sent().last(), Some(&hex("04 09 03 46 13 7E")));
        p.received(&hex("09 04 03 C7 13 7E 00"), &mut out);
        p.received(&curve_answer(4, BASS_BOOST), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // No answer to the mode read: none, and nothing more asked
        let (mut p, mut out) = (Jabra::default(), Out::default());
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 4B 25 09 04 02 C7 13 BE 01"), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn another_apps_reads_show_the_eq() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        watch(&mut p, &mut out, "04 09 30 46 13 7E", "09 04 30 C7 13 7E 01");
        assert_eq!(out.status.eq, None);
        p.observe(&hex("04 09 31 47 13 7D 00"), false, &mut out);
        let answer = curve_answer(0x31, BASS_BOOST);
        p.observe(&answer[..20], true, &mut out);
        p.observe(&answer[20..], true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // The app's writes show nothing; its reads do
        let mut write = hex("04 09 32 A8 13 7D");
        write.extend(curve_write(&PRESETS[5].1));
        watch(&mut p, &mut out, "04 09 33 87 13 7E 01", "09 04 33 80 13 7E");
        p.observe(&write, false, &mut out);
        p.observe(&hex("09 04 32 80 13 7D"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.observe(&hex("04 09 34 47 13 7D 00"), false, &mut out);
        let mut answer = hex("09 04 34 E8 13 7D");
        answer.extend(curve_write(&PRESETS[5].1));
        p.observe(&answer, true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(5));
        // Off: the flat preset
        watch(&mut p, &mut out, "04 09 35 46 13 7E", "09 04 35 C7 13 7E 00");
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // A curve answer to no read seen: not placed
        p.observe(&curve_answer(0x40, BASS_BOOST), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        assert!(p.reads.is_empty());
    }
}

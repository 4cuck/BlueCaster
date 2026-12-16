//! Noise control of Jabra earbuds and headsets that speak GN's own protocol
//! over a serial port channel, while a stream runs ([`CONTROL`]). Their
//! battery is not used.
//!
//! A frame is `destination | source | sequence | kind and length | command
//! | sub-command | data`; 04 is the headset, 09 the app. The fourth byte
//! holds the kind in its top two bits (an event, a read, a write, a reply)
//! and the whole frame's length in the others: frames are cut by it, as one
//! may come in pieces and a piece may hold several. The sequence counts up
//! per request and comes back in the reply; events carry 00, which a
//! request never uses. A write is acknowledged with the command FF, or
//! refused with FE and an error code, each followed by the start of the
//! request; a read is answered with the command and its data.
//!
//! The serial port service is common to many makers, and some earbuds list
//! it twice, once for the chip maker's own service: that one is never
//! opened. The others are tried in turn, the one named as the maker's own
//! first. A channel where the product id read goes unanswered through
//! growing pauses (about 40 seconds in all) is given up for the next.
//!
//! Noise control is used only for the product ids known to take the
//! ambience setting; older forms of the setting are left alone. The modes
//! offered are those the setting's supported data lists (off, hear-through,
//! noise cancelling); the mode in force is read with its one byte. A mode
//! is written once: after its acknowledgement it is read back a moment
//! later, and shown once read. A mode the headset refuses twice is no
//! longer offered. The headset pushes changes once its event mask holds
//! noise control's bit: the mask is read and, where that bit is missing,
//! written back with it, as the maker's app does. Right after a write of
//! ours the headset may push the mode it leaves, so pushes are ignored for
//! a moment then. The mode is also read every 15 seconds.
//!
//! The music equalizer is offered as the maker's app's presets. The headset
//! keeps no preset, only a curve: choosing a preset turns the equalizer on
//! and writes the preset's curve whole. The preset in force is the one
//! whose curve the headset reports (the flat one while the equalizer is
//! off); a curve of no preset shows none. Custom bands are not offered, as
//! the gains' unit is not known. It is read after noise control's reads and
//! shown once both of its reads are answered in their format; a preset is
//! shown once a read-back reports its curve. Multipoint cannot be switched.
//!
//! While another app controls the headset ([`control::Protocol::observe`]),
//! the mode and the equalizer are taken from the headset's answers to that
//! app's reads, told by their sequence, and from the mode it pushes. A
//! write's bare acknowledgement shows nothing: only the next read does.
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
/// The chip maker's own service, listed with a serial port record of its
/// own on some earbuds: never opened
const CHIP_SERVICE: &str = "00000000-0000-0000-0099-aabbccddeeff";
/// The name of the maker's own serial port record, where there are several
const SERIAL_NAME: &str = "SPP Dev";

/// What the stream's control session uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

/// SDP records asked for while another query runs
const RECORDS_TRIES: usize = 5;
const RECORDS_RETRY: Duration = Duration::from_millis(500);

/// The serial port channels listed, but the chip maker's: none while the
/// SDP records are not read, so the next open looks again
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    for _ in 0..RECORDS_TRIES {
        match host.device_services(addr) {
            Ok(records) => return serial_places(&records),
            Err(bt_host::ServicesError::Busy) => std::thread::sleep(RECORDS_RETRY),
            Err(e) => {
                tracing::info!("Jabra: SDP records not known ({e:?})");
                return Vec::new();
            }
        }
    }
    tracing::info!("Jabra: SDP records not known (busy)");
    Vec::new()
}

/// The channels of the serial port records that are not the chip maker's
/// service and share no channel with it: the maker's own name first, the
/// rest as listed
fn serial_places(records: &[bt_host::SdpRecord]) -> Vec<Place> {
    let has = |r: &bt_host::SdpRecord, uuid: &str| r.classes.iter().any(|c| c.eq_ignore_ascii_case(uuid));
    let chip: Vec<u8> = records.iter().filter(|r| has(r, CHIP_SERVICE)).filter_map(|r| r.rfcomm_channel).collect();
    let mut found: Vec<(bool, u8)> = Vec::new();
    for r in records {
        let Some(channel) = r.rfcomm_channel else { continue };
        if has(r, SERIAL_PORT)
            && !has(r, CHIP_SERVICE)
            && !chip.contains(&channel)
            && !found.iter().any(|f| f.1 == channel)
        {
            let named = r.name.as_deref().is_some_and(|n| n.trim().eq_ignore_ascii_case(SERIAL_NAME));
            found.push((named, channel));
        }
    }
    found.sort_by_key(|f| !f.0);
    if found.is_empty() {
        tracing::info!("Jabra: no serial port of theirs listed");
    }
    found.into_iter().map(|(_, c)| Place::Channel(c)).collect()
}

fn protocol(_: &[super::Place]) -> Box<dyn control::Protocol> {
    Box::new(Jabra::default())
}

const REQUEST: [u8; 2] = [0x04, 0x09];
const ANSWER: [u8; 2] = [0x09, 0x04];
/// The kind, in the fourth byte's top bits; the length in the others
const EVENT: u8 = 0x00;
const READ: u8 = 0x40;
const WRITE: u8 = 0x80;
const REPLY: u8 = 0xC0;
const LENGTH: u8 = 0x3F;
/// A reply's command: the write taken, or refused (an error code follows)
const ACK: u8 = 0xFF;
const NACK: u8 = 0xFE;
const PRODUCT_ID: [u8; 2] = [0x02, 0x11];
/// The ambience setting: a parameter, then its value
const NOISE: [u8; 2] = [0x13, 0xBE];
/// Its parameters: the modes and levels supported, the mode in force
const NOISE_SUPPORTED: u8 = 0x00;
const NOISE_MODE: u8 = 0x01;
/// The modes, also bits of the supported data's first byte
const NOISE_OFF: u8 = 0x01;
const NOISE_HEAR_THROUGH: u8 = 0x02;
const NOISE_ON: u8 = 0x04;
/// The event mask (32 bits, big endian), and the events pushed under it
const EVENTS: [u8; 2] = [0x0D, 0x4C];
/// The mask's bit for noise control's events
const NOISE_EVENTS: u32 = 0x0000_0200;
/// An event of the mode: its id and the parameter, then the mode
const NOISE_EVENT: [u8; 2] = [0x09, 0x01];
/// The music equalizer: off (flat) or the curve
const EQ_MODE: [u8; 2] = [0x13, 0x7E];
const EQ_OFF: u8 = 0x00;
const EQ_ON: u8 = 0x01;
/// The music equalizer's curve, parameter 00
const EQ_CURVE: [u8; 2] = [0x13, 0x7D];
const EQ_CURVE_PARAM: u8 = 0x00;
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
/// Destination, source, sequence, kind and length, command, sub-command
const HEADER: usize = 6;
/// The shortest frame: no sub-command
const SHORTEST: usize = 5;

/// The product ids of the headsets that take the ambience setting
/// ([`NOISE`]) at the headset's own address
const AMBIENCE_PRODUCTS: [u16; 23] = [
    0x2E46, 0x2E59, 0x2E47, 0x2E5A, // Elite 10, 8 Active, and their second generations
    0x24DF, 0x24E7, 0x2516, // Elite 7 Pro, Active, Sport
    0x24CD, 0x24A7, 0x24CC, // Elite 85t, 75t, Active 75t
    0x2517, 0x2519, 0x2523, 0x2525, // Evolve2 65 Flex
    0x250B, 0x250C, // Evolve2 Buds
    0x24F3, 0x24F5, 0x24F6, 0x24F8, 0x2512, 0x2514, // Evolve2 55
    0x2530, // Elite Flex
];

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// When the product id or the noise read went unanswered: the pauses
/// before it is sent again, as a headset may take a while to settle once
/// connected (about 40 seconds in all). Then the place is given up.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// Between reads while nothing else is asked: keeps the link in use and
/// picks up the button
const POLL_GAP: Duration = Duration::from_secs(15);
/// From a write's acknowledgement to its read-back
const READ_BACK: Duration = Duration::from_millis(600);
/// After a write of ours, pushes of the mode are ignored this long: the
/// headset may push the mode it leaves
const PUSHES_IGNORED: Duration = Duration::from_millis(1500);
/// Bytes kept while no frame starts (more: not this protocol)
const MAX_BUFFER: usize = 1024;

/// A frame from the headset
#[derive(Debug, Clone, PartialEq, Eq)]
struct Answer {
    seq: u8,
    /// The kind and the length
    result: u8,
    /// The command and the sub-command
    feature: [u8; 2],
    data: Vec<u8>,
}

impl Answer {
    /// A refusal
    fn error(&self) -> bool {
        self.result & !LENGTH == REPLY && self.feature[0] == NACK
    }

    /// A write's acknowledgement
    fn ack(&self) -> bool {
        self.result & !LENGTH == REPLY && self.feature[0] == ACK
    }

    /// Pushed by the headset itself: never the answer to a request, whose
    /// sequence may be the same
    fn event(&self) -> bool {
        self.result & !LENGTH == EVENT
    }
}

/// Cuts the bytes received into frames by their length: one may come in
/// pieces, one piece may hold several. Bytes before a frame's start are
/// dropped, and so are frames without a sub-command (none is used).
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
            let [_, _, seq, result, ..] = self.buf[..] else { break };
            let len = usize::from(result & LENGTH);
            if len < SHORTEST {
                // Not a frame's start: look for the next one
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < len {
                break;
            }
            if len >= HEADER {
                let feature = [self.buf[4], self.buf[5]];
                out.push(Answer { seq, result, feature, data: self.buf[HEADER..len].to_vec() });
            }
            self.buf.drain(..len);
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
    /// A read of the noise mode
    fn reads_noise(&self) -> bool {
        self.command & !LENGTH == READ && self.feature == NOISE && self.params == [NOISE_MODE]
    }

    /// What it reads, when it is a read shown
    fn read(&self) -> Option<Read> {
        if self.command & !LENGTH != READ {
            return None;
        }
        match (self.feature, self.params.as_slice()) {
            _ if self.reads_noise() => Some(Read::Noise),
            (EQ_MODE, []) => Some(Read::EqMode),
            (EQ_CURVE, [EQ_CURVE_PARAM]) => Some(Read::EqCurve),
            _ => None,
        }
    }
}

/// Cuts the bytes another app sends into requests (reads and writes), as
/// [`Answers`] does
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
            let [_, _, seq, command, ..] = self.buf[..] else { break };
            let len = usize::from(command & LENGTH);
            if !matches!(command & !LENGTH, READ | WRITE) || len < SHORTEST {
                // Not a request's start: look for the next one
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < len {
                break;
            }
            if len >= HEADER {
                let feature = [self.buf[4], self.buf[5]];
                out.push(Request { seq, command, feature, params: self.buf[HEADER..len].to_vec() });
            }
            self.buf.drain(..len);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// A request's frame: `kind` a read or a write, its length added
fn request(seq: u8, kind: u8, feature: [u8; 2], params: &[u8]) -> Vec<u8> {
    let len = (HEADER + params.len()) as u8;
    let mut out = vec![REQUEST[0], REQUEST[1], seq, kind | len, feature[0], feature[1]];
    out.extend_from_slice(params);
    out
}

/// The mode a value stands for
fn mode_of(value: u8) -> Option<NoiseMode> {
    match value {
        NOISE_OFF => Some(NoiseMode::Off),
        NOISE_HEAR_THROUGH => Some(NoiseMode::Transparency),
        NOISE_ON => Some(NoiseMode::NoiseCancellation),
        _ => None,
    }
}

/// The noise mode in a read's answer: exactly one byte. A longer answer is
/// that of another parameter (the supported data), not the mode.
fn noise_mode(a: &Answer) -> Option<NoiseMode> {
    mode_of(noise_value(a)?)
}

/// The one byte of a noise mode read's answer, whatever its value
fn noise_value(a: &Answer) -> Option<u8> {
    match (a.feature, a.result & !LENGTH, a.data.as_slice()) {
        (NOISE, REPLY, &[value]) => Some(value),
        _ => None,
    }
}

/// The modes the supported data lists, in the order offered
fn supported_modes(a: &Answer) -> Option<Vec<NoiseMode>> {
    let (NOISE, REPLY, &[mask, _, _, _, _, _]) = (a.feature, a.result & !LENGTH, a.data.as_slice()) else {
        return None;
    };
    let bits = [
        (NOISE_OFF, NoiseMode::Off),
        (NOISE_ON, NoiseMode::NoiseCancellation),
        (NOISE_HEAR_THROUGH, NoiseMode::Transparency),
    ];
    Some(bits.iter().filter(|(bit, _)| mask & bit != 0).map(|&(_, m)| m).collect())
}

/// The product id in its answer (little endian)
fn product_id(a: &Answer) -> Option<u16> {
    match (a.feature, a.result & !LENGTH, a.data.as_slice()) {
        (PRODUCT_ID, REPLY, &[lo, hi]) => Some(u16::from_le_bytes([lo, hi])),
        _ => None,
    }
}

/// The event mask in its answer
fn event_mask(a: &Answer) -> Option<u32> {
    match (a.feature, a.result & !LENGTH, a.data.as_slice()) {
        (EVENTS, REPLY, &[a0, a1, a2, a3]) => Some(u32::from_be_bytes([a0, a1, a2, a3])),
        _ => None,
    }
}

/// The mode a pushed event carries
fn pushed_mode(a: &Answer) -> Option<u8> {
    match (a.event(), a.feature, a.data.as_slice()) {
        (true, EVENTS, &[id, param, value]) if [id, param] == NOISE_EVENT => Some(value),
        _ => None,
    }
}

/// The equalizer on (the curve) or off (flat) in a read's answer
fn eq_mode(a: &Answer) -> Option<bool> {
    match (a.feature, a.result & !LENGTH, a.data.as_slice()) {
        (EQ_MODE, REPLY, [EQ_OFF]) => Some(false),
        (EQ_MODE, REPLY, [EQ_ON]) => Some(true),
        _ => None,
    }
}

/// The gains of a curve read: after the constant head, each band's gain
/// is followed by its constant bytes
fn curve(a: &Answer) -> Option<[u16; 5]> {
    if a.feature != EQ_CURVE || a.result & !LENGTH != REPLY {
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
    /// The modes supported
    Supported,
    /// A read of the mode
    Noise,
    Write(NoiseMode),
    /// The event mask's read, and its write with noise control's bit
    Events,
    Subscribe(u32),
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
    Supported,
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
    /// The modes offered: those supported, less those refused twice
    modes: Vec<NoiseMode>,
    /// A mode written and not read back yet
    asking: Option<NoiseMode>,
    /// The read-back of a write acknowledged is sent then
    read_back: Option<Instant>,
    /// Pushes of the mode are ignored until then (after a write of ours)
    pushes_ignored: Option<Instant>,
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
            Asked::Supported => request(self.seq, READ, NOISE, &[NOISE_SUPPORTED]),
            Asked::Noise => request(self.seq, READ, NOISE, &[NOISE_MODE]),
            Asked::Write(mode) => {
                let value = match mode {
                    NoiseMode::Off => NOISE_OFF,
                    NoiseMode::Transparency => NOISE_HEAR_THROUGH,
                    _ => NOISE_ON,
                };
                self.pushes_ignored = Some(now + PUSHES_IGNORED);
                request(self.seq, WRITE, NOISE, &[NOISE_MODE, value])
            }
            Asked::Events => request(self.seq, READ, EVENTS, &[]),
            Asked::Subscribe(mask) => request(self.seq, WRITE, EVENTS, &mask.to_be_bytes()),
            Asked::EqMode => request(self.seq, READ, EQ_MODE, &[]),
            Asked::EqCurve => request(self.seq, READ, EQ_CURVE, &[EQ_CURVE_PARAM]),
            Asked::EqOn(_) => request(self.seq, WRITE, EQ_MODE, &[EQ_ON]),
            Asked::EqCurveWrite(i) => request(self.seq, WRITE, EQ_CURVE, &curve_write(&PRESETS[i].1)),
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
        self.read_back = None;
    }

    /// No noise control on this channel; the headset answers in this
    /// format, so its equalizer may still be there
    fn no_noise(&mut self, why: &str, now: Instant, out: &mut Out) {
        self.give_up(why);
        self.ask(Asked::EqMode, now, out);
    }

    /// The mode read, or pushed: the modes supported are offered, the mode
    /// in force shown when it is one of ours
    fn noise_read(&mut self, value: u8, out: &mut Out) {
        let mode = mode_of(value);
        out.status.noise_modes = self.modes.clone();
        if mode.is_none() {
            tracing::info!("Jabra: noise mode value {value:#04X} is not one of ours");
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
        if self.phase == Phase::Ready && self.out.is_empty() && self.read_back.is_none() {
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

    /// An event the headset pushed: the mode, unless a write of ours just
    /// went out (the headset may push the mode it leaves)
    fn pushed(&mut self, a: &Answer, now: Instant, out: &mut Out) {
        let Some(value) = pushed_mode(a) else { return };
        if self.phase != Phase::Ready {
            return;
        }
        if self.pushes_ignored.is_some_and(|t| now < t) {
            tracing::debug!("Jabra: a mode pushed right after our write, ignored");
            return;
        }
        tracing::info!("Jabra: the headset reports {:?}", mode_of(value));
        self.noise_read(value, out);
    }

    fn handle(&mut self, a: &Answer, now: Instant, out: &mut Out) {
        if a.event() {
            self.pushed(a, now, out);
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
            (Asked::ProductId, Phase::ProductId) => {
                self.again = None;
                match product_id(a) {
                    Some(id) if AMBIENCE_PRODUCTS.contains(&id) => {
                        tracing::info!("Jabra: product id {id:#06X}");
                        self.phase = Phase::Supported;
                        self.ask(Asked::Supported, now, out);
                    }
                    Some(id) => {
                        self.no_noise(&format!("product id {id:#06X} not known to take the ambience setting"), now, out)
                    }
                    None if a.error() => self.no_noise("the product id read refused", now, out),
                    None => self.no_noise(&format!("a product id answer of {} bytes", a.data.len()), now, out),
                }
            }
            (Asked::Supported, Phase::Supported) => match supported_modes(a) {
                Some(modes) if modes.len() >= 2 => {
                    tracing::info!("Jabra: modes supported {modes:?}");
                    self.modes = modes;
                    self.phase = Phase::Noise;
                    self.ask(Asked::Noise, now, out);
                }
                Some(modes) => self.no_noise(&format!("modes supported {modes:?}"), now, out),
                None => self.no_noise("the supported modes not read", now, out),
            },
            (Asked::Noise, Phase::Noise) => match noise_value(a) {
                Some(value) => {
                    tracing::info!("Jabra: noise mode is {:?}", mode_of(value));
                    self.phase = Phase::Ready;
                    self.again = None;
                    self.noise_read(value, out);
                    self.ask(Asked::Events, now, out);
                }
                None => self.no_noise("the noise mode read is not answered with its one byte", now, out),
            },
            (Asked::Events, Phase::Ready) => match event_mask(a) {
                Some(mask) if mask & NOISE_EVENTS == 0 => self.ask(Asked::Subscribe(mask | NOISE_EVENTS), now, out),
                Some(_) => {
                    tracing::info!("Jabra: the headset pushes noise control's changes");
                    self.ask(Asked::EqMode, now, out);
                }
                None => {
                    tracing::info!("Jabra: the event mask not read, the mode is read every {} s", POLL_GAP.as_secs());
                    self.ask(Asked::EqMode, now, out);
                }
            },
            (Asked::Subscribe(_), Phase::Ready) => {
                if a.ack() {
                    tracing::info!("Jabra: the headset now pushes noise control's changes");
                } else {
                    tracing::info!(
                        "Jabra: the event mask not written, the mode is read every {} s",
                        POLL_GAP.as_secs()
                    );
                }
                self.ask(Asked::EqMode, now, out);
            }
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
                    self.pushes_ignored = None;
                    if !self.refused_once.contains(&mode) {
                        // A refusal may be of the moment: still offered
                        tracing::info!("Jabra: the headset refused {mode:?}");
                        self.refused_once.push(mode);
                        self.idle(now);
                        return;
                    }
                    tracing::info!("Jabra: the headset refused {mode:?} again, no longer offered");
                    self.modes.retain(|&m| m != mode);
                    out.status.noise_modes = self.modes.clone();
                    // One mode alone is no control
                    if self.modes.len() < 2 {
                        out.status.noise_modes.clear();
                        out.status.noise = None;
                        self.give_up("a write refused");
                    }
                } else {
                    // Read back a moment later: the headset may still be
                    // on its way to the new mode
                    self.read_back = Some(now + READ_BACK);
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
        if self.phase != Phase::Ready || !self.modes.contains(&mode) {
            return;
        }
        self.asking = Some(mode);
        self.read_back = None;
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
        self.out.iter().map(|o| o.2).chain(self.next_poll).chain(self.again).chain(self.read_back).min()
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
                Phase::Supported | Phase::Ready | Phase::Done => {}
            }
        }
        if self.read_back.is_some_and(|t| t <= now) {
            self.read_back = None;
            self.ask(Asked::Noise, now, out);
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
                (Asked::Supported, Phase::Supported) => {
                    self.no_noise("no answer to the supported modes read", now, out);
                    return;
                }
                // No answer to the write: read back what is in force
                (Asked::Write(_), Phase::Ready) => self.ask(Asked::Noise, now, out),
                (Asked::Events | Asked::Subscribe(_), Phase::Ready) => {
                    tracing::info!(
                        "Jabra: no answer about the event mask, the mode is read every {} s",
                        POLL_GAP.as_secs()
                    );
                    self.ask(Asked::EqMode, now, out);
                }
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
            if a.event() {
                if let Some(value) = pushed_mode(&a) {
                    out.status.noise = mode_of(value);
                }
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

    /// The acknowledgement of a request: FF, then the request's first five
    /// bytes
    fn ack(request: &[u8]) -> Vec<u8> {
        let mut a = vec![0x09, 0x04, request[2], 0xCA, ACK];
        a.extend(&request[..5]);
        a
    }

    /// Its refusal: FE, an error code, the request's first five bytes
    fn nack(request: &[u8]) -> Vec<u8> {
        let mut a = vec![0x09, 0x04, request[2], 0xCB, NACK, 0xFA];
        a.extend(&request[..5]);
        a
    }

    #[test]
    fn request_frames() {
        assert_eq!(request(0x01, READ, PRODUCT_ID, &[]), hex("04 09 01 46 02 11"));
        assert_eq!(request(0x2A, READ, NOISE, &[NOISE_MODE]), hex("04 09 2A 47 13 BE 01"));
        assert_eq!(request(0x2A, READ, NOISE, &[NOISE_SUPPORTED]), hex("04 09 2A 47 13 BE 00"));
        assert_eq!(request(0x2B, WRITE, NOISE, &[NOISE_MODE, NOISE_OFF]), hex("04 09 2B 88 13 BE 01 01"));
        assert_eq!(request(0x2B, WRITE, NOISE, &[NOISE_MODE, NOISE_HEAR_THROUGH]), hex("04 09 2B 88 13 BE 01 02"));
        assert_eq!(request(0x2B, WRITE, NOISE, &[NOISE_MODE, NOISE_ON]), hex("04 09 2B 88 13 BE 01 04"));
        assert_eq!(request(0x03, READ, EVENTS, &[]), hex("04 09 03 46 0D 4C"));
        assert_eq!(request(0x04, WRITE, EVENTS, &0x296u32.to_be_bytes()), hex("04 09 04 8A 0D 4C 00 00 02 96"));
        assert_eq!(ack(&hex("04 09 6C 88 13 BE 01 02")), hex("09 04 6C CA FF 04 09 6C 88 13"));
        assert_eq!(nack(&hex("04 09 2A 47 13 BE 01")), hex("09 04 2A CB FE FA 04 09 2A 47 13"));
    }

    #[test]
    fn frames_by_their_length() {
        // A product id, the mode, the supported data, an acknowledgement, a
        // refusal, a pushed mode, a setting changed, a link event; noise
        // before
        let stream = hex("00 09 09 04 01 C8 02 11 47 2E 09 04 2A C7 13 BE 04 09 04 2A CC 13 BE 07 04 00 21 01 00 \
             09 04 6C CA FF 04 09 6C 88 13 09 04 2A CB FE FA 04 09 2A 47 13 09 04 00 09 0D 4C 09 01 02 \
             09 04 00 08 0D 4C 04 BE 09 04 00 09 0D 4C 07 01 00");
        let whole = Answers::default().feed(&stream);
        let mut answers = Answers::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(answers.feed(piece));
        }
        assert_eq!(got, whole);
        assert_eq!(got.len(), 8);
        assert_eq!(product_id(&got[0]), Some(0x2E47));
        assert_eq!(noise_mode(&got[1]), Some(Anc));
        assert_eq!(supported_modes(&got[2]), Some(vec![Off, Anc, Transparency]));
        assert_eq!(noise_mode(&got[2]), None);
        assert!(got[3].ack() && !got[3].error() && got[3].seq == 0x6C);
        assert!(got[4].error() && !got[4].ack() && got[4].seq == 0x2A);
        assert_eq!(noise_mode(&got[4]), None);
        assert!(got[5..].iter().all(Answer::event));
        assert_eq!(pushed_mode(&got[5]), Some(NOISE_HEAR_THROUGH));
        assert_eq!(pushed_mode(&got[6]), None);
        assert_eq!(pushed_mode(&got[7]), None);
        // A length too short starts no frame; one of five bytes is skipped
        let got = Answers::default().feed(&hex("09 04 01 C2 09 04 01 C5 FC 09 04 05 C7 13 BE 01"));
        assert_eq!(got.len(), 1);
        assert_eq!(noise_mode(&got[0]), Some(Off));
        // Supported data of other headsets
        let modes = |s| supported_modes(&Answers::default().feed(&hex(s))[0]);
        assert_eq!(modes("09 04 01 CC 13 BE 05 00 04 00 00 00"), Some(vec![Off, Anc]));
        assert_eq!(modes("09 04 01 CC 13 BE 87 04 04 01 01 02"), Some(vec![Off, Anc, Transparency]));
        assert_eq!(modes("09 04 01 CB 13 BE 07 04 00 21 01"), None);
    }

    fn record(classes: &[&str], name: Option<&str>, channel: u8) -> bt_host::SdpRecord {
        bt_host::SdpRecord {
            classes: classes.iter().map(|c| c.to_string()).collect(),
            name: name.map(Into::into),
            rfcomm_channel: Some(channel),
            ..Default::default()
        }
    }

    /// The channels of the places found
    fn channels(records: &[bt_host::SdpRecord]) -> Vec<u8> {
        serial_places(records)
            .into_iter()
            .map(|p| match p {
                Place::Channel(c) => c,
                _ => panic!("not a channel"),
            })
            .collect()
    }

    #[test]
    fn the_serial_port_of_theirs() {
        // Earbuds with the chip maker's serial port too: never that one
        let records = [
            record(&["0000111e-0000-1000-8000-00805f9b34fb"], Some("Hands-Free"), 1),
            record(&["f8d1fbe4-7966-4334-8024-ff96c9330e15"], Some("GSOUND_BT_CONTROL"), 19),
            record(&[SERIAL_PORT, CHIP_SERVICE], Some("Airoha_APP"), 21),
            record(&[SERIAL_PORT], Some("SPP Dev"), 29),
        ];
        assert_eq!(channels(&records), [29]);
        // The named one first, another one after; none sharing the chip's
        // channel
        let records = [
            record(&[SERIAL_PORT], None, 5),
            record(&[CHIP_SERVICE], None, 7),
            record(&[SERIAL_PORT], None, 7),
            record(&[&SERIAL_PORT.to_uppercase()], Some("SPP Dev"), 29),
        ];
        assert_eq!(channels(&records), [29, 5]);
        // One serial port record
        assert_eq!(channels(&[record(&[SERIAL_PORT, "00001108-0000-1000-8000-00805f9b34fb"], None, 3)]), [3]);
        assert!(serial_places(&[record(&[CHIP_SERVICE, SERIAL_PORT], None, 21)]).is_empty());
    }

    /// Up to the modes offered: the product id, the modes supported, the
    /// mode, the event mask (written with noise control's bit), the
    /// equalizer (refused)
    fn ready() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [hex("04 09 01 46 02 11")]);
        p.received(&hex("09 04 01 C8 02 11 47 2E"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 02 47 13 BE 00")]);
        p.received(&hex("09 04 02 CC 13 BE 05 04 00 21 01 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 03 47 13 BE 01")]);
        assert!(out.status.noise_modes.is_empty());
        p.received(&hex("09 04 03 C7 13"), &mut out);
        p.received(&hex("BE 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(out.take_sent(), [hex("04 09 04 46 0D 4C")]);
        p.received(&hex("09 04 04 CA 0D 4C 00 00 00 96"), &mut out);
        let subscribe = hex("04 09 05 8A 0D 4C 00 00 02 96");
        assert_eq!(out.take_sent(), std::slice::from_ref(&subscribe));
        p.received(&ack(&subscribe), &mut out);
        p.received(&hex("09 04 00 09 0D 4C 07 01 00"), &mut out);
        // The equalizer read, refused: none
        let eq = hex("04 09 06 46 13 7E");
        assert_eq!(out.take_sent(), std::slice::from_ref(&eq));
        p.received(&nack(&eq), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.noise, Some(Off));
        (p, out)
    }

    #[test]
    fn a_run_by_hand() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        let write = hex("04 09 07 88 13 BE 01 04");
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        assert_eq!(out.status.noise, Some(Off));
        // Acknowledged; the mode it leaves pushed: ignored
        p.received(&ack(&write), &mut out);
        p.received(&hex("09 04 00 09 0D 4C 09 01 01 09 04 00 08 0D 4C 04 BE"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise, Some(Off));
        // Read back a moment later, then shown
        let t = p.deadline().unwrap();
        assert!(t > Instant::now() + READ_BACK / 2);
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 08 47 13 BE 01")]);
        p.received(&hex("09 04 08 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(p.asking.is_none());
        // Pushed once the write is a while back: shown
        p.pushes_ignored = None;
        p.received(&hex("09 04 00 09 0D 4C 09 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // A read later picks up the button
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 09 47 13 BE 01")]);
        p.received(&hex("09 04 09 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // An answer to no request is ignored
        p.received(&hex("09 04 34 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // A mode not supported is not written
        p.set_noise(Transparency, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn an_unanswered_write_is_read_back() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 08 47 13 BE 01")]);
        // Still off: not taken
        p.received(&hex("09 04 08 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert!(p.asking.is_none());
    }

    #[test]
    fn a_refused_write_takes_noise_control_away() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        let write = out.take_sent().remove(0);
        p.received(&nack(&write), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, Some(Off));
        // Not sent again by itself, nor read back
        assert!(out.take_sent().is_empty());
        assert!(p.read_back.is_none());
        p.set_noise(Anc, &mut out);
        let write = hex("04 09 08 88 13 BE 01 04");
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        p.received(&nack(&write), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        assert!(p.deadline().is_none());
        p.set_noise(Anc, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_device_gets_nothing() {
        // No answer at all: asked again after each pause, then the place
        // is given up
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
        // Other bytes: nothing
        let mut p = Jabra::default();
        p.start(&mut out);
        p.received(b"AT+BRSF=0\r\nOK\r\n", &mut out);
        assert_eq!(p.phase, Phase::ProductId);
    }

    #[test]
    fn only_known_products_and_their_modes() {
        // Was: any product id answer led on to the mode. Now only the
        // products known to take the setting; the others' equalizer is
        // still read
        for answer in [
            "09 04 01 C8 02 11 8B 24",
            "09 04 01 C9 02 11 47 2E 00",
            "09 04 01 C6 02 11",
            "09 04 01 CB FE FA 04 09 01 46 02",
        ] {
            let mut p = Jabra::default();
            let mut out = Out::default();
            p.start(&mut out);
            out.take_sent();
            p.received(&hex(answer), &mut out);
            assert_eq!(out.take_sent(), [hex("04 09 02 46 13 7E")], "{answer}");
            assert_eq!(p.phase, Phase::Done);
            assert!(!p.wrong_place());
        }
        // Supported data refused, unanswered, or with one mode: no noise
        // control
        for answer in [Some("09 04 02 CB FE FA 04 09 02 47 13"), None, Some("09 04 02 CC 13 BE 01 00 00 00 00 00")] {
            let mut p = Jabra::default();
            let mut out = Out::default();
            p.start(&mut out);
            p.received(&hex("09 04 01 C8 02 11 46 2E"), &mut out);
            out.take_sent();
            match answer {
                Some(a) => p.received(&hex(a), &mut out),
                None => p.timer(p.deadline().unwrap(), &mut out),
            }
            assert_eq!(out.take_sent(), [hex("04 09 03 46 13 7E")], "{answer:?}");
            assert_eq!(p.phase, Phase::Done);
            assert!(out.status.noise_modes.is_empty());
        }
        // The mode read answered with more than its byte
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 46 2E 09 04 02 CC 13 BE 07 05 08 01 01 02"), &mut out);
        p.received(&hex("09 04 03 C8 13 BE 00 04"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(p.phase, Phase::Done);
    }

    #[test]
    fn a_late_answer_after_a_pause_is_taken() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 47 2E 09 04 02 CC 13 BE 07 04 00 21 01 00"), &mut out);
        out.take_sent();
        // The noise read times out; its answer comes in the pause
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert!(p.again.is_some());
        p.received(&hex("09 04 03 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(p.phase, Phase::Ready);
        assert!(p.again.is_none());
        assert_eq!(out.take_sent(), [hex("04 09 04 46 0D 4C")]);
    }

    #[test]
    fn unknown_values_and_hear_through() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 CC 24 09 04 02 CC 13 BE 07 05 08 01 01 02"), &mut out);
        // A value not known (calibration): the modes offered, the mode unset
        p.received(&hex("09 04 03 C7 13 BE 80"), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        // The event mask holds noise control's bit already: not written
        out.take_sent();
        p.received(&hex("09 04 04 CA 0D 4C 00 00 02 96"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 05 46 13 7E")]);
        p.set_noise(Transparency, &mut out);
        let write = hex("04 09 06 88 13 BE 01 02");
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        p.received(&ack(&write), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        out.take_sent();
        p.received(&hex("09 04 07 C7 13 BE 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
    }

    #[test]
    fn events_answer_no_request() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        // Sequence 00 is never used: the first request is 01
        assert_eq!(out.take_sent(), [hex("04 09 01 46 02 11")]);
        p.received(&hex("09 04 01 C8 02 11 47 2E 09 04 02 CC 13 BE 07 04 00 21 01 00"), &mut out);
        out.take_sent();
        // A pushed mode and another event with the noise read's sequence:
        // neither answers it, nor is shown before the modes are known
        p.received(&hex("09 04 03 09 0D 4C 09 01 04 09 04 03 08 13 BE 01 04"), &mut out);
        assert_eq!(p.phase, Phase::Noise);
        assert!(out.status.noise_modes.is_empty() && out.status.noise.is_none());
        p.received(&hex("09 04 03 C7 13 BE 01"), &mut out);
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
        assert_eq!(got[0], Request { seq: 0, command: 0x46, feature: PRODUCT_ID, params: vec![] });
        assert!(got[1].reads_noise());
        assert_eq!(got[2].params, [NOISE_MODE, NOISE_ON]);
        assert!(!got[2].reads_noise());
        assert_eq!(got[3].params.len(), 4);
        // A read of another parameter of the setting is not the mode's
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
        watch(&mut p, &mut out, "04 09 10 46 02 11", "09 04 10 C8 02 11 47 2E");
        assert_eq!(out.status.noise, None);
        // A mode read, its answer in pieces with the app's next request between
        p.observe(&hex("04 09 11 47 13 BE 01"), false, &mut out);
        p.observe(&hex("09 04 11 C7"), true, &mut out);
        p.observe(&hex("04 09 12 88 13"), false, &mut out);
        p.observe(&hex("13 BE 04"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // The write's bare acknowledgement shows nothing; a push and the
        // read after it do
        p.observe(&hex("BE 01 01"), false, &mut out);
        p.observe(&hex("09 04 12 CA FF 04 09 12 88 13"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        p.observe(&hex("09 04 00 09 0D 4C 09 01 02"), true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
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
        // The level parameter's answer, a refusal, the supported data,
        // another event, garbage
        watch(&mut p, &mut out, "04 09 22 47 13 BE 03", "09 04 22 C7 13 BE 01");
        watch(&mut p, &mut out, "04 09 23 47 13 BE 01", "09 04 23 CB FE FA 04 09 23 47 13");
        watch(&mut p, &mut out, "04 09 24 47 13 BE 01", "09 04 24 CC 13 BE 07 04 00 21 01 00");
        watch(&mut p, &mut out, "", "09 04 00 08 0D 4C 04 BE");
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
        assert_eq!(request(0x11, READ, EQ_CURVE, &[EQ_CURVE_PARAM]), hex("04 09 11 47 13 7D 00"));
        assert_eq!(request(0x12, WRITE, EQ_MODE, &[EQ_ON]), hex("04 09 12 87 13 7E 01"));
        let mut bass = hex("04 09 13 A8 13 7D");
        bass.extend(hex(BASS_BOOST));
        assert_eq!(request(0x13, WRITE, EQ_CURVE, &curve_write(&PRESETS[2].1)), bass);
        assert_eq!(curve_write(&PRESETS[0].1).len(), 34);
        // A curve read back, with or without the head's first byte
        let a = &Answers::default().feed(&curve_answer(1, BASS_BOOST))[0];
        assert_eq!(curve(a), Some(PRESETS[2].1));
        let mut short = hex("09 04 01 E8 13 7D");
        short.extend(&hex(BASS_BOOST)[1..]);
        short.push(0);
        assert_eq!(curve(&Answers::default().feed(&short)[0]), Some(PRESETS[2].1));
        // Cut short, a refusal: no curve
        let cut = Answers::default().feed(&hex("09 04 01 CB FE FA 04 09 01 47 13"));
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

    /// Up to the equalizer offered: on, Bass boost; no noise control (a
    /// product not known to take it)
    fn eq_ready() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24"), &mut out);
        let sent = [hex("04 09 01 46 02 11"), hex("04 09 02 46 13 7E")];
        assert_eq!(out.take_sent(), sent);
        p.received(&hex("09 04 02 C7 13 7E 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 03 47 13 7D 00")]);
        assert_eq!(out.status.eq, None);
        let answer = curve_answer(3, BASS_BOOST);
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
        let on = hex("04 09 04 87 13 7E 01");
        assert_eq!(out.take_sent(), std::slice::from_ref(&on));
        p.received(&ack(&on), &mut out);
        let mut smooth = hex("04 09 05 A8 13 7D");
        smooth.extend(curve_write(&PRESETS[4].1));
        assert_eq!(out.take_sent(), std::slice::from_ref(&smooth));
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.received(&ack(&smooth), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 06 46 13 7E")]);
        p.received(&hex("09 04 06 C7 13 7E 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 07 47 13 7D 00")]);
        let mut answer = hex("09 04 07 E8 13 7D");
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
        let on = out.take_sent().remove(0);
        // Refused: no curve written, nothing changes
        p.received(&nack(&on), &mut out);
        assert!(out.take_sent().is_empty());
        assert!(p.eq_asking.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // No answer to the curve's write: read back, still Bass boost
        p.set_eq_preset(0, &mut out);
        let on = out.take_sent().remove(0);
        p.received(&ack(&on), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 07 46 13 7E")]);
        p.received(&hex("09 04 07 C7 13 7E 01"), &mut out);
        p.received(&curve_answer(8, BASS_BOOST), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert!(p.eq_asking.is_none());
        // The equalizer off: the flat preset
        let (mut p, mut out) = eq_ready();
        p.set_eq_preset(3, &mut out);
        p.received(&hex("09 04 04 CA FF 04 09 04 87 13 09 04 05 CA FF 04 09 05 A8 13 09 04 06 C7 13 7E 00"), &mut out);
        p.received(&curve_answer(7, BASS_BOOST), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn no_eq_without_both_reads() {
        // The curve in another format: no equalizer
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24 09 04 02 C7 13 7E 01"), &mut out);
        p.received(&hex("09 04 03 C9 13 7D 00 00 00"), &mut out);
        assert_eq!(out.status.eq, None);
        p.set_eq_preset(0, &mut out);
        out.take_sent();
        assert!(p.eq_asking.is_none());
        // No answer to the mode read: none, and nothing more asked
        let (mut p, mut out) = (Jabra::default(), Out::default());
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24"), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.status.eq, None);
        assert!(out.take_sent().is_empty());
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
        watch(&mut p, &mut out, "04 09 33 87 13 7E 01", "09 04 33 CA FF 04 09 33 87 13");
        p.observe(&write, false, &mut out);
        p.observe(&hex("09 04 32 CA FF 04 09 32 A8 13"), true, &mut out);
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

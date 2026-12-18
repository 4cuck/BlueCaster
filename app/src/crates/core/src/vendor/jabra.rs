//! Noise control, the music equalizer and the battery of Jabra earbuds and
//! headsets that speak GN's own protocol over a serial port channel, while
//! a stream runs ([`CONTROL`]).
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
//! The music equalizer: the headset reports its curve, a master gain and
//! per band its largest gain (quarter dB), its frequency (times 3), its gain
//! (1/60 dB) and its width. The custom bands are offered in half dB steps
//! within each band's largest gain. The headset keeps no preset, only the
//! curve: the maker's app's presets are gains in percent of each band's
//! largest one, offered for five bands, the one in force found by its
//! curve. A write sends the whole curve, the master gain, frequencies and
//! widths as read: a curve with any gain turns the equalizer on first, a
//! flat one turns it off after. The switch is never read (the headset
//! refuses that read). A write is shown once the curve read back reports it.
//! It is read after noise control's reads. Multipoint cannot be switched.
//!
//! The battery is read with the equalizer and every 15 seconds; the
//! headset also sends it when a bud goes in or out of the case. Headsets
//! report one level, shown for both sides. Earbuds report the bud that holds
//! the link and a list of the other parts (the other bud, the case): the
//! bud not in the list is the one that holds the link, or the earbuds tell
//! which one in an event. A level of 0 means that part does not report.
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
use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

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
/// The music equalizer's switch: written only (the headset refuses its
/// read)
const EQ_MODE: [u8; 2] = [0x13, 0x7E];
const EQ_OFF: u8 = 0x00;
const EQ_ON: u8 = 0x01;
/// The music equalizer's curve, parameter 00 (all bands)
const EQ_CURVE: [u8; 2] = [0x13, 0x7D];
const EQ_CURVE_PARAM: u8 = 0x00;
/// Bands a curve may have: its write must fit a frame (63 bytes)
const MAX_EQ_BANDS: u8 = 8;
/// The maker's app's presets: their names and gains in percent of each
/// band's largest gain, low band to high, for five bands. The first is
/// flat.
const PRESETS: [(&str, [i16; 5]); 6] = [
    ("Neutral", [0, 0, 0, 0, 0]),
    ("Speech", [-60, 0, 0, 17, -20]),
    ("Bass boost", [60, -33, 0, 0, 0]),
    ("Treble boost", [-20, -33, 0, 33, 40]),
    ("Smooth", [0, 33, 0, -33, 0]),
    ("Energize", [40, 0, -33, -17, 30]),
];
/// Custom bands' step, tenths of a dB
const EQ_STEP: i16 = 5;
/// The battery: the bud that holds the link (or the headset), then the
/// other parts
const BATTERY: [u8; 2] = [0x12, 0x02];
/// The parts in the battery's list
const RIGHT_BUD: u8 = 0x04;
const LEFT_BUD: u8 = 0x05;
const CASE: u8 = 0x15;
/// An event of the buds' link: its id, whether both buds are linked, and
/// whether the right bud holds the link to this device
const LINK_EVENT: u8 = 0x07;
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
            (EQ_CURVE, [EQ_CURVE_PARAM]) => Some(Read::EqCurve),
            (BATTERY, []) => Some(Read::Battery),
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

/// A band of the music equalizer's curve
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Band {
    /// Its largest gain either way, quarter dB
    max: u8,
    /// Its frequency, times 3
    freq: u16,
    /// Its gain, 1/60 dB
    gain: i16,
    /// Its width (Q times 4096)
    q: u16,
}

impl Band {
    /// Its largest gain either way, 1/60 dB
    fn max_wire(self) -> i16 {
        i16::from(self.max) * 15
    }

    /// Its largest gain either way, tenths of a dB
    fn max_tenths(self) -> i16 {
        i16::from(self.max) * 5 / 2
    }
}

/// The music equalizer's curve, as read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Curve {
    /// Written back as read
    master: u16,
    bands: Vec<Band>,
}

impl Curve {
    fn gains(&self) -> Vec<i16> {
        self.bands.iter().map(|b| b.gain).collect()
    }

    /// The presets' gains, 1/60 dB: for five bands only
    fn presets(&self) -> Vec<Vec<i16>> {
        if self.bands.len() != PRESETS[0].1.len() {
            return Vec::new();
        }
        PRESETS
            .iter()
            .map(|(_, pct)| {
                // Rounded toward zero, as the maker's app does
                self.bands.iter().zip(pct).map(|(b, &p)| (i32::from(b.max) * i32::from(p) * 3 / 20) as i16).collect()
            })
            .collect()
    }

    /// The bytes of its write after the feature, with `gains` (1/60 dB)
    fn write(&self, gains: &[i16]) -> Vec<u8> {
        let mut out = vec![self.bands.len() as u8, EQ_CURVE_PARAM];
        out.extend(self.master.to_be_bytes());
        for (b, g) in self.bands.iter().zip(gains) {
            out.extend(b.freq.to_be_bytes());
            out.extend(g.to_be_bytes());
            out.extend(b.q.to_be_bytes());
        }
        out
    }

    /// The gains of custom bands (tenths of a dB) on the wire, each within
    /// its band; None: not one per band
    fn wire_gains(&self, tenths: &[i16]) -> Option<Vec<i16>> {
        (tenths.len() == self.bands.len()).then(|| {
            self.bands
                .iter()
                .zip(tenths)
                .map(|(b, &t)| (i32::from(t) * 6).clamp(-i32::from(b.max_wire()), i32::from(b.max_wire())) as i16)
                .collect()
        })
    }

    fn status(&self) -> EqStatus {
        let presets = self.presets();
        let gains = self.gains();
        EqStatus {
            presets: if presets.is_empty() { Vec::new() } else { PRESETS.iter().map(|p| p.0.to_string()).collect() },
            preset: presets.iter().position(|p| *p == gains).map(|i| i as u32),
            bands: self
                .bands
                .iter()
                .map(|b| EqBand { hz: u32::from(b.freq) / 3, min: -b.max_tenths(), max: b.max_tenths(), step: EQ_STEP })
                .collect(),
            gains: self
                .bands
                .iter()
                .map(|b| {
                    let tenths = (f64::from(b.gain) / 6.0).round() as i16;
                    tenths.clamp(-b.max_tenths(), b.max_tenths())
                })
                .collect(),
        }
    }
}

/// The curve in a read's answer: `count | master gain | count x (largest
/// gain, frequency, gain, width)`, big endian. None: another format.
fn curve(a: &Answer) -> Option<Curve> {
    if a.feature != EQ_CURVE || a.result & !LENGTH != REPLY {
        return None;
    }
    let (&[count, m0, m1], rest) = a.data.split_first_chunk::<3>()?;
    if !(1..=MAX_EQ_BANDS).contains(&count) || rest.len() != 7 * usize::from(count) {
        return None;
    }
    let bands: Vec<Band> = rest
        .as_chunks::<7>()
        .0
        .iter()
        .map(|&[max, f0, f1, g0, g1, q0, q1]| Band {
            max,
            freq: u16::from_be_bytes([f0, f1]),
            gain: i16::from_be_bytes([g0, g1]),
            q: u16::from_be_bytes([q0, q1]),
        })
        .collect();
    bands.iter().all(|b| b.max > 0 && b.freq > 0).then(|| Curve { master: u16::from_be_bytes([m0, m1]), bands })
}

/// The battery in an answer or event: the level of the bud that holds the
/// link (or the headset's), then (part, level) of the others
fn battery(a: &Answer) -> Option<(u8, Vec<(u8, u8)>)> {
    if a.feature != BATTERY || !(a.event() || a.result & !LENGTH == REPLY) {
        return None;
    }
    let &[_flags, level, _, _, n, ref rest @ ..] = a.data.as_slice() else { return None };
    if rest.len() != 3 * usize::from(n) {
        return None;
    }
    Some((level, rest.as_chunks::<3>().0.iter().map(|&[part, _, l]| (part, l)).collect()))
}

/// A battery level; None: that part does not report
fn bud_level(l: u8) -> Option<BudBattery> {
    (1..=100).contains(&l).then_some(BudBattery { percent: l, charging: false })
}

/// Which bud holds the link, from an event of the buds' link: true the
/// right one
fn link_holder(a: &Answer) -> Option<bool> {
    match (a.event(), a.feature, a.data.as_slice()) {
        (true, EVENTS, &[LINK_EVENT, _, right]) => Some(right == 1),
        _ => None,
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
    /// The equalizer's curve read
    EqCurve,
    /// The equalizer's switch written: on before a curve with any gain,
    /// off after a flat one
    EqSwitch(bool),
    /// The curve written (its gains in `eq_writing`)
    EqWrite,
    Battery,
}

/// What another app's read is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Noise,
    EqCurve,
    Battery,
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
    /// The curve read last
    eq_curve: Option<Curve>,
    /// Gains written (1/60 dB) and not read back yet
    eq_asking: Option<Vec<i16>>,
    /// Gains being written: the curve's write sends them
    eq_writing: Option<Vec<i16>>,
    /// The right bud holds the link (an event of the buds' link)
    right_holds: Option<bool>,
    /// A battery level is shown: read again with the mode
    battery_shown: bool,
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
            Asked::EqCurve => request(self.seq, READ, EQ_CURVE, &[EQ_CURVE_PARAM]),
            Asked::EqSwitch(on) => request(self.seq, WRITE, EQ_MODE, &[if on { EQ_ON } else { EQ_OFF }]),
            Asked::EqWrite => {
                let (Some(c), Some(gains)) = (&self.eq_curve, &self.eq_writing) else { return };
                request(self.seq, WRITE, EQ_CURVE, &c.write(gains))
            }
            Asked::Battery => request(self.seq, READ, BATTERY, &[]),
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
    /// format, so its battery and equalizer may still be there
    fn no_noise(&mut self, why: &str, now: Instant, out: &mut Out) {
        self.give_up(why);
        self.extras(now, out);
    }

    /// The reads after noise control's: the battery, the equalizer
    fn extras(&mut self, now: Instant, out: &mut Out) {
        self.ask(Asked::Battery, now, out);
        self.ask(Asked::EqCurve, now, out);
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
                // Kept open only while the equalizer or the battery is shown
                self.wrong_place = self.eq_curve.is_none() && !self.battery_shown;
            }
        }
    }

    /// Reads again after a while, once nothing else is out
    fn idle(&mut self, now: Instant) {
        if (self.phase == Phase::Ready || self.battery_shown) && self.out.is_empty() && self.read_back.is_none() {
            self.next_poll = Some(now + POLL_GAP);
        }
    }

    /// The curve read into the status
    fn show_eq(&mut self, out: &mut Out) {
        let Some(c) = &self.eq_curve else { return };
        let gains = c.gains();
        if let Some(asked) = self.eq_asking.take() {
            if asked == gains {
                tracing::info!("Jabra: equalizer set");
            } else {
                tracing::info!("Jabra: the headset did not take the equalizer's gains");
            }
        }
        out.status.eq = Some(c.status());
    }

    /// Writes the curve with `gains` (1/60 dB): with any gain, the
    /// equalizer on first; flat, the equalizer off after
    fn write_eq(&mut self, gains: Vec<i16>, now: Instant, out: &mut Out) {
        let flat = gains.iter().all(|&g| g == 0);
        self.eq_asking = Some(gains.clone());
        self.eq_writing = Some(gains);
        self.ask(if flat { Asked::EqWrite } else { Asked::EqSwitch(true) }, now, out);
    }

    /// The battery into the status
    fn show_battery(&mut self, (level, others): (u8, Vec<(u8, u8)>), out: &mut Out) {
        let find = |part| others.iter().find(|p| p.0 == part).map(|p| p.1);
        let (left, right, case) = (find(LEFT_BUD), find(RIGHT_BUD), find(CASE));
        let s = &mut out.status;
        if left.is_none() && right.is_none() && case.is_none() {
            // A headset, or earbuds without the others: one level
            s.left = bud_level(level);
            s.right = s.left;
            s.case = None;
        } else {
            // The bud not listed holds the link
            let right_holds = match (left, right) {
                (Some(_), None) => Some(true),
                (None, Some(_)) => Some(false),
                (Some(_), Some(_)) => None,
                (None, None) => self.right_holds,
            };
            s.left = left.or((right_holds == Some(false)).then_some(level)).and_then(bud_level);
            s.right = right.or((right_holds == Some(true)).then_some(level)).and_then(bud_level);
            s.case = case.and_then(bud_level);
        }
        self.battery_shown = s.left.is_some() || s.right.is_some() || s.case.is_some();
    }

    /// An equalizer or battery answer; false: not for such a request
    fn handle_eq(&mut self, asked: Asked, a: &Answer, now: Instant, out: &mut Out) -> bool {
        match asked {
            Asked::EqCurve => match curve(a) {
                Some(c) => {
                    self.eq_curve = Some(c);
                    self.show_eq(out);
                }
                None => {
                    tracing::info!("Jabra: the equalizer curve is not in the format known");
                    self.eq_asking = None;
                }
            },
            Asked::EqSwitch(_) | Asked::EqWrite if a.error() => {
                tracing::info!("Jabra: the headset refused the equalizer's write");
                self.eq_writing = None;
                // A flat curve was taken: read back what is in force
                if asked == Asked::EqSwitch(false) {
                    self.ask(Asked::EqCurve, now, out);
                } else {
                    self.eq_asking = None;
                }
            }
            // The equalizer on, then the curve, as the maker's app writes them
            Asked::EqSwitch(true) => self.ask(Asked::EqWrite, now, out),
            Asked::EqWrite => {
                let flat = self.eq_writing.take().is_some_and(|g| g.iter().all(|&g| g == 0));
                // A flat curve: the equalizer off after it; then read back
                self.ask(if flat { Asked::EqSwitch(false) } else { Asked::EqCurve }, now, out);
            }
            Asked::EqSwitch(false) => self.ask(Asked::EqCurve, now, out),
            Asked::Battery => match battery(a) {
                Some(b) => self.show_battery(b, out),
                None => tracing::info!("Jabra: the battery is not in the format known"),
            },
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
            if let Some(b) = battery(a) {
                self.show_battery(b, out);
            } else if let Some(right) = link_holder(a) {
                self.right_holds = Some(right);
            }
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
                    self.extras(now, out);
                }
                None => {
                    tracing::info!("Jabra: the event mask not read, the mode is read every {} s", POLL_GAP.as_secs());
                    self.extras(now, out);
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
                self.extras(now, out);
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
        let Some(gains) = self.eq_curve.as_ref().and_then(|c| c.presets().get(preset).cloned()) else { return };
        if out.status.eq.is_some() {
            self.write_eq(gains, Instant::now(), out);
        }
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Some(gains) = self.eq_curve.as_ref().and_then(|c| c.wire_gains(gains)) else { return };
        if out.status.eq.is_some() {
            self.write_eq(gains, Instant::now(), out);
        }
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
                    self.extras(now, out);
                }
                // No answer to a write: read back what is in force
                (Asked::EqSwitch(_) | Asked::EqWrite, _) => {
                    self.eq_writing = None;
                    self.ask(Asked::EqCurve, now, out);
                }
                (Asked::EqCurve, _) => {
                    if self.eq_asking.take().is_some() {
                        tracing::info!("Jabra: equalizer write not confirmed");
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
            if self.phase == Phase::Ready {
                self.ask(Asked::Noise, now, out);
            }
            if self.battery_shown {
                self.ask(Asked::Battery, now, out);
            }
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
                } else if let Some(b) = battery(&a) {
                    self.show_battery(b, out);
                } else if let Some(right) = link_holder(&a) {
                    self.right_holds = Some(right);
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
                Read::EqCurve => {
                    if let Some(c) = curve(&a) {
                        self.eq_curve = Some(c);
                        self.show_eq(out);
                    }
                }
                Read::Battery => {
                    if let Some(b) = battery(&a) {
                        self.show_battery(b, out);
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
    /// mode, the event mask (written with noise control's bit), the battery
    /// and the equalizer (both refused)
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
        // The battery and equalizer reads, refused: none
        let reads = [hex("04 09 06 46 12 02"), hex("04 09 07 47 13 7D 00")];
        assert_eq!(out.take_sent(), reads);
        p.received(&nack(&reads[0]), &mut out);
        p.received(&nack(&reads[1]), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.left, None);
        assert_eq!(out.status.noise, Some(Off));
        (p, out)
    }

    #[test]
    fn a_run_by_hand() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        let write = hex("04 09 08 88 13 BE 01 04");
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
        assert_eq!(out.take_sent(), [hex("04 09 09 47 13 BE 01")]);
        p.received(&hex("09 04 09 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(p.asking.is_none());
        // Pushed once the write is a while back: shown
        p.pushes_ignored = None;
        p.received(&hex("09 04 00 09 0D 4C 09 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // A read later picks up the button
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 0A 47 13 BE 01")]);
        p.received(&hex("09 04 0A C7 13 BE 04"), &mut out);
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
        assert_eq!(out.take_sent(), [hex("04 09 09 47 13 BE 01")]);
        // Still off: not taken
        p.received(&hex("09 04 09 C7 13 BE 01"), &mut out);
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
        let write = hex("04 09 09 88 13 BE 01 04");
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
        // products known to take the setting; the others' battery and
        // equalizer are still read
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
            assert_eq!(out.take_sent(), [hex("04 09 02 46 12 02"), hex("04 09 03 47 13 7D 00")], "{answer}");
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
            assert_eq!(out.take_sent(), [hex("04 09 03 46 12 02"), hex("04 09 04 47 13 7D 00")], "{answer:?}");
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
        assert_eq!(out.take_sent(), [hex("04 09 05 46 12 02"), hex("04 09 06 47 13 7D 00")]);
        p.set_noise(Transparency, &mut out);
        let write = hex("04 09 07 88 13 BE 01 02");
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        p.received(&ack(&write), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        out.take_sent();
        p.received(&hex("09 04 08 C7 13 BE 02"), &mut out);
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

    /// Bass boost's write on the Elite 8 Active, as the maker's app sends it
    const BASS_BOOST: &str =
        "05 00 00 00 00 B4 01 0E 06 C2 02 EE FF 8A 06 76 0B B8 00 00 06 29 2E E0 00 00 06 3D 59 10 00 00 08 28";

    /// The Elite 8 Active's curve read with `gains` (1/60 dB)
    fn curve_answer(seq: u8, gains: [i16; 5]) -> Vec<u8> {
        let mut a = hex(&format!("09 04 {seq:02X} EC 13 7D 05 00 00"));
        let bands: [(u8, u16, u16); 5] = [
            (0x1E, 0x00B4, 0x06C2),
            (0x18, 0x02EE, 0x0676),
            (0x18, 0x0BB8, 0x0629),
            (0x18, 0x2EE0, 0x063D),
            (0x28, 0x5910, 0x0828),
        ];
        for ((max, freq, q), g) in bands.into_iter().zip(gains) {
            a.push(max);
            a.extend(freq.to_be_bytes());
            a.extend(g.to_be_bytes());
            a.extend(q.to_be_bytes());
        }
        a
    }

    const BASS: [i16; 5] = [270, -118, 0, 0, 0];
    const SMOOTH: [i16; 5] = [0, 118, 0, -118, 0];

    fn one(bytes: &[u8]) -> Answer {
        let mut got = Answers::default().feed(bytes);
        assert_eq!(got.len(), 1);
        got.remove(0)
    }

    #[test]
    fn eq_frames() {
        assert_eq!(request(0x11, READ, EQ_CURVE, &[EQ_CURVE_PARAM]), hex("04 09 11 47 13 7D 00"));
        assert_eq!(request(0x12, WRITE, EQ_MODE, &[EQ_ON]), hex("04 09 12 87 13 7E 01"));
        assert_eq!(request(0x12, WRITE, EQ_MODE, &[EQ_OFF]), hex("04 09 12 87 13 7E 00"));
        // The read's answer, Bass boost in force
        let answer = curve_answer(0x2C, BASS);
        assert_eq!(
            answer,
            hex("09 04 2C EC 13 7D 05 00 00 1E 00 B4 01 0E 06 C2 18 02 EE FF 8A 06 76 18 0B B8 00 00 06 29 18 \
                 2E E0 00 00 06 3D 28 59 10 00 00 08 28")
        );
        let c = curve(&one(&answer)).unwrap();
        assert_eq!(c.gains(), BASS);
        // Its write: the frequencies and widths as read
        let mut bass = hex("04 09 13 A8 13 7D");
        bass.extend(hex(BASS_BOOST));
        assert_eq!(request(0x13, WRITE, EQ_CURVE, &c.write(&BASS)), bass);
        // The presets in percent of each band's largest gain
        assert_eq!(
            c.presets(),
            [
                vec![0, 0, 0, 0, 0],
                vec![-270, 0, 0, 61, -120],
                BASS.to_vec(),
                vec![-90, -118, 0, 118, 240],
                SMOOTH.to_vec(),
                vec![180, 0, -118, -61, 180],
            ]
        );
        let eq = c.status();
        assert_eq!(eq.presets, ["Neutral", "Speech", "Bass boost", "Treble boost", "Smooth", "Energize"]);
        assert_eq!(eq.preset, Some(2));
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [60, 250, 1000, 4000, 7600]);
        assert_eq!(eq.bands.iter().map(|b| b.max).collect::<Vec<_>>(), [75, 60, 60, 60, 100]);
        assert_eq!(eq.bands[0], EqBand { hz: 60, min: -75, max: 75, step: 5 });
        assert_eq!(eq.gains, [45, -20, 0, 0, 0]);
        // Custom gains to the wire, each within its band
        assert_eq!(c.wire_gains(&[15, -20, 0, 5, 100]), Some(vec![90, -120, 0, 30, 600]));
        assert_eq!(c.wire_gains(&[100, -100, 0, 0, -200]), Some(vec![450, -360, 0, 0, -600]));
        assert_eq!(c.wire_gains(&[0; 4]), None);
        // Not a curve: a refusal, cut short, the write's shape (no largest
        // gains), no bands, too many bands, a band of no frequency
        for bad in [
            "09 04 01 CB FE FA 04 09 01 47 13",
            "09 04 01 CC 13 7D 05 00 00 1E 00 B4",
            &format!("09 04 01 E8 13 7D {BASS_BOOST}"),
            "09 04 01 C9 13 7D 00 00 00",
            "09 04 01 D0 13 7D 01 00 00 1E 00 00 00 00 06 C2",
        ] {
            assert_eq!(curve(&one(&hex(bad))), None, "{bad}");
        }
        // Nine bands do not fit a frame: a count of nine is not a curve
        let mut nine = hex("09 04 01 00 13 7D 09 00 00");
        nine.extend([0x1E, 0x00, 0xB4, 0x00, 0x00, 0x06, 0xC2].repeat(7));
        nine[3] = 0xC0 | nine.len() as u8;
        assert_eq!(curve(&one(&nine)), None);
        // Six bands: custom bands, no presets
        let mut six = hex("09 04 01 00 13 7D 06 00 00");
        six.extend([0x18, 0x00, 0xB4, 0x00, 0x3C, 0x06, 0xC2].repeat(6));
        six[3] = 0xC0 | six.len() as u8;
        let eq = curve(&one(&six)).unwrap().status();
        assert!(eq.presets.is_empty() && eq.preset.is_none());
        assert_eq!(eq.gains, [10; 6]);
    }

    /// Up to the equalizer offered: Bass boost; no noise control (a
    /// product not known to take it), no battery
    fn eq_ready() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24"), &mut out);
        let sent = [hex("04 09 01 46 02 11"), hex("04 09 02 46 12 02"), hex("04 09 03 47 13 7D 00")];
        assert_eq!(out.take_sent(), sent);
        p.received(&nack(&sent[1]), &mut out);
        assert_eq!(out.status.eq, None);
        let answer = curve_answer(3, BASS);
        p.received(&answer[..10], &mut out);
        p.received(&answer[10..], &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.preset, Some(2));
        assert_eq!(eq.bands.len(), 5);
        assert_eq!(out.status.multipoint, None);
        assert!(out.take_sent().is_empty());
        (p, out)
    }

    /// A write's frame of the curve with `gains`
    fn curve_frame(seq: u8, gains: &[i16]) -> Vec<u8> {
        let c = curve(&one(&curve_answer(1, [0; 5]))).unwrap();
        request(seq, WRITE, EQ_CURVE, &c.write(gains))
    }

    #[test]
    fn eq_run() {
        let (mut p, mut out) = eq_ready();
        // Smooth: on, then the curve, then read back
        p.set_eq_preset(4, &mut out);
        let on = hex("04 09 04 87 13 7E 01");
        assert_eq!(out.take_sent(), std::slice::from_ref(&on));
        p.received(&ack(&on), &mut out);
        let smooth = curve_frame(5, &SMOOTH);
        assert_eq!(out.take_sent(), std::slice::from_ref(&smooth));
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.received(&ack(&smooth), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 06 47 13 7D 00")]);
        p.received(&curve_answer(6, SMOOTH), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        assert!(p.eq_asking.is_none());
        // Neutral: the flat curve, then the equalizer off, then read back
        p.set_eq_preset(0, &mut out);
        let flat = curve_frame(7, &[0; 5]);
        assert_eq!(out.take_sent(), std::slice::from_ref(&flat));
        p.received(&ack(&flat), &mut out);
        let off = hex("04 09 08 87 13 7E 00");
        assert_eq!(out.take_sent(), std::slice::from_ref(&off));
        p.received(&ack(&off), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 09 47 13 7D 00")]);
        p.received(&curve_answer(9, [0; 5]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // Custom bands, in tenths of a dB: no preset
        p.set_eq_gains(&[15, -20, 0, 5, 100], &mut out);
        let on = hex("04 09 0A 87 13 7E 01");
        assert_eq!(out.take_sent(), std::slice::from_ref(&on));
        p.received(&ack(&on), &mut out);
        let custom = curve_frame(0x0B, &[90, -120, 0, 30, 600]);
        assert_eq!(out.take_sent(), std::slice::from_ref(&custom));
        p.received(&ack(&custom), &mut out);
        out.take_sent();
        p.received(&curve_answer(0x0C, [90, -120, 0, 30, 600]), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.preset, None);
        assert_eq!(eq.gains, [15, -20, 0, 5, 100]);
        assert!(p.eq_asking.is_none());
        // A preset not offered, gains of another count: nothing
        p.set_eq_preset(6, &mut out);
        p.set_eq_gains(&[0; 4], &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn eq_refused_or_not_answered() {
        let (mut p, mut out) = eq_ready();
        p.set_eq_preset(1, &mut out);
        let on = out.take_sent().remove(0);
        // The switch refused: no curve written, nothing changes
        p.received(&nack(&on), &mut out);
        assert!(out.take_sent().is_empty());
        assert!(p.eq_asking.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // The curve refused: nothing more
        p.set_eq_preset(4, &mut out);
        let on = out.take_sent().remove(0);
        p.received(&ack(&on), &mut out);
        let write = out.take_sent().remove(0);
        p.received(&nack(&write), &mut out);
        assert!(out.take_sent().is_empty());
        assert!(p.eq_asking.is_none());
        // No answer to the curve's write: read back, still Bass boost
        p.set_eq_preset(4, &mut out);
        let on = out.take_sent().remove(0);
        p.received(&ack(&on), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        let read = hex("04 09 09 47 13 7D 00");
        assert_eq!(out.take_sent(), std::slice::from_ref(&read));
        p.received(&curve_answer(0x09, BASS), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert!(p.eq_asking.is_none());
        // Neutral, its switch refused: the flat curve read back
        p.set_eq_preset(0, &mut out);
        let flat = out.take_sent().remove(0);
        p.received(&ack(&flat), &mut out);
        let off = out.take_sent().remove(0);
        p.received(&nack(&off), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 0C 47 13 7D 00")]);
        p.received(&curve_answer(0x0C, [0; 5]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // The read-back unanswered: given up
        p.set_eq_preset(2, &mut out);
        let on = out.take_sent().remove(0);
        p.received(&ack(&on), &mut out);
        let write = out.take_sent().remove(0);
        p.received(&ack(&write), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert!(p.eq_asking.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn no_eq_without_its_curve() {
        // The curve in another format: no equalizer, nothing written
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24"), &mut out);
        p.received(&hex("09 04 03 C9 13 7D 00 00 00"), &mut out);
        assert_eq!(out.status.eq, None);
        out.take_sent();
        p.set_eq_preset(0, &mut out);
        p.set_eq_gains(&[0; 5], &mut out);
        assert!(out.take_sent().is_empty());
        // No answer to the reads: none, and nothing more asked
        let (mut p, mut out) = (Jabra::default(), Out::default());
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24"), &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.left, None);
        assert!(out.take_sent().is_empty());
        assert!(p.deadline().is_none());
    }

    #[test]
    fn another_apps_reads_show_the_eq() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        // The switch's read, refused: nothing
        watch(&mut p, &mut out, "04 09 30 46 13 7E", "09 04 30 CB FE FD 04 09 30 46 13");
        assert_eq!(out.status.eq, None);
        p.observe(&hex("04 09 31 47 13 7D 00"), false, &mut out);
        let answer = curve_answer(0x31, BASS);
        p.observe(&answer[..20], true, &mut out);
        p.observe(&answer[20..], true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // The app's writes show nothing; its reads do
        let write = curve_frame(0x32, &SMOOTH);
        watch(&mut p, &mut out, "04 09 33 87 13 7E 01", "09 04 33 CA FF 04 09 33 87 13");
        p.observe(&write, false, &mut out);
        p.observe(&hex("09 04 32 CA FF 04 09 32 A8 13"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.observe(&hex("04 09 34 47 13 7D 00"), false, &mut out);
        p.observe(&curve_answer(0x34, SMOOTH), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        // A curve answer to no read seen: not placed
        p.observe(&curve_answer(0x40, BASS), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        assert!(p.reads.is_empty());
    }

    // Battery

    /// [left, right, case] in percent
    fn parts(out: &Out) -> [Option<u8>; 3] {
        [out.status.left, out.status.right, out.status.case].map(|b| b.map(|b| b.percent))
    }

    /// Past the product id (one without noise control): the battery read
    /// out
    fn battery_read() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 04 01 C8 02 11 8B 24"), &mut out);
        assert_eq!(out.take_sent()[1], hex("04 09 02 46 12 02"));
        (p, out)
    }

    #[test]
    fn battery_of_earbuds_and_headsets() {
        // The right bud holds the link (80 %); the case 90 %, the left bud 85 %
        let (mut p, mut out) = battery_read();
        p.received(&hex("09 04 02 D1 12 02 80 50 00 00 02 15 00 5A 05 00 55"), &mut out);
        assert_eq!(parts(&out), [Some(85), Some(80), Some(90)]);
        assert_eq!(
            battery(&one(&hex("09 04 02 D1 12 02 80 50 00 00 02 15 00 5A 05 00 55"))),
            Some((0x50, vec![(0x15, 0x5A), (0x05, 0x55)]))
        );
        // The left bud holds it
        let (mut p, mut out) = battery_read();
        p.received(&hex("09 04 02 D1 12 02 80 50 00 00 02 15 00 5A 04 00 55"), &mut out);
        assert_eq!(parts(&out), [Some(80), Some(85), Some(90)]);
        // The case alone listed (the other bud offline): which bud holds
        // the link, from the earbuds' event; until then not shown
        let (mut p, mut out) = battery_read();
        p.received(&hex("09 04 02 CE 12 02 80 50 00 00 01 15 00 5A"), &mut out);
        assert_eq!(parts(&out), [None, None, Some(90)]);
        p.received(&hex("09 04 00 09 0D 4C 07 00 01"), &mut out);
        // Sent by the earbuds when a bud goes in or out of the case
        p.received(&hex("09 04 00 0E 12 02 80 4B 00 00 01 15 00 5A"), &mut out);
        assert_eq!(parts(&out), [None, Some(75), Some(90)]);
        // A part that does not report (0), a level above 100
        p.received(&hex("09 04 00 11 12 02 80 4B 00 00 02 15 00 00 05 00 65"), &mut out);
        assert_eq!(parts(&out), [None, Some(75), None]);
        // A headset: one level for both sides
        let (mut p, mut out) = battery_read();
        p.received(&hex("09 04 02 CB 12 02 00 3C 00 00 00"), &mut out);
        assert_eq!(parts(&out), [Some(60), Some(60), None]);
        // Read again with the poll, even without noise control
        out.take_sent();
        p.received(&curve_answer(3, BASS), &mut out);
        let t = p.deadline().unwrap();
        assert!(t >= Instant::now() + POLL_GAP / 2);
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 04 46 12 02")]);
    }

    #[test]
    fn battery_malformed_or_refused() {
        for bad in [
            // The list's count does not match, cut short, a refusal
            "09 04 02 CE 12 02 80 50 00 00 02 15 00 5A",
            "09 04 02 CA 12 02 80 50 00 00",
            "09 04 02 CB FE FA 04 09 02 46 12",
        ] {
            let (mut p, mut out) = battery_read();
            p.received(&hex(bad), &mut out);
            assert_eq!(parts(&out), [None, None, None], "{bad}");
            assert!(!p.battery_shown);
        }
        // The battery unanswered: nothing, no poll for it
        let (mut p, mut out) = battery_read();
        p.received(&curve_answer(3, BASS), &mut out);
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(parts(&out), [None, None, None]);
        assert!(out.take_sent().is_empty());
        assert!(p.deadline().is_none());
    }

    #[test]
    fn another_apps_reads_show_the_battery() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        watch(&mut p, &mut out, "04 09 40 46 12 02", "09 04 40 D1 12 02 80 50 00 00 02 15 00 5A 05 00 55");
        assert_eq!(parts(&out), [Some(85), Some(80), Some(90)]);
        // Pushed when a bud goes in the case
        p.observe(&hex("09 04 00 11 12 02 80 4B 00 00 02 15 00 5A 05 00 00"), true, &mut out);
        assert_eq!(parts(&out), [None, Some(75), Some(90)]);
    }

    /// Writes never sent: the calibration mode, the noise setting's other
    /// parameters, the button table, the old hear-through switch, names,
    /// configuration mode, and any acknowledgement of our own
    #[test]
    fn writes_are_only_the_mode_the_equalizer_and_the_event_mask() {
        let (mut p, mut out) = ready();
        let mut sent = Vec::new();
        p.received(&curve_answer(7, BASS), &mut out);
        for m in [Anc, Off, Transparency, NoiseMode::Adaptive] {
            p.set_noise(m, &mut out);
            sent.extend(out.take_sent());
            p.timer(p.deadline().unwrap(), &mut out);
        }
        for i in 0..PRESETS.len() {
            p.set_eq_preset(i, &mut out);
            sent.extend(out.take_sent());
            p.timer(p.deadline().unwrap(), &mut out);
        }
        p.set_eq_gains(&[75, -60, 60, -60, 100], &mut out);
        for _ in 0..5 {
            sent.extend(out.take_sent());
            p.timer(p.deadline().unwrap(), &mut out);
        }
        sent.extend(out.take_sent());
        let writes: Vec<Request> =
            Requests::default().feed(&sent.concat()).into_iter().filter(|r| r.command & !LENGTH == WRITE).collect();
        assert!(!writes.is_empty());
        for w in &writes {
            match (w.feature, w.params.as_slice()) {
                (NOISE, [NOISE_MODE, v]) => assert!([NOISE_OFF, NOISE_HEAR_THROUGH, NOISE_ON].contains(v)),
                (EQ_MODE, [v]) => assert!(*v == EQ_ON || *v == EQ_OFF),
                (EQ_CURVE, [5, EQ_CURVE_PARAM, ..]) => assert_eq!(w.params.len(), 34),
                (EVENTS, [_, _, _, _]) => {}
                other => panic!("write {other:02X?}"),
            }
        }
    }
}

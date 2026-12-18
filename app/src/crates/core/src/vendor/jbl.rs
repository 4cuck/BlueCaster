//! JBL (Harman) headphones and earbuds whose maker's app speaks to them over
//! Bluetooth LE: the battery, noise control and the equalizer
//! ([`super::control`]). The control service is Harman's GATT service
//! `65786365-6c70-6f69-6e74-2e636f6d0000`: commands are written with
//! response to its characteristic ending `0002`, answers are notified by the
//! one ending `0001`. The LE link goes to the classic address of the device
//! streamed to ([`super::gatt`]), so it reaches that device and no other.
//!
//! A frame is `AA | command | length | payload`, without a checksum. The
//! length is one byte, but two (little endian) on the feature records
//! (`06`) and on the equalizer's answers and writes (`A2`). A write is
//! acknowledged with `AA 00 | length | command | status`. One request is sent
//! at a time, and its answer is waited for 1 s at most.
//!
//! JBL's models fall into families that take different frames. Only the two
//! families that take these frames over LE are served here; the models of
//! the others (newer ones with another frame format, models on Airoha chips
//! over a serial port, models over a serial port only) are left alone. The
//! Device ID's product id is the model's id: a model known to be of another
//! family is not even connected to over LE. The model id the device reports
//! itself decides in any case: the first request is the device information
//! read (`AA 11 00`), and nothing else is sent until its answer (`AA 12`)
//! names a model of the two families. Its other fields (the device's name
//! and address) are never logged.
//!
//! Then, in this order: `AA 9B 02 01 01` turns on the reports the device
//! sends by itself; the battery is read (`AA 25 01 00` on the older family,
//! the feature records of each bud, the case and the headband on the newer
//! one); the noise mode is read on models with noise control (`AA 91 01
//! 11`); the equalizer is read (`AA A2 02 01 FF`). The battery is read again
//! every 5 minutes.
//!
//! Noise control: the mode read is answered with three (mode, on) pairs, for
//! noise cancellation (01), Ambient Aware (02) and TalkThru (03), at most
//! one of them on. Off, noise cancellation and transparency (Ambient Aware)
//! are offered once that answer came in that form; TalkThru in force shows
//! no mode. A mode is set with the three pairs (all off for Off) and read
//! back after the write's acknowledgement; it shows once read back, or once
//! the device reports it by itself. Levels and adaptive noise cancellation
//! are not offered.
//!
//! The equalizer: its answer and its writes carry a category (0 off, 2
//! Vocal, 3 Bass, 9 Extreme Bass, 230 custom), a calibration value, the
//! sample rate, a gain for each side, and the bands, each a filter type, a
//! gain and a frequency (32-bit floats) and a Q byte. Models differ in how
//! that Q byte counts, which the write says in its first byte: the curve
//! the device reports tells which, and until it has (an equalizer that is
//! off reports no bands) the equalizer is not offered. A write keeps the
//! bands' types, frequencies and Q as read and changes only their gains,
//! within +-6 dB, which every model takes. Presets offered: Off and the
//! three whose curves do not differ between models. The curve shows once
//! read back.
//!
//! Never sent: anything else. [`allowed`] checks every frame before it goes
//! out; among what it refuses are the commands that power the device off,
//! reset it, update its firmware or restart its Bluetooth.
//!
//! Identified by JBL's id in the Device ID record. Not tried with real
//! headphones yet ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::{BtHost, DeviceId, ID_SOURCE_BLUETOOTH};
use ipc::{BudBattery, BudsStatus, EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};
use super::gatt::{GattPlace, GattUuids, GattWrite};

/// What the generic noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol: |_| Box::new(Jbl::new()) };

/// JBL's id in a Device ID record (Bluetooth source)
pub const COMPANY: u16 = 0x0ECB;

const NAME: &str = "JBL";

const fn uuid(last: u8) -> [u8; 16] {
    [0x65, 0x78, 0x63, 0x65, 0x6C, 0x70, 0x6F, 0x69, 0x6E, 0x74, 0x2E, 0x63, 0x6F, 0x6D, 0x00, last]
}

const UUIDS: GattUuids = GattUuids { service: uuid(0), command: uuid(2), answers: uuid(1), events: None };
const PLACE: GattPlace = GattPlace { uuids: Some(&UUIDS), write: GattWrite::Request, ..GattPlace::BASE };

/// SDP records asked for while another query runs
const RECORDS_TRIES: usize = 5;
const RECORDS_RETRY: Duration = Duration::from_millis(500);

/// How a model is controlled
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    /// `AA` frames over LE; the battery by `AA 25`
    Direct { noise: bool },
    /// `AA` frames over LE; the battery by feature records
    Records { noise: bool },
    /// Another frame format, another transport: not served here
    Other,
}

use Family::{Direct, Other, Records};

/// Models by their id, and their family
const MODELS: &[(u16, Family)] = &[
    // Noise control by command 91
    (0x2021, Direct { noise: true }),
    (0x2028, Direct { noise: true }),
    (0x2049, Direct { noise: true }),
    (0x204A, Direct { noise: true }),
    (0x204B, Direct { noise: true }),
    (0x204C, Direct { noise: true }),
    (0x20E5, Direct { noise: true }),
    (0x2058, Direct { noise: true }),
    (0x2059, Direct { noise: true }),
    (0x2083, Direct { noise: true }),
    (0x2084, Direct { noise: true }),
    (0x212A, Direct { noise: true }),
    (0x212B, Direct { noise: true }),
    (0x207F, Direct { noise: true }),
    (0x2080, Direct { noise: true }),
    (0x2092, Direct { noise: true }),
    (0x2090, Direct { noise: true }),
    (0x2091, Direct { noise: true }),
    (0x2085, Direct { noise: true }),
    (0x2086, Direct { noise: true }),
    (0x2099, Direct { noise: true }),
    (0x209A, Direct { noise: true }),
    (0x2093, Direct { noise: true }),
    (0x2094, Direct { noise: true }),
    (0x20E8, Direct { noise: true }),
    (0x211E, Direct { noise: true }),
    (0x20BB, Direct { noise: true }),
    (0x20BC, Direct { noise: true }),
    (0x20B9, Direct { noise: true }),
    (0x20BA, Direct { noise: true }),
    (0x20CC, Direct { noise: true }),
    (0x20CE, Direct { noise: true }),
    (0x20CF, Direct { noise: true }),
    (0x20CD, Direct { noise: true }),
    (0x2124, Direct { noise: true }),
    (0x2020, Direct { noise: true }),
    (0x202C, Direct { noise: true }),
    (0x1F60, Direct { noise: true }),
    (0x2044, Direct { noise: true }),
    // Noise control by older commands (not served), or none
    (0x2031, Direct { noise: false }),
    (0x2032, Direct { noise: false }),
    (0x2033, Direct { noise: false }),
    (0x2034, Direct { noise: false }),
    (0x202D, Direct { noise: false }),
    (0x202E, Direct { noise: false }),
    (0x204D, Direct { noise: false }),
    (0x204E, Direct { noise: false }),
    (0x1F42, Direct { noise: false }),
    (0x2015, Direct { noise: false }),
    (0x1F32, Direct { noise: false }),
    (0x1F37, Direct { noise: false }),
    (0x201D, Direct { noise: false }),
    (0x1F11, Direct { noise: false }),
    (0x1F12, Direct { noise: false }),
    (0x1F15, Direct { noise: false }),
    (0x1F40, Direct { noise: false }),
    (0x2013, Direct { noise: false }),
    (0x1F41, Direct { noise: false }),
    (0x2014, Direct { noise: false }),
    (0x203B, Direct { noise: false }),
    (0x2043, Direct { noise: false }),
    (0x2060, Direct { noise: false }),
    (0x20B4, Direct { noise: false }),
    (0x20C4, Direct { noise: false }),
    (0x20E6, Direct { noise: false }),
    (0x20B3, Direct { noise: false }),
    (0x20F7, Direct { noise: false }),
    (0x20E7, Direct { noise: false }),
    (0x2122, Direct { noise: false }),
    // Feature records
    (0x20EF, Records { noise: true }),
    (0x20F0, Records { noise: true }),
    (0x2100, Records { noise: true }),
    (0x20FF, Records { noise: true }),
    (0x210C, Records { noise: true }),
    (0x210E, Records { noise: true }),
    (0x210D, Records { noise: true }),
    (0x2105, Records { noise: true }),
    (0x2164, Records { noise: true }),
    (0x2103, Records { noise: true }),
    (0x2104, Records { noise: true }),
    (0x2106, Records { noise: false }),
    // The same frames over a serial port only
    (0x20A6, Other),
    (0x20AC, Other),
    (0x2113, Other),
    // Another frame format over LE
    (0x2101, Other),
    (0x2151, Other),
    (0x215E, Other),
    (0x215F, Other),
    (0x21A4, Other),
    (0x2160, Other),
    (0x2161, Other),
    (0x2179, Other),
    (0x217B, Other),
    (0x217D, Other),
    (0x21B3, Other),
    (0x21B4, Other),
    (0x21B2, Other),
    (0x21AB, Other),
    (0x21AC, Other),
    (0x21AD, Other),
    (0x21B7, Other),
    (0x21B8, Other),
    (0x21B6, Other),
    (0x2133, Other),
    (0x2134, Other),
    (0x2135, Other),
    (0x2136, Other),
    (0x2152, Other),
    (0x2154, Other),
    (0x214F, Other),
    (0x2150, Other),
    (0x2153, Other),
    (0x2162, Other),
    (0x2189, Other),
    (0x2163, Other),
    (0x2188, Other),
    (0x2194, Other),
    (0x2195, Other),
    // Airoha's chips, over a serial port
    (0x1F65, Other),
    (0x202B, Other),
    (0x201C, Other),
    (0x2027, Other),
    (0x201F, Other),
    (0x2024, Other),
    (0x2067, Other),
    (0x2068, Other),
    (0x207B, Other),
    (0x207D, Other),
    (0x207E, Other),
    (0x20BD, Other),
    (0x20B5, Other),
    (0x20B6, Other),
    (0x20B7, Other),
    (0x20B8, Other),
    (0x20F1, Other),
    (0x2089, Other),
    (0x209E, Other),
    (0x20A3, Other),
    (0x20F2, Other),
    (0x2110, Other),
    (0x20FE, Other),
    (0x2102, Other),
    (0x2123, Other),
    (0x215D, Other),
    (0x20D8, Other),
    (0x20D9, Other),
    // Not served by JBL's app over these frames
    (0x21AE, Other),
    (0x2193, Other),
    (0x21BE, Other),
];

/// A model's family; None: not known
fn family(model: u16) -> Option<Family> {
    MODELS.iter().find(|&&(m, _)| m == model).map(|&(_, f)| f)
}

/// Whether the LE link is worth opening to a device with this Device ID:
/// not for a model of JBL's known to be of another family
fn worth_a_link(d: Option<DeviceId>) -> bool {
    match d {
        Some(d) if d.source == ID_SOURCE_BLUETOOTH && d.vendor == COMPANY => family(d.product) != Some(Other),
        _ => true,
    }
}

/// Harman's GATT service while LE runs, unless the Device ID names a model
/// of another family
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    if !host.le_ready() && !host.asha_ready() {
        tracing::info!("{NAME}: Bluetooth LE is not running, the headphones' control is not reached");
        return Vec::new();
    }
    let mut d = None;
    for _ in 0..RECORDS_TRIES {
        match host.device_services(addr) {
            Ok(records) => {
                d = bt_host::device_id(&records);
                break;
            }
            Err(bt_host::ServicesError::Busy) => std::thread::sleep(RECORDS_RETRY),
            Err(_) => break,
        }
    }
    if worth_a_link(d) {
        vec![Place::Gatt(PLACE)]
    } else {
        let model = d.map_or(0, |d| d.product);
        tracing::info!("{NAME}: model 0x{model:04X} takes another protocol, not supported yet");
        Vec::new()
    }
}

const START: u8 = 0xAA;
const ACK: u8 = 0x00;
const RECORDS: u8 = 0x06;
const INFO: u8 = 0x11;
const INFO_REPLY: u8 = 0x12;
const BATTERY: u8 = 0x25;
const NOISE: u8 = 0x91;
const PUSH: u8 = 0x9B;
const EQ: u8 = 0xA2;

/// Noise control's sub-commands: set, read, the read's answer
const NOISE_SET: u8 = 0x10;
const NOISE_READ: u8 = 0x11;
const NOISE_REPLY: u8 = 0x12;
/// Noise control's modes in its pairs
const ANC: u8 = 0x01;
const AMBIENT: u8 = 0x02;
const TALK_THRU: u8 = 0x03;

/// Feature records: a read's type byte, the answer's
const RECORDS_READ: u8 = 0x01;
const RECORDS_REPLY: u8 = 0x02;
/// Feature records of the batteries
const HEADBAND: u16 = 0x0019;
const LEFT: u16 = 0x001A;
const RIGHT: u16 = 0x001B;
const CASE: u16 = 0x001C;

/// The equalizer write's first byte: Q as a plain number, Q in tenths
const EQ_PLAIN: u8 = 0x00;
const EQ_TENTHS: u8 = 0x03;
/// What the equalizer write carries before the bands: the first byte, the
/// category, the calibration, the rate, both sides' gains, the band count
const EQ_HEAD: usize = 16;
const EQ_BAND: usize = 10;
const EQ_MAX_BANDS: usize = 20;
/// No calibration stored
const EQ_CALIBRATION: f32 = -1.0;
const EQ_RATE: u8 = 48;
const EQ_CUSTOM: u8 = 230;
/// Gains offered, tenths of a dB
const EQ_MIN: i16 = -60;
const EQ_MAX: i16 = 60;
const EQ_STEP: i16 = 5;
/// The presets: name, category, gains (tenths of a dB, low band first)
const PRESETS: [(&str, u8, [i16; 10]); 4] = [
    ("Off", 0, [0; 10]),
    ("Vocal", 2, [-15, -30, -30, 10, 35, 35, 30, 15, 0, -15]),
    ("Bass", 3, [40, 40, 30, 25, 5, 0, 0, 0, 0, 0]),
    ("Extreme Bass", 9, [40, 45, 45, 35, -10, 0, 0, 20, 20, 0]),
];

/// Two-byte lengths
fn long_length(command: u8) -> bool {
    matches!(command, RECORDS | EQ)
}

/// The longest payload taken in
const MAX_PAYLOAD: usize = 1024;
const MAX_BUFFER: usize = 4096;

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(1);
/// Device information reads before the place is given up
const INFO_TRIES: u32 = 2;
/// From a write's acknowledgement to its read-back
const READ_BACK: Duration = Duration::from_millis(300);
/// How often the battery is read
const BATTERY_EVERY: Duration = Duration::from_secs(300);

/// A frame with a one-byte length
fn frame(command: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![START, command, payload.len() as u8];
    f.extend_from_slice(payload);
    f
}

/// A frame with a two-byte length
fn long_frame(command: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![START, command];
    f.extend_from_slice(&(payload.len() as u16).to_le_bytes());
    f.extend_from_slice(payload);
    f
}

fn info_read() -> Vec<u8> {
    frame(INFO, &[])
}

fn push_on() -> Vec<u8> {
    frame(PUSH, &[0x01, 0x01])
}

fn battery_read() -> Vec<u8> {
    frame(BATTERY, &[0x00])
}

fn records_read(ids: &[u16]) -> Vec<u8> {
    let mut p = vec![RECORDS_READ];
    for id in ids {
        p.extend_from_slice(&id.to_be_bytes());
    }
    long_frame(RECORDS, &p)
}

fn noise_read() -> Vec<u8> {
    frame(NOISE, &[NOISE_READ])
}

fn noise_write(mode: NoiseMode) -> Option<Vec<u8>> {
    let (anc, ambient) = match mode {
        NoiseMode::Off => (0, 0),
        NoiseMode::NoiseCancellation => (1, 0),
        NoiseMode::Transparency => (0, 1),
        NoiseMode::Adaptive => return None,
    };
    Some(frame(NOISE, &[NOISE_SET, ANC, anc, AMBIENT, ambient, TALK_THRU, 0]))
}

fn eq_read() -> Vec<u8> {
    frame(EQ, &[0x01, 0xFF])
}

/// The payload after a one-byte length that fits it
fn one(rest: &[u8]) -> Option<&[u8]> {
    rest.first().is_some_and(|&n| usize::from(n) + 1 == rest.len()).then(|| &rest[1..])
}

/// The payload after a two-byte length that fits it
fn two(rest: &[u8]) -> Option<&[u8]> {
    (rest.len() >= 2 && usize::from(u16::from_le_bytes([rest[0], rest[1]])) + 2 == rest.len()).then(|| &rest[2..])
}

/// Whether a frame may go to the device: only the reads and writes above,
/// in their exact form. Everything else is refused, among it the commands
/// that power the device off (97), reset it (95), update its firmware (F0,
/// A3, A4), restart its Bluetooth (B1) or broadcast (B0).
pub(crate) fn allowed(f: &[u8]) -> bool {
    let [START, command, rest @ ..] = f else {
        return false;
    };
    match *command {
        INFO => one(rest) == Some(&[][..]),
        PUSH => one(rest) == Some(&[0x01, 0x01][..]),
        BATTERY => one(rest) == Some(&[0x00][..]),
        RECORDS => two(rest).is_some_and(|p| {
            p.first() == Some(&RECORDS_READ)
                && p.len() % 2 == 1
                && p[1..].chunks(2).all(|id| matches!(u16::from_be_bytes([id[0], id[1]]), HEADBAND..=CASE))
        }),
        NOISE => match one(rest) {
            Some([NOISE_READ]) => true,
            Some([NOISE_SET, ANC, a, AMBIENT, b, TALK_THRU, 0]) => *a <= 1 && *b <= 1 && a + b <= 1,
            _ => false,
        },
        EQ => {
            one(rest) == Some(&[0x01, 0xFF][..])
                || two(rest).is_some_and(|p| {
                    p.len() >= EQ_HEAD
                        && matches!(p[0], EQ_PLAIN | EQ_TENTHS)
                        && usize::from(p[EQ_HEAD - 1]) <= EQ_MAX_BANDS
                        && p.len() == EQ_HEAD + EQ_BAND * usize::from(p[EQ_HEAD - 1])
                })
        }
        _ => false,
    }
}

/// A frame from the device
#[derive(Debug, Clone, PartialEq, Eq)]
struct Reply {
    command: u8,
    payload: Vec<u8>,
}

/// Frames out of the notifications: a frame may come in pieces. Bytes that
/// start no frame are skipped.
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Reply> {
        self.buf.extend_from_slice(data);
        let mut replies = Vec::new();
        loop {
            match self.buf.iter().position(|&b| b == START) {
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
                None => {
                    self.buf.clear();
                    break;
                }
            }
            if self.buf.len() < 3 {
                break;
            }
            let command = self.buf[1];
            let (head, len) = if long_length(command) {
                if self.buf.len() < 4 {
                    break;
                }
                (4, usize::from(u16::from_le_bytes([self.buf[2], self.buf[3]])))
            } else {
                (3, usize::from(self.buf[2]))
            };
            if len > MAX_PAYLOAD {
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < head + len {
                if self.buf.len() > MAX_BUFFER {
                    self.buf.clear();
                }
                break;
            }
            replies.push(Reply { command, payload: self.buf[head..head + len].to_vec() });
            self.buf.drain(..head + len);
        }
        replies
    }

    /// A piece of a frame waited for in vain: dropped
    fn reset(&mut self) {
        self.buf.clear();
    }
}

/// The model id in the device information's answer (after a 16-byte name)
fn info_model(payload: &[u8]) -> Option<u16> {
    payload.get(16..18).map(|b| u16::from_le_bytes([b[0], b[1]]))
}

/// The noise mode in an answer (or report) of the three pairs: Some(None)
/// for TalkThru or a mix, None: not that form
fn pairs_mode(payload: &[u8]) -> Option<Option<NoiseMode>> {
    let [sub, ANC, anc, AMBIENT, ambient, TALK_THRU, talk] = *payload else {
        return None;
    };
    if !matches!(sub, NOISE_REPLY | NOISE_SET) {
        return None;
    }
    Some(match (anc != 0, ambient != 0, talk != 0) {
        (false, false, false) => Some(NoiseMode::Off),
        (true, false, false) => Some(NoiseMode::NoiseCancellation),
        (false, true, false) => Some(NoiseMode::Transparency),
        _ => None,
    })
}

/// A battery byte pair: charging, percent (over 100: unknown)
fn battery(charging: u8, percent: u8) -> Option<BudBattery> {
    (percent <= 100).then_some(BudBattery { percent, charging: charging == 1 })
}

/// The `AA 25` answer: (left, right, case)
type Batteries = (Option<BudBattery>, Option<BudBattery>, Option<BudBattery>);

fn battery_reply(p: &[u8]) -> Option<Batteries> {
    let [0x01, sec_charging, pri_charging, sec, pri, case_charging, case, ..] = *p else {
        return None;
    };
    Some((battery(sec_charging, sec), battery(pri_charging, pri), battery(case_charging, case)))
}

/// Feature records' answer: (id, value) each
fn records(p: &[u8]) -> Option<Vec<(u16, Vec<u8>)>> {
    let (&RECORDS_REPLY, mut rest) = p.split_first()? else {
        return None;
    };
    let mut out = Vec::new();
    while !rest.is_empty() {
        let [hi, lo, size, ref tail @ ..] = *rest else {
            return None;
        };
        let size = usize::from(size);
        if tail.len() < size {
            return None;
        }
        out.push((u16::from_be_bytes([hi, lo]), tail[..size].to_vec()));
        rest = &tail[size..];
    }
    Some(out)
}

fn f32_at(p: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(p.get(at..at + 4)?.try_into().ok()?))
}

/// A band as read: type, frequency and Q are kept for the writes
#[derive(Debug, Clone, Copy, PartialEq)]
struct Band {
    kind: u8,
    hz: f32,
    q: u8,
}

/// An equalizer answer
#[derive(Debug, Clone, PartialEq)]
struct Curve {
    category: u8,
    left: f32,
    right: f32,
    bands: Vec<Band>,
    /// Tenths of a dB
    gains: Vec<i16>,
}

/// An equalizer answer; it may be longer than its bands (an equalizer that
/// is off answers with the length of ten bands and none in them)
fn eq_reply(p: &[u8]) -> Option<Curve> {
    if p.len() < EQ_HEAD {
        return None;
    }
    let count = usize::from(p[EQ_HEAD - 1]);
    let end = EQ_HEAD + EQ_BAND * count;
    if count > EQ_MAX_BANDS || p.len() < end {
        return None;
    }
    let mut bands = Vec::new();
    let mut gains = Vec::new();
    for b in p[EQ_HEAD..end].chunks(EQ_BAND) {
        let gain = f32_at(b, 1)?;
        let hz = f32_at(b, 5)?;
        if !gain.is_finite() || !hz.is_finite() || !(0.0..=24_000.0).contains(&hz) {
            return None;
        }
        bands.push(Band { kind: b[0], hz, q: b[9] });
        gains.push((gain * 10.0).round().clamp(-1000.0, 1000.0) as i16);
    }
    Some(Curve { category: p[1], left: f32_at(p, 7)?, right: f32_at(p, 11)?, bands, gains })
}

/// How a model's writes count Q, from the bands it reports: all Q 10 (one
/// in tenths), or all Q 1; None: it does not tell
fn q_form(bands: &[Band]) -> Option<u8> {
    if bands.len() != PRESETS[0].2.len() {
        return None;
    }
    if bands.iter().all(|b| b.q == 10) {
        Some(EQ_TENTHS)
    } else if bands.iter().all(|b| b.q == 1) {
        Some(EQ_PLAIN)
    } else {
        None
    }
}

/// What the equalizer writes keep: learnt from a curve the device reported
#[derive(Debug, Clone, PartialEq)]
struct Layout {
    form: u8,
    left: f32,
    right: f32,
    bands: Vec<Band>,
}

fn eq_write(layout: &Layout, category: u8, gains: &[i16]) -> Option<Vec<u8>> {
    if gains.len() != layout.bands.len() {
        return None;
    }
    let mut p = vec![layout.form, category];
    p.extend_from_slice(&EQ_CALIBRATION.to_le_bytes());
    p.push(EQ_RATE);
    p.extend_from_slice(&layout.left.to_le_bytes());
    p.extend_from_slice(&layout.right.to_le_bytes());
    p.push(layout.bands.len() as u8);
    for (b, &g) in layout.bands.iter().zip(gains) {
        p.push(b.kind);
        p.extend_from_slice(&(f32::from(g.clamp(EQ_MIN, EQ_MAX)) / 10.0).to_le_bytes());
        p.extend_from_slice(&b.hz.to_le_bytes());
        p.push(b.q);
    }
    Some(long_frame(EQ, &p))
}

/// What a request waits for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    Info,
    Push,
    Battery,
    Records,
    NoiseRead,
    NoiseWrite,
    EqRead,
    EqWrite,
}

impl Ask {
    /// The command whose frame (or acknowledgement) answers it
    fn command(self) -> u8 {
        match self {
            Ask::Info => INFO,
            Ask::Push => PUSH,
            Ask::Battery => BATTERY,
            Ask::Records => RECORDS,
            Ask::NoiseRead | Ask::NoiseWrite => NOISE,
            Ask::EqRead | Ask::EqWrite => EQ,
        }
    }

    fn answered_by(self, r: &Reply) -> bool {
        let command = self.command();
        match r.command {
            ACK => r.payload.first() == Some(&command),
            INFO_REPLY => self == Ask::Info,
            c => c == command && self != Ask::Info,
        }
    }
}

/// JBL's side of [`super::control`]
struct Jbl {
    frames: Frames,
    /// Frames another app's traffic carried
    observed: Frames,
    queue: VecDeque<(Ask, Vec<u8>)>,
    /// The request sent, and until when its answer is waited for
    waiting: Option<(Ask, Instant)>,
    info_tries: u32,
    family: Option<Family>,
    gave_up: bool,
    /// Read-backs due: noise, equalizer
    noise_read_at: Option<Instant>,
    eq_read_at: Option<Instant>,
    battery_at: Option<Instant>,
    layout: Option<Layout>,
    /// The custom bands asked for, while not read back
    eq_asked: Option<(u8, Vec<i16>)>,
    status: BudsStatus,
}

impl Jbl {
    fn new() -> Jbl {
        Jbl {
            frames: Frames::default(),
            observed: Frames::default(),
            queue: VecDeque::new(),
            waiting: None,
            info_tries: 0,
            family: None,
            gave_up: false,
            noise_read_at: None,
            eq_read_at: None,
            battery_at: None,
            layout: None,
            eq_asked: None,
            status: BudsStatus::default(),
        }
    }

    fn ask(&mut self, ask: Ask, frame: Vec<u8>) {
        if allowed(&frame) {
            self.queue.push_back((ask, frame));
        } else {
            tracing::warn!("{NAME}: a frame of command {:02X} not sent: not one of those allowed", frame[1]);
        }
    }

    /// Sends the next request unless one is waited for
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        if let Some((ask, frame)) = self.queue.pop_front() {
            out.send(frame);
            self.waiting = Some((ask, now + ANSWER_TIMEOUT));
        }
    }

    fn battery_ask(&mut self) {
        match self.family {
            Some(Direct { .. }) => self.ask(Ask::Battery, battery_read()),
            Some(Records { .. }) => self.ask(Ask::Records, records_read(&[HEADBAND, LEFT, RIGHT, CASE])),
            _ => {}
        }
    }

    fn noise(&self) -> bool {
        matches!(self.family, Some(Direct { noise: true } | Records { noise: true }))
    }

    /// The device information's answer: the model decides whether the
    /// place is JBL's; then the reads
    fn identify(&mut self, payload: &[u8]) {
        if self.family.is_some() {
            return;
        }
        let model = info_model(payload);
        match model.and_then(family) {
            Some(f @ (Direct { .. } | Records { .. })) => {
                tracing::info!("{NAME}: model 0x{:04X}", model.unwrap_or(0));
                self.family = Some(f);
                self.queue.clear();
                self.ask(Ask::Push, push_on());
                self.battery_ask();
                if self.noise() {
                    self.ask(Ask::NoiseRead, noise_read());
                }
                self.ask(Ask::EqRead, eq_read());
            }
            _ => {
                match model {
                    Some(m) => tracing::info!("{NAME}: model 0x{m:04X} is not served over these frames"),
                    None => tracing::info!("{NAME}: the device information has no model"),
                }
                self.gave_up = true;
                self.queue.clear();
            }
        }
    }

    /// What a frame from the device tells; `ours`: in answer to our own
    /// requests (else another app's, only watched)
    fn take(&mut self, r: &Reply, now: Instant, ours: bool) {
        match r.command {
            INFO_REPLY if ours => self.identify(&r.payload),
            BATTERY => {
                if let Some((left, right, case)) = battery_reply(&r.payload) {
                    (self.status.left, self.status.right, self.status.case) = (left, right, case);
                }
            }
            RECORDS => {
                for (id, value) in records(&r.payload).unwrap_or_default() {
                    let b = match value[..] {
                        [charging, percent] => battery(charging, percent),
                        _ => continue,
                    };
                    match id {
                        HEADBAND => {
                            if b.is_some() {
                                (self.status.left, self.status.right) = (b, b);
                            }
                        }
                        LEFT => self.status.left = b,
                        RIGHT => self.status.right = b,
                        CASE => self.status.case = b,
                        _ => {}
                    }
                }
            }
            NOISE => {
                if let Some(mode) = pairs_mode(&r.payload) {
                    if ours || !self.status.noise_modes.is_empty() {
                        self.status.noise_modes =
                            vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
                    }
                    self.status.noise = mode;
                }
            }
            EQ => {
                if let Some(curve) = eq_reply(&r.payload) {
                    self.show_eq(curve);
                }
            }
            ACK if ours => {
                let [command, status] = r.payload[..] else { return };
                if status != 0 {
                    tracing::info!("{NAME}: command {command:02X} answered with status {status:#04X}");
                }
                match self.waiting.map(|(a, _)| a) {
                    Some(Ask::NoiseWrite) => self.noise_read_at = Some(now + READ_BACK),
                    Some(Ask::EqWrite) => self.eq_read_at = Some(now + READ_BACK),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn show_eq(&mut self, curve: Curve) {
        if let Some(form) = q_form(&curve.bands) {
            self.layout = Some(Layout { form, left: curve.left, right: curve.right, bands: curve.bands.clone() });
        }
        let Some(layout) = &self.layout else {
            // How the writes count Q is not known yet: not offered
            return;
        };
        let gains = if curve.bands.is_empty() { vec![0; layout.bands.len()] } else { curve.gains };
        if gains.len() != layout.bands.len() {
            return;
        }
        let preset = PRESETS.iter().position(|p| p.1 == curve.category);
        let bands = layout
            .bands
            .iter()
            .map(|b| EqBand { hz: b.hz.round() as u32, min: EQ_MIN, max: EQ_MAX, step: EQ_STEP })
            .collect();
        if self.eq_asked.as_ref().is_some_and(|(c, g)| *c == curve.category && *g == gains) {
            self.eq_asked = None;
        }
        self.status.eq = Some(EqStatus {
            presets: PRESETS.iter().map(|p| p.0.to_string()).collect(),
            preset: preset.map(|p| p as u32),
            bands,
            gains,
        });
    }

    fn write_eq(&mut self, category: u8, gains: &[i16]) {
        let Some(frame) = self.layout.as_ref().and_then(|l| eq_write(l, category, gains)) else {
            return;
        };
        self.eq_asked = Some((category, gains.to_vec()));
        self.ask(Ask::EqWrite, frame);
    }
}

impl Protocol for Jbl {
    fn name(&self) -> &'static str {
        NAME
    }

    fn start(&mut self, out: &mut Out) {
        self.info_tries = 1;
        self.ask(Ask::Info, info_read());
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for r in self.frames.feed(data) {
            self.take(&r, now, true);
            if self.waiting.is_some_and(|(a, _)| a.answered_by(&r)) {
                self.waiting = None;
            }
        }
        if self.family.is_some() && self.battery_at.is_none() {
            self.battery_at = Some(now + BATTERY_EVERY);
        }
        self.pump(now, out);
        out.status = self.status.clone();
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !self.status.noise_modes.contains(&mode) {
            return;
        }
        if let Some(f) = noise_write(mode) {
            self.ask(Ask::NoiseWrite, f);
        }
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if let Some(&(_, category, gains)) = PRESETS.get(preset) {
            self.write_eq(category, &gains);
        }
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        self.write_eq(EQ_CUSTOM, gains);
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn deadline(&self) -> Option<Instant> {
        [self.waiting.map(|(_, t)| t), self.noise_read_at, self.eq_read_at, self.battery_at].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((ask, at)) = self.waiting
            && at <= now
        {
            self.waiting = None;
            self.frames.reset();
            match ask {
                Ask::Info if self.info_tries < INFO_TRIES => {
                    self.info_tries += 1;
                    self.ask(Ask::Info, info_read());
                }
                Ask::Info => {
                    tracing::info!("{NAME}: no device information in answer");
                    self.gave_up = true;
                }
                // A write never acknowledged: read back all the same
                Ask::NoiseWrite => self.noise_read_at = Some(now),
                Ask::EqWrite => self.eq_read_at = Some(now),
                _ => {}
            }
        }
        if self.noise_read_at.is_some_and(|t| t <= now) {
            self.noise_read_at = None;
            self.ask(Ask::NoiseRead, noise_read());
        }
        if self.eq_read_at.is_some_and(|t| t <= now) {
            self.eq_read_at = None;
            self.ask(Ask::EqRead, eq_read());
        }
        if self.battery_at.is_some_and(|t| t <= now) {
            self.battery_at = Some(now + BATTERY_EVERY);
            self.battery_ask();
        }
        self.pump(now, out);
        out.status = self.status.clone();
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        let now = Instant::now();
        for r in self.observed.feed(data) {
            self.take(&r, now, false);
        }
        out.status = self.status.clone();
    }

    fn wrong_place(&self) -> bool {
        self.gave_up
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// The device information's answer of a model (name and address are
    /// made up)
    fn info(model: u16) -> Vec<u8> {
        let mut p = b"Headphones\0\0\0\0\0\0".to_vec();
        p.extend_from_slice(&model.to_le_bytes());
        p.extend_from_slice(&[0x00, 0x64, 1, 2, 3, 4, 5, 6, 0x02, 0x07, 0x00]);
        frame(INFO_REPLY, &p)
    }

    /// A started protocol that identified `model`, and what it sent
    fn started(model: u16) -> (Jbl, Out, Vec<Vec<u8>>) {
        let mut j = Jbl::new();
        let mut out = Out::default();
        j.start(&mut out);
        assert_eq!(out.take_sent(), [hex("AA 11 00")]);
        j.received(&info(model), &mut out);
        let sent = out.take_sent();
        (j, out, sent)
    }

    /// Answers each request with `answer` until nothing more is sent
    fn answer_all(j: &mut Jbl, out: &mut Out, answer: impl Fn(&[u8]) -> Vec<u8>, first: Vec<Vec<u8>>) -> Vec<Vec<u8>> {
        let mut all = first.clone();
        let mut next = first;
        while let Some(f) = next.pop() {
            j.received(&answer(&f), out);
            next = out.take_sent();
            all.extend(next.clone());
        }
        all
    }

    #[test]
    fn the_sheet_frames() {
        assert_eq!(info_read(), hex("AA 11 00"));
        assert_eq!(push_on(), hex("AA 9B 02 01 01"));
        assert_eq!(battery_read(), hex("AA 25 01 00"));
        assert_eq!(noise_read(), hex("AA 91 01 11"));
        assert_eq!(eq_read(), hex("AA A2 02 01 FF"));
        assert_eq!(records_read(&[LEFT, RIGHT, CASE]), hex("AA 06 07 00 01 00 1A 00 1B 00 1C"));
        assert_eq!(noise_write(NoiseMode::NoiseCancellation), Some(hex("AA 91 07 10 01 01 02 00 03 00")));
        assert_eq!(noise_write(NoiseMode::Transparency), Some(hex("AA 91 07 10 01 00 02 01 03 00")));
        assert_eq!(noise_write(NoiseMode::Off), Some(hex("AA 91 07 10 01 00 02 00 03 00")));
        assert_eq!(noise_write(NoiseMode::Adaptive), None);
        // The spatial sound read and the setting writes of the sheet use the
        // same record framing; only the battery records are ever sent
        assert!(!allowed(&hex("AA 06 03 00 01 00 0C")));
        assert!(!allowed(&hex("AA 06 07 00 00 00 0B 03 01 3C 00")));
        assert!(!allowed(&hex("AA 06 05 00 00 00 11 01 00")));
    }

    #[test]
    fn the_preset_write_of_the_sheet() {
        // Bass on a model that counts Q in tenths: 116 payload bytes
        let bands = [32.0, 64.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]
            .map(|hz| Band { kind: 1, hz, q: 10 })
            .to_vec();
        let layout = Layout { form: EQ_TENTHS, left: 0.0, right: 0.0, bands };
        let f = eq_write(&layout, 3, &PRESETS[2].2).unwrap();
        let want = hex("AA A2 74 00 03 03 00 00 80 BF 30 00 00 00 00 00 00 00 00 0A
             01 00 00 80 40 00 00 00 42 0A   01 00 00 80 40 00 00 80 42 0A
             01 00 00 40 40 00 00 FA 42 0A   01 00 00 20 40 00 00 7A 43 0A
             01 00 00 00 3F 00 00 FA 43 0A   01 00 00 00 00 00 00 7A 44 0A
             01 00 00 00 00 00 00 FA 44 0A   01 00 00 00 00 00 00 7A 45 0A
             01 00 00 00 00 00 00 FA 45 0A   01 00 00 00 00 00 00 7A 46 0A");
        assert_eq!(f, want);
        assert!(allowed(&f));
        // Read back as written: the same layout and gains
        let curve = eq_reply(&f[4..]).unwrap();
        assert_eq!(curve.category, 3);
        assert_eq!(curve.gains, PRESETS[2].2);
        assert_eq!(q_form(&curve.bands), Some(EQ_TENTHS));
    }

    #[test]
    fn only_known_frames_go_out() {
        // Power off, factory reset, firmware update, preserve settings,
        // analytics, find my buds, tuning, case update, standby, broadcast,
        // the LE Audio switch that restarts Bluetooth, the older noise
        // commands, auto play, latency
        for command in [
            0x97, 0x95, 0xF0, 0xAA, 0x13, 0x15, 0x36, 0x23, 0x74, 0xA4, 0xA3, 0x37, 0x61, 0x96, 0xB0, 0xB1, 0x31, 0x32,
            0x35, 0x81, 0x82,
        ] {
            assert!(!allowed(&frame(command, &[])), "{command:02X}");
            assert!(!allowed(&frame(command, &[0x01])), "{command:02X}");
            assert!(!allowed(&frame(command, &[0x01, 0x01, 0x01, 0x01])), "{command:02X}");
        }
        // The LE Audio write of the sheet
        assert!(!allowed(&hex("AA B1 04 01 01 01 01")));
        assert!(!allowed(&hex("AA B1 04 01 00 01 00")));
        // Noise control: all off and the advanced settings, two modes at once
        assert!(!allowed(&hex("AA 91 01 13")));
        assert!(!allowed(&hex("AA 91 03 20 04 05")));
        assert!(!allowed(&hex("AA 91 03 20 01 01")));
        assert!(!allowed(&hex("AA 91 07 10 01 01 02 01 03 00")));
        assert!(!allowed(&hex("AA 91 07 10 01 00 02 00 03 01")));
        // Equalizer: other sub-commands, a length that does not fit
        assert!(!allowed(&hex("AA A2 02 03 FF")));
        assert!(!allowed(&hex("AA A2 10 00 05 00 00 00 80 BF 30 00 00 00 00 00 00 00 00 00")));
        assert!(!allowed(&hex("AA A2 11 00 03 00 00 00 80 BF 30 00 00 00 00 00 00 00 00 01")));
        // Wrong lengths, no start, nothing
        assert!(!allowed(&hex("AA 11 01")));
        assert!(!allowed(&hex("AA 25 01")));
        assert!(!allowed(&hex("55 11 00")));
        assert!(!allowed(&[]));
        assert!(!allowed(&[START]));
        // The records of the batteries only
        assert!(allowed(&records_read(&[HEADBAND, LEFT, RIGHT, CASE])));
        assert!(!allowed(&records_read(&[0x003B])));
        // And a protocol never sends one refused
        let mut j = Jbl::new();
        j.ask(Ask::Push, frame(0x97, &[]));
        assert!(j.queue.is_empty());
    }

    #[test]
    fn every_frame_sent_is_allowed() {
        for model in [0x2058, 0x2100, 0x2031] {
            let (mut j, mut out, first) = started(model);
            let all = answer_all(&mut j, &mut out, |f| frame(ACK, &[f[1], 0]), first);
            assert!(all.iter().all(|f| allowed(f)), "{model:04X}");
            for mode in [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency] {
                assert!(allowed(&noise_write(mode).unwrap()));
            }
        }
    }

    #[test]
    fn the_model_decides_what_is_read() {
        // The older family with noise control: push on, battery, noise, EQ,
        // one at a time
        let (mut j, mut out, sent) = started(0x2058);
        assert_eq!(sent, [hex("AA 9B 02 01 01")]);
        j.received(&hex("AA 00 02 9B 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 25 01 00")]);
        j.received(&hex("AA 25 0D 01 00 00 50 50 FF FF 00 00 00 00 00 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 91 01 11")]);
        assert_eq!(out.status.left, Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(out.status.case, None);
        j.received(&hex("AA 91 07 12 01 00 02 01 03 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("AA A2 02 01 FF")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert!(!j.wrong_place());
        // The newer family: the batteries by their records
        let (mut j, mut out, sent) = started(0x2100);
        assert_eq!(sent, [hex("AA 9B 02 01 01")]);
        j.received(&hex("AA 00 02 9B 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 06 09 00 01 00 19 00 1A 00 1B 00 1C")]);
        // The capture's records: left 100 %, right in the case, case 100 %
        j.received(&hex("AA 06 10 00 02 00 1A 02 00 64 00 1B 02 00 FF 00 1C 02 00 64"), &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.status.right, None);
        assert_eq!(out.status.case, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.take_sent(), [hex("AA 91 01 11")]);
        // A model without noise control: no noise read
        let (mut j, mut out, first) = started(0x2031);
        let all = answer_all(&mut j, &mut out, |f| frame(ACK, &[f[1], 0]), first);
        assert!(all.contains(&battery_read()) && all.contains(&eq_read()));
        assert!(!all.contains(&noise_read()));
    }

    #[test]
    fn other_families_and_unknown_models_are_left_alone() {
        // Another frame format, an Airoha model, an unknown id
        for model in [0x2161, 0x20B7, 0x20F1, 0x1234] {
            let (j, _, sent) = started(model);
            assert!(sent.is_empty(), "{model:04X}");
            assert!(j.wrong_place(), "{model:04X}");
        }
        // No answer to two reads: given up, nothing else sent
        let mut j = Jbl::new();
        let mut out = Out::default();
        j.start(&mut out);
        out.take_sent();
        let t = j.deadline().unwrap();
        j.timer(t, &mut out);
        assert_eq!(out.take_sent(), [info_read()]);
        assert!(!j.wrong_place());
        let t = j.deadline().unwrap();
        j.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(j.wrong_place());
        // A short device information: no model
        let mut j = Jbl::new();
        j.start(&mut out);
        j.received(&frame(INFO_REPLY, &[0; 10]), &mut out);
        assert!(j.wrong_place());
    }

    #[test]
    fn the_device_id_decides_whether_to_connect() {
        let id = |vendor, product| Some(DeviceId { source: ID_SOURCE_BLUETOOTH, vendor, product });
        assert!(worth_a_link(id(COMPANY, 0x2058)));
        assert!(worth_a_link(id(COMPANY, 0x2100)));
        // A model id not known: its answer decides
        assert!(worth_a_link(id(COMPANY, 0x1234)));
        // The Tune 770NC (Airoha), a newer model
        assert!(!worth_a_link(id(COMPANY, 0x20B7)));
        assert!(!worth_a_link(id(COMPANY, 0x2161)));
        // Another maker's id with the same product number, none
        assert!(worth_a_link(id(0x0094, 0x20B7)));
        assert!(worth_a_link(None));
        // Each model once
        for (m, _) in MODELS {
            assert_eq!(MODELS.iter().filter(|(x, _)| x == m).count(), 1, "{m:04X}");
        }
    }

    #[test]
    fn noise_shows_once_read_back() {
        let (mut j, mut out, _) = started(0x2058);
        j.received(&hex("AA 00 02 9B 00"), &mut out);
        j.received(&hex("AA 25 07 01 00 00 50 50 FF FF"), &mut out);
        j.received(&hex("AA 91 07 12 01 00 02 00 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // The equalizer read answered with nothing usable
        j.received(&hex("AA 00 02 A2 00"), &mut out);
        out.take_sent();
        j.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 91 07 10 01 01 02 00 03 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        j.received(&hex("AA 00 02 91 00"), &mut out);
        assert!(out.take_sent().is_empty());
        let t = j.deadline().unwrap();
        j.timer(t, &mut out);
        assert_eq!(out.take_sent(), [noise_read()]);
        j.received(&hex("AA 91 07 12 01 01 02 00 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A change on the headphones, reported by themselves
        j.received(&hex("AA 91 07 10 01 00 02 00 03 01"), &mut out);
        assert_eq!(out.status.noise, None);
        j.received(&hex("AA 91 07 10 01 00 02 01 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // A mode not offered
        j.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn noise_is_offered_only_on_the_three_pairs() {
        // Another form of answer (an older model's sub-modes): nothing offered
        let (mut j, mut out, _) = started(0x2021);
        j.received(&hex("AA 00 02 9B 00"), &mut out);
        j.received(&hex("AA 25 07 01 00 00 50 50 FF FF"), &mut out);
        j.received(&hex("AA 91 02 00 01"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        j.set_noise(NoiseMode::Off, &mut out);
        assert!(!out.take_sent().iter().any(|f| f[1] == NOISE && f[3] == NOISE_SET));
        assert_eq!(pairs_mode(&hex("12 01 01 02 01 03 00")), Some(None));
        assert_eq!(pairs_mode(&hex("12 01 00 02 00")), None);
        assert_eq!(pairs_mode(&hex("13 01 00 02 00 03 00")), None);
        assert_eq!(pairs_mode(&hex("12 02 00 01 00 03 00")), None);
    }

    #[test]
    fn the_equalizer_is_offered_once_its_form_is_known() {
        let (mut j, mut out, _) = started(0x2100);
        // The capture of an equalizer that is off: the length of ten bands,
        // none in them. How the model counts Q is not known: not offered yet
        let mut off = hex("AA A2 74 00 04 00");
        off.extend([0; 114]);
        let curve = eq_reply(&off[4..]).unwrap();
        assert_eq!((curve.category, curve.bands.len()), (0, 0));
        j.received(&off, &mut out);
        assert_eq!(out.status.eq, None);
        // A custom curve, Q as a plain number: offered, the bands as read
        let layout = Layout {
            form: EQ_PLAIN,
            left: 0.0,
            right: 0.0,
            bands: [31.5, 63.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0]
                .map(|hz| Band { kind: 1, hz, q: 1 })
                .to_vec(),
        };
        let gains = [10, 20, 0, -5, 0, 0, 0, 0, 0, 60];
        let mut answer = eq_write(&layout, EQ_CUSTOM, &gains).unwrap();
        answer[4] = 0x04;
        j.received(&answer, &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.preset, None);
        assert_eq!(eq.gains, gains);
        assert_eq!(eq.bands[0], EqBand { hz: 32, min: -60, max: 60, step: 5 });
        assert_eq!(eq.presets, ["Off", "Vocal", "Bass", "Extreme Bass"]);
        out.take_sent();
        j.waiting = None;
        j.queue.clear();
        // A preset: written in the model's form, shown once read back
        j.set_eq_preset(1, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1);
        assert!(allowed(&sent[0]));
        assert_eq!(&sent[0][4..6], &[EQ_PLAIN, 2]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        j.received(&hex("AA 00 02 A2 00"), &mut out);
        let t = j.deadline().unwrap();
        j.timer(t, &mut out);
        assert_eq!(out.take_sent(), [eq_read()]);
        let mut back = sent[0].clone();
        back[4] = 0x04;
        j.received(&back, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        // Off read back without bands: the form stays known
        let mut off = hex("AA A2 10 00 04 00");
        off.extend([0; 14]);
        j.received(&off, &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!((eq.preset, eq.gains), (Some(0), vec![0; 10]));
        // Custom bands
        j.waiting = None;
        j.set_eq_gains(&[0, 0, 0, 0, 0, 0, 0, 0, 0, 100], &mut out);
        let sent = out.take_sent();
        assert_eq!(sent[0][5], EQ_CUSTOM);
        // Clamped to the range offered
        let curve = eq_reply(&sent[0][4..]).unwrap();
        assert_eq!(curve.gains[9], EQ_MAX);
    }

    #[test]
    fn mixed_q_tells_no_form() {
        let mut bands: Vec<Band> = (0..10).map(|_| Band { kind: 1, hz: 100.0, q: 10 }).collect();
        assert_eq!(q_form(&bands), Some(EQ_TENTHS));
        bands[3].q = 7;
        assert_eq!(q_form(&bands), None);
        assert_eq!(q_form(&bands[..5]), None);
    }

    #[test]
    fn frames_in_pieces_and_garbage() {
        let mut f = Frames::default();
        // Garbage before, a frame split in two
        assert!(f.feed(&hex("00 13 AA 25")).is_empty());
        let r = f.feed(&hex("07 01 00 00 50 50 FF FF AA 00 02 91 00"));
        assert_eq!(r.len(), 2);
        assert_eq!(r[0], Reply { command: BATTERY, payload: hex("01 00 00 50 50 FF FF") });
        assert_eq!(r[1], Reply { command: ACK, payload: hex("91 00") });
        // A two-byte length over three notifications
        assert!(f.feed(&hex("AA A2")).is_empty());
        assert!(f.feed(&hex("02")).is_empty());
        let r = f.feed(&hex("00 04 00"));
        assert_eq!(r, [Reply { command: EQ, payload: hex("04 00") }]);
        // A length beyond the limit: skipped
        assert!(f.feed(&hex("AA 06 FF FF 00")).is_empty());
        assert!(f.buf.len() < 5);
        // A piece waited for in vain is dropped on a timeout
        f.reset();
        assert!(f.feed(&hex("AA 91 07 12 01")).is_empty());
        f.reset();
        assert_eq!(f.feed(&hex("AA 00 02 91 00")).len(), 1);
    }

    #[test]
    fn malformed_answers_change_nothing() {
        let (mut j, mut out, _) = started(0x2058);
        let before = out.status.clone();
        for bad in [
            "AA 25 03 01 00 00",
            "AA 06 05 00 02 00 1A 05 00",
            "AA 91 03 12 01 00",
            "AA A2 05 00 04 00 00 00 00",
            "AA 00 01 91",
            "AA 12 02 00 00",
        ] {
            j.received(&hex(bad), &mut out);
            assert_eq!(out.status.noise, before.noise, "{bad}");
            assert_eq!(out.status.left, before.left, "{bad}");
            assert_eq!(out.status.eq, None, "{bad}");
        }
        // Records cut short, a NaN gain, a frequency out of range
        assert_eq!(records(&hex("02 00 1A 02 00")), None);
        assert_eq!(records(&hex("02 00 1A")), None);
        assert_eq!(records(&hex("01 00 1A 02 00 64")), None);
        let mut p = vec![4, 230];
        p.extend([0; 13]);
        p.push(1);
        p.extend([1, 0, 0, 0xC0, 0x7F, 0, 0, 0x7A, 0x44, 1]);
        assert_eq!(eq_reply(&p), None);
        let n = p.len();
        p[n - 9..n - 5].copy_from_slice(&0f32.to_le_bytes());
        p[n - 5..n - 1].copy_from_slice(&1.0e6f32.to_le_bytes());
        assert_eq!(eq_reply(&p), None);
        assert_eq!(battery_reply(&hex("02 00 00 50 50 FF FF")), None);
    }

    #[test]
    fn another_apps_traffic_is_only_watched() {
        let mut j = Jbl::new();
        let mut out = Out::default();
        // Its requests tell nothing; the device's answers do
        j.observe(&hex("AA 91 01 11"), false, &mut out);
        assert_eq!(out.status, BudsStatus::default());
        j.observe(&hex("AA 91 07 12 01 01 02 00 03 00 AA 25 07 01 00 01 40 41 FF FF"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.right, Some(BudBattery { percent: 65, charging: true }));
        // Its device information identifies nothing, and nothing is sent
        j.observe(&info(0x2058), true, &mut out);
        assert_eq!(j.family, None);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn the_place_is_harmans_service() {
        let mut want = [0u8; 16];
        want.copy_from_slice(&hex("65 78 63 65 6c 70 6f 69 6e 74 2e 63 6f 6d 00 00"));
        assert_eq!(UUIDS.service, want);
        assert_eq!(UUIDS.answers[15], 1);
        assert_eq!(UUIDS.command[15], 2);
        assert_eq!(PLACE.write, GattWrite::Request);
        assert_eq!(PLACE.at, None);
        assert_eq!(format!("{PLACE:?}"), "LE service 65786365-6c70-6f69-6e74-2e636f6d0000");
    }

    #[test]
    fn the_battery_is_read_again_now_and_then() {
        let (mut j, mut out, first) = started(0x2058);
        answer_all(&mut j, &mut out, |f| frame(ACK, &[f[1], 0]), first);
        let t = j.deadline().unwrap();
        assert!(t >= Instant::now() + BATTERY_EVERY - Duration::from_secs(5));
        j.timer(t, &mut out);
        assert_eq!(out.take_sent(), [battery_read()]);
    }
}

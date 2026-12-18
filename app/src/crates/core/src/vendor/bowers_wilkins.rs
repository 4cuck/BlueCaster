//! Bowers & Wilkins headphones and earbuds: the battery, noise control and
//! the equalizer ([`super::control`]). Their app speaks to them over
//! Bluetooth LE only, through a GATT service of their own
//! (`85ba93a5-09ac-439a-8cc4-1c3f0cb4f29f`): requests are written to one
//! characteristic (with response when it allows that), replies are notified
//! by a second, and reports of the headphones' own by a third.
//!
//! The headphones advertise that service at an LE address of their own, not
//! at the classic one, and some change it often. Their advert carries their
//! product code ("FP" and five digits) in its manufacturer data: the
//! advertisers with a code of [`MODELS`] are the places tried, the strongest
//! first ([`places`]). Before anything else, the address the headphones
//! report (`08:02`) is read and must be the classic address of the device
//! streamed to, in either byte order; any other answer, or none, and the
//! place is given up without another request. Neither address is logged.
//!
//! A request is `size | 0B 12 | command | group` without a value, or `size |
//! 0B 92 | command | group | length (2, little endian) | value` with one; a
//! reply is `0C 12 | command | group | error (2)` or `0C 92 | command | group
//! | error | length | value`, and a report `0D 12 | command | group` or `0D
//! 92 | command | group | length | value`. There is no checksum. Values are
//! MessagePack. One request is sent at a time; its reply is matched by its
//! command and group. Error 3 means a setting is still being applied: the
//! request is sent again a moment later. A setting is read back once its own
//! reply came, and shows only then.
//!
//! Read and set (group:command):
//!
//! - `08:0C` the battery (percent) and `08:0B` whether it charges, on
//!   headphones; `08:17` each earbud's and the case's battery on earbuds;
//!   read every 5 minutes;
//! - `03:01` reads and `03:02` sets the noise mode. Its values differ per
//!   model, so modes are offered only on the models whose values are known
//!   ([`Model::noise`]) and only once the read answered one of them. A report
//!   of a mode changed on the headphones shows it.
//! - `04:2A` reads and `04:29` sets the five equalizer bands (-60 to 60
//!   each); `04:2C` reads and `04:2B` sets True Sound, which bypasses them
//!   and is offered as the one preset. Bands are offered once their read
//!   answered five values in range; while True Sound is on, it is turned off
//!   before bands are written.
//!
//! Never sent: anything else. [`allowed`] checks every frame before it goes
//! out; among what it refuses are firmware updates, factory resets, the
//! boot mode, the paired-device list and the commands that connect or drop
//! a source. The firmware update characteristics are never written.
//!
//! No Device ID or classic service of theirs is known: only developer
//! mode's "Always" uses this, and the advert and the address check decide.
//! Not tried with real headphones yet ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::{BtHost, LeScanResult};
use ipc::{BudBattery, BudsStatus, EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};
use super::gatt::{GattPlace, GattUuids, GattWrite};

/// What the generic noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol: |_| Box::new(Bw::new()) };

const NAME: &str = "Bowers & Wilkins";

const UUIDS: GattUuids = GattUuids {
    service: [0x85, 0xBA, 0x93, 0xA5, 0x09, 0xAC, 0x43, 0x9A, 0x8C, 0xC4, 0x1C, 0x3F, 0x0C, 0xB4, 0xF2, 0x9F],
    command: [0xAD, 0xA5, 0x0C, 0xE9, 0x67, 0xB8, 0x4A, 0x97, 0x9D, 0x8E, 0x37, 0xE1, 0xD0, 0x83, 0x15, 0x6C],
    answers: [0xCB, 0x90, 0x90, 0x93, 0x35, 0x59, 0x4B, 0x0C, 0x9A, 0x8E, 0x3F, 0x17, 0x73, 0x12, 0x2F, 0xDC],
    events: Some([0xDF, 0x55, 0xD4, 0x75, 0x9A, 0x32, 0x45, 0x7A, 0x9E, 0x20, 0x38, 0xCF, 0x14, 0xE8, 0x53, 0xFB]),
};

/// A model, as its product code tells it
struct Model {
    /// For the log
    name: &'static str,
    codes: &'static [u32],
    earbuds: bool,
    /// The noise mode values, where known for certain; empty: not offered
    noise: &'static [(u8, NoiseMode)],
}

const OFF_ANC_THROUGH_FROM_0: &[(u8, NoiseMode)] =
    &[(0, NoiseMode::Off), (1, NoiseMode::NoiseCancellation), (2, NoiseMode::Transparency)];
const OFF_ANC_THROUGH_FROM_1: &[(u8, NoiseMode)] =
    &[(1, NoiseMode::Off), (2, NoiseMode::NoiseCancellation), (3, NoiseMode::Transparency)];

const MODELS: &[Model] = &[
    Model {
        name: "Px7 S3",
        codes: &[45330, 45349, 45357, 46604, 46612],
        earbuds: false,
        noise: OFF_ANC_THROUGH_FROM_0,
    },
    Model {
        name: "Px8",
        codes: &[42951, 42978, 44261, 44326, 44563, 45748],
        earbuds: false,
        noise: OFF_ANC_THROUGH_FROM_1,
    },
    Model {
        name: "Px7 S2",
        codes: &[42927, 42935, 42943, 45853, 45861],
        earbuds: false,
        noise: OFF_ANC_THROUGH_FROM_1,
    },
    Model {
        name: "Pi5 S2",
        codes: &[43818, 43826, 43834, 43842, 45640, 45659, 45675, 45683],
        earbuds: true,
        noise: &[(1, NoiseMode::Off), (3, NoiseMode::NoiseCancellation)],
    },
    // Noise mode values not known for certain: the battery and the
    // equalizer only
    Model { name: "Px7 S2e", codes: &[44520, 44539, 44547, 44555, 45721], earbuds: false, noise: &[] },
    Model { name: "Px8 S2", codes: &[45365, 45373, 46620, 47104, 47112], earbuds: false, noise: &[] },
    Model { name: "Pi5", codes: &[42412, 42579], earbuds: true, noise: &[] },
    Model { name: "Pi6", codes: &[45004, 45012, 45020, 45039, 45756, 45764, 45772, 45780], earbuds: true, noise: &[] },
    Model { name: "Pi7", codes: &[42420, 42560], earbuds: true, noise: &[] },
    Model { name: "Pi7 S2", codes: &[43761, 43788, 43796, 45691, 45705, 45713], earbuds: true, noise: &[] },
    Model {
        name: "Pi8",
        codes: &[44962, 44970, 44989, 44997, 45799, 45802, 45810, 45829, 45837, 45845, 46531, 46558, 46582, 46590],
        earbuds: true,
        noise: &[],
    },
];

/// The model of a product code
fn model_of(code: u32) -> Option<usize> {
    MODELS.iter().position(|m| m.codes.contains(&code))
}

/// The product code in advertising data: "FP" and five digits in a
/// manufacturer data field
fn product_code(ad: &[u8]) -> Option<u32> {
    let mut rest = ad;
    while let [len, tail @ ..] = rest {
        let len = usize::from(*len);
        if len == 0 || tail.len() < len {
            break;
        }
        let (field, next) = tail.split_at(len);
        if field[0] == 0xFF {
            let data = &field[1..];
            for i in 0..data.len().saturating_sub(6) {
                let digits = &data[i + 2..i + 7];
                if &data[i..i + 2] == b"FP" && digits.iter().all(u8::is_ascii_digit) {
                    return std::str::from_utf8(digits).ok()?.parse().ok();
                }
            }
        }
        rest = next;
    }
    None
}

/// The model an advertiser names, in its advert or scan response
fn advertised_model(r: &LeScanResult) -> Option<usize> {
    product_code(&r.adv).or_else(|| product_code(&r.scan_rsp)).and_then(model_of)
}

/// How long the headphones' advert is looked for, with a quiet scan: a
/// stream runs beside it
const SCAN_TIME: Duration = Duration::from_secs(6);
/// Advertisers tried at most
const MAX_PLACES: usize = 3;

/// The advertisers with a product code of [`MODELS`], strongest first, as
/// places at their advertised address. None while LE does not run or is
/// busy with LE Audio: asked again later.
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    if !host.le_ready() && !host.asha_ready() {
        tracing::info!("{NAME}: Bluetooth LE is not running, the headphones' control is not reached");
        return Vec::new();
    }
    if let Some(why) = super::gatt::busy_elsewhere(host) {
        tracing::info!("{NAME}: no LE scan for the headphones now ({why})");
        return Vec::new();
    }
    if !host.le_scan_start_quietly() {
        return Vec::new();
    }
    std::thread::sleep(SCAN_TIME);
    let found = host.le_scan_results();
    host.le_scan_stop();
    let places = places_in(&found, addr);
    tracing::info!("{NAME}: {} advertiser(s) with a known product code", places.len());
    places
}

fn places_in(found: &[LeScanResult], addr: [u8; 6]) -> Vec<Place> {
    let mut ours: Vec<(&LeScanResult, usize)> =
        found.iter().filter(|r| r.connectable).filter_map(|r| Some((r, advertised_model(r)?))).collect();
    ours.sort_by_key(|(r, _)| std::cmp::Reverse(r.rssi));
    ours.dedup_by_key(|(r, _)| r.addr);
    ours.into_iter()
        .take(MAX_PLACES)
        .map(|(r, model)| {
            Place::Gatt(GattPlace {
                uuids: Some(&UUIDS),
                write: GattWrite::Either,
                at: Some(r.addr),
                classic: addr,
                tag: model as u16,
                ..GattPlace::BASE
            })
        })
        .collect()
}

/// A MessagePack value, the kinds the headphones use
#[derive(Debug, Clone, PartialEq, Eq)]
enum Value {
    Nil,
    Bool(bool),
    Int(i64),
    Str(Vec<u8>),
    Bin(Vec<u8>),
    Array(Vec<Value>),
    Map(Vec<(Value, Value)>),
}

/// Nesting taken in at most
const MAX_DEPTH: u32 = 4;

/// One value at the start of `b`, and the bytes it took
fn decode(b: &[u8]) -> Option<(Value, usize)> {
    decode_at(b, 0)
}

fn decode_at(b: &[u8], depth: u32) -> Option<(Value, usize)> {
    if depth > MAX_DEPTH {
        return None;
    }
    let (&first, rest) = b.split_first()?;
    let bytes = |n: usize| rest.get(..n);
    let items = |n: usize, at: usize| -> Option<(Vec<Value>, usize)> {
        let mut v = Vec::new();
        let mut used = at;
        for _ in 0..n {
            let (x, len) = decode_at(b.get(used..)?, depth + 1)?;
            v.push(x);
            used += len;
        }
        Some((v, used))
    };
    Some(match first {
        0x00..=0x7F => (Value::Int(first.into()), 1),
        0xE0..=0xFF => (Value::Int((first as i8).into()), 1),
        0xC0 => (Value::Nil, 1),
        0xC2 => (Value::Bool(false), 1),
        0xC3 => (Value::Bool(true), 1),
        0xCC => (Value::Int(bytes(1)?[0].into()), 2),
        0xCD => (Value::Int(u16::from_be_bytes(bytes(2)?.try_into().ok()?).into()), 3),
        0xD0 => (Value::Int((bytes(1)?[0] as i8).into()), 2),
        0xD1 => (Value::Int(i16::from_be_bytes(bytes(2)?.try_into().ok()?).into()), 3),
        0xA0..=0xBF => {
            let n = usize::from(first & 0x1F);
            (Value::Str(bytes(n)?.to_vec()), 1 + n)
        }
        0xD9 | 0xC4 => {
            let n = usize::from(bytes(1)?[0]);
            let data = rest.get(1..1 + n)?.to_vec();
            (if first == 0xD9 { Value::Str(data) } else { Value::Bin(data) }, 2 + n)
        }
        0x90..=0x9F => {
            let (v, used) = items(usize::from(first & 0x0F), 1)?;
            (Value::Array(v), used)
        }
        0x80..=0x8F => {
            let (v, used) = items(2 * usize::from(first & 0x0F), 1)?;
            let mut pairs = Vec::new();
            let mut it = v.into_iter();
            while let (Some(k), Some(x)) = (it.next(), it.next()) {
                pairs.push((k, x));
            }
            (Value::Map(pairs), used)
        }
        _ => return None,
    })
}

fn encode_int(v: i16, out: &mut Vec<u8>) {
    match v {
        0..=127 => out.push(v as u8),
        -32..=-1 => out.push(v as i8 as u8),
        -128..=-33 => out.extend([0xD0, v as i8 as u8]),
        _ => {
            out.push(0xD1);
            out.extend(v.to_be_bytes());
        }
    }
}

fn encode_bool(v: bool) -> Vec<u8> {
    vec![if v { 0xC3 } else { 0xC2 }]
}

fn encode_ints(v: &[i16]) -> Vec<u8> {
    let mut out = vec![0x90 | v.len().min(15) as u8];
    for &x in v.iter().take(15) {
        encode_int(x, &mut out);
    }
    out
}

const REQUEST: u8 = 0x0B;
const REPLY: u8 = 0x0C;
const REPORT: u8 = 0x0D;
const PLAIN: u8 = 0x12;
const WITH_VALUE: u8 = 0x92;

/// What a request asks for: (group, command)
type Cmd = (u8, u8);

const ADDRESS: Cmd = (0x08, 0x02);
const BATTERY: Cmd = (0x08, 0x0C);
const CHARGING: Cmd = (0x08, 0x0B);
const BUDS_BATTERY: Cmd = (0x08, 0x17);
const NOISE: Cmd = (0x03, 0x01);
const SET_NOISE: Cmd = (0x03, 0x02);
const EQ: Cmd = (0x04, 0x2A);
const SET_EQ: Cmd = (0x04, 0x29);
const TRUE_SOUND: Cmd = (0x04, 0x2C);
const SET_TRUE_SOUND: Cmd = (0x04, 0x2B);

/// Reads sent, and settings set with the kind of value each takes
const READS: [Cmd; 7] = [ADDRESS, BATTERY, CHARGING, BUDS_BATTERY, NOISE, EQ, TRUE_SOUND];

/// The equalizer's bands, and their gains' range
const EQ_BANDS: usize = 5;
const EQ_MIN: i16 = -60;
const EQ_MAX: i16 = 60;
const TRUE_SOUND_NAME: &str = "True Sound";

fn request((group, command): Cmd, value: Option<&[u8]>) -> Vec<u8> {
    match value {
        None => vec![4, REQUEST, PLAIN, command, group],
        Some(v) => {
            let mut f = vec![(6 + v.len()) as u8, REQUEST, WITH_VALUE, command, group];
            f.extend((v.len() as u16).to_le_bytes());
            f.extend_from_slice(v);
            f
        }
    }
}

/// Whether a frame may go to the headphones: only the reads of [`READS`]
/// and the three settings, each with a value of its kind. Everything else
/// is refused: among it firmware updates (group 07), factory resets and
/// wipes (08:0E, 02:17, 02:1A), the boot mode (02:0C), the paired-device
/// list's deletion (05:0D), connecting or dropping a source (05:05, 05:10)
/// and the name (05:02).
pub(crate) fn allowed(f: &[u8]) -> bool {
    match *f {
        [4, REQUEST, PLAIN, command, group] => READS.contains(&(group, command)),
        [size, REQUEST, WITH_VALUE, command, group, lo, hi, ref value @ ..] => {
            if usize::from(size) != f.len() - 1 || usize::from(u16::from_le_bytes([lo, hi])) != value.len() {
                return false;
            }
            let Some((v, used)) = decode(value) else { return false };
            if used != value.len() {
                return false;
            }
            match ((group, command), v) {
                (SET_NOISE, Value::Int(x)) => (0..=4).contains(&x),
                (SET_TRUE_SOUND, Value::Bool(_)) => true,
                (SET_EQ, Value::Array(a)) => {
                    a.len() == EQ_BANDS
                        && a.iter()
                            .all(|x| matches!(x, Value::Int(g) if (i64::from(EQ_MIN)..=i64::from(EQ_MAX)).contains(g)))
                }
                _ => false,
            }
        }
        _ => false,
    }
}

/// A frame from the headphones
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    report: bool,
    cmd: Cmd,
    error: u16,
    value: Option<Vec<u8>>,
}

const MAX_BUFFER: usize = 2048;

/// Frames out of the notifications: a frame may come in pieces. Bytes that
/// start no frame are skipped.
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            let Some(start) = self.buf.windows(2).position(|w| matches!(w, [REPLY | REPORT, PLAIN | WITH_VALUE]))
            else {
                // A last byte may start a frame
                let keep = usize::from(self.buf.last().is_some_and(|&b| matches!(b, REPLY | REPORT)));
                self.buf.drain(..self.buf.len() - keep);
                break;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            let report = b[0] == REPORT;
            let has_value = b[1] == WITH_VALUE;
            let head = if report { 4 } else { 6 };
            let head = head + if has_value { 2 } else { 0 };
            if b.len() < head {
                break;
            }
            let error = if report { 0 } else { u16::from_le_bytes([b[4], b[5]]) };
            let len = if has_value { usize::from(u16::from_le_bytes([b[head - 2], b[head - 1]])) } else { 0 };
            if b.len() < head + len {
                if b.len() > MAX_BUFFER {
                    self.buf.clear();
                }
                break;
            }
            frames.push(Frame {
                report,
                cmd: (b[3], b[2]),
                error,
                value: has_value.then(|| b[head..head + len].to_vec()),
            });
            self.buf.drain(..head + len);
        }
        frames
    }

    fn reset(&mut self) {
        self.buf.clear();
    }
}

/// The value of a frame, decoded whole
fn value_of(f: &Frame) -> Option<Value> {
    let v = f.value.as_deref()?;
    let (value, used) = decode(v)?;
    (used == v.len()).then_some(value)
}

/// An address in the headphones' answer: 6 bytes, 12 hex digits (with
/// separators or not) or 6 numbers
fn address_in(v: &Value) -> Option<[u8; 6]> {
    let bytes: Vec<u8> = match v {
        Value::Bin(b) => b.clone(),
        Value::Str(s) => {
            let digits: Vec<u8> = s.iter().copied().filter(|c| !matches!(c, b':' | b'-' | b' ')).collect();
            if digits.len() != 12 || !digits.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            digits
                .chunks(2)
                .map(|p| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok())
                .collect::<Option<_>>()?
        }
        Value::Array(a) => a
            .iter()
            .map(|x| match x {
                Value::Int(n) => u8::try_from(*n).ok(),
                _ => None,
            })
            .collect::<Option<_>>()?,
        _ => return None,
    };
    bytes.try_into().ok()
}

/// Whether the address the headphones report is `classic`, in either byte
/// order
fn same_device(reported: [u8; 6], classic: [u8; 6]) -> bool {
    let mut reversed = reported;
    reversed.reverse();
    classic != [0; 6] && (reported == classic || reversed == classic)
}

fn percent(v: &Value) -> Option<u8> {
    match v {
        Value::Int(n) => u8::try_from(*n).ok().filter(|&p| p <= 100),
        _ => None,
    }
}

/// How long a reply is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1500);
/// Address reads before the place is given up
const ADDRESS_TRIES: u32 = 2;
/// From a reply of error 3 (busy) to the request sent again, and how often
const BUSY_WAIT: Duration = Duration::from_millis(500);
const BUSY_TRIES: u32 = 3;
/// How often the battery is read
const BATTERY_EVERY: Duration = Duration::from_secs(300);
/// The error of a setting still being applied
const BUSY: u16 = 3;

#[derive(Debug, Clone)]
struct Request {
    cmd: Cmd,
    frame: Vec<u8>,
    tries: u32,
}

/// Bowers & Wilkins' side of [`super::control`]
struct Bw {
    frames: Frames,
    observed: Frames,
    model: Option<&'static Model>,
    classic: [u8; 6],
    queue: VecDeque<Request>,
    waiting: Option<(Request, Instant)>,
    /// A request sent again after error 3, and when
    again: Option<(Request, Instant)>,
    /// The address matched: the headphones are the device streamed to
    checked: bool,
    gave_up: bool,
    battery_at: Option<Instant>,
    percent: Option<u8>,
    charging: bool,
    true_sound: Option<bool>,
    gains: Option<Vec<i16>>,
    status: BudsStatus,
}

impl Bw {
    fn new() -> Bw {
        Bw {
            frames: Frames::default(),
            observed: Frames::default(),
            model: None,
            classic: [0; 6],
            queue: VecDeque::new(),
            waiting: None,
            again: None,
            checked: false,
            gave_up: false,
            battery_at: None,
            percent: None,
            charging: false,
            true_sound: None,
            gains: None,
            status: BudsStatus::default(),
        }
    }

    fn ask(&mut self, cmd: Cmd, value: Option<Vec<u8>>) {
        let frame = request(cmd, value.as_deref());
        if allowed(&frame) {
            self.queue.push_back(Request { cmd, frame, tries: 0 });
        } else {
            tracing::warn!("{NAME}: a request {:02X}:{:02X} not sent: not one of those allowed", cmd.0, cmd.1);
        }
    }

    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        if let Some(r) = self.queue.pop_front() {
            out.send(r.frame.clone());
            self.waiting = Some((r, now + ANSWER_TIMEOUT));
        }
    }

    fn earbuds(&self) -> bool {
        self.model.is_some_and(|m| m.earbuds)
    }

    fn battery_asks(&mut self) {
        if self.earbuds() {
            self.ask(BUDS_BATTERY, None);
        } else {
            self.ask(BATTERY, None);
            self.ask(CHARGING, None);
        }
    }

    fn noise_values(&self) -> &'static [(u8, NoiseMode)] {
        self.model.map_or(&[], |m| m.noise)
    }

    /// The address answered: the reads, or the place given up
    fn check(&mut self, f: &Frame) {
        let reported = (f.error == 0).then(|| value_of(f)).flatten().as_ref().and_then(address_in);
        match reported {
            Some(a) if same_device(a, self.classic) => {
                tracing::info!(
                    "{NAME}: the LE link reaches the headphones streamed to ({})",
                    self.model.map_or("model not known", |m| m.name)
                );
                self.checked = true;
                self.battery_asks();
                if !self.noise_values().is_empty() {
                    self.ask(NOISE, None);
                }
                self.ask(TRUE_SOUND, None);
                self.ask(EQ, None);
            }
            Some(_) => {
                tracing::info!("{NAME}: these headphones are not the ones streamed to");
                self.give_up();
            }
            None => {
                tracing::info!("{NAME}: no address in the answer (error {})", f.error);
                self.give_up();
            }
        }
    }

    fn give_up(&mut self) {
        self.gave_up = true;
        self.queue.clear();
    }

    /// What a frame tells; `ours`: on our own link (else another app's
    /// traffic, only watched)
    fn take(&mut self, f: &Frame, now: Instant, ours: bool) {
        let waited = self.waiting.as_ref().map(|(r, _)| r.cmd);
        if ours && !f.report && waited == Some(f.cmd) {
            let (r, _) = self.waiting.take().unwrap_or_else(|| unreachable!());
            if f.error == BUSY && r.tries < BUSY_TRIES {
                self.again = Some((Request { tries: r.tries + 1, ..r }, now + BUSY_WAIT));
                return;
            }
            if f.error != 0 && f.cmd != ADDRESS {
                tracing::info!("{NAME}: {:02X}:{:02X} answered with error {}", f.cmd.0, f.cmd.1, f.error);
            }
            match f.cmd {
                ADDRESS => return self.check(f),
                SET_NOISE => self.ask(NOISE, None),
                SET_TRUE_SOUND => self.ask(TRUE_SOUND, None),
                SET_EQ => {
                    self.ask(TRUE_SOUND, None);
                    self.ask(EQ, None);
                }
                _ => {}
            }
        }
        if !self.checked && ours {
            return;
        }
        if f.error != 0 {
            return;
        }
        let Some(v) = value_of(f) else { return };
        match f.cmd {
            BATTERY => self.percent = percent(&v).or(self.percent),
            CHARGING => {
                if let Value::Bool(b) = v {
                    self.charging = b;
                }
            }
            BUDS_BATTERY => {
                if let Value::Array(a) = &v {
                    let bud =
                        |i: usize| a.get(i).and_then(percent).map(|percent| BudBattery { percent, charging: false });
                    (self.status.left, self.status.right, self.status.case) = (bud(0), bud(1), bud(2));
                }
            }
            NOISE => {
                let values = self.noise_values();
                let mode = match v {
                    Value::Int(n) => values.iter().find(|(x, _)| i64::from(*x) == n).map(|&(_, m)| m),
                    _ => None,
                };
                match mode {
                    Some(m) => {
                        if ours {
                            self.status.noise_modes = values.iter().map(|&(_, m)| m).collect();
                        }
                        self.status.noise = Some(m);
                    }
                    None if !values.is_empty() => {
                        tracing::info!("{NAME}: a noise mode value not known for this model");
                        self.status.noise = None;
                    }
                    None => {}
                }
            }
            TRUE_SOUND => {
                if let Value::Bool(b) = v {
                    self.true_sound = Some(b);
                }
            }
            EQ => {
                if let Value::Array(a) = &v {
                    let gains: Option<Vec<i16>> = a
                        .iter()
                        .map(|x| match x {
                            Value::Int(g) => i16::try_from(*g).ok().filter(|g| (EQ_MIN..=EQ_MAX).contains(g)),
                            _ => None,
                        })
                        .collect();
                    if let Some(g) = gains.filter(|g| g.len() == EQ_BANDS) {
                        self.gains = Some(g);
                    }
                }
            }
            _ => {}
        }
        self.show();
    }

    fn show(&mut self) {
        if !self.earbuds()
            && let Some(percent) = self.percent
        {
            let b = Some(BudBattery { percent, charging: self.charging });
            (self.status.left, self.status.right) = (b, b);
        }
        if let Some(gains) = &self.gains {
            self.status.eq = Some(EqStatus {
                presets: self.true_sound.map(|_| vec![TRUE_SOUND_NAME.to_string()]).unwrap_or_default(),
                preset: (self.true_sound == Some(true)).then_some(0),
                bands: (0..EQ_BANDS).map(|_| EqBand { hz: 0, min: EQ_MIN, max: EQ_MAX, step: 1 }).collect(),
                gains: gains.clone(),
            });
        }
    }
}

impl Protocol for Bw {
    fn name(&self) -> &'static str {
        NAME
    }

    fn opened(&mut self, place: &Place) {
        if let Place::Gatt(g) = place {
            self.model = MODELS.get(usize::from(g.tag));
            self.classic = g.classic;
        }
    }

    fn start(&mut self, out: &mut Out) {
        self.ask(ADDRESS, None);
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for f in self.frames.feed(data) {
            self.take(&f, now, true);
        }
        if self.checked && self.battery_at.is_none() {
            self.battery_at = Some(now + BATTERY_EVERY);
        }
        if !self.gave_up {
            self.pump(now, out);
        }
        out.status = self.status.clone();
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !self.status.noise_modes.contains(&mode) {
            return;
        }
        if let Some(&(value, _)) = self.noise_values().iter().find(|&&(_, m)| m == mode) {
            let mut v = Vec::new();
            encode_int(value.into(), &mut v);
            self.ask(SET_NOISE, Some(v));
        }
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if preset == 0 && self.true_sound.is_some() {
            self.ask(SET_TRUE_SOUND, Some(encode_bool(true)));
        }
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        if gains.len() == EQ_BANDS && self.gains.is_some() {
            if self.true_sound == Some(true) {
                self.ask(SET_TRUE_SOUND, Some(encode_bool(false)));
            }
            let g: Vec<i16> = gains.iter().map(|g| (*g).clamp(EQ_MIN, EQ_MAX)).collect();
            self.ask(SET_EQ, Some(encode_ints(&g)));
        }
        self.pump(Instant::now(), out);
        out.status = self.status.clone();
    }

    fn deadline(&self) -> Option<Instant> {
        [self.waiting.as_ref().map(|(_, t)| *t), self.again.as_ref().map(|(_, t)| *t), self.battery_at]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((r, at)) = self.waiting.take() {
            if at > now {
                self.waiting = Some((r, at));
            } else {
                self.frames.reset();
                if r.cmd == ADDRESS {
                    if r.tries + 1 < ADDRESS_TRIES {
                        self.queue.push_front(Request { tries: r.tries + 1, ..r });
                    } else {
                        tracing::info!("{NAME}: no answer to the address read");
                        self.give_up();
                    }
                }
            }
        }
        if let Some((r, at)) = self.again.take() {
            if at <= now {
                self.queue.push_front(r);
            } else {
                self.again = Some((r, at));
            }
        }
        if self.battery_at.is_some_and(|t| t <= now) {
            self.battery_at = Some(now + BATTERY_EVERY);
            self.battery_asks();
        }
        if !self.gave_up {
            self.pump(now, out);
        }
        out.status = self.status.clone();
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        let now = Instant::now();
        for f in self.observed.feed(data) {
            self.take(&f, now, false);
        }
        out.status = self.status.clone();
    }

    fn wrong_place(&self) -> bool {
        self.gave_up
    }
}

#[cfg(test)]
mod tests {
    use bt_host::LeAddr;

    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    const CLASSIC: [u8; 6] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];

    fn place(model: &str) -> Place {
        let tag = MODELS.iter().position(|m| m.name == model).unwrap() as u16;
        Place::Gatt(GattPlace { uuids: Some(&UUIDS), classic: CLASSIC, tag, ..GattPlace::BASE })
    }

    /// The address answer, as 6 bytes
    fn address_reply(addr: [u8; 6]) -> Vec<u8> {
        let mut v = vec![0xC4, 6];
        v.extend(addr);
        reply(ADDRESS, 0, Some(&v))
    }

    fn reply((group, command): Cmd, error: u16, value: Option<&[u8]>) -> Vec<u8> {
        let mut f = vec![REPLY, if value.is_some() { WITH_VALUE } else { PLAIN }, command, group];
        f.extend(error.to_le_bytes());
        if let Some(v) = value {
            f.extend((v.len() as u16).to_le_bytes());
            f.extend_from_slice(v);
        }
        f
    }

    /// A protocol opened for `model` whose address check passed; what it
    /// sent after
    fn checked(model: &str) -> (Bw, Out, Vec<Vec<u8>>) {
        let mut b = Bw::new();
        b.opened(&place(model));
        let mut out = Out::default();
        b.start(&mut out);
        assert_eq!(out.take_sent(), [hex("04 0B 12 02 08")]);
        b.received(&address_reply(CLASSIC), &mut out);
        let sent = out.take_sent();
        (b, out, sent)
    }

    #[test]
    fn the_sheet_frames() {
        assert_eq!(request((0x02, 0x01), None), hex("04 0B 12 01 02"));
        assert_eq!(request(BATTERY, None), hex("04 0B 12 0C 08"));
        assert_eq!(request(CHARGING, None), hex("04 0B 12 0B 08"));
        assert_eq!(request(BUDS_BATTERY, None), hex("04 0B 12 17 08"));
        assert_eq!(request(NOISE, None), hex("04 0B 12 01 03"));
        for (v, want) in
            [(1, "07 0B 92 02 03 01 00 01"), (2, "07 0B 92 02 03 01 00 02"), (0, "07 0B 92 02 03 01 00 00")]
        {
            let mut e = Vec::new();
            encode_int(v, &mut e);
            assert_eq!(request(SET_NOISE, Some(&e)), hex(want));
            assert!(allowed(&hex(want)));
        }
        assert_eq!(request(SET_NOISE, Some(&[3])), hex("07 0B 92 02 03 01 00 03"));
        assert_eq!(request(SET_EQ, Some(&encode_ints(&[0; 5]))), hex("0C 0B 92 29 04 06 00 95 00 00 00 00 00"));
        assert_eq!(
            request(SET_EQ, Some(&encode_ints(&[10, 0, -5, 0, 15]))),
            hex("0C 0B 92 29 04 06 00 95 0A 00 FB 00 0F")
        );
        let mut e = Vec::new();
        encode_int(-60, &mut e);
        assert_eq!(request((0x04, 0x17), Some(&e)), hex("08 0B 92 17 04 02 00 D0 C4"));
        // Replies and reports
        let mut f = Frames::default();
        assert_eq!(
            f.feed(&hex("0C 92 01 03 00 00 01 00 01")),
            [Frame { report: false, cmd: NOISE, error: 0, value: Some(vec![1]) }]
        );
        assert_eq!(
            f.feed(&hex("0D 92 01 03 01 00 02")),
            [Frame { report: true, cmd: NOISE, error: 0, value: Some(vec![2]) }]
        );
        assert_eq!(
            f.feed(&hex("0C 12 17 04 08 00")),
            [Frame { report: false, cmd: (0x04, 0x17), error: 8, value: None }]
        );
        let buds = f.feed(&hex("0C 92 17 08 00 00 05 00 93 50 4B CC FF"));
        assert_eq!(value_of(&buds[0]), Some(Value::Array(vec![Value::Int(80), Value::Int(75), Value::Int(255)])));
    }

    #[test]
    fn only_known_requests_go_out() {
        // Firmware, resets and wipes, boot mode, paired list, sources, name,
        // wear sensor, standby, any other setting
        for (group, command) in [
            (0x07, 0x01),
            (0x07, 0x04),
            (0x08, 0x0E),
            (0x02, 0x17),
            (0x02, 0x1A),
            (0x05, 0x0D),
            (0x02, 0x0C),
            (0x05, 0x05),
            (0x05, 0x10),
            (0x05, 0x02),
            (0x0A, 0x02),
            (0x02, 0x05),
            (0x03, 0x06),
            (0x04, 0x17),
        ] {
            assert!(!allowed(&request((group, command), None)), "{group:02X}:{command:02X}");
            for v in [vec![0x01], vec![0xC3], vec![0xA6, b'N', b'O', b'R', b'M', b'A', b'L'], encode_ints(&[0; 5])] {
                assert!(!allowed(&request((group, command), Some(&v))), "{group:02X}:{command:02X}");
            }
        }
        // The settings with a value of another kind, out of range, cut short
        assert!(!allowed(&request(SET_NOISE, Some(&encode_bool(true)))));
        assert!(!allowed(&request(SET_NOISE, Some(&[0x05]))));
        assert!(!allowed(&request(SET_TRUE_SOUND, Some(&[0x01]))));
        assert!(!allowed(&request(SET_EQ, Some(&encode_ints(&[0; 4])))));
        assert!(!allowed(&request(SET_EQ, Some(&encode_ints(&[61, 0, 0, 0, 0])))));
        assert!(!allowed(&hex("07 0B 92 02 03 02 00 01")));
        assert!(!allowed(&hex("08 0B 92 02 03 01 00 01")));
        assert!(!allowed(&hex("07 0B 92 02 03 01 00 01 00")));
        assert!(!allowed(&hex("05 0B 12 01 03")));
        assert!(!allowed(&[]));
        // Reads of personal data other than the address: never
        assert!(!allowed(&request((0x08, 0x04), None)));
        assert!(!allowed(&request((0x05, 0x01), None)));
        assert!(!allowed(&request((0x05, 0x04), None)));
        // And a protocol never queues one refused
        let mut b = Bw::new();
        b.ask((0x07, 0x01), None);
        assert!(b.queue.is_empty());
        // The firmware update characteristics are not the place's
        let dfu = [
            hex("b4 a5 3e 25 6e c8 42 d7 a7 ab 63 bf 9a 3e f8 ba"),
            hex("b9 9b 50 02 29 14 4d 48 bd e0 56 de ba 8a 3b d9"),
        ];
        for u in dfu {
            assert!(u != UUIDS.command && u != UUIDS.answers && Some(&u[..]) != UUIDS.events.as_ref().map(|e| &e[..]));
        }
    }

    #[test]
    fn nothing_but_the_address_read_before_the_check() {
        // Another device's address, or the right one in reverse order
        let mut other = CLASSIC;
        other[5] = 0x56;
        let mut b = Bw::new();
        b.opened(&place("Px8"));
        let mut out = Out::default();
        b.start(&mut out);
        out.take_sent();
        b.received(&address_reply(other), &mut out);
        assert!(b.wrong_place());
        assert!(out.take_sent().is_empty());
        let mut reversed = CLASSIC;
        reversed.reverse();
        let (b, _, sent) = {
            let mut b = Bw::new();
            b.opened(&place("Px8"));
            let mut out = Out::default();
            b.start(&mut out);
            out.take_sent();
            b.received(&address_reply(reversed), &mut out);
            let sent = out.take_sent();
            (b, out, sent)
        };
        assert!(!b.wrong_place() && b.checked);
        assert_eq!(sent, [request(BATTERY, None)]);
        // An error, no value, a value of another kind, no answer at all
        for answer in [reply(ADDRESS, 1, None), reply(ADDRESS, 0, None), reply(ADDRESS, 0, Some(&[0x01]))] {
            let mut b = Bw::new();
            b.opened(&place("Px8"));
            let mut out = Out::default();
            b.start(&mut out);
            out.take_sent();
            b.received(&answer, &mut out);
            assert!(b.wrong_place());
            assert!(out.take_sent().is_empty());
        }
        let mut b = Bw::new();
        b.opened(&place("Px8"));
        let mut out = Out::default();
        b.start(&mut out);
        out.take_sent();
        let t = b.deadline().unwrap();
        b.timer(t, &mut out);
        assert_eq!(out.take_sent(), [request(ADDRESS, None)]);
        let t = b.deadline().unwrap();
        b.timer(t, &mut out);
        assert!(out.take_sent().is_empty() && b.wrong_place());
        // Not opened at a place of ours: no address to check against
        let mut b = Bw::new();
        let mut out = Out::default();
        b.start(&mut out);
        b.received(&address_reply([0; 6]), &mut out);
        assert!(b.wrong_place());
        // Reports before the check change nothing
        let mut b = Bw::new();
        b.opened(&place("Px8"));
        b.start(&mut out);
        b.received(&hex("0D 92 01 03 01 00 02"), &mut out);
        assert_eq!(out.status, BudsStatus::default());
    }

    #[test]
    fn addresses_in_each_form() {
        let want = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
        assert_eq!(address_in(&Value::Bin(want.to_vec())), Some(want));
        assert_eq!(address_in(&Value::Str(b"00:11:22:33:44:55".to_vec())), Some(want));
        assert_eq!(address_in(&Value::Str(b"001122334455".to_vec())), Some(want));
        assert_eq!(address_in(&Value::Array(want.iter().map(|&b| Value::Int(b.into())).collect())), Some(want));
        assert_eq!(address_in(&Value::Str(b"00:11:22:33:44".to_vec())), None);
        assert_eq!(address_in(&Value::Str(b"00:11:22:33:44:5G".to_vec())), None);
        assert_eq!(address_in(&Value::Array(vec![Value::Int(256); 6])), None);
        assert_eq!(address_in(&Value::Int(1)), None);
        assert!(same_device(want, want));
        assert!(same_device([0x55, 0x44, 0x33, 0x22, 0x11, 0x00], want));
        assert!(!same_device([0x55, 0x44, 0x33, 0x22, 0x11, 0x01], want));
        assert!(!same_device([0; 6], [0; 6]));
    }

    #[test]
    fn the_reads_and_noise_control() {
        let (mut b, mut out, sent) = checked("Px8");
        assert_eq!(sent, [request(BATTERY, None)]);
        b.received(&reply(BATTERY, 0, Some(&[80])), &mut out);
        assert_eq!(out.take_sent(), [request(CHARGING, None)]);
        b.received(&reply(CHARGING, 0, Some(&[0xC3])), &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 80, charging: true }));
        assert_eq!(out.status.right, out.status.left);
        assert_eq!(out.take_sent(), [request(NOISE, None)]);
        // Px8: 1 off, 2 noise cancelling, 3 pass-through
        b.received(&hex("0C 92 01 03 00 00 01 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert_eq!(out.take_sent(), [request(TRUE_SOUND, None)]);
        b.received(&reply(TRUE_SOUND, 1, None), &mut out);
        assert_eq!(out.take_sent(), [request(EQ, None)]);
        b.received(&reply(EQ, 1, None), &mut out);
        assert_eq!(out.status.eq, None);
        // A mode: written, shown once read back after its reply
        b.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [hex("07 0B 92 02 03 01 00 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        b.received(&reply(SET_NOISE, 0, None), &mut out);
        assert_eq!(out.take_sent(), [request(NOISE, None)]);
        b.received(&hex("0C 92 01 03 00 00 01 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Changed on the headphones
        b.received(&hex("0D 92 01 03 01 00 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // A value this model does not have: no mode shown
        b.received(&hex("0D 92 01 03 01 00 04"), &mut out);
        assert_eq!(out.status.noise, None);
        // Busy: the setting is sent again a moment later
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        let set = out.take_sent();
        b.received(&reply(SET_NOISE, BUSY, None), &mut out);
        assert!(out.take_sent().is_empty());
        let t = b.deadline().unwrap();
        b.timer(t, &mut out);
        assert_eq!(out.take_sent(), set);
    }

    #[test]
    fn each_models_values() {
        // Px7 S3 counts from 0
        let (mut b, mut out, _) = checked("Px7 S3");
        b.received(&reply(BATTERY, 0, Some(&[50])), &mut out);
        b.received(&reply(CHARGING, 0, Some(&[0xC2])), &mut out);
        b.received(&reply(NOISE, 0, Some(&[0])), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        out.take_sent();
        b.waiting = None;
        b.queue.clear();
        b.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("07 0B 92 02 03 01 00 02")]);
        // Pi5 S2: off and noise cancelling, earbuds' batteries
        let (mut b, mut out, sent) = checked("Pi5 S2");
        assert_eq!(sent, [request(BUDS_BATTERY, None)]);
        b.received(&hex("0C 92 17 08 00 00 05 00 93 50 4B CC FF"), &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 75, charging: false }));
        assert_eq!(out.status.case, None);
        b.received(&reply(NOISE, 0, Some(&[3])), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        out.take_sent();
        b.waiting = None;
        b.queue.clear();
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("07 0B 92 02 03 01 00 03")]);
        // A model whose values are not known: no noise read at all
        let (mut b, mut out, first) = checked("Px8 S2");
        let mut sent = first;
        while let Some(f) = sent.pop() {
            assert_ne!(f, request(NOISE, None));
            b.received(&reply((f[4], f[3]), 1, None), &mut out);
            sent = out.take_sent();
        }
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn the_equalizer_and_true_sound() {
        let (mut b, mut out, _) = checked("Px8 S2");
        b.received(&reply(BATTERY, 0, Some(&[90])), &mut out);
        b.received(&reply(CHARGING, 0, Some(&[0xC2])), &mut out);
        b.received(&reply(TRUE_SOUND, 0, Some(&[0xC3])), &mut out);
        assert_eq!(out.take_sent().last(), Some(&request(EQ, None)));
        b.received(&reply(EQ, 0, Some(&hex("95 0A 00 FB 00 0F"))), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, [TRUE_SOUND_NAME]);
        assert_eq!(eq.preset, Some(0));
        assert_eq!(eq.gains, [10, 0, -5, 0, 15]);
        assert_eq!(eq.bands.len(), 5);
        assert_eq!(eq.bands[0], EqBand { hz: 0, min: -60, max: 60, step: 1 });
        // Bands while True Sound is on: it is turned off first
        b.set_eq_gains(&[0, 0, 0, 0, -60], &mut out);
        assert_eq!(out.take_sent(), [hex("07 0B 92 2B 04 01 00 C2")]);
        b.received(&reply(SET_TRUE_SOUND, 0, None), &mut out);
        assert_eq!(out.take_sent(), [hex("0D 0B 92 29 04 07 00 95 00 00 00 00 D0 C4")]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [10, 0, -5, 0, 15]);
        b.received(&reply(SET_EQ, 0, None), &mut out);
        assert_eq!(out.take_sent(), [request(TRUE_SOUND, None)]);
        b.received(&reply(TRUE_SOUND, 0, Some(&[0xC2])), &mut out);
        // The read-back of the bands' setting comes once True Sound's did
        let sent = out.take_sent();
        assert_eq!(sent, [request(TRUE_SOUND, None)]);
        b.received(&reply(TRUE_SOUND, 0, Some(&[0xC2])), &mut out);
        assert_eq!(out.take_sent(), [request(EQ, None)]);
        b.received(&reply(EQ, 0, Some(&hex("95 00 00 00 00 D0 C4"))), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!((eq.preset, eq.gains), (None, vec![0, 0, 0, 0, -60]));
        // True Sound on again, as the one preset
        b.set_eq_preset(0, &mut out);
        assert_eq!(out.take_sent(), [hex("07 0B 92 2B 04 01 00 C3")]);
        // Out of range or the wrong count: not offered, not sent
        let (mut b, mut out, _) = checked("Px8 S2");
        b.received(&reply(BATTERY, 0, Some(&[90])), &mut out);
        b.received(&reply(CHARGING, 0, Some(&[0xC2])), &mut out);
        b.received(&reply(TRUE_SOUND, 1, None), &mut out);
        b.received(&reply(EQ, 0, Some(&hex("94 00 00 00 00"))), &mut out);
        assert_eq!(out.status.eq, None);
        b.received(&reply(EQ, 0, Some(&hex("95 3D 00 00 00 00"))), &mut out);
        assert_eq!(out.status.eq, None);
        out.take_sent();
        b.set_eq_gains(&[0; 5], &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn frames_in_pieces_and_garbage() {
        let mut f = Frames::default();
        assert!(f.feed(&hex("FF 01 0C")).is_empty());
        assert!(f.feed(&hex("92 01 03 00")).is_empty());
        let r = f.feed(&hex("00 01 00 01 0D 12 09 02"));
        assert_eq!(r.len(), 2);
        assert_eq!(r[0].value, Some(vec![1]));
        assert_eq!(r[1], Frame { report: true, cmd: (0x02, 0x09), error: 0, value: None });
        // A piece waited for in vain
        assert!(f.feed(&hex("0C 92 01 03 00 00 05 00 01")).is_empty());
        f.reset();
        assert_eq!(f.feed(&hex("0C 12 02 03 00 00")).len(), 1);
    }

    #[test]
    fn message_pack() {
        for (bytes, want) in [
            ("05", Value::Int(5)),
            ("FB", Value::Int(-5)),
            ("D0 C4", Value::Int(-60)),
            ("CC FF", Value::Int(255)),
            ("CD 01 00", Value::Int(256)),
            ("D1 FF 00", Value::Int(-256)),
            ("C3", Value::Bool(true)),
            ("C0", Value::Nil),
            ("A3 61 62 63", Value::Str(b"abc".to_vec())),
            ("D9 02 61 62", Value::Str(b"ab".to_vec())),
            ("C4 02 01 02", Value::Bin(vec![1, 2])),
            ("81 01 C2", Value::Map(vec![(Value::Int(1), Value::Bool(false))])),
        ] {
            let b = hex(bytes);
            assert_eq!(decode(&b), Some((want, b.len())), "{bytes}");
        }
        // Cut short, a kind not taken, nested too deep
        for bad in ["A3 61", "D9 05 61", "C4", "CD 01", "93 01 02", "C1", "CA 00 00 00 00", "91 91 91 91 91 91 01"] {
            assert_eq!(decode(&hex(bad)), None, "{bad}");
        }
        let mut e = Vec::new();
        for v in [0, 127, -1, -32, -33, -128, 200, -200] {
            e.clear();
            encode_int(v, &mut e);
            assert_eq!(decode(&e), Some((Value::Int(v.into()), e.len())), "{v}");
        }
    }

    fn advert(ad: &[u8], rssi: i8, last: u8) -> LeScanResult {
        LeScanResult {
            addr: LeAddr { addr: [0x40, 1, 2, 3, 4, last], addr_type: LeAddr::RANDOM },
            rssi,
            connectable: true,
            adv: ad.to_vec(),
            ..Default::default()
        }
    }

    /// Advertising data with a manufacturer field holding `code`
    fn with_code(code: &str) -> Vec<u8> {
        let mut field = vec![0xFF, 0x4F, 0x01, 0x00];
        field.extend(code.as_bytes());
        field.extend([9, 9, 9, 9]);
        let mut ad = vec![0x02, 0x01, 0x06, field.len() as u8];
        ad.extend(field);
        ad
    }

    #[test]
    fn found_by_the_product_code_in_the_advert() {
        assert_eq!(product_code(&with_code("FP42927")), Some(42927));
        assert_eq!(MODELS[model_of(42927).unwrap()].name, "Px7 S2");
        assert_eq!(MODELS[model_of(45330).unwrap()].name, "Px7 S3");
        // Not a manufacturer field, too few digits, cut short
        assert_eq!(product_code(&[0x08, 0x09, b'F', b'P', b'4', b'2', b'9', b'2', b'7']), None);
        assert_eq!(product_code(&with_code("FP429")), None);
        assert_eq!(product_code(&[0x09, 0xFF, b'F', b'P']), None);
        assert_eq!(product_code(&[]), None);
        // An older model whose protocol is not known: not one of ours
        assert_eq!(model_of(41289), None);
        // Strongest first, unknown codes and others' adverts left out
        let found = [
            advert(&with_code("FP45330"), -70, 1),
            advert(&with_code("FP41289"), -40, 2),
            advert(&[0x02, 0x01, 0x06], -30, 3),
            advert(&with_code("FP42951"), -50, 4),
        ];
        let places = places_in(&found, CLASSIC);
        let got: Vec<(u8, u16, [u8; 6])> = places
            .iter()
            .map(|p| match p {
                Place::Gatt(g) => (g.at.unwrap().addr[5], g.tag, g.classic),
                _ => unreachable!(),
            })
            .collect();
        let px8 = model_of(42951).unwrap() as u16;
        let s3 = model_of(45330).unwrap() as u16;
        assert_eq!(got, [(4, px8, CLASSIC), (1, s3, CLASSIC)]);
        // Never the addresses in the log's text of a place
        assert_eq!(
            format!("{:?}", places[0]),
            "Gatt(LE service 85ba93a5-09ac-439a-8cc4-1c3f0cb4f29f at its advertised address)"
        );
        // Not connectable: left out
        let mut quiet = advert(&with_code("FP45330"), -30, 5);
        quiet.connectable = false;
        assert!(places_in(&[quiet], CLASSIC).is_empty());
        // Each code once
        for m in MODELS {
            for c in m.codes {
                assert_eq!(MODELS.iter().filter(|x| x.codes.contains(c)).count(), 1, "{c}");
            }
        }
    }

    #[test]
    fn another_apps_traffic_is_only_watched() {
        let mut b = Bw::new();
        b.opened(&place("Px7 S2"));
        let mut out = Out::default();
        b.observe(&request(NOISE, None), false, &mut out);
        assert_eq!(out.status, BudsStatus::default());
        b.observe(&hex("0C 92 01 03 00 00 01 00 03"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(out.status.noise_modes.is_empty());
        assert!(out.take_sent().is_empty());
        assert!(!b.checked);
    }

    #[test]
    fn every_frame_sent_is_allowed() {
        for model in MODELS {
            let (mut b, mut out, first) = checked(model.name);
            let mut sent = first;
            let mut all = sent.clone();
            while let Some(f) = sent.pop() {
                b.received(&reply((f[4], f[3]), 1, None), &mut out);
                sent = out.take_sent();
                all.extend(sent.clone());
            }
            for m in [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency] {
                b.status.noise_modes = model.noise.iter().map(|&(_, m)| m).collect();
                b.set_noise(m, &mut out);
                b.waiting = None;
                all.extend(out.take_sent());
            }
            assert!(all.iter().all(|f| allowed(f)), "{}", model.name);
        }
    }
}

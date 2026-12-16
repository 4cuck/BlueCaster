//! Google Pixel Buds: noise control, multipoint, the custom equalizer and
//! the battery of each bud and of the case, over the earbuds' own RFCOMM control service ([`super::control`]).
//!
//! The service carries remote procedure calls. A call is a small protobuf
//! message (type, channel, service, method, payload, status, call id), sent
//! in an HDLC-style frame: `7E | address | 03 | message | CRC-32 (LE) | 7E`,
//! with 7E and 7D escaped as 7D and the byte XOR 0x20. Six channels lead to
//! the case and the buds; the earbuds answer on one of them, so the first
//! request goes to all six and the channel that answers is used from then
//! on.
//!
//! What is used, and nothing else:
//!
//! - ReadSetting 13 reads the listening mode (1 off, 2 noise cancellation,
//!   3 transparency, 4 adaptive); WriteSetting 13 writes it, and the mode is
//!   read back once the write is answered;
//! - ReadSetting 12 reads which modes the earbuds' touch gesture cycles
//!   through: Adaptive is offered once it is on that list, or in force;
//! - ReadSetting 11 reads multipoint (on/off), WriteSetting 11 writes it;
//! - ReadSetting 16 reads the custom equalizer (five gains, -6 to +6 dB),
//!   WriteSetting 16 writes it; the earbuds have no presets here;
//! - the settings subscription reports a mode (or multipoint, or the
//!   equalizer) changed on the earbuds;
//! - the runtime info subscription reports the batteries.
//!
//! Multipoint and the equalizer are offered once their read answers, and
//! read back after each write the earbuds accept.
//!
//! Off, noise cancellation and transparency are offered once the mode read
//! answers: every model with this service has them; a mode value not known
//! here leaves the mode in force unset. A mode the earbuds refuse twice is
//! no longer offered. When no channel answers the probe, or the mode read
//! goes unanswered, it is sent again after growing pauses (about 40
//! seconds in all); then nothing is offered, and a channel that carries
//! nothing else is closed.
//!
//! While another app controls the earbuds, its calls are only watched: the
//! mode, multipoint and equalizer shown come from the earbuds' answers to
//! the app's reads and from the settings subscription, the batteries from the runtime info
//! subscription, each paired with the app's call by channel and call id.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// The earbuds' own control service
pub const SERVICE: &str = "25e97ff7-24ce-4c4c-8951-f764a708f7b5";

/// What the generic noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol: |_| Box::new(Pixel::new()) };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    vec![Place::Service(SERVICE)]
}

const NAME: &str = "Pixel Buds";

// Frames
const FLAG: u8 = 0x7E;
const ESCAPE: u8 = 0x7D;
const ESCAPE_XOR: u8 = 0x20;
const CONTROL_UI: u8 = 0x03;
/// Bytes kept while no frame ends (more: not this protocol)
const MAX_BUFFER: usize = 4096;

// Peers in a frame's address
const PEER_A: u32 = 10;
const PEER_B: u32 = 13;
const PEER_CASE: u32 = 2;
const PEER_LEFT: u32 = 3;
const PEER_RIGHT: u32 = 4;

/// The channels tried, with the peers they lead from and to
const CHANNELS: [(u32, u32, u32); 6] = [
    (18, PEER_A, PEER_CASE),
    (19, PEER_A, PEER_LEFT),
    (21, PEER_A, PEER_RIGHT),
    (23, PEER_B, PEER_CASE),
    (24, PEER_B, PEER_LEFT),
    (26, PEER_B, PEER_RIGHT),
];

// Call types and statuses
const REQUEST: u32 = 0;
const RESPONSE: u32 = 1;
const CLIENT_ERROR: u32 = 4;
const SERVER_ERROR: u32 = 5;
const SERVER_STREAM: u32 = 7;
const OK: u32 = 0;
const FAILED_PRECONDITION: u32 = 9;

// Service and methods
const SERVICE_ID: u32 = 0x7EDE_71EA;
const GET_SOFTWARE_INFO: u32 = 0x7199_FA44;
const SUBSCRIBE_RUNTIME_INFO: u32 = 0xE61E_8290;
const READ_SETTING: u32 = 0xAED0_AE51;
const WRITE_SETTING: u32 = 0x9E8C_9A1D;
const SUBSCRIBE_SETTINGS: u32 = 0x2821_ADF5;

// Settings
const SETTING_MULTIPOINT: u32 = 11;
const SETTING_LOOP: u32 = 12;
const SETTING_NOISE: u32 = 13;
const SETTING_EQ: u32 = 16;

/// The custom equalizer: five bands (low bass, bass, mid, treble, upper
/// treble), each -6.0 to +6.0 dB as a float. The earbuds report no
/// frequencies, so none is given (0).
const EQ_BANDS: usize = 5;
const EQ_BAND: EqBand = EqBand { hz: 0, min: -60, max: 60, step: 1 };

// Call ids
const PROBE_CALL: u32 = 0xFFFF_FFFF;
const RUNTIME_CALL: u32 = 1;
const READ_NOISE_CALL: u32 = 2;
const READ_LOOP_CALL: u32 = 3;
const SETTINGS_CALL: u32 = 4;
const READ_MULTIPOINT_CALL: u32 = 5;
const READ_EQ_CALL: u32 = 6;
/// Writes and read-backs count up from here
const FIRST_CALL: u32 = 100;

/// How long the channel probe is waited for
const PROBE_TIMEOUT: Duration = Duration::from_secs(2);
const PROBE_TRIES: u32 = 2;
/// How long the mode read is waited for
const READ_TIMEOUT: Duration = Duration::from_secs(3);
const READ_TRIES: u32 = 2;
/// How long a write and its read-back are waited for
const WRITE_TIMEOUT: Duration = Duration::from_secs(3);
/// When the probe, or the mode read, went unanswered through its tries: the
/// pauses before it is sent again, as the earbuds may take a while to
/// settle once connected (about 40 seconds in all). Then noise control
/// gives up on the channel.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(4), Duration::from_secs(8), Duration::from_secs(16)];

/// The CRC-32 of the frames (reflected 0xEDB88320, init and final XOR all ones)
fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xEDB8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// A frame's address: 7 bits per byte in bits 7..1, lowest first; bit 0
/// marks the last byte
fn address_bytes(mut value: u32) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let group = (value & 0x7F) as u8;
        value >>= 7;
        if value == 0 {
            out.push(group << 1 | 1);
            return out;
        }
        out.push(group << 1);
    }
}

fn address(source: u32, target: u32) -> u32 {
    source << 6 | target << 10
}

/// A frame to `address` carrying `message`
fn frame(address: u32, message: &[u8]) -> Vec<u8> {
    let mut body = address_bytes(address);
    body.push(CONTROL_UI);
    body.extend_from_slice(message);
    body.extend(crc32(&body).to_le_bytes());
    let mut out = vec![FLAG];
    for b in body {
        if b == FLAG || b == ESCAPE {
            out.extend([ESCAPE, b ^ ESCAPE_XOR]);
        } else {
            out.push(b);
        }
    }
    out.push(FLAG);
    out
}

/// Frames out of a byte stream that may come in pieces
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    /// The messages of every whole frame so far that is well-formed
    fn feed(&mut self, data: &[u8]) -> Vec<Vec<u8>> {
        self.buf.extend_from_slice(data);
        let mut messages = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == FLAG) else {
                self.buf.clear();
                break;
            };
            let Some(len) = self.buf[start + 1..].iter().position(|&b| b == FLAG) else {
                self.buf.drain(..start);
                if self.buf.len() > MAX_BUFFER {
                    self.buf.clear();
                }
                break;
            };
            let end = start + 1 + len;
            if let Some(m) = unframe(&self.buf[start + 1..end]) {
                messages.push(m);
            }
            // The closing flag may open the next frame
            self.buf.drain(..end);
        }
        messages
    }
}

/// The message between two flags; None: not a well-formed frame
fn unframe(raw: &[u8]) -> Option<Vec<u8>> {
    let mut body = Vec::with_capacity(raw.len());
    let mut escaped = false;
    for &b in raw {
        if escaped {
            body.push(b ^ ESCAPE_XOR);
            escaped = false;
        } else if b == ESCAPE {
            escaped = true;
        } else {
            body.push(b);
        }
    }
    if escaped || body.len() < 6 {
        return None;
    }
    let (content, crc) = body.split_at(body.len() - 4);
    if crc32(content).to_le_bytes() != crc {
        return None;
    }
    // The address ends at the byte with bit 0 set; then the control byte
    let address_len = content.iter().position(|b| b & 1 == 1)? + 1;
    (content.get(address_len) == Some(&CONTROL_UI)).then(|| content[address_len + 1..].to_vec())
}

// Protobuf, as far as these messages need it

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push(v as u8 | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_tag(out: &mut Vec<u8>, field: u32, wire: u8) {
    put_varint(out, u64::from(field) << 3 | u64::from(wire));
}

fn put_varint_field(out: &mut Vec<u8>, field: u32, v: u64) {
    put_tag(out, field, 0);
    put_varint(out, v);
}

fn put_bytes_field(out: &mut Vec<u8>, field: u32, bytes: &[u8]) {
    put_tag(out, field, 2);
    put_varint(out, bytes.len() as u64);
    out.extend_from_slice(bytes);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Value<'a> {
    Varint(u64),
    Fixed32(u32),
    Fixed64(u64),
    Bytes(&'a [u8]),
}

fn take_varint(b: &mut &[u8]) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let (&byte, rest) = b.split_first()?;
        *b = rest;
        v |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

fn take<'a>(b: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    if b.len() < n {
        return None;
    }
    let (head, rest) = b.split_at(n);
    *b = rest;
    Some(head)
}

/// The fields of a message; None: malformed
fn fields(mut b: &[u8]) -> Option<Vec<(u32, Value<'_>)>> {
    let mut out = Vec::new();
    while !b.is_empty() {
        let tag = take_varint(&mut b)?;
        let field = u32::try_from(tag >> 3).ok()?;
        let value = match tag & 7 {
            0 => Value::Varint(take_varint(&mut b)?),
            1 => Value::Fixed64(u64::from_le_bytes(take(&mut b, 8)?.try_into().ok()?)),
            2 => {
                let len = usize::try_from(take_varint(&mut b)?).ok()?;
                Value::Bytes(take(&mut b, len)?)
            }
            5 => Value::Fixed32(u32::from_le_bytes(take(&mut b, 4)?.try_into().ok()?)),
            _ => return None,
        };
        out.push((field, value));
    }
    Some(out)
}

/// One field's sub-message, the last one if repeated
fn sub(fields: &[(u32, Value<'_>)], field: u32) -> Option<Vec<u8>> {
    fields.iter().rev().find_map(|&(f, v)| match v {
        Value::Bytes(b) if f == field => Some(b.to_vec()),
        _ => None,
    })
}

fn varint_field(fields: &[(u32, Value<'_>)], field: u32) -> Option<u64> {
    fields.iter().rev().find_map(|&(f, v)| match v {
        Value::Varint(n) if f == field => Some(n),
        _ => None,
    })
}

/// One remote procedure call message. Fields left out count as 0.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Packet {
    kind: u32,
    channel: u32,
    service: u32,
    method: u32,
    payload: Vec<u8>,
    status: u32,
    call: u32,
}

impl Packet {
    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        if self.kind != 0 {
            put_varint_field(&mut out, 1, self.kind.into());
        }
        put_varint_field(&mut out, 2, self.channel.into());
        put_tag(&mut out, 3, 5);
        out.extend(self.service.to_le_bytes());
        put_tag(&mut out, 4, 5);
        out.extend(self.method.to_le_bytes());
        if !self.payload.is_empty() {
            put_bytes_field(&mut out, 5, &self.payload);
        }
        if self.status != 0 {
            put_varint_field(&mut out, 6, self.status.into());
        }
        put_varint_field(&mut out, 7, self.call.into());
        out
    }

    fn decode(b: &[u8]) -> Option<Packet> {
        let mut p = Packet::default();
        for (field, value) in fields(b)? {
            match (field, value) {
                (1, Value::Varint(v)) => p.kind = v as u32,
                (2, Value::Varint(v)) => p.channel = v as u32,
                (3, Value::Fixed32(v)) => p.service = v,
                (4, Value::Fixed32(v)) => p.method = v,
                (5, Value::Bytes(v)) => p.payload = v.to_vec(),
                (6, Value::Varint(v)) => p.status = v as u32,
                (7, Value::Varint(v)) => p.call = v as u32,
                _ => {}
            }
        }
        Some(p)
    }
}

/// The frame of a request on `channel`
fn request(channel: u32, method: u32, payload: Vec<u8>, call: u32) -> Vec<u8> {
    let packet = Packet { kind: REQUEST, channel, service: SERVICE_ID, method, payload, status: 0, call };
    let address = CHANNELS.iter().find(|c| c.0 == channel).map_or(0, |&(_, from, to)| address(from, to));
    frame(address, &packet.encode())
}

fn read_setting(channel: u32, setting: u32, call: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    put_varint_field(&mut payload, 4, setting.into());
    request(channel, READ_SETTING, payload, call)
}

/// A WriteSetting of `value`, a setting value (one field, numbered as
/// the setting)
fn write_setting(channel: u32, value: &[u8], call: u32) -> Vec<u8> {
    let mut payload = Vec::new();
    put_bytes_field(&mut payload, 4, value);
    request(channel, WRITE_SETTING, payload, call)
}

fn write_noise(channel: u32, mode: NoiseMode, call: u32) -> Vec<u8> {
    let mut value = Vec::new();
    put_varint_field(&mut value, SETTING_NOISE, noise_value(mode).into());
    write_setting(channel, &value, call)
}

fn write_multipoint(channel: u32, on: bool, call: u32) -> Vec<u8> {
    let mut value = Vec::new();
    put_varint_field(&mut value, SETTING_MULTIPOINT, on.into());
    write_setting(channel, &value, call)
}

/// The equalizer's gains (tenths of a dB) as floats in dB, fields 1 to 5.
/// Every band is written, zeros included, so that no band is left to how
/// the earbuds treat a missing field.
fn write_eq(channel: u32, gains: &[i16; EQ_BANDS], call: u32) -> Vec<u8> {
    let mut bands = Vec::new();
    for (field, &g) in (1u32..).zip(gains) {
        put_tag(&mut bands, field, 5);
        bands.extend((f32::from(g) / 10.0).to_le_bytes());
    }
    let mut value = Vec::new();
    put_bytes_field(&mut value, SETTING_EQ, &bands);
    write_setting(channel, &value, call)
}

/// The equalizer shown for `gains`
fn eq_status(gains: [i16; EQ_BANDS]) -> EqStatus {
    EqStatus { presets: Vec::new(), preset: None, bands: vec![EQ_BAND; EQ_BANDS], gains: gains.to_vec() }
}

fn noise_value(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Off => 1,
        NoiseMode::NoiseCancellation => 2,
        NoiseMode::Transparency => 3,
        NoiseMode::Adaptive => 4,
    }
}

fn noise_mode(value: u64) -> Option<NoiseMode> {
    match value {
        1 => Some(NoiseMode::Off),
        2 => Some(NoiseMode::NoiseCancellation),
        3 => Some(NoiseMode::Transparency),
        4 => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

/// A setting's value, from a read answer or a settings-change item (the
/// value in field 4; its field number is the setting)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Noise(NoiseMode),
    /// A listening mode value not known here
    NoiseUnknown(u64),
    /// Whether the gesture's cycle has Adaptive
    Loop {
        adaptive: bool,
    },
    Multipoint(bool),
    /// The equalizer's gains, tenths of a dB
    Eq([i16; EQ_BANDS]),
    Other,
}

impl Setting {
    /// Its setting number; None: one not read here
    fn id(self) -> Option<u32> {
        match self {
            Setting::Noise(_) | Setting::NoiseUnknown(_) => Some(SETTING_NOISE),
            Setting::Loop { .. } => Some(SETTING_LOOP),
            Setting::Multipoint(_) => Some(SETTING_MULTIPOINT),
            Setting::Eq(_) => Some(SETTING_EQ),
            Setting::Other => None,
        }
    }
}

fn setting(payload: &[u8]) -> Option<Setting> {
    let value = sub(&fields(payload)?, 4)?;
    let value = fields(&value)?;
    if let Some(v) = varint_field(&value, SETTING_NOISE) {
        return Some(noise_mode(v).map_or(Setting::NoiseUnknown(v), Setting::Noise));
    }
    if let Some(cycle) = sub(&value, SETTING_LOOP) {
        let cycle = fields(&cycle)?;
        return Some(Setting::Loop { adaptive: varint_field(&cycle, 4).is_some_and(|v| v != 0) });
    }
    if let Some(v) = varint_field(&value, SETTING_MULTIPOINT) {
        return Some(Setting::Multipoint(v != 0));
    }
    if let Some(bands) = sub(&value, SETTING_EQ) {
        // A band left out is 0 dB
        let mut gains = [0i16; EQ_BANDS];
        for (field, v) in fields(&bands)? {
            if let (Value::Fixed32(bits), Some(g)) = (v, gains.get_mut((field as usize).wrapping_sub(1))) {
                let db = f32::from_bits(bits);
                if !db.is_finite() {
                    return None;
                }
                *g = ((db * 10.0).round() as i16).clamp(EQ_BAND.min, EQ_BAND.max);
            }
        }
        return Some(Setting::Eq(gains));
    }
    Some(Setting::Other)
}

/// The batteries in a runtime info item: case, left, right. None: the
/// item has none.
fn batteries(payload: &[u8]) -> Option<[Option<BudBattery>; 3]> {
    let raw = sub(&fields(payload)?, 6)?;
    let battery = fields(&raw)?;
    let one = |field: u32| -> Option<BudBattery> {
        let raw = sub(&battery, field)?;
        let cell = fields(&raw)?;
        let percent = u8::try_from(varint_field(&cell, 1)?).ok().filter(|&p| p <= 100)?;
        Some(BudBattery { percent, charging: varint_field(&cell, 2) == Some(2) })
    };
    Some([one(1), one(2), one(3)])
}

/// What a call id stands for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Call {
    Write(NoiseMode),
    /// A write of multipoint or the equalizer: read back once answered
    WriteSetting(u32),
    /// A read of this setting after a write
    ReadBack(u32),
}

/// A mode asked for and not yet confirmed
#[derive(Debug, Clone, Copy)]
struct Asked {
    mode: NoiseMode,
    call: u32,
    until: Instant,
}

/// The Pixel Buds' side of [`super::control`]
struct Pixel {
    frames: Frames,
    /// The channel that answered the probe
    channel: Option<u32>,
    probes: u32,
    probe_until: Option<Instant>,
    /// The mode read answered: the earbuds have noise control
    has_noise: bool,
    reads: u32,
    read_until: Option<Instant>,
    adaptive: bool,
    /// Modes refused twice: no longer offered
    refused: Vec<NoiseMode>,
    /// Modes refused once
    refused_once: Vec<NoiseMode>,
    asked: Option<Asked>,
    calls: Vec<(u32, Call)>,
    next_call: u32,
    /// Watching another app: its frames to the earbuds (the earbuds' own
    /// go through `frames`), and its calls still open
    app_frames: Frames,
    app_calls: Vec<AppCall>,
    /// Pauses taken after the probe or the mode read went unanswered
    /// ([`SETTLE_AGAIN`])
    rounds: u8,
    /// When the probe or the mode read is sent again
    again: Option<Instant>,
    /// The earbuds reported something besides the mode (batteries,
    /// multipoint, the equalizer): the channel is of use without it
    other: bool,
    /// Nothing answers through every pause: the session closes the channel
    wrong_place: bool,
}

/// A call another app made, by channel and call id
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct AppCall {
    channel: u32,
    call: u32,
    method: u32,
    /// The setting a ReadSetting asked for
    setting: Option<u64>,
}

/// Open calls of another app kept at most (a subscription stays open)
const MAX_APP_CALLS: usize = 32;

impl Pixel {
    fn new() -> Pixel {
        Pixel {
            app_frames: Frames::default(),
            app_calls: Vec::new(),
            frames: Frames::default(),
            channel: None,
            probes: 0,
            probe_until: None,
            has_noise: false,
            reads: 0,
            read_until: None,
            adaptive: false,
            refused: Vec::new(),
            refused_once: Vec::new(),
            asked: None,
            calls: Vec::new(),
            next_call: FIRST_CALL,
            rounds: 0,
            again: None,
            other: false,
            wrong_place: false,
        }
    }

    /// The probe or the mode read went unanswered through its tries: a
    /// pause before it is sent again, or, once the pauses ran out, false
    fn pause(&mut self, what: &str, now: Instant) -> bool {
        let Some(&pause) = SETTLE_AGAIN.get(usize::from(self.rounds)) else { return false };
        self.rounds += 1;
        tracing::info!("{NAME}: no answer to the {what} yet, asking again in {} s", pause.as_secs());
        self.again = Some(now + pause);
        true
    }

    fn probe(&mut self, now: Instant, out: &mut Out) {
        self.probes += 1;
        self.probe_until = Some(now + PROBE_TIMEOUT);
        for &(channel, ..) in &CHANNELS {
            out.send(request(channel, GET_SOFTWARE_INFO, Vec::new(), PROBE_CALL));
        }
    }

    fn read_noise(&mut self, channel: u32, now: Instant, out: &mut Out) {
        self.reads += 1;
        self.read_until = Some(now + READ_TIMEOUT);
        out.send(read_setting(channel, SETTING_NOISE, READ_NOISE_CALL));
    }

    fn call_id(&mut self, call: Call) -> u32 {
        let id = self.next_call;
        self.next_call = self.next_call.wrapping_add(1).max(FIRST_CALL);
        self.calls.push((id, call));
        if self.calls.len() > 16 {
            self.calls.remove(0);
        }
        id
    }

    fn modes(&self, out: &mut Out) {
        let mut modes = Vec::new();
        if self.has_noise {
            modes.extend([NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
            if self.adaptive {
                modes.push(NoiseMode::Adaptive);
            }
            modes.retain(|m| !self.refused.contains(m));
        }
        out.status.noise_modes = modes;
    }

    /// The mode in force, as reported; None: a value not known here (the
    /// modes are offered all the same)
    fn noise_now(&mut self, mode: Option<NoiseMode>, out: &mut Out) {
        self.has_noise = true;
        self.read_until = None;
        self.again = None;
        if let Some(mode) = mode {
            self.adaptive |= mode == NoiseMode::Adaptive;
            self.refused.retain(|&m| m != mode);
            self.refused_once.retain(|&m| m != mode);
        }
        if self.asked.is_some_and(|a| Some(a.mode) == mode) {
            self.asked = None;
        }
        out.status.noise = mode;
        self.modes(out);
    }

    /// A setting's value the earbuds reported
    fn setting_now(&mut self, s: Setting, out: &mut Out) {
        match s {
            Setting::Noise(mode) => self.noise_now(Some(mode), out),
            Setting::NoiseUnknown(v) => {
                tracing::info!("{NAME}: listening mode value {v} is not one of ours");
                self.noise_now(None, out);
            }
            Setting::Loop { adaptive } => {
                self.adaptive |= adaptive;
                self.modes(out);
            }
            Setting::Multipoint(on) => {
                self.other = true;
                out.status.multipoint = Some(on);
            }
            Setting::Eq(gains) => {
                self.other = true;
                out.status.eq = Some(eq_status(gains));
            }
            Setting::Other => {}
        }
    }

    /// A write of multipoint or the equalizer, `value` being its setting value
    fn write(&mut self, setting: u32, value: impl FnOnce(u32, u32) -> Vec<u8>, out: &mut Out) {
        let Some(channel) = self.channel else { return };
        let id = self.call_id(Call::WriteSetting(setting));
        out.send(value(channel, id));
    }

    fn packet(&mut self, p: Packet, out: &mut Out) {
        if p.service != SERVICE_ID && p.service != 0 {
            return;
        }
        let Some(channel) = self.channel else {
            if p.call == PROBE_CALL && p.kind == RESPONSE && p.status == OK && CHANNELS.iter().any(|c| c.0 == p.channel)
            {
                tracing::info!("{NAME}: control answers on channel {}", p.channel);
                self.channel = Some(p.channel);
                self.probe_until = None;
                self.again = None;
                let now = Instant::now();
                self.read_noise(p.channel, now, out);
                out.send(read_setting(p.channel, SETTING_LOOP, READ_LOOP_CALL));
                out.send(request(p.channel, SUBSCRIBE_SETTINGS, Vec::new(), SETTINGS_CALL));
                out.send(request(p.channel, SUBSCRIBE_RUNTIME_INFO, Vec::new(), RUNTIME_CALL));
                out.send(read_setting(p.channel, SETTING_MULTIPOINT, READ_MULTIPOINT_CALL));
                out.send(read_setting(p.channel, SETTING_EQ, READ_EQ_CALL));
            }
            return;
        };
        if p.channel != channel {
            return;
        }
        match (p.kind, p.call) {
            (SERVER_STREAM, SETTINGS_CALL)
            | (RESPONSE, READ_NOISE_CALL | READ_LOOP_CALL | READ_MULTIPOINT_CALL | READ_EQ_CALL)
                if p.status == OK =>
            {
                // A read answers with the setting it asked for only
                let asked = match p.call {
                    READ_NOISE_CALL => Some(SETTING_NOISE),
                    READ_LOOP_CALL => Some(SETTING_LOOP),
                    READ_MULTIPOINT_CALL => Some(SETTING_MULTIPOINT),
                    READ_EQ_CALL => Some(SETTING_EQ),
                    _ => None,
                };
                if let Some(s) = setting(&p.payload).filter(|s| asked.is_none() || s.id() == asked) {
                    self.setting_now(s, out);
                }
            }
            (SERVER_STREAM, RUNTIME_CALL) => {
                if let Some([case, left, right]) = batteries(&p.payload) {
                    self.other = true;
                    out.status.case = case;
                    out.status.left = left;
                    out.status.right = right;
                }
            }
            (SERVER_STREAM, PROBE_CALL | READ_NOISE_CALL | READ_LOOP_CALL | READ_MULTIPOINT_CALL | READ_EQ_CALL) => {}
            (SERVER_STREAM, call) if !self.calls.iter().any(|c| c.0 == call) => {
                // A stream we did not ask for: the earbuds are told so
                let error = Packet { kind: CLIENT_ERROR, status: FAILED_PRECONDITION, payload: Vec::new(), ..p };
                out.send(frame(
                    CHANNELS.iter().find(|c| c.0 == channel).map_or(0, |&(_, f, t)| address(f, t)),
                    &error.encode(),
                ));
            }
            (RESPONSE | SERVER_ERROR, READ_NOISE_CALL) => {
                tracing::info!("{NAME}: listening mode not read (status {})", p.status);
            }
            (RESPONSE | SERVER_ERROR, READ_MULTIPOINT_CALL) => {
                tracing::info!("{NAME}: multipoint not read (status {}), not offered", p.status);
            }
            (RESPONSE | SERVER_ERROR, READ_EQ_CALL) => {
                tracing::info!("{NAME}: equalizer not read (status {}), not offered", p.status);
            }
            (RESPONSE | SERVER_ERROR, call) => self.answer(channel, call, &p, out),
            _ => {}
        }
    }

    /// The answer to a write or a read-back
    fn answer(&mut self, channel: u32, call: u32, p: &Packet, out: &mut Out) {
        let Some(i) = self.calls.iter().position(|c| c.0 == call) else { return };
        let (_, what) = self.calls.remove(i);
        let current = self.asked.is_some_and(|a| a.call == call);
        match what {
            Call::Write(mode) if p.kind == RESPONSE && p.status == OK => {
                if current {
                    let id = self.call_id(Call::ReadBack(SETTING_NOISE));
                    self.asked = Some(Asked { mode, call: id, until: Instant::now() + WRITE_TIMEOUT });
                    out.send(read_setting(channel, SETTING_NOISE, id));
                }
            }
            // Still offered after a first refusal, which may be of the
            // moment; no longer after a second
            Call::Write(mode) => {
                if current {
                    self.asked = None;
                }
                if !self.refused_once.contains(&mode) {
                    tracing::info!("{NAME}: {mode:?} refused (status {})", p.status);
                    self.refused_once.push(mode);
                } else {
                    tracing::info!("{NAME}: {mode:?} refused again (status {}), no longer offered", p.status);
                    if !self.refused.contains(&mode) {
                        self.refused.push(mode);
                    }
                    self.modes(out);
                }
            }
            Call::WriteSetting(id) if p.kind == RESPONSE && p.status == OK => {
                let call = self.call_id(Call::ReadBack(id));
                out.send(read_setting(channel, id, call));
            }
            Call::WriteSetting(id) => {
                tracing::info!("{NAME}: setting {id} refused (status {})", p.status);
            }
            Call::ReadBack(id) => {
                if current {
                    self.asked = None;
                }
                if p.kind == RESPONSE
                    && p.status == OK
                    && let Some(s) = setting(&p.payload).filter(|s| s.id() == Some(id))
                {
                    self.setting_now(s, out);
                }
            }
        }
    }

    /// A call another app sent the earbuds: kept to read their answer
    fn app_request(&mut self, p: Packet) {
        if p.service != SERVICE_ID {
            return;
        }
        let key = |c: &AppCall| c.channel == p.channel && c.call == p.call;
        match p.kind {
            REQUEST => {
                let setting =
                    (p.method == READ_SETTING).then(|| fields(&p.payload).and_then(|f| varint_field(&f, 4))).flatten();
                self.app_calls.retain(|c| !key(c));
                self.app_calls.push(AppCall { channel: p.channel, call: p.call, method: p.method, setting });
                if self.app_calls.len() > MAX_APP_CALLS {
                    self.app_calls.remove(0);
                }
            }
            // A subscription cancelled
            CLIENT_ERROR => self.app_calls.retain(|c| !key(c)),
            _ => {}
        }
    }

    /// What the earbuds sent another app, read against the app's calls
    fn app_answer(&mut self, p: Packet, out: &mut Out) {
        if p.service != SERVICE_ID && p.service != 0 {
            return;
        }
        let Some(i) = self.app_calls.iter().position(|c| c.channel == p.channel && c.call == p.call) else {
            return;
        };
        let call = self.app_calls[i];
        if p.method != 0 && p.method != call.method {
            return;
        }
        match p.kind {
            RESPONSE | SERVER_ERROR => {
                self.app_calls.remove(i);
            }
            SERVER_STREAM => {}
            _ => return,
        }
        if p.status != OK {
            return;
        }
        let shown = |s: Setting, out: &mut Out| match s {
            Setting::Noise(mode) => out.status.noise = Some(mode),
            Setting::NoiseUnknown(_) => out.status.noise = None,
            Setting::Multipoint(on) => out.status.multipoint = Some(on),
            Setting::Eq(gains) => out.status.eq = Some(eq_status(gains)),
            Setting::Loop { .. } | Setting::Other => {}
        };
        match (p.kind, call.method) {
            (RESPONSE, READ_SETTING) => {
                // Only the setting the app asked for
                if let Some(s) = setting(&p.payload).filter(|s| s.id().map(u64::from) == call.setting) {
                    shown(s, out);
                }
            }
            (SERVER_STREAM, SUBSCRIBE_SETTINGS) => {
                if let Some(s) = setting(&p.payload) {
                    shown(s, out);
                }
            }
            (SERVER_STREAM, SUBSCRIBE_RUNTIME_INFO) => {
                if let Some([case, left, right]) = batteries(&p.payload) {
                    out.status.case = case;
                    out.status.left = left;
                    out.status.right = right;
                }
            }
            _ => {}
        }
    }
}

impl Protocol for Pixel {
    fn name(&self) -> &'static str {
        NAME
    }

    fn start(&mut self, out: &mut Out) {
        self.probe(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for message in self.frames.feed(data) {
            if let Some(p) = Packet::decode(&message) {
                self.packet(p, out);
            }
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let Some(channel) = self.channel else { return };
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        let id = self.call_id(Call::Write(mode));
        self.asked = Some(Asked { mode, call: id, until: Instant::now() + WRITE_TIMEOUT });
        out.send(write_noise(channel, mode, id));
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Ok(gains) = <[i16; EQ_BANDS]>::try_from(gains) else { return };
        if out.status.eq.is_none() {
            return;
        }
        self.write(SETTING_EQ, |channel, call| write_eq(channel, &gains, call), out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if out.status.multipoint.is_none() {
            return;
        }
        self.write(SETTING_MULTIPOINT, |channel, call| write_multipoint(channel, on, call), out);
    }

    fn deadline(&self) -> Option<Instant> {
        [self.probe_until, self.read_until, self.asked.map(|a| a.until), self.again].into_iter().flatten().min()
    }

    /// No channel answered the probe through every pause; or the mode read
    /// went unanswered so, and nothing else came on the channel
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.probe_until.is_some_and(|t| t <= now) {
            self.probe_until = None;
            if self.probes < PROBE_TRIES {
                self.probe(now, out);
            } else if !self.pause("probe", now) {
                tracing::info!("{NAME}: no channel answered, no noise control here");
                self.wrong_place = true;
            }
        }
        if self.read_until.is_some_and(|t| t <= now) {
            self.read_until = None;
            match self.channel {
                Some(channel) if self.reads < READ_TRIES => self.read_noise(channel, now, out),
                _ => {
                    if !self.pause("listening mode read", now) {
                        tracing::info!("{NAME}: listening mode never read, no noise control");
                        // Kept open only while it carries something else
                        self.wrong_place = !self.other;
                    }
                }
            }
        }
        if self.again.is_some_and(|t| t <= now) {
            self.again = None;
            // A read only, never a write
            match self.channel {
                None => self.probe(now, out),
                Some(channel) if !self.has_noise => self.read_noise(channel, now, out),
                Some(_) => {}
            }
        }
        if let Some(a) = self.asked.filter(|a| a.until <= now) {
            tracing::info!("{NAME}: {:?} not confirmed", a.mode);
            self.asked = None;
        }
    }

    /// The mode, multipoint and equalizer from the earbuds' answers to the
    /// app's reads and from its settings subscription; the batteries from
    /// its runtime info subscription. A write's answer carries no value:
    /// not used.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if from_earbuds {
            for message in self.frames.feed(data) {
                if let Some(p) = Packet::decode(&message) {
                    self.app_answer(p, out);
                }
            }
        } else {
            for message in self.app_frames.feed(data) {
                if let Some(p) = Packet::decode(&message) {
                    self.app_request(p);
                }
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

    /// The method id: a hash over the name
    fn hash(name: &str) -> u32 {
        let mut h = name.len() as u32;
        let mut k = 65599u32;
        for c in name.bytes() {
            h = h.wrapping_add(k.wrapping_mul(c.into()));
            k = k.wrapping_mul(65599);
        }
        h
    }

    /// A message from the earbuds on channel 18
    fn reply(kind: u32, call: u32, method: u32, payload: &str, status: u32) -> Vec<u8> {
        let p = Packet { kind, channel: 18, service: SERVICE_ID, method, payload: hex(payload), status, call };
        frame(address(PEER_CASE, PEER_A), &p.encode())
    }

    /// A protocol whose channel 18 answered the probe, and what it sent
    fn ready() -> (Pixel, Out) {
        let mut p = Pixel::new();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&reply(RESPONSE, PROBE_CALL, GET_SOFTWARE_INFO, "", OK), &mut out);
        (p, out)
    }

    fn sent(out: &mut Out) -> Vec<Vec<u8>> {
        out.take_sent()
    }

    #[test]
    fn ids_and_checks() {
        assert_eq!(hash("maestro_pw.Maestro"), SERVICE_ID);
        assert_eq!(hash("GetSoftwareInfo"), GET_SOFTWARE_INFO);
        assert_eq!(hash("SubscribeRuntimeInfo"), SUBSCRIBE_RUNTIME_INFO);
        assert_eq!(hash("ReadSetting"), READ_SETTING);
        assert_eq!(hash("WriteSetting"), WRITE_SETTING);
        assert_eq!(hash("SubscribeToSettingsChanges"), SUBSCRIBE_SETTINGS);
        assert_eq!(crc32(b"test test test"), 0x235B_6A02);
        assert_eq!(address_bytes(0), hex("01"));
        assert_eq!(address_bytes(0x7F), hex("FF"));
        assert_eq!(address_bytes(0x80), hex("00 03"));
        assert_eq!(address_bytes(0x1234), hex("68 49"));
        assert_eq!(frame(0x01_0203, &[]), hex("7E 06 08 09 03 8B 3B F7 42 7E"));
        let addresses: Vec<_> = CHANNELS.iter().map(|&(_, f, t)| address_bytes(address(f, t))).collect();
        let want = ["00 2B", "00 3B", "00 4B", "80 2D", "80 3D", "80 4D"];
        assert_eq!(addresses, want.map(hex));
    }

    #[test]
    fn frames_sent() {
        assert_eq!(
            Packet {
                channel: 18,
                service: SERVICE_ID,
                method: GET_SOFTWARE_INFO,
                call: PROBE_CALL,
                ..Packet::default()
            }
            .encode(),
            hex("10 12 1D EA 71 DE 7E 25 44 FA 99 71 38 FF FF FF FF 0F")
        );
        assert_eq!(
            request(18, GET_SOFTWARE_INFO, Vec::new(), PROBE_CALL),
            hex("7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 44 FA 99 71 38 FF FF FF FF 0F C8 5E 0D 12 7E")
        );
        assert_eq!(
            request(18, SUBSCRIBE_RUNTIME_INFO, Vec::new(), RUNTIME_CALL),
            hex("7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 90 82 1E E6 38 01 3E E7 D2 3A 7E")
        );
        assert_eq!(
            read_setting(18, SETTING_NOISE, READ_NOISE_CALL),
            hex("7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 51 AE D0 AE 2A 02 20 0D 38 02 4D AA AA 5B 7E")
        );
        assert_eq!(
            write_noise(18, NoiseMode::NoiseCancellation, 100),
            hex("7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 1D 9A 8C 9E 2A 04 22 02 68 02 38 64 E8 43 CB 28 7E")
        );
    }

    #[test]
    fn frames_received() {
        let one = request(18, GET_SOFTWARE_INFO, Vec::new(), PROBE_CALL);
        let two = read_setting(18, SETTING_NOISE, READ_NOISE_CALL);
        let mut f = Frames::default();
        // In pieces, then two at once
        assert!(f.feed(&one[..5]).is_empty());
        assert_eq!(f.feed(&one[5..]).len(), 1);
        let both = [one.clone(), two.clone()].concat();
        let got = f.feed(&both);
        assert_eq!(got.len(), 2);
        assert_eq!(Packet::decode(&got[1]).unwrap().call, READ_NOISE_CALL);
        // A broken CRC is dropped, the next frame still read
        let mut bad = one.clone();
        let n = bad.len();
        bad[n - 2] ^= 1;
        assert_eq!(f.feed(&[bad, two].concat()).len(), 1);
    }

    #[test]
    fn answers_parse() {
        assert_eq!(setting(&hex("22 02 68 03")), Some(Setting::Noise(NoiseMode::Transparency)));
        assert_eq!(setting(&hex("22 02 58 01")), Some(Setting::Multipoint(true)));
        assert_eq!(setting(&hex("22 02 58 00")), Some(Setting::Multipoint(false)));
        assert_eq!(setting(&hex("22 02 78 01")), Some(Setting::Other));
        assert_eq!(setting(&hex("22 06 62 04 08 01 10 01")), Some(Setting::Loop { adaptive: false }));
        assert_eq!(setting(&hex("22 08 62 06 08 01 10 01 20 01")), Some(Setting::Loop { adaptive: true }));
        // Battery: left 80 % not charging, right 55 % with no state, no case
        let b = batteries(&hex("32 0A 12 04 08 50 10 01 1A 02 08 37")).unwrap();
        assert_eq!(b[0], None);
        assert_eq!(b[1], Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(b[2], Some(BudBattery { percent: 55, charging: false }));
        let b = batteries(&hex("32 06 1A 04 08 37 10 02")).unwrap();
        assert_eq!(b[2], Some(BudBattery { percent: 55, charging: true }));
        assert_eq!(batteries(&hex("3A 02 08 01")), None);
    }

    #[test]
    fn run_by_hand() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let mut p = Pixel::new();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(sent(&mut out).len(), 6);
        // Nothing offered before the mode is read
        p.received(&reply(RESPONSE, PROBE_CALL, GET_SOFTWARE_INFO, "", OK), &mut out);
        assert_eq!(p.channel, Some(18));
        assert_eq!(sent(&mut out).len(), 6);
        assert!(out.status.noise_modes.is_empty());
        // A second channel's answer changes nothing
        p.received(&reply(RESPONSE, PROBE_CALL, GET_SOFTWARE_INFO, "", OK), &mut out);
        assert!(sent(&mut out).is_empty());

        p.received(&reply(RESPONSE, READ_NOISE_CALL, READ_SETTING, "22 02 68 03", OK), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        p.received(&reply(RESPONSE, READ_LOOP_CALL, READ_SETTING, "22 08 62 06 08 01 10 01 20 01", OK), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);

        // A write, answered, then read back
        p.set_noise(Anc, &mut out);
        assert_eq!(sent(&mut out), [write_noise(18, Anc, 100)]);
        p.received(&reply(RESPONSE, 100, WRITE_SETTING, "", OK), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(sent(&mut out), [read_setting(18, SETTING_NOISE, 101)]);
        p.received(&reply(RESPONSE, 101, READ_SETTING, "22 02 68 02", OK), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(p.asked.is_none());

        // A refused write: still offered (was: dropped at once); refused
        // again, no longer offered. Never sent again by itself.
        p.set_noise(Adaptive, &mut out);
        sent(&mut out);
        p.received(&reply(SERVER_ERROR, 102, WRITE_SETTING, "", FAILED_PRECONDITION), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert!(sent(&mut out).is_empty());
        p.set_noise(Adaptive, &mut out);
        sent(&mut out);
        p.received(&reply(SERVER_ERROR, 103, WRITE_SETTING, "", FAILED_PRECONDITION), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);

        // Changed on the earbuds, with the battery in the same piece
        let change = reply(SERVER_STREAM, SETTINGS_CALL, SUBSCRIBE_SETTINGS, "22 02 68 01", OK);
        let battery = reply(SERVER_STREAM, RUNTIME_CALL, SUBSCRIBE_RUNTIME_INFO, "32 06 12 04 08 50 10 01", OK);
        p.received(&[change, battery].concat(), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(out.status.left, Some(BudBattery { percent: 80, charging: false }));

        // A stream not asked for is refused
        p.received(&reply(SERVER_STREAM, 7, 0x1234_5678, "", OK), &mut out);
        let refusal = sent(&mut out);
        assert_eq!(refusal.len(), 1);
        let got = Packet::decode(&Frames::default().feed(&refusal[0])[0]).unwrap();
        assert_eq!((got.kind, got.status, got.call, got.method), (CLIENT_ERROR, FAILED_PRECONDITION, 7, 0x1234_5678));
    }

    /// The equalizer's setting value for +1, -2.5, 0, 0, +6 dB
    const EQ_VALUE: &str = "82 01 0F 0D 00 00 80 3F 15 00 00 20 C0 2D 00 00 C0 40";
    const EQ_GAINS: [i16; EQ_BANDS] = [10, -25, 0, 0, 60];

    /// The payload of a request frame
    fn payload_of(frame: &[u8]) -> Vec<u8> {
        Packet::decode(&Frames::default().feed(frame)[0]).unwrap().payload
    }

    #[test]
    fn eq_and_multipoint_frames() {
        assert_eq!(
            read_setting(18, SETTING_MULTIPOINT, 3),
            hex("7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 51 AE D0 AE 2A 02 20 0B 38 03 69 E6 20 28 7E")
        );
        assert_eq!(
            write_multipoint(18, false, 101),
            hex("7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 1D 9A 8C 9E 2A 04 22 02 58 00 38 65 B1 5F 63 AC 7E")
        );
        assert_eq!(payload_of(&write_multipoint(18, true, 101)), hex("22 02 58 01"));
        assert_eq!(payload_of(&read_setting(18, SETTING_EQ, READ_EQ_CALL)), hex("20 10"));
        // Floats in dB, every band written (zeros included)
        assert_eq!(
            write_eq(18, &[50, 30, 0, 0, 0], 102),
            hex(
                "7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 1D 9A 8C 9E 2A 1E 22 1C 82 01 19 0D 00 00 A0 40 15 00 00 40 40 1D 00 00 00 00 25 00 00 00 00 2D 00 00 00 00 38 66 7A 54 53 7A 7E"
            )
        );
        assert_eq!(
            write_eq(18, &[0; EQ_BANDS], 103),
            hex(
                "7E 00 2B 03 10 12 1D EA 71 DE 7D 5E 25 1D 9A 8C 9E 2A 1E 22 1C 82 01 19 0D 00 00 00 00 15 00 00 00 00 1D 00 00 00 00 25 00 00 00 00 2D 00 00 00 00 38 67 84 EA 74 4C 7E"
            )
        );
    }

    #[test]
    fn eq_parses() {
        assert_eq!(setting(&hex(&format!("22 12 {EQ_VALUE}"))), Some(Setting::Eq(EQ_GAINS)));
        // Every band left out: all at 0 dB
        assert_eq!(setting(&hex("22 03 82 01 00")), Some(Setting::Eq([0; EQ_BANDS])));
        // Out of range: clamped; an unknown band field: ignored
        assert_eq!(setting(&hex("22 0D 82 01 0A 0D 00 00 E0 40 35 00 00 80 3F")), Some(Setting::Eq([60, 0, 0, 0, 0])));
        // Not a number: dropped
        assert_eq!(setting(&hex("22 08 82 01 05 0D 00 00 C0 7F")), None);
        // A gain the float does not hit exactly still rounds right
        let mut value = vec![0x0D];
        value.extend(0.3f32.to_le_bytes());
        let mut sv = Vec::new();
        put_bytes_field(&mut sv, SETTING_EQ, &value);
        let mut payload = Vec::new();
        put_bytes_field(&mut payload, 4, &sv);
        assert_eq!(setting(&payload), Some(Setting::Eq([3, 0, 0, 0, 0])));
    }

    #[test]
    fn eq_and_multipoint_run() {
        let (mut p, mut out) = ready();
        let start = sent(&mut out);
        assert_eq!(start[start.len() - 2], read_setting(18, SETTING_MULTIPOINT, READ_MULTIPOINT_CALL));
        assert_eq!(start[start.len() - 1], read_setting(18, SETTING_EQ, READ_EQ_CALL));
        // Not offered before read: nothing sent
        p.set_multipoint(false, &mut out);
        p.set_eq_gains(&EQ_GAINS, &mut out);
        assert!(sent(&mut out).is_empty());
        assert_eq!((out.status.multipoint, out.status.eq.clone()), (None, None));

        // An answer to another setting than the one read: not taken
        p.received(&reply(RESPONSE, READ_MULTIPOINT_CALL, READ_SETTING, "22 02 68 03", OK), &mut out);
        assert_eq!(out.status.noise, None);
        p.received(&reply(RESPONSE, READ_MULTIPOINT_CALL, READ_SETTING, "22 02 58 01", OK), &mut out);
        p.received(&reply(RESPONSE, READ_EQ_CALL, READ_SETTING, "22 03 82 01 00", OK), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        let eq = out.status.eq.clone().unwrap();
        assert!(eq.presets.is_empty() && eq.preset.is_none());
        assert_eq!(eq.bands, vec![EQ_BAND; EQ_BANDS]);
        assert_eq!(eq.gains, vec![0; EQ_BANDS]);

        // Multipoint off: shown only after the read-back
        p.set_multipoint(false, &mut out);
        assert_eq!(sent(&mut out), [write_multipoint(18, false, 100)]);
        p.received(&reply(RESPONSE, 100, WRITE_SETTING, "", OK), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(sent(&mut out), [read_setting(18, SETTING_MULTIPOINT, 101)]);
        p.received(&reply(RESPONSE, 101, READ_SETTING, "22 02 58 00", OK), &mut out);
        assert_eq!(out.status.multipoint, Some(false));

        // The equalizer, the same way
        p.set_eq_gains(&EQ_GAINS, &mut out);
        assert_eq!(sent(&mut out), [write_eq(18, &EQ_GAINS, 102)]);
        p.received(&reply(RESPONSE, 102, WRITE_SETTING, "", OK), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, vec![0; EQ_BANDS]);
        assert_eq!(sent(&mut out), [read_setting(18, SETTING_EQ, 103)]);
        p.received(&reply(RESPONSE, 103, READ_SETTING, &format!("22 12 {EQ_VALUE}"), OK), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, EQ_GAINS);

        // A refused write: nothing read back, nothing changed
        p.set_eq_gains(&[0; EQ_BANDS], &mut out);
        sent(&mut out);
        p.received(&reply(SERVER_ERROR, 104, WRITE_SETTING, "", FAILED_PRECONDITION), &mut out);
        assert!(sent(&mut out).is_empty());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, EQ_GAINS);
        // Not one gain per band: not sent
        p.set_eq_gains(&[0; 4], &mut out);
        assert!(sent(&mut out).is_empty());

        // Changed elsewhere: the settings subscription tells
        let multipoint = reply(SERVER_STREAM, SETTINGS_CALL, SUBSCRIBE_SETTINGS, "22 02 58 01", OK);
        let eq = reply(SERVER_STREAM, SETTINGS_CALL, SUBSCRIBE_SETTINGS, "22 03 82 01 00", OK);
        p.received(&[multipoint, eq].concat(), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.status.eq.as_ref().unwrap().gains, vec![0; EQ_BANDS]);
    }

    #[test]
    fn eq_and_multipoint_not_there() {
        // Reads refused (a model without them): neither offered
        let (mut p, mut out) = ready();
        sent(&mut out);
        p.received(&reply(SERVER_ERROR, READ_MULTIPOINT_CALL, READ_SETTING, "", 2), &mut out);
        p.received(&reply(RESPONSE, READ_EQ_CALL, READ_SETTING, "", 2), &mut out);
        p.set_multipoint(true, &mut out);
        p.set_eq_gains(&EQ_GAINS, &mut out);
        assert!(sent(&mut out).is_empty());
        assert_eq!(out.status, ipc::BudsStatus::default());
    }

    #[test]
    fn observe_eq_and_multipoint() {
        let mut p = Pixel::new();
        let mut out = Out::default();
        let app = [read_setting(19, SETTING_MULTIPOINT, 3), read_setting(19, SETTING_EQ, 6)].concat();
        let earbuds = [
            buds(19, RESPONSE, 3, READ_SETTING, "22 02 58 01"),
            buds(19, RESPONSE, 6, READ_SETTING, &format!("22 12 {EQ_VALUE}")),
        ]
        .concat();
        watch(&mut p, &mut out, &app, &earbuds);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.status.eq.as_ref().unwrap().gains, EQ_GAINS);
        // The app's write and its bare answer: not shown
        watch(&mut p, &mut out, &write_multipoint(19, false, 100), &buds(19, RESPONSE, 100, WRITE_SETTING, ""));
        assert_eq!(out.status.multipoint, Some(true));
        // A read answered with another setting: not taken
        watch(&mut p, &mut out, &read_setting(19, SETTING_EQ, 7), &buds(19, RESPONSE, 7, READ_SETTING, "22 02 58 00"));
        assert_eq!(out.status.multipoint, Some(true));
        // The settings subscription
        watch(&mut p, &mut out, &request(19, SUBSCRIBE_SETTINGS, Vec::new(), 4), &[]);
        watch(&mut p, &mut out, &[], &buds(19, SERVER_STREAM, 4, SUBSCRIBE_SETTINGS, "22 02 58 00"));
        assert_eq!(out.status.multipoint, Some(false));

        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        assert_eq!(w.feed(&read_setting(18, SETTING_EQ, 6), false), None);
        let status = w.feed(&buds(18, RESPONSE, 6, READ_SETTING, "22 03 82 01 00"), true).unwrap();
        assert!(status.read_only && status.eq.is_some() && status.noise.is_none());
    }

    /// A message from the earbuds on `channel`
    fn buds(channel: u32, kind: u32, call: u32, method: u32, payload: &str) -> Vec<u8> {
        let p = Packet { kind, channel, service: SERVICE_ID, method, payload: hex(payload), status: OK, call };
        let (_, from, to) = CHANNELS.iter().find(|c| c.0 == channel).copied().unwrap();
        frame(address(to, from), &p.encode())
    }

    /// Feeds the app's and the earbuds' bytes in small, interleaved pieces;
    /// the app's go faster, as a request leaves before its answer comes
    fn watch(p: &mut Pixel, out: &mut Out, app: &[u8], earbuds: &[u8]) {
        let (mut a, mut e) = (app.chunks(4), earbuds.chunks(1));
        loop {
            let (x, y) = (a.next(), e.next());
            if x.is_none() && y.is_none() {
                break;
            }
            if let Some(x) = x {
                p.observe(x, false, out);
            }
            if let Some(y) = y {
                p.observe(y, true, out);
            }
        }
        assert!(sent(out).is_empty());
    }

    #[test]
    fn observe_another_app() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let mut p = Pixel::new();
        let mut out = Out::default();
        // The app probes every channel; channel 21 answers
        let probes: Vec<u8> =
            CHANNELS.iter().flat_map(|&(c, ..)| request(c, GET_SOFTWARE_INFO, Vec::new(), PROBE_CALL)).collect();
        watch(&mut p, &mut out, &probes, &buds(21, RESPONSE, PROBE_CALL, GET_SOFTWARE_INFO, ""));
        assert_eq!(out.status, ipc::BudsStatus::default());

        // Its mode read, subscriptions, and the answers to them
        let app = [
            read_setting(21, SETTING_NOISE, 2),
            request(21, SUBSCRIBE_SETTINGS, Vec::new(), 4),
            request(21, SUBSCRIBE_RUNTIME_INFO, Vec::new(), 1),
        ]
        .concat();
        let earbuds = [
            buds(21, RESPONSE, 2, READ_SETTING, "22 02 68 03"),
            buds(21, SERVER_STREAM, 1, SUBSCRIBE_RUNTIME_INFO, "32 06 12 04 08 50 10 01"),
        ]
        .concat();
        watch(&mut p, &mut out, &app, &earbuds);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.left, Some(BudBattery { percent: 80, charging: false }));
        assert!(out.status.noise_modes.is_empty());

        // A write and its bare answer: not enough; the read-back is
        watch(&mut p, &mut out, &write_noise(21, Anc, 100), &buds(21, RESPONSE, 100, WRITE_SETTING, ""));
        assert_eq!(out.status.noise, Some(Transparency));
        watch(
            &mut p,
            &mut out,
            &read_setting(21, SETTING_NOISE, 101),
            &buds(21, RESPONSE, 101, READ_SETTING, "22 02 68 02"),
        );
        assert_eq!(out.status.noise, Some(Anc));

        // Changed on the earbuds: the settings subscription tells
        watch(&mut p, &mut out, &[], &buds(21, SERVER_STREAM, 4, SUBSCRIBE_SETTINGS, "22 02 68 01"));
        assert_eq!(out.status.noise, Some(Off));
        assert!(sent(&mut out).is_empty());
    }

    #[test]
    fn observe_without_context() {
        let mut p = Pixel::new();
        let mut out = Out::default();
        // Answers to calls the app was not seen making
        p.observe(&buds(18, RESPONSE, 2, READ_SETTING, "22 02 68 03"), true, &mut out);
        p.observe(&buds(18, SERVER_STREAM, 4, SUBSCRIBE_SETTINGS, "22 02 68 03"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // On another channel than the call, or for another setting's read
        p.observe(&read_setting(18, SETTING_NOISE, 2), false, &mut out);
        p.observe(&buds(19, RESPONSE, 2, READ_SETTING, "22 02 68 03"), true, &mut out);
        p.observe(&read_setting(19, SETTING_LOOP, 3), false, &mut out);
        p.observe(&buds(19, RESPONSE, 3, READ_SETTING, "22 02 68 03"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // The app's own write is never the mode
        p.observe(&write_noise(18, NoiseMode::Transparency, 100), false, &mut out);
        assert_eq!(out.status.noise, None);
        // A refused read gives nothing; the call is closed
        let refused = Packet {
            kind: SERVER_ERROR,
            channel: 18,
            service: SERVICE_ID,
            method: READ_SETTING,
            payload: hex("22 02 68 03"),
            status: FAILED_PRECONDITION,
            call: 2,
        };
        p.observe(&frame(address(PEER_CASE, PEER_A), &refused.encode()), true, &mut out);
        p.observe(&buds(18, RESPONSE, 2, READ_SETTING, "22 02 68 03"), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
    }

    #[test]
    fn observe_garbage() {
        let mut p = Pixel::new();
        let mut out = Out::default();
        p.observe(&read_setting(18, SETTING_NOISE, 2), false, &mut out);
        // Another service's answer with the same ids, a broken CRC, noise
        let other = Packet {
            kind: RESPONSE,
            channel: 18,
            service: 0x4E4A_BEE7,
            method: READ_SETTING,
            payload: hex("22 02 68 03"),
            status: OK,
            call: 2,
        };
        p.observe(&frame(address(PEER_CASE, PEER_A), &other.encode()), true, &mut out);
        let mut bad = buds(18, RESPONSE, 2, READ_SETTING, "22 02 68 03");
        let n = bad.len();
        bad[n - 3] ^= 0x40;
        p.observe(&bad, true, &mut out);
        let mut x = 0x1234_5678u32;
        let noise: Vec<u8> = (0..5000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                x as u8
            })
            .collect();
        for piece in noise.chunks(97) {
            p.observe(piece, true, &mut out);
            p.observe(piece, false, &mut out);
        }
        assert_eq!(out.status, ipc::BudsStatus::default());
        // Still read once a well-formed answer comes
        p.observe(&[FLAG], true, &mut out);
        p.observe(&buds(18, RESPONSE, 2, READ_SETTING, "22 02 68 02"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn watcher_shows_read_only() {
        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        assert_eq!(w.feed(&read_setting(18, SETTING_NOISE, 2), false), None);
        let status = w.feed(&buds(18, RESPONSE, 2, READ_SETTING, "22 02 68 04"), true).unwrap();
        assert_eq!(status.noise, Some(NoiseMode::Adaptive));
        assert!(status.read_only && status.noise_modes.is_empty());
    }

    #[test]
    fn unanswered() {
        // Was: probed twice, then nothing offered with the channel kept
        // open. Now probed again after each pause, then the session moves on.
        let mut p = Pixel::new();
        let mut out = Out::default();
        p.start(&mut out);
        sent(&mut out);
        let later = Instant::now() + PROBE_TIMEOUT;
        p.timer(later, &mut out);
        assert_eq!(sent(&mut out).len(), 6);
        let mut t = later + PROBE_TIMEOUT;
        for pause in SETTLE_AGAIN {
            p.timer(t, &mut out);
            assert!(sent(&mut out).is_empty());
            assert_eq!(p.deadline(), Some(t + pause));
            assert!(!p.wrong_place());
            t += pause;
            p.timer(t, &mut out);
            assert_eq!(sent(&mut out).len(), 6);
            t += PROBE_TIMEOUT;
        }
        p.timer(t, &mut out);
        assert!(sent(&mut out).is_empty());
        assert!(p.deadline().is_none());
        assert!(p.wrong_place());
        assert!(out.status.noise_modes.is_empty());

        // The mode read never answers: read twice, then again after each
        // pause; nothing else came, so the session moves on
        let (mut p, mut out) = ready();
        sent(&mut out);
        let later = Instant::now() + READ_TIMEOUT;
        p.timer(later, &mut out);
        assert_eq!(sent(&mut out), [read_setting(18, SETTING_NOISE, READ_NOISE_CALL)]);
        let mut t = later + READ_TIMEOUT;
        for pause in SETTLE_AGAIN {
            p.timer(t, &mut out);
            assert!(sent(&mut out).is_empty());
            t += pause;
            p.timer(t, &mut out);
            assert_eq!(sent(&mut out), [read_setting(18, SETTING_NOISE, READ_NOISE_CALL)]);
            t += READ_TIMEOUT;
        }
        p.timer(t, &mut out);
        assert!(sent(&mut out).is_empty());
        assert!(out.status.noise_modes.is_empty());
        assert!(p.wrong_place());

        // The same with batteries coming: the channel stays
        let (mut p, mut out) = ready();
        p.received(
            &reply(SERVER_STREAM, RUNTIME_CALL, SUBSCRIBE_RUNTIME_INFO, "32 06 12 04 08 50 10 01", OK),
            &mut out,
        );
        while let Some(t) = p.deadline() {
            p.timer(t, &mut out);
        }
        assert!(!p.wrong_place());
        assert_eq!(out.status.left.map(|b| b.percent), Some(80));

        // A late probe answer, after a pause began: on to the reads
        let mut p = Pixel::new();
        let mut out = Out::default();
        p.start(&mut out);
        let t = Instant::now() + PROBE_TIMEOUT;
        p.timer(t, &mut out);
        p.timer(t + PROBE_TIMEOUT, &mut out);
        assert!(p.again.is_some());
        sent(&mut out);
        p.received(&reply(RESPONSE, PROBE_CALL, GET_SOFTWARE_INFO, "", OK), &mut out);
        assert!(p.again.is_none());
        assert_eq!(sent(&mut out).len(), 6);
        // The mode read answered after its pause: offered
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        p.timer(t + READ_TIMEOUT, &mut out);
        assert!(p.again.is_some());
        sent(&mut out);
        p.received(&reply(RESPONSE, READ_NOISE_CALL, READ_SETTING, "22 02 68 02", OK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 3);
        assert!(p.again.is_none());
        assert!(!p.wrong_place());

        // A mode value not known: the modes offered, the mode unset
        let (mut p, mut out) = ready();
        assert_eq!(setting(&hex("22 02 68 07")), Some(Setting::NoiseUnknown(7)));
        p.received(&reply(RESPONSE, READ_NOISE_CALL, READ_SETTING, "22 02 68 07", OK), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes.len(), 3);
        assert!(p.read_until.is_none());
        p.received(&reply(SERVER_STREAM, SETTINGS_CALL, SUBSCRIBE_SETTINGS, "22 02 68 03", OK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));

        // A write never answered: the mode shown stays
        let (mut p, mut out) = ready();
        p.received(&reply(RESPONSE, READ_NOISE_CALL, READ_SETTING, "22 02 68 01", OK), &mut out);
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.timer(Instant::now() + WRITE_TIMEOUT, &mut out);
        assert!(p.asked.is_none());
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }
}

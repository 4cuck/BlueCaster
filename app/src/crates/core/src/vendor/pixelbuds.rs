//! Google Pixel Buds: noise control and the battery of each bud and of the
//! case, over the earbuds' own RFCOMM control service ([`super::control`]).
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
//! - the settings subscription reports a mode changed on the earbuds;
//! - the runtime info subscription reports the batteries.
//!
//! Off, noise cancellation and transparency are offered once the mode read
//! answers: every model with this service has them. A mode the earbuds
//! refuse is no longer offered. When the mode read never answers, nothing
//! is offered.
//!
//! While another app controls the earbuds, its calls are only watched: the
//! mode shown comes from the earbuds' answer to a mode read and from the
//! settings subscription, the batteries from the runtime info
//! subscription, each paired with the app's call by channel and call id.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, NoiseMode};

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
const SETTING_LOOP: u32 = 12;
const SETTING_NOISE: u32 = 13;

// Call ids
const PROBE_CALL: u32 = 0xFFFF_FFFF;
const RUNTIME_CALL: u32 = 1;
const READ_NOISE_CALL: u32 = 2;
const READ_LOOP_CALL: u32 = 3;
const SETTINGS_CALL: u32 = 4;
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

fn write_noise(channel: u32, mode: NoiseMode, call: u32) -> Vec<u8> {
    let mut value = Vec::new();
    put_varint_field(&mut value, SETTING_NOISE, noise_value(mode).into());
    let mut payload = Vec::new();
    put_bytes_field(&mut payload, 4, &value);
    request(channel, WRITE_SETTING, payload, call)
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
    /// Whether the gesture's cycle has Adaptive
    Loop {
        adaptive: bool,
    },
    Other,
}

fn setting(payload: &[u8]) -> Option<Setting> {
    let value = sub(&fields(payload)?, 4)?;
    let value = fields(&value)?;
    if let Some(v) = varint_field(&value, SETTING_NOISE) {
        return noise_mode(v).map(Setting::Noise);
    }
    if let Some(cycle) = sub(&value, SETTING_LOOP) {
        let cycle = fields(&cycle)?;
        return Some(Setting::Loop { adaptive: varint_field(&cycle, 4).is_some_and(|v| v != 0) });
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
    ReadBack,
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
    refused: Vec<NoiseMode>,
    asked: Option<Asked>,
    calls: Vec<(u32, Call)>,
    next_call: u32,
    /// Watching another app: its frames to the earbuds (the earbuds' own
    /// go through `frames`), and its calls still open
    app_frames: Frames,
    app_calls: Vec<AppCall>,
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
            asked: None,
            calls: Vec::new(),
            next_call: FIRST_CALL,
        }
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

    fn noise_now(&mut self, mode: NoiseMode, out: &mut Out) {
        self.has_noise = true;
        self.read_until = None;
        self.adaptive |= mode == NoiseMode::Adaptive;
        self.refused.retain(|&m| m != mode);
        if self.asked.is_some_and(|a| a.mode == mode) {
            self.asked = None;
        }
        out.status.noise = Some(mode);
        self.modes(out);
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
                let now = Instant::now();
                self.read_noise(p.channel, now, out);
                out.send(read_setting(p.channel, SETTING_LOOP, READ_LOOP_CALL));
                out.send(request(p.channel, SUBSCRIBE_SETTINGS, Vec::new(), SETTINGS_CALL));
                out.send(request(p.channel, SUBSCRIBE_RUNTIME_INFO, Vec::new(), RUNTIME_CALL));
            }
            return;
        };
        if p.channel != channel {
            return;
        }
        match (p.kind, p.call) {
            (SERVER_STREAM, SETTINGS_CALL) | (RESPONSE, READ_NOISE_CALL | READ_LOOP_CALL) if p.status == OK => {
                match setting(&p.payload) {
                    Some(Setting::Noise(mode)) => self.noise_now(mode, out),
                    Some(Setting::Loop { adaptive }) => {
                        self.adaptive |= adaptive;
                        self.modes(out);
                    }
                    _ => {}
                }
            }
            (SERVER_STREAM, RUNTIME_CALL) => {
                if let Some([case, left, right]) = batteries(&p.payload) {
                    out.status.case = case;
                    out.status.left = left;
                    out.status.right = right;
                }
            }
            (SERVER_STREAM, PROBE_CALL | READ_NOISE_CALL | READ_LOOP_CALL) => {}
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
                    let id = self.call_id(Call::ReadBack);
                    self.asked = Some(Asked { mode, call: id, until: Instant::now() + WRITE_TIMEOUT });
                    out.send(read_setting(channel, SETTING_NOISE, id));
                }
            }
            Call::Write(mode) => {
                tracing::info!("{NAME}: {mode:?} refused (status {})", p.status);
                if current {
                    self.asked = None;
                }
                if !self.refused.contains(&mode) {
                    self.refused.push(mode);
                }
                self.modes(out);
            }
            Call::ReadBack => {
                if current {
                    self.asked = None;
                }
                if p.kind == RESPONSE
                    && p.status == OK
                    && let Some(Setting::Noise(mode)) = setting(&p.payload)
                {
                    self.noise_now(mode, out);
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
        match (p.kind, call.method) {
            (RESPONSE, READ_SETTING) if call.setting == Some(SETTING_NOISE.into()) => {
                if let Some(Setting::Noise(mode)) = setting(&p.payload) {
                    out.status.noise = Some(mode);
                }
            }
            (SERVER_STREAM, SUBSCRIBE_SETTINGS) => {
                if let Some(Setting::Noise(mode)) = setting(&p.payload) {
                    out.status.noise = Some(mode);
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

    fn deadline(&self) -> Option<Instant> {
        [self.probe_until, self.read_until, self.asked.map(|a| a.until)].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.probe_until.is_some_and(|t| t <= now) {
            self.probe_until = None;
            if self.probes < PROBE_TRIES {
                self.probe(now, out);
            } else {
                tracing::info!("{NAME}: no channel answered, no noise control");
            }
        }
        if self.read_until.is_some_and(|t| t <= now) {
            self.read_until = None;
            match self.channel {
                Some(channel) if self.reads < READ_TRIES => self.read_noise(channel, now, out),
                _ => tracing::info!("{NAME}: listening mode never read, no noise control"),
            }
        }
        if let Some(a) = self.asked.filter(|a| a.until <= now) {
            tracing::info!("{NAME}: {:?} not confirmed", a.mode);
            self.asked = None;
        }
    }

    /// The mode from the earbuds' answers to the app's mode reads and from
    /// its settings subscription; the batteries from its runtime info
    /// subscription. A write's answer carries no mode: not used.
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
        assert_eq!(setting(&hex("22 02 58 01")), Some(Setting::Other));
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
        assert_eq!(sent(&mut out).len(), 4);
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

        // A refused write: the mode is no longer offered
        p.set_noise(Adaptive, &mut out);
        sent(&mut out);
        p.received(&reply(SERVER_ERROR, 102, WRITE_SETTING, "", FAILED_PRECONDITION), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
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
        assert!(status.noise_read_only && status.noise_modes.is_empty());
    }

    #[test]
    fn unanswered() {
        // No channel answers: probed twice, then nothing offered
        let mut p = Pixel::new();
        let mut out = Out::default();
        p.start(&mut out);
        sent(&mut out);
        let later = Instant::now() + PROBE_TIMEOUT;
        p.timer(later, &mut out);
        assert_eq!(sent(&mut out).len(), 6);
        p.timer(later + PROBE_TIMEOUT, &mut out);
        assert!(sent(&mut out).is_empty());
        assert!(p.deadline().is_none());
        assert!(out.status.noise_modes.is_empty());

        // The mode read never answers: read twice, nothing offered
        let (mut p, mut out) = ready();
        sent(&mut out);
        let later = Instant::now() + READ_TIMEOUT;
        p.timer(later, &mut out);
        assert_eq!(sent(&mut out), [read_setting(18, SETTING_NOISE, READ_NOISE_CALL)]);
        p.timer(later + READ_TIMEOUT, &mut out);
        assert!(sent(&mut out).is_empty());
        assert!(out.status.noise_modes.is_empty());

        // A write never answered: the mode shown stays
        let (mut p, mut out) = ready();
        p.received(&reply(RESPONSE, READ_NOISE_CALL, READ_SETTING, "22 02 68 01", OK), &mut out);
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.timer(Instant::now() + WRITE_TIMEOUT, &mut out);
        assert!(p.asked.is_none());
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }
}

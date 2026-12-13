//! Nothing and CMF earbuds offer their hi-res codec, LDAC or LHDC V5 by the
//! model, only while their app's hi-res setting selects it; otherwise they
//! list AAC and SBC. The app sets it over the earbuds' own control service.
//! A profile that asks for one of those codecs sets it the same way
//! ([`super::CodecSwitch`]); earbuds that had another value get it back
//! when the codec did not come of it.
//!
//! The protocol as nada (chukfinley's, MIT) and nadamas (ezvk's, MIT)
//! describe it (THIRD_PARTY_LICENSES.md). A frame is `55 | control (2) |
//! command (2) | length (2) | sequence | payload | CRC (2)`, all little
//! endian. The CRC is CRC-16/MODBUS over everything before it and is there
//! when control bit 0x0020 is set; the host always sends control 0x0160.
//! The earbuds ignore setting writes for the rest of the connection once a
//! frame without the CRC came, so every frame sent carries it. A read
//! (0xCxxx) is answered, a write (0xFxxx) acknowledged, under the command
//! with bit 15 cleared. An acknowledgement means the write was received,
//! not applied.
//!
//! The setting holds 0 (standard codecs), 1 (LHDC) or 2 (LDAC). The earbuds
//! take any value, store it and then close the control channel, and may
//! restart: the codecs they list are fixed when A2DP is set up, so a new
//! connection is due. Which hi-res codec a model has is known for the model
//! codes the earbuds report (never their name); other models are asked
//! anyway, and set back when the codec does not appear. The codec switch
//! never touches their dual connection setting (the hint tells the user).
//!
//! While a stream runs, the same channel carries noise control ([`CONTROL`]),
//! dual connection (multipoint) and each bud's battery. The session starts
//! as the app starts it, then the model, the batteries, the listening mode
//! and dual connection are read. The mode
//! written is the strongest noise cancelling level, adaptive, transparency
//! or off; any level reported counts as noise cancellation. The modes
//! offered are known for a few model codes; other models that report a
//! mode are offered every one, and a mode they do not take goes. Nothing is
//! offered until the earbuds report a mode. A write's acknowledgement only
//! means it arrived, so the mode is read back before it is shown.
//!
//! Dual connection is offered once the earbuds report it, and read back
//! after a write as the mode is. Some models restart to apply it: the
//! channel closes, and the stream and the session connect again. The
//! earbuds' equalizer is not offered.
//!
//! While another app controls the earbuds over a channel of its own, its
//! traffic is only watched ([`Protocol::observe`]): the mode, dual
//! connection and the batteries come from what the earbuds answer or report.
//! A write they take, or a dual connection change they announce, leaves that
//! setting unknown until they report the new value.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudBattery, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The control service (RFCOMM)
pub const SERVICE: &str = "aeac4a03-dff5-498f-843a-34487cf133eb";
const PLACES: [Place; 1] = [Place::Service(SERVICE)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac, CodecKind::LhdcV5], ask, set_back };

const START: u8 = 0x55;
/// The control word the host sends: CRC present, a headset, status 0
const HOST_CONTROL: u16 = 0x0160;
const CONTROL_CRC: u16 = 0x0020;
/// The status in an answer: 0 = accepted
const CONTROL_STATUS: u16 = 0x001F;
/// Start, control, command, length, sequence
const HEADER: usize = 8;
/// Longest payload accepted (more: not a frame)
const MAX_PAYLOAD: usize = 1024;

const VERSION_READ: u16 = 0xC001;
/// The session start the app sends after the version read (no payload)
const ACTIVATE: u16 = 0xF001;
const MODEL_READ: u16 = 0xC01C;
const CODEC_READ: u16 = 0xC029;
const CODEC_WRITE: u16 = 0xF01C;

/// The hi-res codec setting's values
const STANDARD: u8 = 0x00;
const LHDC: u8 = 0x01;
const LDAC: u8 = 0x02;

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// From a write to the channel's close, after which the setting is read again
const WRITE_WAIT: Duration = Duration::from_secs(3);
/// Frames kept unread at most
const MAX_INBOX: usize = 32;

/// CRC-16/MODBUS: polynomial 0x8005 reflected (0xA001), initial 0xFFFF
fn crc16(bytes: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in bytes {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

/// A frame the host sends, with the CRC
fn frame(command: u16, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![START];
    out.extend(HOST_CONTROL.to_le_bytes());
    out.extend(command.to_le_bytes());
    out.extend((payload.len() as u16).to_le_bytes());
    out.push(seq);
    out.extend(payload);
    out.extend(crc16(&out).to_le_bytes());
    out
}

/// The sequence number after `seq`: 1 to 250, never 0
fn next_seq(seq: u8) -> u8 {
    if seq >= 250 { 1 } else { seq + 1 }
}

/// The command an answer or acknowledgement comes under
fn answer_to(command: u16) -> u16 {
    command & 0x7FFF
}

/// A frame received
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    control: u16,
    command: u16,
    seq: u8,
    payload: Vec<u8>,
}

impl Frame {
    fn status(&self) -> u16 {
        self.control & CONTROL_STATUS
    }
}

/// Cuts the bytes received into frames: one may come in pieces, one piece
/// may hold several. Bytes that start no valid frame are skipped.
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == START) else {
                self.buf.clear();
                break;
            };
            self.buf.drain(..start);
            if self.buf.len() < HEADER {
                break;
            }
            let b = &self.buf;
            let control = u16::from_le_bytes([b[1], b[2]]);
            let command = u16::from_le_bytes([b[3], b[4]]);
            let length = usize::from(u16::from_le_bytes([b[5], b[6]]));
            if length > MAX_PAYLOAD {
                self.buf.drain(..1);
                continue;
            }
            let with_crc = control & CONTROL_CRC != 0;
            let total = HEADER + length + if with_crc { 2 } else { 0 };
            if b.len() < total {
                break;
            }
            if with_crc && crc16(&b[..total - 2]) != u16::from_le_bytes([b[total - 2], b[total - 1]]) {
                tracing::debug!("Nothing: a frame of {total} bytes has a wrong CRC");
                self.buf.drain(..1);
                continue;
            }
            out.push(Frame { control, command, seq: b[7], payload: b[HEADER..HEADER + length].to_vec() });
            self.buf.drain(..total);
        }
        out
    }
}

/// The model code: the first two payload bytes, little endian (`55 B1`:
/// B155)
fn model(payload: &[u8]) -> Option<u16> {
    match *payload {
        [a, b, ..] => Some(u16::from_le_bytes([a, b])),
        _ => None,
    }
}

/// The hi-res codecs of the models known, by the code they report; None
/// for the others
fn model_codecs(model: u16) -> Option<&'static [CodecKind]> {
    match model {
        // Ear (2)
        0xB155 => Some(&[CodecKind::LhdcV5]),
        // Ear (2024)
        0xB171 => Some(&[CodecKind::Ldac, CodecKind::LhdcV5]),
        // Ear (a), CMF Buds Pro 2, Headphone (1), Ear (3a)
        0xB162 | 0xB183 | 0xB172 | 0xB170 | 0xB190 => Some(&[CodecKind::Ldac]),
        // Ear (1), Ear (stick), CMF Buds Pro, CMF Buds, Ear (open)
        0xB181 | 0xB157 | 0xB163 | 0xB168 | 0xB174 => Some(&[]),
        _ => None,
    }
}

/// The setting's value that brings a codec
fn value_for(codec: CodecKind) -> Option<u8> {
    match codec {
        CodecKind::Ldac => Some(LDAC),
        CodecKind::LhdcV5 => Some(LHDC),
        _ => None,
    }
}

fn value_name(value: u8) -> &'static str {
    match value {
        STANDARD => "standard",
        LHDC => "LHDC",
        LDAC => "LDAC",
        _ => "not known",
    }
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// The control channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    frames: Frames,
    /// Frames received and not taken yet
    inbox: VecDeque<Frame>,
    /// The sequence number of the last frame sent (1..=250)
    seq: u8,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "Nothing", &PLACES)?;
        Some(Link { channel, frames: Frames::default(), inbox: VecDeque::new(), seq: 0 })
    }

    fn next_seq(&mut self) -> u8 {
        self.seq = next_seq(self.seq);
        self.seq
    }

    /// Reads what comes until `deadline` once
    fn pump(&mut self, deadline: Instant) -> Result<(), Wait> {
        let data = match self.channel.receive(deadline) {
            Received::Data(d) => d,
            Received::Timeout => return Err(Wait::Timeout),
            Received::Closed => return Err(Wait::Closed),
        };
        for f in self.frames.feed(&data) {
            tracing::debug!("Nothing: received {:04X}, {} bytes", f.command, f.payload.len());
            if self.inbox.len() == MAX_INBOX {
                self.inbox.pop_front();
            }
            self.inbox.push_back(f);
        }
        Ok(())
    }

    /// Sends a command and waits for its answer or acknowledgement
    fn request(&mut self, command: u16, payload: &[u8]) -> Result<Frame, Wait> {
        let seq = self.next_seq();
        if !self.channel.send(frame(command, seq, payload)) {
            return Err(Wait::Closed);
        }
        let wanted = answer_to(command);
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        loop {
            if let Some(i) = self.inbox.iter().position(|f| f.command == wanted) {
                return Ok(self.inbox.remove(i).expect("found"));
            }
            self.pump(deadline)?;
        }
    }

    /// A read's payload; a refusal counts as no answer
    fn read(&mut self, command: u16) -> Result<Vec<u8>, Wait> {
        let f = self.request(command, &[])?;
        if f.status() != 0 {
            tracing::info!("Nothing: read {command:04X} refused (status {:02X})", f.status());
            return Err(Wait::Timeout);
        }
        Ok(f.payload)
    }

    /// Whether the channel closes before `deadline`
    fn closes(&mut self, deadline: Instant) -> bool {
        loop {
            match self.pump(deadline) {
                Ok(()) => {}
                Err(Wait::Closed) => return true,
                Err(Wait::Timeout) => return false,
            }
        }
    }

    fn read_codec(&mut self) -> Result<u8, Wait> {
        self.read(CODEC_READ)?.first().copied().ok_or(Wait::Timeout)
    }
}

/// Opens the channel, starts the session as the app does and reads the model
/// and the hi-res codec setting. None: no channel, or no setting reported.
fn connect<'a>(host: &'a BtHost, addr: [u8; 6]) -> Option<(Link<'a>, Option<u16>, u8)> {
    let mut link = Link::open(host, addr)?;
    let model = match link.read(VERSION_READ) {
        Ok(version) => {
            tracing::info!("Nothing: protocol version {:?}", String::from_utf8_lossy(&version[..version.len().min(8)]));
            if link.request(ACTIVATE, &[]) == Err(Wait::Closed) {
                return None;
            }
            match link.read(MODEL_READ) {
                Ok(p) => model(&p),
                Err(Wait::Closed) => return None,
                Err(Wait::Timeout) => None,
            }
        }
        Err(Wait::Closed) => return None,
        // Some earbuds may answer reads without the session start
        Err(Wait::Timeout) => {
            tracing::info!("Nothing: no answer to the protocol version read");
            None
        }
    };
    let value = match link.read_codec() {
        Ok(v) => v,
        Err(_) => {
            tracing::info!("Nothing: no hi-res codec setting reported");
            return None;
        }
    };
    match model {
        Some(m) => tracing::info!("Nothing: model {m:04X}, hi-res codec {} ({value})", value_name(value)),
        None => tracing::info!("Nothing: model not reported, hi-res codec {} ({value})", value_name(value)),
    }
    Some((link, model, value))
}

/// Writes the hi-res codec setting. True when the earbuds took it, also when
/// they close the channel for it.
fn write(link: &mut Link, value: u8) -> bool {
    match link.request(CODEC_WRITE, &[value]) {
        Ok(f) if f.status() != 0 => {
            tracing::info!(
                "Nothing: the earbuds refused hi-res codec {} (status {:02X})",
                value_name(value),
                f.status()
            );
            return false;
        }
        Ok(_) => {}
        Err(Wait::Closed) => {
            tracing::info!("Nothing: the control channel closed at the write");
            return true;
        }
        Err(Wait::Timeout) => tracing::info!("Nothing: the write was not acknowledged"),
    }
    if link.closes(Instant::now() + WRITE_WAIT) {
        tracing::info!("Nothing: hi-res codec set to {}, the earbuds closed the control channel", value_name(value));
        return true;
    }
    match link.read_codec() {
        Ok(v) if v != value => {
            tracing::warn!(
                "Nothing: the earbuds did not take hi-res codec {} (they report {})",
                value_name(value),
                value_name(v)
            );
            false
        }
        Ok(_) => {
            tracing::info!("Nothing: hi-res codec set to {}", value_name(value));
            true
        }
        // Not read back: a new connection tells
        Err(_) => true,
    }
}

/// Asks for the setting that brings `codec` ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    let Some(wanted) = value_for(codec) else { return Asked::Nothing };
    let Some((mut link, model, value)) = connect(host, addr) else { return Asked::Nothing };
    if value == wanted {
        return Asked::AlreadySet;
    }
    if let Some(m) = model
        && let Some(codecs) = model_codecs(m)
        && !codecs.contains(&codec)
    {
        tracing::info!("Nothing: model {m:04X} has no {}, the setting stays as it is", codec.name());
        return Asked::Nothing;
    }
    if write(&mut link, wanted) { Asked::Written(u32::from(value)) } else { Asked::Nothing }
}

/// Sets the value read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Ok(before) = u8::try_from(before) else { return false };
    let Some((mut link, _, value)) = connect(host, addr) else { return false };
    if value == before {
        return false;
    }
    write(&mut link, before)
}

/// Noise control, dual connection and the buds' batteries
/// ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Noise::new()) };

/// Dual connection (multipoint): one byte, 1 on and 0 off
const MULTI_READ: u16 = 0xC027;
const MULTI_WRITE: u16 = 0xF01A;
/// Sent on their own when dual connection changes; read again then
const MULTI_PUSH: u16 = 0xE006;

/// Models whose app asks for a restart to change dual connection
fn restarts_for_multipoint(model: u16) -> bool {
    // Ear (2), CMF Neckband Pro, CMF Buds, CMF Buds Pro 2
    matches!(model, 0xB155 | 0xB164 | 0xB168 | 0xB172)
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Dual connection in a read's answer
fn multipoint_reported(payload: &[u8]) -> Option<bool> {
    match payload.first() {
        Some(0x00) => Some(false),
        Some(0x01) => Some(true),
        _ => None,
    }
}

const BATTERY_READ: u16 = 0xC007;
/// The batteries, sent on their own when they change
const BATTERY_PUSH: u16 = 0xE001;
const NOISE_READ: u16 = 0xC01E;
const NOISE_WRITE: u16 = 0xF00F;
/// The listening mode, sent on their own when it changes on the earbuds
const NOISE_PUSH: u16 = 0xE003;
/// The noise read's payload as the official app sends it; some earbuds may
/// want none
const NOISE_READ_APP: &[u8] = &[0x03];

/// The listening mode's values. Of the three noise cancelling levels the
/// strongest is the one written.
const ANC_HIGH: u8 = 0x01;
const ANC_MID: u8 = 0x02;
const ANC_LOW: u8 = 0x03;
const ADAPTIVE: u8 = 0x04;
const OFF: u8 = 0x05;
const TRANSPARENCY: u8 = 0x07;
/// The mode's group in a noise answer: `group, value, 00` each
const NOISE_GROUP_MODE: u8 = 0x01;

/// Battery places in a battery report
const BATTERY_LEFT: u8 = 0x02;
const BATTERY_RIGHT: u8 = 0x03;
const BATTERY_CASE: u8 = 0x04;
/// Headphones' one battery
const BATTERY_SINGLE: u8 = 0x06;

/// From a mode written to its read-back, and between read-backs (some
/// earbuds report the old mode at first)
const READ_BACK: Duration = Duration::from_secs(1);
const READ_BACK_AGAIN: Duration = Duration::from_secs(2);
const READ_BACKS: u8 = 2;

const ALL_MODES: [NoiseMode; 4] =
    [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive];

/// The listening modes of the models known, by the code they report; None
/// for the others, which are offered every mode until they refuse one
fn model_modes(model: u16) -> Option<&'static [NoiseMode]> {
    match model {
        // Ear (3a)
        0xB190 => Some(&ALL_MODES),
        // Ear (1): no adaptive noise cancelling
        0xB181 => Some(&[NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]),
        // Ear (stick), Ear (open): no noise control
        0xB157 | 0xB174 => Some(&[]),
        _ => None,
    }
}

fn noise_value(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Off => OFF,
        NoiseMode::NoiseCancellation => ANC_HIGH,
        NoiseMode::Transparency => TRANSPARENCY,
        NoiseMode::Adaptive => ADAPTIVE,
    }
}

/// The mode in a noise answer or report; every noise cancelling level is
/// noise cancellation
fn noise_reported(payload: &[u8]) -> Option<NoiseMode> {
    let [_, value, _] = *payload.as_chunks::<3>().0.iter().find(|g| g[0] == NOISE_GROUP_MODE)?;
    match value {
        ANC_HIGH | ANC_MID | ANC_LOW => Some(NoiseMode::NoiseCancellation),
        ADAPTIVE => Some(NoiseMode::Adaptive),
        OFF | 0x00 => Some(NoiseMode::Off),
        TRANSPARENCY | 0xFE => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// A battery report: `count, (place, level) x count`; the level's bit 7 is
/// charging, the rest the percentage
fn batteries(payload: &[u8]) -> Vec<(u8, BudBattery)> {
    let Some((&count, cells)) = payload.split_first() else { return Vec::new() };
    cells
        .as_chunks::<2>()
        .0
        .iter()
        .take(usize::from(count))
        .filter(|&&[_, level]| level & 0x7F <= 100)
        .map(|&[place, level]| (place, BudBattery { percent: level & 0x7F, charging: level & 0x80 != 0 }))
        .collect()
}

/// A command as received: reports may come with bit 15 cleared too
fn received_command(command: u16) -> u16 {
    if command & 0xF000 == 0x6000 { command | 0x8000 } else { command }
}

/// A value asked for, until the earbuds report it or not
struct Pending<T> {
    value: T,
    /// When it is read back next; None while that read runs
    read_at: Option<Instant>,
    reads: u8,
}

impl<T> Pending<T> {
    fn new(value: T) -> Pending<T> {
        Pending { value, read_at: Some(Instant::now() + READ_BACK), reads: 0 }
    }

    /// A read-back ended without the value: true when that was the last
    fn missed(&mut self, now: Instant) -> bool {
        if self.read_at.is_some() {
            return false;
        }
        if self.reads < READ_BACKS {
            self.read_at = Some(now + READ_BACK_AGAIN);
            false
        } else {
            true
        }
    }
}

/// The noise control protocol on one channel ([`Protocol`])
struct Noise {
    frames: Frames,
    seq: u8,
    /// Requests not sent yet: one is sent at a time
    queue: VecDeque<(u16, Vec<u8>)>,
    /// The answer to the request sent, waited for until then
    waiting: Option<(u16, Instant)>,
    model: Option<u16>,
    /// The earbuds reported a listening mode: they have noise control
    heard: bool,
    noise_read: &'static [u8],
    /// Asked for and not taken: not offered again until reported
    refused: Vec<NoiseMode>,
    asked: Option<Pending<NoiseMode>>,
    /// Dual connection asked for
    multi_asked: Option<Pending<bool>>,
}

impl Noise {
    fn new() -> Noise {
        Noise {
            frames: Frames::default(),
            seq: 0,
            queue: VecDeque::new(),
            waiting: None,
            model: None,
            heard: false,
            noise_read: NOISE_READ_APP,
            refused: Vec::new(),
            asked: None,
            multi_asked: None,
        }
    }

    fn push(&mut self, command: u16, payload: &[u8]) {
        self.queue.push_back((command, payload.to_vec()));
    }

    /// Sends the next request once the one before is answered or given up
    fn send_next(&mut self, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        let Some((command, payload)) = self.queue.pop_front() else { return };
        self.seq = next_seq(self.seq);
        out.send(frame(command, self.seq, &payload));
        self.waiting = Some((answer_to(command), Instant::now() + ANSWER_TIMEOUT));
    }

    fn update_modes(&self, out: &mut Out) {
        let base = self.model.and_then(model_modes).unwrap_or(&ALL_MODES);
        out.status.noise_modes = if !self.heard || base.is_empty() {
            Vec::new()
        } else {
            ALL_MODES
                .into_iter()
                .filter(|m| (base.contains(m) || out.status.noise == Some(*m)) && !self.refused.contains(m))
                .collect()
        };
    }

    fn refuse(&mut self, mode: NoiseMode, out: &mut Out) {
        tracing::info!("Nothing: {mode:?} not taken, no longer offered");
        self.asked = None;
        self.refused.push(mode);
        self.update_modes(out);
    }

    fn on_frame(&mut self, f: &Frame, out: &mut Out) {
        let command = received_command(f.command);
        if self.waiting.is_some_and(|(c, _)| c == command) {
            self.waiting = None;
        }
        let accepted = f.status() == 0;
        match command {
            c if c == answer_to(MODEL_READ) && accepted => {
                self.model = model(&f.payload);
                if let Some(m) = self.model {
                    tracing::info!("Nothing: model {m:04X}");
                }
            }
            c if c == answer_to(BATTERY_READ) && accepted => self.on_battery(&f.payload, out),
            BATTERY_PUSH => self.on_battery(&f.payload, out),
            c if c == answer_to(NOISE_READ) && accepted => self.on_noise(&f.payload, true, out),
            NOISE_PUSH => self.on_noise(&f.payload, false, out),
            c if c == answer_to(NOISE_WRITE) && !accepted => {
                if let Some(a) = self.asked.take() {
                    tracing::info!("Nothing: {:?} refused (status {:02X})", a.value, f.status());
                    self.refuse(a.value, out);
                }
            }
            c if c == answer_to(MULTI_READ) && accepted => self.on_multipoint(&f.payload, out),
            // What the report holds is not relied on: read again
            MULTI_PUSH if !self.reading(MULTI_READ) => self.push(MULTI_READ, &[]),
            c if c == answer_to(MULTI_WRITE) && !accepted && self.multi_asked.take().is_some() => {
                tracing::info!("Nothing: dual connection change refused (status {:02X})", f.status());
            }
            _ => {}
        }
    }

    /// Whether `command` is sent and waited for, or waits to be sent
    fn reading(&self, command: u16) -> bool {
        self.waiting.is_some_and(|(c, _)| c == answer_to(command)) || self.queue.iter().any(|(c, _)| *c == command)
    }

    /// Dual connection read
    fn on_multipoint(&mut self, payload: &[u8], out: &mut Out) {
        let Some(on) = multipoint_reported(payload) else { return };
        if out.status.multipoint.is_none() {
            tracing::info!("Nothing: dual connection reported ({})", on_off(on));
        }
        if let Some(a) = self.multi_asked.as_mut() {
            if a.value == on {
                tracing::info!("Nothing: dual connection {} in force", on_off(on));
                self.multi_asked = None;
            } else if a.missed(Instant::now()) {
                tracing::info!("Nothing: dual connection stays {}", on_off(on));
                self.multi_asked = None;
            }
        }
        out.status.multipoint = Some(on);
    }

    fn on_battery(&mut self, payload: &[u8], out: &mut Out) {
        for (place, b) in batteries(payload) {
            match place {
                BATTERY_LEFT => out.status.left = Some(b),
                BATTERY_RIGHT => out.status.right = Some(b),
                BATTERY_CASE => out.status.case = Some(b),
                // Headphones: shown as both sides
                BATTERY_SINGLE => {
                    out.status.left = Some(b);
                    out.status.right = Some(b);
                }
                _ => {}
            }
        }
    }

    /// A mode reported; `read`: as the answer to a read (a read-back)
    fn on_noise(&mut self, payload: &[u8], read: bool, out: &mut Out) {
        let Some(mode) = noise_reported(payload) else { return };
        if !self.heard {
            self.heard = true;
            tracing::info!("Nothing: noise control reported ({mode:?})");
        }
        if let Some(a) = self.asked.as_mut() {
            if a.value == mode {
                tracing::info!("Nothing: {mode:?} in force");
                self.asked = None;
            } else if read && a.missed(Instant::now()) {
                let asked = a.value;
                self.refuse(asked, out);
            }
        }
        self.refused.retain(|m| *m != mode);
        out.status.noise = Some(mode);
        self.update_modes(out);
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "Nothing"
    }

    /// The session start as the app sends it, the model, the batteries, the
    /// listening mode and dual connection, one after another
    fn start(&mut self, out: &mut Out) {
        self.push(VERSION_READ, &[]);
        self.push(ACTIVATE, &[]);
        self.push(MODEL_READ, &[]);
        self.push(BATTERY_READ, &[]);
        self.push(NOISE_READ, self.noise_read);
        self.push(MULTI_READ, &[]);
        self.send_next(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for f in self.frames.feed(data) {
            self.on_frame(&f, out);
        }
        self.send_next(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        // A write not sent yet is replaced
        self.queue.retain(|(c, _)| *c != NOISE_WRITE);
        self.push(NOISE_WRITE, &[0x01, noise_value(mode), 0x00]);
        self.asked = Some(Pending::new(mode));
        self.send_next(out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        self.queue.retain(|(c, _)| *c != MULTI_WRITE);
        if let Some(m) = self.model
            && restarts_for_multipoint(m)
        {
            tracing::info!("Nothing: model {m:04X} restarts to change dual connection");
        }
        self.push(MULTI_WRITE, &[u8::from(on)]);
        self.multi_asked = Some(Pending::new(on));
        self.send_next(out);
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.waiting.map(|(_, t)| t),
            self.asked.as_ref().and_then(|a| a.read_at),
            self.multi_asked.as_ref().and_then(|a| a.read_at),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((command, until)) = self.waiting
            && now >= until
        {
            self.waiting = None;
            tracing::info!("Nothing: no answer to {:04X}", command | 0x8000);
            if command == answer_to(NOISE_READ) {
                if !self.heard && !self.noise_read.is_empty() {
                    // Asked once more as other apps do, without the payload
                    self.noise_read = &[];
                    self.queue.push_front((NOISE_READ, Vec::new()));
                } else if let Some(a) = self.asked.as_mut()
                    && a.missed(now)
                {
                    tracing::info!("Nothing: {:?} not read back", a.value);
                    self.asked = None;
                }
            } else if command == answer_to(MULTI_READ)
                && let Some(a) = self.multi_asked.as_mut()
                && a.missed(now)
            {
                tracing::info!("Nothing: dual connection {} not read back", on_off(a.value));
                self.multi_asked = None;
            }
        }
        if let Some(a) = self.asked.as_mut()
            && a.read_at.is_some_and(|t| now >= t)
        {
            a.read_at = None;
            a.reads += 1;
            let payload = self.noise_read;
            self.push(NOISE_READ, payload);
        }
        if let Some(a) = self.multi_asked.as_mut()
            && a.read_at.is_some_and(|t| now >= t)
        {
            a.read_at = None;
            a.reads += 1;
            self.push(MULTI_READ, &[]);
        }
        self.send_next(out);
    }

    /// The earbuds' answers and reports only: the app's requests tell
    /// nothing the earbuds do not report themselves
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for f in self.frames.feed(data) {
            let accepted = f.status() == 0;
            match received_command(f.command) {
                c if c == answer_to(BATTERY_READ) && accepted => self.on_battery(&f.payload, out),
                BATTERY_PUSH => self.on_battery(&f.payload, out),
                c if (c == answer_to(NOISE_READ) && accepted) || c == NOISE_PUSH => {
                    if let Some(mode) = noise_reported(&f.payload) {
                        out.status.noise = Some(mode);
                    }
                }
                // Taken in, not yet applied: the new mode is shown once reported
                c if c == answer_to(NOISE_WRITE) && accepted => out.status.noise = None,
                c if c == answer_to(MULTI_READ) && accepted => {
                    if let Some(on) = multipoint_reported(&f.payload) {
                        out.status.multipoint = Some(on);
                    }
                }
                // Changed, or a change taken in: shown again once read
                c if c == MULTI_PUSH || (c == answer_to(MULTI_WRITE) && accepted) => out.status.multipoint = None,
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ipc::BudsStatus;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    fn one(bytes: &[u8]) -> Frame {
        let got = Frames::default().feed(bytes);
        assert_eq!(got.len(), 1, "{bytes:02X?}");
        got.into_iter().next().unwrap()
    }

    #[test]
    fn crc_is_modbus() {
        // The check value of CRC-16/MODBUS
        assert_eq!(crc16(b"123456789"), 0x4B37);
        // A firmware read as the official app sent it
        assert_eq!(frame(0xC042, 0x03, &[]), hex("55 60 01 42 C0 00 00 03 E0 D1"));
    }

    #[test]
    fn reads_and_writes() {
        assert_eq!(frame(VERSION_READ, 0x13, &[]), hex("55 60 01 01 C0 00 00 13 A4 D2"));
        assert_eq!(frame(MODEL_READ, 0x02, &[]), hex("55 60 01 1C C0 00 00 02 88 DC"));
        assert_eq!(frame(CODEC_READ, 0x04, &[]), hex("55 60 01 29 C0 00 00 04 84 DA"));
        assert_eq!(frame(CODEC_WRITE, 0x05, &[LDAC]), hex("55 60 01 1C F0 01 00 05 02 1E 6F"));
        assert_eq!(frame(CODEC_WRITE, 0x06, &[STANDARD]), hex("55 60 01 1C F0 01 00 06 00 9F 5E"));
        assert_eq!(frame(CODEC_WRITE, 0x07, &[LHDC]), hex("55 60 01 1C F0 01 00 07 01 5F 0E"));
        assert_eq!(answer_to(CODEC_READ), 0x4029);
        assert_eq!(answer_to(CODEC_WRITE), 0x701C);
    }

    #[test]
    fn answers() {
        // Noise control as an Ear (2) answered it
        let f = one(&hex("55 60 01 1E 40 06 00 0C 01 07 00 02 04 00 10 7A"));
        assert_eq!(f, Frame { control: 0x0160, command: 0x401E, seq: 0x0C, payload: hex("01 07 00 02 04 00") });
        assert_eq!(f.status(), 0);
        // A codec answer (LDAC) and a write's acknowledgement
        let mut codec = hex("55 60 01 29 40 01 00 04 02");
        codec.extend(crc16(&codec).to_le_bytes());
        assert_eq!(one(&codec).payload, [LDAC]);
        let mut ack = hex("55 60 01 1C 70 00 00 05");
        ack.extend(crc16(&ack).to_le_bytes());
        assert_eq!(one(&ack).command, answer_to(CODEC_WRITE));
        // A notification without a CRC (control 0x0100)
        let n = one(&hex("55 00 01 01 E0 03 00 09 02 64 03"));
        assert_eq!((n.command, n.payload.as_slice()), (0xE001, &[0x02, 0x64, 0x03][..]));
        // A refusal: the status bits
        let mut refused = hex("55 61 01 1C 70 00 00 05");
        refused.extend(crc16(&refused).to_le_bytes());
        assert_eq!(one(&refused).status(), 1);
    }

    #[test]
    fn frames_in_pieces_together_and_broken() {
        let reply = hex("55 60 01 1E 40 06 00 0C 01 07 00 02 04 00 10 7A");
        let mut stream = hex("00 03 01");
        stream.extend(&reply);
        stream.extend(frame(CODEC_WRITE, 5, &[LDAC]));
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(got[1].command, CODEC_WRITE);
        assert_eq!(Frames::default().feed(&stream).len(), 2);
        // A wrong CRC: dropped, the next frame still found
        let mut bad = reply.clone();
        *bad.last_mut().unwrap() ^= 1;
        bad.extend(&reply);
        assert_eq!(Frames::default().feed(&bad), [one(&reply)]);
        // A length beyond any frame
        assert!(Frames::default().feed(&hex("55 60 01 29 40 FF FF 01 02")).is_empty());
    }

    #[test]
    fn sequence_numbers_skip_zero() {
        assert_eq!(next_seq(0), 1);
        assert_eq!(next_seq(249), 250);
        assert_eq!(next_seq(250), 1);
        assert_eq!(next_seq(255), 1);
    }

    #[test]
    fn models_and_their_codecs() {
        assert_eq!(model(&hex("55 B1")), Some(0xB155));
        assert_eq!(model(&hex("90 B1 00")), Some(0xB190));
        assert_eq!(model(&hex("55")), None);
        assert_eq!(model_codecs(0xB155), Some(&[CodecKind::LhdcV5][..]));
        assert!(model_codecs(0xB171).unwrap().contains(&CodecKind::Ldac));
        assert!(model_codecs(0xB171).unwrap().contains(&CodecKind::LhdcV5));
        assert_eq!(model_codecs(0xB190), Some(&[CodecKind::Ldac][..]));
        assert_eq!(model_codecs(0xB181), Some(&[][..]));
        // A model not known: asked anyway
        assert_eq!(model_codecs(0xB199), None);
        assert_eq!(value_for(CodecKind::Ldac), Some(LDAC));
        assert_eq!(value_for(CodecKind::LhdcV5), Some(LHDC));
        assert_eq!(value_for(CodecKind::Aac), None);
    }

    /// A frame as the earbuds send it
    fn answer(command: u16, seq: u8, payload: &[u8]) -> Vec<u8> {
        let mut f = frame(command, seq, payload);
        f.truncate(f.len() - 2);
        f.extend(crc16(&f).to_le_bytes());
        f
    }

    #[test]
    fn noise_frames() {
        assert_eq!(frame(NOISE_READ, 0x08, &[]), hex("55 60 01 1E C0 00 00 08 71 1B"));
        assert_eq!(frame(NOISE_READ, 0x09, NOISE_READ_APP), hex("55 60 01 1E C0 01 00 09 03 9B 49"));
        let write = |seq, mode| frame(NOISE_WRITE, seq, &[0x01, noise_value(mode), 0x00]);
        assert_eq!(write(0x0A, NoiseMode::Transparency), hex("55 60 01 0F F0 03 00 0A 01 07 00 F8 53"));
        assert_eq!(write(0x0B, NoiseMode::Off), hex("55 60 01 0F F0 03 00 0B 01 05 00 F8 CF"));
        assert_eq!(write(0x0C, NoiseMode::NoiseCancellation), hex("55 60 01 0F F0 03 00 0C 01 01 00 FB 7B"));
        assert_eq!(write(0xCB, NoiseMode::Transparency), hex("55 60 01 0F F0 03 00 CB 01 07 00 C5 AF"));
        assert_eq!(frame(BATTERY_READ, 0x01, &[]), hex("55 60 01 07 C0 00 00 01 AC DF"));
    }

    #[test]
    fn noise_and_battery_reports() {
        let f = one(&hex("55 60 01 1E 40 06 00 0C 01 07 00 02 04 00 10 7A"));
        assert_eq!(noise_reported(&f.payload), Some(NoiseMode::Transparency));
        assert_eq!(noise_reported(&hex("01 01 00 02 01 00")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(noise_reported(&hex("02 01 00 01 03 00")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(noise_reported(&hex("01 04 00")), Some(NoiseMode::Adaptive));
        assert_eq!(noise_reported(&hex("01 05 00")), Some(NoiseMode::Off));
        assert_eq!(noise_reported(&hex("01 00 00")), Some(NoiseMode::Off));
        assert_eq!(noise_reported(&hex("01 FE 00")), Some(NoiseMode::Transparency));
        assert_eq!(noise_reported(&hex("01 09 00")), None);
        assert_eq!(noise_reported(&hex("02 04 00")), None);
        assert_eq!(noise_reported(&hex("01 07")), None);
        let charging = BudBattery { percent: 100, charging: true };
        assert_eq!(
            batteries(&hex("03 02 E4 03 64 04 32")),
            [
                (BATTERY_LEFT, charging),
                (BATTERY_RIGHT, BudBattery { percent: 100, charging: false }),
                (BATTERY_CASE, BudBattery { percent: 50, charging: false })
            ]
        );
        // Cut short, a level beyond 100, more cells than counted
        assert_eq!(batteries(&hex("02 02 E4 03")).len(), 1);
        assert!(batteries(&hex("01 02 7F")).is_empty());
        assert_eq!(batteries(&hex("01 02 10 03 10")).len(), 1);
        assert!(batteries(&[]).is_empty());
        assert_eq!(received_command(0x6003), NOISE_PUSH);
        assert_eq!(received_command(0x401E), 0x401E);
    }

    /// Drives the start: version, activation, model, batteries, mode, dual
    /// connection (off)
    fn started(model: &[u8], mode: u8) -> (Noise, Out) {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [frame(VERSION_READ, 1, &[])]);
        p.received(&answer(0x4001, 1, b"4.0"), &mut out);
        assert_eq!(out.take_sent(), [frame(ACTIVATE, 2, &[])]);
        p.received(&answer(0x7001, 2, &[]), &mut out);
        assert_eq!(out.take_sent(), [frame(MODEL_READ, 3, &[])]);
        p.received(&answer(0x401C, 3, model), &mut out);
        assert_eq!(out.take_sent(), [frame(BATTERY_READ, 4, &[])]);
        // Battery answer and noise answer in pieces
        let mut both = answer(0x4007, 4, &hex("02 02 32 03 B2"));
        let cut = both.len() + 5;
        both.extend(answer(0x401E, 5, &[0x01, mode, 0x00, 0x02, 0x01, 0x00]));
        let (a, b) = both.split_at(cut);
        p.received(a, &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 50, charging: false }));
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 5, NOISE_READ_APP)]);
        p.received(b, &mut out);
        assert_eq!(out.status.right, Some(BudBattery { percent: 50, charging: true }));
        assert_eq!(out.take_sent(), [frame(MULTI_READ, 6, &[])]);
        assert_eq!(out.status.multipoint, None);
        p.received(&answer(0x4027, 6, &[0x00]), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        (p, out)
    }

    #[test]
    fn a_mode_is_written_and_read_back() {
        let (mut p, mut out) = started(&hex("90 B1"), TRANSPARENCY);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes, ALL_MODES);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_WRITE, 7, &[0x01, ANC_HIGH, 0x00])]);
        p.received(&answer(0x700F, 7, &[]), &mut out);
        // Shown only once read back
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        let at = p.deadline().unwrap();
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 8, NOISE_READ_APP)]);
        // A slow model: the old mode first, the new one at the next read
        p.received(&answer(0x401E, 8, &hex("01 07 00 02 01 00")), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 9, NOISE_READ_APP)]);
        p.received(&answer(0x401E, 9, &hex("01 01 00 02 01 00")), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(p.deadline(), None);
        // Changed on the earbuds, reported without a CRC
        p.received(&hex("55 00 01 03 E0 03 00 00 01 04 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn a_refused_or_ignored_mode_goes() {
        // A model not known: every mode offered
        let (mut p, mut out) = started(&hex("99 B1"), OFF);
        assert_eq!(out.status.noise_modes, ALL_MODES);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        out.take_sent();
        let mut refused = hex("55 61 01 0F 70 00 00 06");
        refused.extend(crc16(&refused).to_le_bytes());
        p.received(&refused, &mut out);
        assert!(!out.status.noise_modes.contains(&NoiseMode::Adaptive));
        assert_eq!(p.deadline(), None);
        // Acknowledged but never taken: gone after two read-backs
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.received(&answer(0x700F, 7, &[]), &mut out);
        for seq in [8, 9] {
            p.timer(p.deadline().unwrap(), &mut out);
            p.received(&answer(0x401E, seq, &hex("01 05 00")), &mut out);
        }
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Reported from the earbuds: offered again
        p.received(&answer(NOISE_PUSH, 1, &hex("01 07 00")), &mut out);
        assert!(out.status.noise_modes.contains(&NoiseMode::Transparency));
    }

    #[test]
    fn models_without_noise_control_or_no_answer() {
        let (_, out) = started(&hex("57 B1"), OFF);
        assert!(out.status.noise_modes.is_empty());
        let (_, out) = started(&hex("81 B1"), ANC_LOW);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 3);
        // Nothing answers: every request given up in turn, the noise read
        // once more without its payload, nothing offered
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        let mut sent = out.take_sent();
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent.extend(out.take_sent());
        }
        assert_eq!(sent.len(), 7);
        assert_eq!(sent[5], frame(NOISE_READ, 6, &[]));
        assert_eq!(sent[6], frame(MULTI_READ, 7, &[]));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status, BudsStatus::default());
    }

    /// An answer that refuses (status 1)
    fn refusal(command: u16, seq: u8, payload: &[u8]) -> Vec<u8> {
        let mut f = answer(command, seq, payload);
        f[1] |= 0x01;
        f.truncate(f.len() - 2);
        f.extend(crc16(&f).to_le_bytes());
        f
    }

    #[test]
    fn another_apps_traffic_is_watched() {
        let mut p = Noise::new();
        let mut out = Out::default();
        // The app's requests, in pieces, between pieces of the earbuds'
        // answers: neither direction disturbs the other
        let app = [frame(BATTERY_READ, 1, &[]), frame(NOISE_READ, 2, NOISE_READ_APP)].concat();
        let earbuds =
            [answer(0x4007, 1, &hex("03 02 E4 03 64 04 32")), hex("55 60 01 1E 40 06 00 0C 01 07 00 02 04 00 10 7A")]
                .concat();
        for (a, e) in app.chunks(5).zip(earbuds.chunks(4)) {
            p.observe(a, false, &mut out);
            p.observe(e, true, &mut out);
        }
        for e in earbuds.chunks(4).skip(app.chunks(5).len()) {
            p.observe(e, true, &mut out);
        }
        assert_eq!(out.status.left, Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(out.status.case, Some(BudBattery { percent: 50, charging: false }));
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // The app's write alone changes nothing; its acknowledgement leaves
        // the mode unknown, the report brings it
        p.observe(&frame(NOISE_WRITE, 3, &[0x01, ANC_HIGH, 0x00]), false, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.observe(&refusal(0x700F, 3, &[]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.observe(&answer(0x700F, 3, &[]), true, &mut out);
        assert_eq!(out.status.noise, None);
        p.observe(&answer(0x401E, 4, &hex("01 01 00 02 01 00")), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Changed on the earbuds: a report without a CRC, and one with
        // bit 15 cleared
        p.observe(&hex("55 00 01 03 E0 03 00 00 01 04 00"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        p.observe(&answer(0x6003, 5, &hex("01 05 00")), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // A battery report on its own
        p.observe(&answer(BATTERY_PUSH, 6, &hex("01 03 21")), true, &mut out);
        assert_eq!(out.status.right, Some(BudBattery { percent: 33, charging: false }));
        // Nothing is ever sent, nothing offered
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn watching_ignores_what_it_cannot_place() {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.observe(&hex("55 60 01 1E 40 06 00 0C 01 07 00 02 04 00 10 7A"), true, &mut out);
        let before = out.status.clone();
        // A noise answer as the app's: a request is never a report
        p.observe(&answer(0x401E, 1, &hex("01 01 00")), false, &mut out);
        // A refused read, a wrong CRC, a mode not known, another command,
        // garbage
        p.observe(&refusal(0x401E, 2, &hex("01 05 00")), true, &mut out);
        let mut bad = answer(0x401E, 3, &hex("01 05 00"));
        *bad.last_mut().unwrap() ^= 0xFF;
        p.observe(&bad, true, &mut out);
        p.observe(&answer(0x401E, 4, &hex("01 09 00")), true, &mut out);
        p.observe(&answer(0x4029, 5, &[LDAC]), true, &mut out);
        p.observe(&hex("55 55 FF 00 13 37 01 02 03 55"), true, &mut out);
        p.observe(&(0..=255u8).collect::<Vec<_>>(), true, &mut out);
        assert_eq!(out.status, before);
        // Nothing reported: nothing known
        let mut p = Noise::new();
        let mut out = Out::default();
        p.observe(&frame(NOISE_READ, 1, NOISE_READ_APP), false, &mut out);
        p.observe(&frame(NOISE_WRITE, 2, &[0x01, OFF, 0x00]), false, &mut out);
        assert_eq!(out.status, BudsStatus::default());
    }

    #[test]
    fn multipoint_frames() {
        assert_eq!(frame(MULTI_READ, 0x0D, &[]), hex("55 60 01 27 C0 00 00 0D 2D 1D"));
        assert_eq!(frame(MULTI_WRITE, 0x0E, &[0x00]), hex("55 60 01 1A F0 01 00 0E 00 98 F8"));
        assert_eq!(frame(MULTI_WRITE, 0x0F, &[0x01]), hex("55 60 01 1A F0 01 00 0F 01 58 A8"));
        assert_eq!(answer_to(MULTI_READ), 0x4027);
        assert_eq!(answer_to(MULTI_WRITE), 0x701A);
        assert_eq!(received_command(0x6006), MULTI_PUSH);
        assert_eq!(multipoint_reported(&[0x01]), Some(true));
        assert_eq!(multipoint_reported(&[0x00, 0x05]), Some(false));
        assert_eq!(multipoint_reported(&[0x02]), None);
        assert_eq!(multipoint_reported(&[]), None);
        assert!(restarts_for_multipoint(0xB155));
        assert!(!restarts_for_multipoint(0xB162));
    }

    #[test]
    fn multipoint_is_written_and_read_back() {
        // Ear (a)
        let (mut p, mut out) = started(&hex("62 B1"), OFF);
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [frame(MULTI_WRITE, 7, &[0x01])]);
        p.received(&answer(0x701A, 7, &[]), &mut out);
        // Shown only once read back
        assert_eq!(out.status.multipoint, Some(false));
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(MULTI_READ, 8, &[])]);
        p.received(&answer(0x4027, 8, &[0x01]), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(p.deadline(), None);
        // Changed elsewhere: the report brings a read
        p.received(&answer(MULTI_PUSH, 1, &[0x00]), &mut out);
        assert_eq!(out.take_sent(), [frame(MULTI_READ, 9, &[])]);
        assert_eq!(out.status.multipoint, Some(true));
        p.received(&answer(0x4027, 9, &[0x00]), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // The noise mode is untouched by all of it
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn multipoint_refused_or_not_taken() {
        let (mut p, mut out) = started(&hex("99 B1"), OFF);
        p.set_multipoint(true, &mut out);
        out.take_sent();
        p.received(&refusal(0x701A, 7, &[]), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(p.deadline(), None);
        // Acknowledged, read back twice as off: given up, still off
        p.set_multipoint(true, &mut out);
        p.received(&answer(0x701A, 8, &[]), &mut out);
        for seq in [9, 10] {
            p.timer(p.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent().last(), Some(&frame(MULTI_READ, seq, &[])));
            p.received(&answer(0x4027, seq, &[0x00]), &mut out);
        }
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(p.deadline(), None);
        // A read-back never answered: given up as well
        p.set_multipoint(true, &mut out);
        out.take_sent();
        let mut sent = 0;
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent += out.take_sent().len();
        }
        assert_eq!(sent, 2);
        assert_eq!(out.status.multipoint, Some(false));
    }

    #[test]
    fn multipoint_not_offered_unless_read() {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        for (command, payload) in
            [(0x4001, &b"4.0"[..]), (0x7001, &[]), (0x401C, &[0x55, 0xB1]), (0x4007, &[]), (0x401E, &[0x01, OFF, 0x00])]
        {
            p.received(&answer(command, 1, payload), &mut out);
        }
        assert_eq!(out.take_sent().last(), Some(&frame(MULTI_READ, 6, &[])));
        // A value not known, then a refused read
        p.received(&answer(0x4027, 6, &[0x07]), &mut out);
        assert_eq!(out.status.multipoint, None);
        p.received(&refusal(0x4027, 6, &[0x01]), &mut out);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn another_apps_multipoint_is_watched() {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.observe(&frame(MULTI_READ, 1, &[]), false, &mut out);
        p.observe(&answer(0x4027, 1, &[0x01]), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // The app's write alone changes nothing; the acknowledgement leaves
        // it unknown, the read brings it
        p.observe(&frame(MULTI_WRITE, 2, &[0x00]), false, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        p.observe(&refusal(0x701A, 2, &[]), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        p.observe(&answer(0x701A, 2, &[]), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        p.observe(&answer(0x4027, 3, &[0x00]), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // Changed on the earbuds: unknown until read
        p.observe(&answer(0x6006, 4, &[0x01]), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        // A read answer as the app's request is never a report
        p.observe(&answer(0x4027, 5, &[0x01]), false, &mut out);
        assert_eq!(out.status.multipoint, None);
        assert!(out.take_sent().is_empty());
    }
}

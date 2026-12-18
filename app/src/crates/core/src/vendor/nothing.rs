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
//! offered are known for most model codes, and only those are offered: a
//! mode whose value sources disagree on for a model (the single noise
//! cancelling level of some CMF earbuds) is shown but never written. Other
//! models that report a mode are offered every one, and a mode they refuse
//! goes. Nothing is
//! offered until the earbuds report a mode (also one not known); the read
//! is tried again after growing pauses while it gets no answer. A write's
//! acknowledgement only means it arrived, so the mode is read back, up to
//! three times in about 5 s, before it is shown.
//!
//! Dual connection is offered once the earbuds report it, and read back
//! after a write as the mode is. Some models restart to apply it: the
//! channel closes, and the stream and the session connect again.
//!
//! The equalizer's presets come in two sets, by the model code: CMF's
//! earbuds have their own commands and names, Nothing's earbuds theirs.
//! Sources number most of Nothing's presets differently, so only the two
//! that every source numbers alike (Balanced, More Treble) are offered
//! there, and no custom bands (the Custom preset's number differs too).
//! CMF models whose preset list is known get it (Dirac's preset is 0x00 on
//! most, 0x07 on one) and the Custom preset's three custom bands (bass,
//! mid, treble; -6 to +6 dB; the treble band's frequency by model). The
//! bands apply only while Custom is in force: Custom is chosen first, then
//! the bands written with the frequencies and Q the earbuds reported (or
//! the model's own). Spatial audio makes the earbuds acknowledge an
//! equalizer write and ignore it, so presets and bands are read back before
//! they are shown. The 8-band advanced equalizer is not offered.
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
use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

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

/// The writes this module sends. Any other write (0xFxxx) is never sent:
/// among them are firmware update, debug, calibration, the clock, the
/// gestures, find and the ear tip test.
const WRITES: [u16; 7] =
    [ACTIVATE, CODEC_WRITE, NOISE_WRITE, MULTI_WRITE, PRESET_WRITE, CMF_PRESET_WRITE, CUSTOM_WRITE];

/// Whether the module may send `command`: a read (0xCxxx), or one of
/// [`WRITES`]
fn sendable(command: u16) -> bool {
    command & 0xF000 == 0xC000 || WRITES.contains(&command)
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

/// A frame's size by its header: None when the header is not all there or
/// announces more than any frame holds
fn frame_size(b: &[u8]) -> Option<usize> {
    let control = u16::from_le_bytes([*b.get(1)?, *b.get(2)?]);
    let length = usize::from(u16::from_le_bytes([*b.get(5)?, *b.get(6)?]));
    (length <= MAX_PAYLOAD).then_some(HEADER + length + if control & CONTROL_CRC != 0 { 2 } else { 0 })
}

/// Whether `b` starts with a whole frame whose CRC is right
fn whole_frame_at(b: &[u8]) -> bool {
    let Some(total) = frame_size(b) else { return false };
    u16::from_le_bytes([b[1], b[2]]) & CONTROL_CRC != 0
        && b.len() >= total
        && crc16(&b[..total - 2]) == u16::from_le_bytes([b[total - 2], b[total - 1]])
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
            let Some(total) = frame_size(b) else {
                self.buf.drain(..1);
                continue;
            };
            let with_crc = control & CONTROL_CRC != 0;
            if b.len() < total {
                // A stray start byte may announce more than ever comes: a
                // whole frame with a right CRC after it means it began none
                if let Some(at) = (1..b.len()).find(|&i| b[i] == START && whole_frame_at(&b[i..])) {
                    tracing::debug!("Nothing: {at} bytes before a frame skipped");
                    self.buf.drain(..at);
                    continue;
                }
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

    /// Drops the bytes of a frame not complete yet; how many
    fn drop_held(&mut self) -> usize {
        std::mem::take(&mut self.buf).len()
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
        // Ear (a), CMF Buds Pro 2 (three codes), CMF Buds 2 Plus,
        // Headphone (1), Ear (3a)
        0xB162 | 0xB183 | 0xB172 | 0xB187 | 0xB195 | 0xB184 | 0xB170 | 0xB190 => Some(&[CodecKind::Ldac]),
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
        if !sendable(command) {
            tracing::warn!("Nothing: {command:04X} is never sent");
            return Err(Wait::Timeout);
        }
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
    // Ear (2), CMF Neckband Pro, CMF Buds, CMF Buds Pro 2 (two codes)
    matches!(model, 0xB155 | 0xB164 | 0xB168 | 0xB172 | 0xB187)
}

/// The equalizer's preset of Nothing's earbuds: read, write `[preset, 00]`
const PRESET_READ: u16 = 0xC01F;
const PRESET_WRITE: u16 = 0xF010;
/// The same of CMF's earbuds (their app's "listening mode")
const CMF_PRESET_READ: u16 = 0xC050;
const CMF_PRESET_WRITE: u16 = 0xF01D;
/// The custom bands: read, write
const CUSTOM_READ: u16 = 0xC044;
const CUSTOM_WRITE: u16 = 0xF041;

/// Nothing's presets that every source numbers alike
const NOTHING_PRESETS: &[(u8, &str)] = &[(0x00, "Balanced"), (0x02, "More Treble")];
/// CMF's presets, in their app's order, without Custom (0x06). Dirac's
/// preset is 0x00 on most models and 0x07 on the CMF Buds 2a.
const CMF_PRESETS: &[(u8, &str)] = &[
    (0x00, "Dirac OPTEO"),
    (0x03, "Pop"),
    (0x01, "Rock"),
    (0x05, "Classical"),
    (0x02, "Electronic"),
    (0x04, "Enhance vocals"),
];
/// The same without Dirac
const CMF_PRESETS_NO_DIRAC: &[(u8, &str)] = CMF_PRESETS.split_at(1).1;
/// The CMF Buds 2a's: Dirac as 0x07
const CMF_PRESETS_DIRAC_07: &[(u8, &str)] = &[
    (0x07, "Dirac"),
    (0x03, "Pop"),
    (0x01, "Rock"),
    (0x05, "Classical"),
    (0x02, "Electronic"),
    (0x04, "Enhance vocals"),
];
/// The CMF Clip Pro's: no Dirac, in its app's order
const CMF_PRESETS_CLIP: &[(u8, &str)] =
    &[(0x03, "Pop"), (0x01, "Rock"), (0x02, "Electronic"), (0x05, "Classical"), (0x04, "Enhance vocals")];
const CMF_CUSTOM: u8 = 0x06;

/// A model's equalizer
struct EqModel {
    read: u16,
    write: u16,
    /// Its presets as (value, name), in its app's order
    presets: &'static [(u8, &'static str)],
    /// The preset that plays the custom bands; None: no custom bands offered
    custom: Option<u8>,
    /// The treble band's frequency
    treble_hz: f32,
}

/// The equalizer of a model, by the code it reports; None: none offered
fn eq_model(model: u16) -> Option<EqModel> {
    let cmf = |presets, treble_hz| EqModel {
        read: CMF_PRESET_READ,
        write: CMF_PRESET_WRITE,
        presets,
        custom: Some(CMF_CUSTOM),
        treble_hz,
    };
    match model {
        // CMF Buds, CMF Buds Pro 2 (three codes), CMF Buds 2 (two codes)
        0xB168 | 0xB172 | 0xB187 | 0xB195 | 0xB179 | 0xB197 => Some(cmf(CMF_PRESETS, 6900.0)),
        // CMF Buds 2 Plus: no Dirac
        0xB184 => Some(cmf(CMF_PRESETS_NO_DIRAC, 6900.0)),
        // CMF Buds 2a: Dirac as 0x07
        0xB185 => Some(cmf(CMF_PRESETS_DIRAC_07, 6900.0)),
        // CMF Clip Pro: no Dirac, its treble band lower
        0xB189 => Some(cmf(CMF_PRESETS_CLIP, 3400.0)),
        // CMF Headphone Pro and Ear (open), whose set sources disagree on;
        // CMF Buds Neo, whose set only one source gives
        0xB175 | 0xB174 | 0xB193 => None,
        _ => Some(EqModel {
            read: PRESET_READ,
            write: PRESET_WRITE,
            presets: NOTHING_PRESETS,
            custom: None,
            treble_hz: 0.0,
        }),
    }
}

/// The custom bands' filter types, which also tell the band
const LOW_SHELF: u8 = 0x00;
const PEAK: u8 = 0x01;
const HIGH_SHELF: u8 = 0x02;
/// The custom bands' gains: -6 to +6 dB in 1 dB steps
const CUSTOM_BAND: EqBand = EqBand { hz: 0, min: -60, max: 60, step: 10 };
/// A custom band record: type, gain, frequency, Q
const RECORD: usize = 13;
/// Zero bytes after the records
const CUSTOM_PAD: usize = 9;

/// A custom band as the earbuds take it: gain (dB), frequency, Q
#[derive(Debug, Clone, Copy, PartialEq)]
struct Band {
    gain: f32,
    hz: f32,
    q: f32,
}

/// The model's own bands, flat: bass, mid, treble
fn default_bands(treble_hz: f32) -> [Band; 3] {
    [
        Band { gain: 0.0, hz: 140.0, q: 0.8 },
        Band { gain: 0.0, hz: 980.0, q: 0.7 },
        Band { gain: 0.0, hz: treble_hz, q: 1.0 },
    ]
}

fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    Some(f32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

/// The custom bands read (bass, mid, treble): `03 | total gain | 3 records
/// of type, gain, frequency, Q`, floats little endian
fn custom_reported(payload: &[u8]) -> Option<[Band; 3]> {
    if payload.first() != Some(&3) {
        return None;
    }
    let mut bands: [Option<Band>; 3] = [None; 3];
    for i in 0..3 {
        let at = 5 + i * RECORD;
        let kind = usize::from(*payload.get(at)?);
        let band = Band { gain: f32_at(payload, at + 1)?, hz: f32_at(payload, at + 5)?, q: f32_at(payload, at + 9)? };
        if !(band.gain.is_finite() && band.hz.is_finite() && band.q.is_finite()) {
            return None;
        }
        match bands.get_mut(kind) {
            Some(slot @ None) => *slot = Some(band),
            _ => return None,
        }
    }
    Some([bands[0]?, bands[1]?, bands[2]?])
}

/// The custom bands' write: as read, in the order the app sends them (mid,
/// treble, bass), after a gain that keeps the loudest band from clipping
fn custom_payload(bands: &[Band; 3]) -> Vec<u8> {
    let loudest = bands.iter().map(|b| b.gain).fold(0.0f32, f32::max);
    let total = if loudest > 0.0 { -loudest } else { 0.0 };
    let mut out = vec![3];
    out.extend(total.to_le_bytes());
    for (kind, b) in [(PEAK, bands[1]), (HIGH_SHELF, bands[2]), (LOW_SHELF, bands[0])] {
        out.push(kind);
        out.extend(b.gain.to_le_bytes());
        out.extend(b.hz.to_le_bytes());
        out.extend(b.q.to_le_bytes());
    }
    out.extend([0; CUSTOM_PAD]);
    out
}

/// A band's gain in tenths of a dB
fn tenths(gain: f32) -> i16 {
    (gain * 10.0).round().clamp(-1000.0, 1000.0) as i16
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

/// From a value written to its first read-back, then between read-backs
/// (about 5 s in all): slow earbuds report the old value at first
const READ_BACKS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(2), Duration::from_secs(2)];
/// Pauses before the noise read is tried again while it gets no answer:
/// the earbuds may still settle after the channel opened
const NOISE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// Silence after which the bytes of a frame not complete are dropped
const HELD_SILENCE: Duration = Duration::from_millis(500);

const ALL_MODES: [NoiseMode; 4] =
    [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive];

/// The listening modes of the models known, by the code they report; None
/// for the others, which are offered every mode until they refuse one
fn model_modes(model: u16) -> Option<&'static [NoiseMode]> {
    match model {
        // Ear (3a); CMF Neckband Pro, CMF Buds Pro 2 (three codes), CMF
        // Buds 2 Plus, CMF Headphone Pro
        0xB190 | 0xB164 | 0xB172 | 0xB187 | 0xB195 | 0xB184 | 0xB175 => Some(&ALL_MODES),
        // Ear (1), CMF Buds Pro: no adaptive noise cancelling. CMF Buds 2
        // (two codes): sources disagree on adaptive, left out
        0xB181 | 0xB163 | 0xB179 | 0xB197 => Some(&NO_ADAPTIVE),
        // CMF Buds, CMF Buds 2a: one noise cancelling level, whose value
        // sources disagree on; it is shown, never written
        0xB168 | 0xB185 => Some(&[NoiseMode::Off, NoiseMode::Transparency]),
        // Ear (stick), Ear (open): no noise control
        0xB157 | 0xB174 => Some(&[]),
        _ => None,
    }
}

const NO_ADAPTIVE: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

fn noise_value(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Off => OFF,
        NoiseMode::NoiseCancellation => ANC_HIGH,
        NoiseMode::Transparency => TRANSPARENCY,
        NoiseMode::Adaptive => ADAPTIVE,
    }
}

/// The mode group's value in a noise answer or report
fn noise_value_reported(payload: &[u8]) -> Option<u8> {
    payload.as_chunks::<3>().0.iter().find(|g| g[0] == NOISE_GROUP_MODE).map(|g| g[1])
}

/// The mode in a noise answer or report; every noise cancelling level is
/// noise cancellation
fn noise_reported(payload: &[u8]) -> Option<NoiseMode> {
    noise_mode(noise_value_reported(payload)?)
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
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
        Pending { value, read_at: Some(Instant::now() + READ_BACKS[0]), reads: 0 }
    }

    /// A read-back ended without the value: true when that was the last
    fn missed(&mut self, now: Instant) -> bool {
        if self.read_at.is_some() {
            return false;
        }
        if let Some(&gap) = READ_BACKS.get(usize::from(self.reads)) {
            self.read_at = Some(now + gap);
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
    /// The noise read is tried again then, while it got no answer
    /// ([`NOISE_AGAIN`]), and how many times it was
    noise_again: Option<Instant>,
    noise_rounds: u8,
    /// When bytes came last
    received_at: Option<Instant>,
    /// Refused: not offered again until reported
    refused: Vec<NoiseMode>,
    asked: Option<Pending<NoiseMode>>,
    /// Dual connection asked for
    multi_asked: Option<Pending<bool>>,
    /// The equalizer's preset value and custom bands, as reported
    eq_value: Option<u8>,
    custom: Option<[Band; 3]>,
    /// The preset asked for (by value), and custom gains (tenths of a dB)
    preset_asked: Option<Pending<u8>>,
    gains_asked: Option<Pending<[i16; 3]>>,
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
            noise_again: None,
            noise_rounds: 0,
            received_at: None,
            refused: Vec::new(),
            asked: None,
            multi_asked: None,
            eq_value: None,
            custom: None,
            preset_asked: None,
            gains_asked: None,
        }
    }

    fn eq_model(&self) -> Option<EqModel> {
        self.model.and_then(eq_model)
    }

    /// The equalizer shown: once the preset in force is reported
    fn update_eq(&self, out: &mut Out) {
        out.status.eq = match (self.eq_model(), self.eq_value) {
            (Some(m), Some(value)) => Some(EqStatus {
                presets: m.presets.iter().map(|(_, name)| name.to_string()).collect(),
                preset: m.presets.iter().position(|(v, _)| *v == value).map(|i| i as u32),
                bands: match m.custom {
                    Some(_) => [140, 980, m.treble_hz as u32].map(|hz| EqBand { hz, ..CUSTOM_BAND }).to_vec(),
                    None => Vec::new(),
                },
                gains: match (m.custom, self.custom) {
                    (Some(_), Some(bands)) => bands.iter().map(|b| tenths(b.gain)).collect(),
                    _ => Vec::new(),
                },
            }),
            _ => None,
        };
    }

    /// The model is known: its equalizer is read after the rest
    fn read_eq(&mut self) {
        let Some(m) = self.eq_model() else { return };
        self.push(m.read, &[]);
        if m.custom.is_some() {
            self.push(CUSTOM_READ, &[]);
        }
    }

    /// The preset in force reported
    fn on_preset(&mut self, payload: &[u8], out: &mut Out) {
        let Some(&value) = payload.first() else { return };
        if self.eq_value.is_none() {
            tracing::info!("Nothing: equalizer preset reported ({value})");
        }
        if let Some(a) = self.preset_asked.as_mut() {
            if a.value == value {
                tracing::info!("Nothing: equalizer preset {value} in force");
                self.preset_asked = None;
            } else if a.missed(Instant::now()) {
                tracing::info!("Nothing: equalizer preset {} not taken", a.value);
                self.preset_asked = None;
            }
        }
        self.eq_value = Some(value);
        self.update_eq(out);
    }

    /// The custom bands reported
    fn on_custom(&mut self, payload: &[u8], out: &mut Out) {
        let Some(bands) = custom_reported(payload) else {
            tracing::info!("Nothing: custom bands of {} bytes not understood", payload.len());
            return;
        };
        let gains = bands.map(|b| tenths(b.gain));
        if let Some(a) = self.gains_asked.as_mut() {
            if a.value == gains {
                tracing::info!("Nothing: custom bands in force");
                self.gains_asked = None;
            } else if a.missed(Instant::now()) {
                tracing::info!("Nothing: custom bands not taken (spatial audio may be on)");
                self.gains_asked = None;
            }
        }
        self.custom = Some(bands);
        self.update_eq(out);
    }

    fn push(&mut self, command: u16, payload: &[u8]) {
        if !sendable(command) {
            tracing::warn!("Nothing: {command:04X} is never sent");
            return;
        }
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

    /// The modes offered: a known model's own (a mode it reports beside them
    /// is shown, never offered), every mode for the others
    fn update_modes(&self, out: &mut Out) {
        let base = self.model.and_then(model_modes).unwrap_or(&ALL_MODES);
        out.status.noise_modes = if !self.heard || base.is_empty() {
            Vec::new()
        } else {
            ALL_MODES.into_iter().filter(|m| base.contains(m) && !self.refused.contains(m)).collect()
        };
    }

    /// The earbuds refused `mode` outright (a status in the acknowledgement)
    fn refuse(&mut self, mode: NoiseMode, out: &mut Out) {
        tracing::info!("Nothing: {mode:?} refused, no longer offered");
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
                self.read_eq();
            }
            c if c == answer_to(CUSTOM_READ) && accepted => self.on_custom(&f.payload, out),
            c if c == answer_to(CUSTOM_WRITE) && !accepted && self.gains_asked.take().is_some() => {
                tracing::info!("Nothing: custom bands refused (status {:02X})", f.status());
            }
            c if self.eq_model().is_some_and(|m| c == answer_to(m.read)) && accepted => self.on_preset(&f.payload, out),
            c if self.eq_model().is_some_and(|m| c == answer_to(m.write))
                && !accepted
                && self.preset_asked.take().is_some() =>
            {
                tracing::info!("Nothing: equalizer preset refused (status {:02X})", f.status());
            }
            c if c == answer_to(BATTERY_READ) && accepted => self.on_battery(&f.payload, out),
            BATTERY_PUSH => self.on_battery(&f.payload, out),
            c if c == answer_to(NOISE_READ) && accepted => self.on_noise(&f.payload, true, out),
            NOISE_PUSH => self.on_noise(&f.payload, false, out),
            c if c == answer_to(NOISE_WRITE) && !accepted => {
                if let Some(a) = self.asked.take() {
                    tracing::info!("Nothing: status {:02X} for {:?}", f.status(), a.value);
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

    /// A mode reported; `read`: as the answer to a read (a read-back). A
    /// value not known still means noise control: the modes are offered,
    /// none shown in force.
    fn on_noise(&mut self, payload: &[u8], read: bool, out: &mut Out) {
        let Some(value) = noise_value_reported(payload) else { return };
        let mode = noise_mode(value);
        if mode.is_none() {
            tracing::info!("Nothing: listening mode {value:#04X} not known");
        }
        if !self.heard {
            self.heard = true;
            self.noise_again = None;
            tracing::info!("Nothing: noise control reported ({mode:?})");
        }
        if let Some(a) = self.asked.as_mut() {
            if Some(a.value) == mode {
                tracing::info!("Nothing: {:?} in force", a.value);
                self.asked = None;
            } else if read && a.missed(Instant::now()) {
                // Slow earbuds or not taken: the mode stays offered, as
                // only a refusal tells it is not there
                tracing::info!("Nothing: {:?} not read back after {} reads", a.value, a.reads);
                self.asked = None;
            }
        }
        if let Some(m) = mode {
            self.refused.retain(|r| *r != m);
        }
        out.status.noise = mode;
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
        self.received_at = Some(Instant::now());
        for f in self.frames.feed(data) {
            self.on_frame(&f, out);
        }
        self.send_next(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        // A known model's modes only (its value of one may be unsure)
        if self.model.and_then(model_modes).is_some_and(|modes| !modes.contains(&mode)) {
            return;
        }
        // A write not sent yet is replaced
        self.queue.retain(|(c, _)| *c != NOISE_WRITE);
        self.push(NOISE_WRITE, &[0x01, noise_value(mode), 0x00]);
        self.asked = Some(Pending::new(mode));
        self.send_next(out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let Some(m) = self.eq_model() else { return };
        let Some(&(value, _)) = m.presets.get(preset) else { return };
        self.queue.retain(|(c, _)| *c != m.write);
        self.push(m.write, &[value, 0x00]);
        self.preset_asked = Some(Pending::new(value));
        self.send_next(out);
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Some(m) = self.eq_model() else { return };
        let (Some(custom), Ok(gains)) = (m.custom, <[i16; 3]>::try_from(gains)) else { return };
        // Each band's frequency and Q as the earbuds reported them, else
        // the model's own; only the gains change
        let mut bands = self.custom.unwrap_or_else(|| default_bands(m.treble_hz));
        for (b, &g) in bands.iter_mut().zip(&gains) {
            b.gain = f32::from(g.clamp(CUSTOM_BAND.min, CUSTOM_BAND.max)) / 10.0;
        }
        self.queue.retain(|(c, _)| *c != m.write && *c != CUSTOM_WRITE);
        // The bands play only while Custom is in force: Custom first, then
        // the bands, as the app does
        self.push(m.write, &[custom, 0x00]);
        self.push(CUSTOM_WRITE, &custom_payload(&bands));
        let preset = Pending::new(custom);
        // Both read back together
        self.gains_asked = Some(Pending { read_at: preset.read_at, ..Pending::new(bands.map(|b| tenths(b.gain))) });
        self.preset_asked = Some(preset);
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
            self.preset_asked.as_ref().and_then(|a| a.read_at),
            self.gains_asked.as_ref().and_then(|a| a.read_at),
            self.noise_again,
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
            // A stray start byte may hold back what follows it
            if self.received_at.is_none_or(|t| t + HELD_SILENCE <= now) {
                let held = self.frames.drop_held();
                if held > 0 {
                    tracing::debug!("Nothing: {held} bytes of a frame not complete dropped");
                }
            }
            if command == answer_to(NOISE_READ) {
                if !self.heard && !self.noise_read.is_empty() {
                    // Asked once more as other apps do, without the payload
                    self.noise_read = &[];
                    self.queue.push_front((NOISE_READ, Vec::new()));
                } else if !self.heard {
                    match NOISE_AGAIN.get(usize::from(self.noise_rounds)) {
                        // A read only, never a write
                        Some(&pause) => {
                            self.noise_rounds += 1;
                            tracing::info!("Nothing: no noise answer yet, reading it again in {} s", pause.as_secs());
                            self.noise_again = Some(now + pause);
                        }
                        None => tracing::info!("Nothing: no noise answer, no noise control"),
                    }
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
            } else if command == answer_to(CUSTOM_READ)
                && let Some(a) = self.gains_asked.as_mut()
                && a.missed(now)
            {
                tracing::info!("Nothing: custom bands not read back");
                self.gains_asked = None;
            } else if self.eq_model().is_some_and(|m| command == answer_to(m.read))
                && let Some(a) = self.preset_asked.as_mut()
                && a.missed(now)
            {
                tracing::info!("Nothing: equalizer preset {} not read back", a.value);
                self.preset_asked = None;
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
        if let Some(m) = self.eq_model()
            && let Some(a) = self.preset_asked.as_mut()
            && a.read_at.is_some_and(|t| now >= t)
        {
            a.read_at = None;
            a.reads += 1;
            self.push(m.read, &[]);
        }
        if let Some(a) = self.gains_asked.as_mut()
            && a.read_at.is_some_and(|t| now >= t)
        {
            a.read_at = None;
            a.reads += 1;
            self.push(CUSTOM_READ, &[]);
        }
        if self.noise_again.is_some_and(|t| now >= t) {
            self.noise_again = None;
            // In the app's form first again, then without the payload
            if !self.heard && !self.reading(NOISE_READ) {
                self.noise_read = NOISE_READ_APP;
                self.push(NOISE_READ, NOISE_READ_APP);
            }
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
                // The model tells the equalizer's commands and presets
                c if c == answer_to(MODEL_READ) && accepted => {
                    self.model = model(&f.payload);
                    self.update_eq(out);
                }
                c if c == answer_to(CUSTOM_READ) && accepted => {
                    if let Some(bands) = custom_reported(&f.payload) {
                        self.custom = Some(bands);
                        self.update_eq(out);
                    }
                }
                // Taken in, not yet applied: unknown until read
                c if c == answer_to(CUSTOM_WRITE) && accepted => {
                    self.custom = None;
                    self.update_eq(out);
                }
                c => {
                    let Some(m) = self.eq_model() else { continue };
                    if c == answer_to(m.read) && accepted && !f.payload.is_empty() {
                        self.eq_value = f.payload.first().copied();
                        self.update_eq(out);
                    } else if c == answer_to(m.write) && accepted {
                        self.eq_value = None;
                        self.update_eq(out);
                    }
                }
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
    fn a_stray_start_byte_holds_nothing_back() {
        let reply = hex("55 60 01 1E 40 06 00 0C 01 07 00 02 04 00 10 7A");
        // A start byte announcing 1000 bytes, then a real answer: the
        // answer is found at once, also when it comes in pieces
        let mut stream = hex("55 60 01 00 00 E8 03 00");
        stream.extend(&reply);
        assert_eq!(Frames::default().feed(&stream), [one(&reply)]);
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in stream.chunks(5) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got, [one(&reply)]);
        // A notification without a CRC cannot be told from garbage: it
        // waits, and goes once the bytes held are dropped
        let mut frames = Frames::default();
        let mut stream = hex("55 60 01 00 00 E8 03 00");
        stream.extend(hex("55 00 01 03 E0 03 00 00 01 04 00"));
        assert!(frames.feed(&stream).is_empty());
        assert_eq!(frames.drop_held(), stream.len());
        assert_eq!(frames.feed(&reply), [one(&reply)]);
        // A long frame in pieces is still waited for
        let long = answer(0x4044, 1, &custom_payload(&ear2_bands()));
        let mut frames = Frames::default();
        assert!(frames.feed(&long[..30]).is_empty());
        assert_eq!(frames.feed(&long[30..]).len(), 1);
    }

    #[test]
    fn bytes_held_are_dropped_after_an_answer_timeout() {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        // Half a frame, then nothing: dropped once the answer is given up
        p.received(&hex("55 60 01 00 00 E8 03"), &mut out);
        let t = p.deadline().unwrap();
        p.received_at = Some(t - HELD_SILENCE);
        p.timer(t, &mut out);
        assert!(p.frames.buf.is_empty());
        assert_eq!(out.take_sent(), [frame(ACTIVATE, 2, &[])]);
        // Bytes that came just before the timeout are kept
        p.received(&hex("55 60 01"), &mut out);
        let t = p.deadline().unwrap();
        p.received_at = Some(t);
        p.timer(t, &mut out);
        assert_eq!(p.frames.buf.len(), 3);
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
        // Then the equalizer, one read at a time: the first preset, flat
        // custom bands
        loop {
            let sent = out.take_sent();
            let Some(f) = sent.first() else { break };
            let command = u16::from_le_bytes([f[3], f[4]]);
            let payload = match command {
                PRESET_READ => vec![0x00],
                CMF_PRESET_READ => vec![0x03],
                CUSTOM_READ => custom_payload(&default_bands(6900.0)),
                _ => panic!("{command:04X}"),
            };
            p.received(&answer(answer_to(command), f[7], &payload), &mut out);
        }
        assert_eq!(p.deadline(), None);
        (p, out)
    }

    #[test]
    fn a_mode_is_written_and_read_back() {
        let (mut p, mut out) = started(&hex("90 B1"), TRANSPARENCY);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes, ALL_MODES);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        // Sequence 8: the equalizer's preset read took 7
        assert_eq!(out.take_sent(), [frame(NOISE_WRITE, 8, &[0x01, ANC_HIGH, 0x00])]);
        p.received(&answer(0x700F, 8, &[]), &mut out);
        // Shown only once read back
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        let at = p.deadline().unwrap();
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 9, NOISE_READ_APP)]);
        // A slow model: the old mode first, the new one at the next read
        p.received(&answer(0x401E, 9, &hex("01 07 00 02 01 00")), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 10, NOISE_READ_APP)]);
        p.received(&answer(0x401E, 10, &hex("01 01 00 02 01 00")), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(p.deadline(), None);
        // Changed on the earbuds, reported without a CRC
        p.received(&hex("55 00 01 03 E0 03 00 00 01 04 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn a_refused_mode_goes() {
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
        // Reported from the earbuds: offered again
        p.received(&answer(NOISE_PUSH, 1, &hex("01 04 00")), &mut out);
        assert_eq!(out.status.noise_modes, ALL_MODES);
    }

    #[test]
    fn a_mode_read_back_old_stays_offered() {
        let (mut p, mut out) = started(&hex("99 B1"), OFF);
        // Acknowledged, the old mode read back three times in about 5 s:
        // given up, still offered (slow earbuds, or a write not taken)
        assert_eq!(READ_BACKS.iter().sum::<Duration>(), Duration::from_secs(5));
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_WRITE, 8, &[0x01, TRANSPARENCY, 0x00])]);
        p.received(&answer(0x700F, 8, &[]), &mut out);
        for seq in [9, 10, 11] {
            p.timer(p.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent(), [frame(NOISE_READ, seq, NOISE_READ_APP)]);
            p.received(&answer(0x401E, seq, &hex("01 05 00")), &mut out);
        }
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.noise_modes, ALL_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // The third read-back brings the new mode: in force
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.received(&answer(0x700F, 12, &[]), &mut out);
        for (seq, mode) in [(13, OFF), (14, OFF), (15, TRANSPARENCY)] {
            p.timer(p.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent().last(), Some(&frame(NOISE_READ, seq, NOISE_READ_APP)));
            p.received(&answer(0x401E, seq, &[0x01, mode, 0x00]), &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(p.deadline(), None);
        // A read-back never answered: given up after three, nothing written
        // again, the mode still offered
        p.set_noise(NoiseMode::Off, &mut out);
        let mut sent = out.take_sent();
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent.extend(out.take_sent());
        }
        assert_eq!(sent.iter().filter(|f| f[3..5] == NOISE_WRITE.to_le_bytes()).count(), 1);
        assert_eq!(sent.iter().filter(|f| f[3..5] == NOISE_READ.to_le_bytes()).count(), 3);
        assert_eq!(out.status.noise_modes, ALL_MODES);
    }

    #[test]
    fn a_mode_not_known_still_offers_the_modes() {
        // Ear (3a) reports a value no source names: the modes offered,
        // none in force
        let (mut p, mut out) = started(&hex("90 B1"), 0x09);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, ALL_MODES);
        // A mode written is read back as usual
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_WRITE, 8, &[0x01, OFF, 0x00])]);
        p.received(&answer(0x700F, 8, &[]), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        p.received(&answer(0x401E, 9, &hex("01 05 00")), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Changed on the earbuds to another value not known
        p.received(&answer(NOISE_PUSH, 1, &hex("01 0A 00")), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, ALL_MODES);
        // A model known to have no noise control: still nothing offered
        let (_, out) = started(&hex("57 B1"), 0x09);
        assert!(out.status.noise_modes.is_empty());
        // No mode group at all: not noise control
        let mut p = Noise::new();
        let mut out = Out::default();
        p.received(&answer(0x401E, 1, &hex("02 04 00")), &mut out);
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn the_noise_read_is_tried_again_after_pauses() {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        for (command, payload) in
            [(0x4001, &b"4.0"[..]), (0x7001, &[]), (0x401C, &[0x74, 0xB1]), (0x4007, &hex("01 02 32")[..])]
        {
            p.received(&answer(command, 1, payload), &mut out);
        }
        assert_eq!(out.take_sent().last(), Some(&frame(NOISE_READ, 5, NOISE_READ_APP)));
        // No answer: once more without the payload, then dual connection
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 6, &[])]);
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [frame(MULTI_READ, 7, &[])]);
        p.received(&answer(0x4027, 7, &[0x00]), &mut out);
        // Read again after 3 s, in both forms
        assert_eq!(p.deadline(), Some(t + NOISE_AGAIN[0]));
        p.timer(t + NOISE_AGAIN[0], &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 8, NOISE_READ_APP)]);
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_READ, 9, &[])]);
        // Answered in the second form: no more rounds, and that form is
        // the one read back with
        p.received(&answer(0x401E, 9, &hex("01 05 00")), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        assert_eq!(p.noise_read, &[] as &[u8]);
        // Ear (open) has no noise control: nothing offered all the same
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn models_without_noise_control_or_no_answer() {
        let (_, out) = started(&hex("57 B1"), OFF);
        assert!(out.status.noise_modes.is_empty());
        let (_, out) = started(&hex("81 B1"), ANC_LOW);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 3);
        // Nothing answers: every request given up in turn, the noise read
        // once more without its payload, then both again after each pause,
        // nothing offered
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        let mut sent = out.take_sent();
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent.extend(out.take_sent());
        }
        assert_eq!(sent.len(), 7 + 2 * NOISE_AGAIN.len());
        assert_eq!(sent[5], frame(NOISE_READ, 6, &[]));
        assert_eq!(sent[6], frame(MULTI_READ, 7, &[]));
        assert_eq!(sent[7], frame(NOISE_READ, 8, NOISE_READ_APP));
        assert_eq!(sent[12], frame(NOISE_READ, 13, &[]));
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
        assert!(restarts_for_multipoint(0xB187));
        assert!(!restarts_for_multipoint(0xB162));
        // Sources disagree on Ear (3a)
        assert!(!restarts_for_multipoint(0xB190));
    }

    #[test]
    fn multipoint_is_written_and_read_back() {
        // Ear (a)
        let (mut p, mut out) = started(&hex("62 B1"), OFF);
        p.set_multipoint(true, &mut out);
        // Sequence 8: the equalizer's preset read took 7
        assert_eq!(out.take_sent(), [frame(MULTI_WRITE, 8, &[0x01])]);
        p.received(&answer(0x701A, 8, &[]), &mut out);
        // Shown only once read back
        assert_eq!(out.status.multipoint, Some(false));
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(MULTI_READ, 9, &[])]);
        p.received(&answer(0x4027, 9, &[0x01]), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(p.deadline(), None);
        // Changed elsewhere: the report brings a read
        p.received(&answer(MULTI_PUSH, 1, &[0x00]), &mut out);
        assert_eq!(out.take_sent(), [frame(MULTI_READ, 10, &[])]);
        assert_eq!(out.status.multipoint, Some(true));
        p.received(&answer(0x4027, 10, &[0x00]), &mut out);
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
        // Acknowledged, read back three times as off: given up, still off
        p.set_multipoint(true, &mut out);
        p.received(&answer(0x701A, 8, &[]), &mut out);
        for seq in [10, 11, 12] {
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
        assert_eq!(sent, READ_BACKS.len());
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

    /// The custom bands' answer or write of the sheet's example: Ear (2),
    /// bass +3, mid 0, treble -2 dB at 3400 Hz
    fn ear2_bands() -> [Band; 3] {
        [
            Band { gain: 3.0, hz: 140.0, q: 0.8 },
            Band { gain: 0.0, hz: 980.0, q: 0.7 },
            Band { gain: -2.0, hz: 3400.0, q: 1.0 },
        ]
    }

    #[test]
    fn equalizer_frames() {
        assert_eq!(frame(PRESET_READ, 0x20, &[]), hex("55 60 01 1F C0 00 00 20 4C C5"));
        assert_eq!(frame(PRESET_WRITE, 0x21, &[0x03, 0x00]), hex("55 60 01 10 F0 02 00 21 03 00 26 93"));
        assert_eq!(frame(PRESET_WRITE, 0x22, &[0x00, 0x00]), hex("55 60 01 10 F0 02 00 22 00 00 D6 63"));
        assert_eq!(frame(CMF_PRESET_READ, 0x23, &[]), hex("55 60 01 50 C0 00 00 23 59 0A"));
        assert_eq!(frame(CMF_PRESET_WRITE, 0x24, &[0x01, 0x00]), hex("55 60 01 1D F0 02 00 24 01 00 EB 32"));
        assert_eq!(frame(CUSTOM_READ, 0x25, &[]), hex("55 60 01 44 C0 00 00 25 E9 0B"));
        let write = hex("55 60 01 41 F0 35 00 28 03 00 00 40 C0
             01 00 00 00 00 00 00 75 44 33 33 33 3F
             02 00 00 00 C0 00 80 54 45 00 00 80 3F
             00 00 00 40 40 00 00 0C 43 CD CC 4C 3F
             00 00 00 00 00 00 00 00 00 34 89");
        assert_eq!(frame(CUSTOM_WRITE, 0x28, &custom_payload(&ear2_bands())), write);
        // Read back in the same layout
        assert_eq!(custom_reported(&write[HEADER..write.len() - 2]), Some(ear2_bands()));
        // All flat: no gain before the bands (+0.0, not -0.0)
        let flat = custom_payload(&default_bands(6900.0));
        assert_eq!(flat.len(), 53);
        assert_eq!(flat[1..5], [0, 0, 0, 0]);
    }

    #[test]
    fn custom_bands_not_understood() {
        let good = custom_payload(&ear2_bands());
        assert!(custom_reported(&good).is_some());
        // Another count, cut short, a band twice, a type not known, NaN
        let mut other = good.clone();
        other[0] = 2;
        assert_eq!(custom_reported(&other), None);
        assert_eq!(custom_reported(&good[..40]), None);
        let mut twice = good.clone();
        twice[5 + RECORD] = PEAK;
        assert_eq!(custom_reported(&twice), None);
        let mut kind = good.clone();
        kind[5] = 0x07;
        assert_eq!(custom_reported(&kind), None);
        let mut nan = good.clone();
        nan[6..10].copy_from_slice(&f32::NAN.to_le_bytes());
        assert_eq!(custom_reported(&nan), None);
    }

    #[test]
    fn equalizer_by_model() {
        let buds_pro_2 = eq_model(0xB172).unwrap();
        assert_eq!(
            (buds_pro_2.read, buds_pro_2.write, buds_pro_2.custom),
            (CMF_PRESET_READ, CMF_PRESET_WRITE, Some(6))
        );
        assert_eq!(buds_pro_2.presets.len(), 6);
        assert_eq!(eq_model(0xB187).unwrap().presets, CMF_PRESETS);
        let plus = eq_model(0xB184).unwrap();
        assert!(plus.presets.iter().all(|(v, _)| *v != 0x00 && *v != 0x07));
        assert_eq!(plus.presets.len(), 5);
        // Every CMF model with a known list has the custom bands
        for m in [0xB168, 0xB172, 0xB187, 0xB195, 0xB179, 0xB197, 0xB184, 0xB185, 0xB189] {
            assert_eq!(eq_model(m).unwrap().custom, Some(CMF_CUSTOM), "{m:04X}");
            assert_eq!(eq_model(m).unwrap().read, CMF_PRESET_READ, "{m:04X}");
        }
        // Sources disagree, or only one gives the set: none
        for m in [0xB175, 0xB174, 0xB193] {
            assert!(eq_model(m).is_none(), "{m:04X}");
        }
        // Nothing's earbuds: the two presets every source numbers alike
        let ear2 = eq_model(0xB155).unwrap();
        assert_eq!((ear2.read, ear2.write, ear2.custom), (PRESET_READ, PRESET_WRITE, None));
        assert_eq!(ear2.presets, NOTHING_PRESETS);
    }

    #[test]
    fn nothing_presets_written_and_read_back() {
        // Ear (a): More Bass in force by one numbering, Voice by the other:
        // none of the two offered
        let (mut p, mut out) = started(&hex("62 B1"), OFF);
        p.received(&answer(0x401F, 1, &[0x03]), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Balanced", "More Treble"]);
        assert_eq!(eq.preset, None);
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        p.set_eq_preset(1, &mut out);
        assert_eq!(out.take_sent(), [frame(PRESET_WRITE, 8, &[0x02, 0x00])]);
        p.received(&answer(0x7010, 8, &[]), &mut out);
        // Shown only once read back
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(PRESET_READ, 9, &[])]);
        p.received(&answer(0x401F, 9, &[0x02]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        assert_eq!(p.deadline(), None);
        // Not offered: not written; custom bands not offered
        p.set_eq_preset(2, &mut out);
        p.set_eq_gains(&[10, 0, 0], &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn cmf_presets_and_custom_bands() {
        // CMF Buds Pro 2: Pop in force, flat bands
        let (mut p, mut out) = started(&hex("72 B1"), OFF);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Dirac OPTEO", "Pop", "Rock", "Classical", "Electronic", "Enhance vocals"]);
        assert_eq!(eq.preset, Some(1));
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [140, 980, 6900]);
        assert_eq!(eq.bands[0], EqBand { hz: 140, min: -60, max: 60, step: 10 });
        assert_eq!(eq.gains, [0, 0, 0]);
        // Rock
        p.set_eq_preset(2, &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_WRITE, 9, &[0x01, 0x00])]);
        p.received(&answer(0x701D, 9, &[]), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_READ, 10, &[])]);
        p.received(&answer(0x4050, 10, &[0x01]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // Custom bands: Custom first, then the bands with the frequencies
        // and Q the earbuds reported
        p.set_eq_gains(&[30, 0, -20], &mut out);
        let mut bands = default_bands(6900.0);
        bands[0].gain = 3.0;
        bands[2].gain = -2.0;
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_WRITE, 11, &[CMF_CUSTOM, 0x00])]);
        p.received(&answer(0x701D, 11, &[]), &mut out);
        assert_eq!(out.take_sent(), [frame(CUSTOM_WRITE, 12, &custom_payload(&bands))]);
        p.received(&answer(0x7041, 12, &[]), &mut out);
        // Shown only once read back
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0, 0, 0]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_READ, 13, &[])]);
        p.received(&answer(0x4050, 13, &[CMF_CUSTOM]), &mut out);
        assert_eq!(out.take_sent(), [frame(CUSTOM_READ, 14, &[])]);
        p.received(&answer(0x4044, 14, &custom_payload(&bands)), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!((eq.preset, eq.gains), (None, vec![30, 0, -20]));
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn custom_bands_ignored_or_refused() {
        // CMF Buds 2 Plus; acknowledged but ignored (spatial audio on):
        // gains stay as read after two read-backs
        let (mut p, mut out) = started(&hex("84 B1"), OFF);
        p.set_eq_gains(&[60, 60, 60], &mut out);
        let mut reads = 0;
        loop {
            // Every request answered as it is sent: the old values read
            while let Some(f) = out.take_sent().pop() {
                let command = u16::from_le_bytes([f[3], f[4]]);
                let payload = match command {
                    CMF_PRESET_READ => vec![0x03],
                    CUSTOM_READ => custom_payload(&default_bands(6900.0)),
                    _ => Vec::new(),
                };
                reads += usize::from(command == CUSTOM_READ);
                p.received(&answer(answer_to(command), f[7], &payload), &mut out);
            }
            let Some(at) = p.deadline() else { break };
            p.timer(at, &mut out);
        }
        assert_eq!(reads, READ_BACKS.len());
        let eq = out.status.eq.clone().unwrap();
        assert_eq!((eq.preset, eq.gains), (Some(0), vec![0, 0, 0]));
        // Refused: no read-back
        p.set_eq_gains(&[10, 10, 10], &mut out);
        out.take_sent();
        p.received(&answer(0x701D, 1, &[]), &mut out);
        out.take_sent();
        p.received(&refusal(0x7041, 2, &[]), &mut out);
        assert!(p.gains_asked.is_none());
        p.received(&refusal(0x701D, 2, &[]), &mut out);
        assert!(p.preset_asked.is_none());
        // A model without custom bands (Nothing's): never written
        let (mut p, mut out) = started(&hex("62 B1"), OFF);
        assert!(out.status.eq.as_ref().unwrap().bands.is_empty());
        p.set_eq_gains(&[10, 10, 10], &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn no_equalizer_without_a_model_or_an_answer() {
        // Ear (open): no reads
        let (_, out) = started(&hex("74 B1"), OFF);
        assert_eq!(out.status.eq, None);
        // No answer to the preset read: nothing offered
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        for (command, payload) in [
            (0x4001, &b"4.0"[..]),
            (0x7001, &[]),
            (0x401C, &[0x55, 0xB1]),
            (0x4007, &[]),
            (0x401E, &[0x01, OFF, 0x00]),
            (0x4027, &[0x01]),
        ] {
            p.received(&answer(command, 1, payload), &mut out);
        }
        assert_eq!(out.take_sent().last(), Some(&frame(PRESET_READ, 7, &[])));
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn another_apps_equalizer_is_watched() {
        let mut p = Noise::new();
        let mut out = Out::default();
        // Before the model: a preset answer cannot be placed
        p.observe(&answer(0x4050, 1, &[0x01]), true, &mut out);
        assert_eq!(out.status.eq, None);
        p.observe(&answer(0x401C, 2, &[0x79, 0xB1]), true, &mut out);
        p.observe(&answer(0x4050, 3, &[0x01]), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.observe(&answer(0x4044, 4, &custom_payload(&ear2_bands())), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, -20]);
        // The app's write alone changes nothing; its acknowledgement leaves
        // the preset unknown, the read brings it
        p.observe(&frame(CMF_PRESET_WRITE, 5, &[0x06, 0x00]), false, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.observe(&answer(0x701D, 5, &[]), true, &mut out);
        assert_eq!(out.status.eq, None);
        p.observe(&answer(0x4050, 6, &[0x06]), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, -20]);
        // Bands written: unknown until read
        p.observe(&answer(0x7041, 7, &[]), true, &mut out);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        // A read answer as the app's request is never a report
        p.observe(&answer(0x4050, 8, &[0x03]), false, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn cmf_frames() {
        // The model read and a CMF Buds Pro 2's answer (B187)
        assert_eq!(frame(MODEL_READ, 0x46, &[]), hex("55 60 01 1C C0 00 00 46 88 EF"));
        let f = one(&hex("55 60 01 1C 40 02 00 46 87 B1 E2 08"));
        assert_eq!((f.command, model(&f.payload)), (0x401C, Some(0xB187)));
        // The preset read, an answer (Dirac OPTEO), and the writes of
        // Dirac OPTEO, Dirac (CMF Buds 2a) and Custom
        assert_eq!(frame(CMF_PRESET_READ, 0x39, &[]), hex("55 60 01 50 C0 00 00 39 D8 C1"));
        let f = one(&hex("55 60 01 50 40 02 00 39 00 00 FD 90"));
        assert_eq!((f.command, f.payload.as_slice()), (0x4050, &[0x00, 0x00][..]));
        assert_eq!(frame(CMF_PRESET_WRITE, 0x3A, &[0x00, 0x00]), hex("55 60 01 1D F0 02 00 3A 00 00 8A A4"));
        assert_eq!(frame(CMF_PRESET_WRITE, 0x3B, &[0x07, 0x00]), hex("55 60 01 1D F0 02 00 3B 07 00 D9 54"));
        assert_eq!(frame(CMF_PRESET_WRITE, 0x3C, &[CMF_CUSTOM, 0x00]), hex("55 60 01 1D F0 02 00 3C 06 00 69 05"));
        assert_eq!(frame(MULTI_READ, 0x47, &[]), hex("55 60 01 27 C0 00 00 47 AC EA"));
        assert_eq!(frame(CODEC_READ, 0x48, &[]), hex("55 60 01 29 C0 00 00 48 85 2F"));
    }

    /// The value the preset named `name` writes on `model`; None: not offered
    fn preset_value(model: u16, name: &str) -> Option<u8> {
        eq_model(model)?.presets.iter().find(|(_, n)| *n == name).map(|(v, _)| *v)
    }

    #[test]
    fn dirac_by_model() {
        for m in [0xB168, 0xB172, 0xB187, 0xB195, 0xB179, 0xB197] {
            assert_eq!(preset_value(m, "Dirac OPTEO"), Some(0x00), "{m:04X}");
            assert_eq!(preset_value(m, "Dirac"), None, "{m:04X}");
        }
        assert_eq!(preset_value(0xB185, "Dirac"), Some(0x07));
        assert_eq!(preset_value(0xB185, "Dirac OPTEO"), None);
        for m in [0xB184, 0xB189] {
            assert!(eq_model(m).unwrap().presets.iter().all(|(v, _)| *v != 0x00 && *v != 0x07), "{m:04X}");
        }
        // The rest numbered alike on every CMF model with a list
        for m in [0xB168, 0xB172, 0xB179, 0xB184, 0xB185, 0xB189] {
            let names: Vec<_> = [("Pop", 3), ("Rock", 1), ("Electronic", 2), ("Enhance vocals", 4), ("Classical", 5)]
                .into_iter()
                .map(|(n, v)| (preset_value(m, n), v))
                .collect();
            assert!(names.iter().all(|(got, v)| *got == Some(*v)), "{m:04X}");
        }
        // Custom is never one of the presets: it plays the bands
        for m in [0xB168, 0xB185, 0xB189] {
            assert!(eq_model(m).unwrap().presets.iter().all(|(v, _)| *v != CMF_CUSTOM));
        }
    }

    #[test]
    fn dirac_written_with_the_models_value() {
        // CMF Buds 2 (B179): 0x00, which the earlier table sent as 0x07
        let (mut p, mut out) = started(&hex("79 B1"), OFF);
        p.set_eq_preset(0, &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_WRITE, 9, &[0x00, 0x00])]);
        // CMF Buds 2a (B185): 0x07
        let (mut p, mut out) = started(&hex("85 B1"), OFF);
        assert_eq!(out.status.eq.as_ref().unwrap().presets[0], "Dirac");
        p.set_eq_preset(0, &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_WRITE, 9, &[0x07, 0x00])]);
        // Its custom bands: Custom first
        p.received(&answer(0x701D, 9, &[]), &mut out);
        p.set_eq_gains(&[10, 0, 0], &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_WRITE, 10, &[CMF_CUSTOM, 0x00])]);
    }

    #[test]
    fn custom_bands_treble_by_model() {
        let treble = |m| eq_model(m).unwrap().treble_hz;
        for m in [0xB168, 0xB172, 0xB187, 0xB195, 0xB179, 0xB197, 0xB184, 0xB185] {
            assert_eq!(treble(m), 6900.0, "{m:04X}");
        }
        assert_eq!(treble(0xB189), 3400.0);
        // Nothing answered yet: the bands written with the model's own
        // treble frequency
        let mut p = Noise::new();
        let mut out = Out::default();
        p.received(&answer(0x401C, 1, &[0x89, 0xB1]), &mut out);
        out.take_sent();
        p.queue.clear();
        p.waiting = None;
        p.set_eq_gains(&[0, 0, 20], &mut out);
        assert_eq!(out.take_sent(), [frame(CMF_PRESET_WRITE, 2, &[CMF_CUSTOM, 0x00])]);
        p.received(&answer(0x701D, 2, &[]), &mut out);
        let sent = out.take_sent().concat();
        let mut bands = default_bands(3400.0);
        bands[2].gain = 2.0;
        assert_eq!(sent[HEADER..sent.len() - 2], custom_payload(&bands)[..]);
        assert_eq!(p.eq_model().unwrap().presets, CMF_PRESETS_CLIP);
    }

    #[test]
    fn noise_modes_by_model() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        for m in [0xB164, 0xB172, 0xB187, 0xB195, 0xB184, 0xB175, 0xB190] {
            assert_eq!(model_modes(m), Some(&ALL_MODES[..]), "{m:04X}");
        }
        for m in [0xB163, 0xB181, 0xB179, 0xB197] {
            assert_eq!(model_modes(m), Some(&[Off, Anc, Transparency][..]), "{m:04X}");
        }
        for m in [0xB168, 0xB185] {
            assert_eq!(model_modes(m), Some(&[Off, Transparency][..]), "{m:04X}");
        }
        assert_eq!(model_modes(0xB157), Some(&[][..]));
        assert_eq!(model_modes(0xB189), None);
        // CMF Buds Pro: adaptive never offered
        let (_, out) = started(&hex("63 B1"), ANC_MID);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(!out.status.noise_modes.contains(&Adaptive));
    }

    #[test]
    fn a_single_noise_cancelling_level_is_shown_never_written() {
        // CMF Buds 2a reports its noise cancelling: shown, not offered, and
        // a write of it is never sent
        for m in ["85 B1", "68 B1"] {
            let (mut p, mut out) = started(&hex(m), ANC_HIGH);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
            assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
            p.set_noise(NoiseMode::NoiseCancellation, &mut out);
            assert!(out.take_sent().is_empty());
            assert_eq!(p.deadline(), None);
            // Off is written as usual
            p.set_noise(NoiseMode::Off, &mut out);
            assert_eq!(out.take_sent(), [frame(NOISE_WRITE, 9, &[0x01, OFF, 0x00])]);
        }
    }

    #[test]
    fn ldac_by_model() {
        for m in [0xB184, 0xB187, 0xB195, 0xB172] {
            assert_eq!(model_codecs(m), Some(&[CodecKind::Ldac][..]), "{m:04X}");
        }
        // Only one source names these: asked, and set back without the codec
        for m in [0xB175, 0xB189] {
            assert_eq!(model_codecs(m), None, "{m:04X}");
        }
    }

    #[test]
    fn single_battery_of_a_neckband() {
        // CMF Neckband Pro: one battery, shown on both sides
        let mut p = Noise::new();
        let mut out = Out::default();
        p.received(&answer(0x4007, 1, &hex("01 06 C6")), &mut out);
        let b = Some(BudBattery { percent: 70, charging: true });
        assert_eq!((out.status.left, out.status.right, out.status.case), (b, b, None));
    }

    #[test]
    fn only_known_writes_are_ever_sent() {
        // Firmware update has no known id; these are known and never sent:
        // debug, calibration, gestures, clock, find, ear tip test, long
        // battery mode
        for c in [0xFC08, 0xFC09, 0xF012, 0xF003, 0xF00A, 0xF002, 0xF014, 0xF068] {
            assert!(!sendable(c), "{c:04X}");
        }
        for c in WRITES {
            assert!(sendable(c));
        }
        // Every request of every path, for models of each kind
        for m in ["55 B1", "72 B1", "85 B1", "89 B1", "84 B1", "99 B1", "57 B1"] {
            let (mut p, mut out) = started(&hex(m), OFF);
            let mut sent = Vec::new();
            for mode in ALL_MODES {
                p.set_noise(mode, &mut out);
            }
            for i in 0..8 {
                p.set_eq_preset(i, &mut out);
            }
            p.set_eq_gains(&[60, -60, 0], &mut out);
            p.set_multipoint(true, &mut out);
            p.received(&answer(MULTI_PUSH, 1, &[0x01]), &mut out);
            for _ in 0..100 {
                sent.extend(out.take_sent());
                let Some(at) = p.deadline() else { break };
                p.timer(at, &mut out);
            }
            for f in &sent {
                let command = u16::from_le_bytes([f[3], f[4]]);
                assert!(sendable(command), "{m}: {command:04X}");
            }
            // A stray request never gets past the guard
            p.push(0xF002, &[0x06, 0x01]);
            assert!(p.queue.iter().all(|(c, _)| sendable(*c)));
        }
    }

    #[test]
    fn truncated_and_malformed_answers() {
        let (mut p, mut out) = started(&hex("72 B1"), OFF);
        let before = out.status.clone();
        // An empty preset answer, an empty model answer, a cut battery
        // report, a noise answer without a whole group
        p.received(&answer(0x4050, 1, &[]), &mut out);
        p.received(&answer(0x4007, 2, &hex("03 02")), &mut out);
        p.received(&answer(0x401E, 3, &hex("01 01")), &mut out);
        p.received(&answer(0x4044, 4, &hex("03 00 00")), &mut out);
        assert_eq!(out.status, before);
        // A frame cut short: nothing until the rest comes
        let full = answer(0x4050, 5, &[0x01]);
        assert!(p.frames.feed(&full[..6]).is_empty());
        assert_eq!(p.frames.feed(&full[6..]).len(), 1);
        // A model answer of one byte: no model, the equalizer stays as it is
        let mut p = Noise::new();
        let mut out = Out::default();
        p.received(&answer(0x401C, 1, &[0x72]), &mut out);
        assert_eq!(p.model, None);
        assert!(p.queue.is_empty());
    }
}

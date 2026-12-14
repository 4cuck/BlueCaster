//! SoundPEATS earbuds with LDAC have a setting in SoundPEATS' app that turns
//! LDAC on and off. A profile that asks for LDAC turns it on the same way
//! ([`super::CodecSwitch`]), and turns it off again when LDAC still did not
//! come of it.
//!
//! The app speaks to the earbuds over their serial port service, which has no
//! service class of SoundPEATS' own. The earbuds of one model answered on
//! RFCOMM channel 11 and the same on 12, so those two are tried when the
//! service is not found, then channel 1, where SoundPEATS' app looks last. A packet is `FF | version | flags (00: no checksum) |
//! payload length | vendor (2 bytes) | command (2 bytes) | payload`, big
//! endian. A request has version 04; an answer was seen with 03 and with 04.
//! The commands are under vendor 0x000A. An answer carries the request's
//! command with the top bit set, and its payload starts with a status (0: done)
//! followed by the value. Some firmware answers without the top bit: such an
//! answer is taken only for the read waiting for it, and only with a status
//! in it (a read itself has no payload). Commands sent right after the channel
//! opens go unanswered, so the first one waits a moment. Answers do not always
//! come, so a read is sent again when none does; a write is never sent twice.
//!
//! A place where the firmware read gets no answer, or one not of SoundPEATS'
//! shape, is closed, and the places after it are tried, each once. Noise
//! control first reads the firmware string again a few times with growing
//! pauses (about 40 seconds in all), as the earbuds may take a while to
//! settle once connected.
//!
//! Commands used, and nothing else:
//!
//! - 0x0309 reads the firmware string, `<model>_<yyyymmdd>_V<x.y.z>` (`v` or
//!   `V`, two version numbers or more), with or without a status before it;
//! - 0x0338 reads LDAC (00 off, 01 on), 0x0339 writes it;
//! - 0x0314 reads multipoint (00 off, 01 on). It is never written: only
//!   the write that turns it on is known, so multipoint is not offered;
//! - 0x0310 reads the noise mode (00 off, 01 noise cancelling, 02
//!   transparency), 0x0311 writes it ([`CONTROL`]);
//! - 0x0306, 0x0307 and 0x0323 read the left, right and case battery in
//!   percent (the case's: the last level the buds got from it);
//! - under vendor 0x001D, the chip maker's (Qualcomm's) commands, framed as
//!   in [`super::moondrop`]: the feature list, and the equalizer (below).
//!
//! Turning multipoint on turns LDAC off. What turning LDAC on does to
//! multipoint is not known, and multipoint is never written back: so LDAC is
//! not turned on while multipoint reads on.
//!
//! The vendor id 0x000A is not SoundPEATS' own: other makers' earbuds (EarFun's
//! among them, see [`super::earfun`]) use it on the same service with commands
//! of their own, and EarFun's answer the firmware read in the same shape. So
//! nothing is written unless the earbuds first answer the firmware read with
//! a string of that shape whose model code is SoundPEATS' (`S<n>`, `T<n>`,
//! `ZKLX...` or one listed; EarFun's start `TW`), then the LDAC and
//! multipoint reads with exactly a status of 0 and a value of 00 or 01.
//!
//! Noise control reads the firmware string first, the same way. Off, noise
//! cancelling and transparency are offered once the noise mode reads as one
//! of them; a mode whose write is answered with a status other than 0 is
//! dropped. A mode is written once and never again, even without an answer
//! (a repeated write plays the earbuds' voice prompt again): the earbuds
//! answer it with the new mode under the read's command, else it is read
//! back. No notice of a change made on the earbuds is known, so the mode is
//! read again every 30 seconds, the batteries every 5 minutes.
//!
//! The equalizer is that of the earbuds' Qualcomm chip, its music
//! processing feature (5), offered when the chip's feature list holds it
//! (earbuds that do not answer the list get no equalizer). Only the user bands are
//! offered: the earbuds name none of their presets. The presets are read
//! (the user bands are id 0x3F), then the one in force, the band count and
//! the bands with their frequencies, Qs, filter types and gains (1/60 dB),
//! in the layout [`super::moondrop`] reads. A change writes only the gains
//! (command 6: first band, last band, a gain each), after choosing the user
//! bands as the preset in force when another one is: the bands play only
//! while chosen. The earbuds apply it a moment after answering, so the
//! bands are read back after a pause; the write is never sent again. Their
//! gains show while they are the preset in force. Notices of feature 5 are
//! asked for, and one makes the bands read again. SoundPEATS' app has a
//! second equalizer of its own, written band by band and never read; it is
//! not used, as its band frequencies are not known.
//!
//! While another app controls the earbuds, the mode and batteries are taken
//! from the earbuds' answers to that app's reads, and the mode from their
//! answer to its write too, which carries the new mode. Multipoint is shown
//! from their answers to that app's multipoint reads, the user bands from
//! their answers to its equalizer reads. Nothing is taken until the earbuds
//! answered that app's firmware read with a string of
//! SoundPEATS' shape: before it, the earbuds may be another maker's.
//!
//! No Device ID record or service of SoundPEATS' own is known: developer
//! mode's "Always" uses the protocol, and earbuds that name no maker get a
//! probe ([`super::probe`]): the firmware read alone, up to three times
//! 1.5 s apart, on a serial port record SDP lists. Not tried with real
//! earbuds yet ([`super::Vendor::untested`]); the LDAC write was never seen
//! on the wire.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudBattery, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::moondrop::{
    self as gaia, Curve, EQ_COUNT, EQ_CURVE_READ, EQ_CURVE_WRITE, EQ_PRESETS, EQ_SELECT, EQ_SELECTED, MUSIC, USER_SET,
};
use super::{Asked, CodecSwitch};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 4] = [Place::Service(SERIAL_PORT), Place::Channel(11), Place::Channel(12), Place::Channel(1)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const START: u8 = 0xFF;
const VERSION: u8 = 0x04;
const VENDOR: u16 = 0x000A;
const ANSWER: u16 = 0x8000;
const FIRMWARE_READ: u16 = 0x0309;
const LDAC_READ: u16 = 0x0338;
const LDAC_WRITE: u16 = 0x0339;
const MULTIPOINT_READ: u16 = 0x0314;
const NOISE_READ: u16 = 0x0310;
const NOISE_WRITE: u16 = 0x0311;
const LEFT_READ: u16 = 0x0306;
const RIGHT_READ: u16 = 0x0307;
const CASE_READ: u16 = 0x0323;

const OFF: u8 = 0x00;
const ON: u8 = 0x01;

/// How long the earbuds are given after the channel opens
const OPEN_SETTLE: Duration = Duration::from_millis(600);
/// How long the answer to one read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2000);
/// How often a read is sent when no answer comes
const READ_TRIES: usize = 2;
/// How long the earbuds are given to answer a write, or to restart for it
const WRITE_WAIT: Duration = Duration::from_secs(4);
/// Bytes kept while no packet fits (more: not SoundPEATS' protocol)
const MAX_BUFFER: usize = 1024;
/// Bytes a packet may lack of the length it announces ([`Packets::short`])
const MAX_SHORT: usize = 2;
/// How long the rest of a packet begun is waited for while a stream runs
const SHORT_WAIT: Duration = Duration::from_millis(200);

/// Everything ever sent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    FirmwareRead,
    LdacRead,
    MultipointRead,
    Ldac(bool),
    NoiseRead,
    /// A noise mode's value
    Noise(u8),
    LeftRead,
    RightRead,
    CaseRead,
    /// A request of the chip maker's (Qualcomm's) commands under vendor
    /// 0x001D: feature, command, payload
    Gaia(u8, u8, GaiaArg),
}

/// A GAIA request's payload
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GaiaArg {
    None,
    Byte(u8),
    /// All bands, this many: the first and the last
    Bands(u8),
}

impl Request {
    fn command(self) -> u16 {
        match self {
            Request::FirmwareRead => FIRMWARE_READ,
            Request::LdacRead => LDAC_READ,
            Request::MultipointRead => MULTIPOINT_READ,
            Request::Ldac(_) => LDAC_WRITE,
            Request::NoiseRead => NOISE_READ,
            Request::Noise(_) => NOISE_WRITE,
            Request::LeftRead => LEFT_READ,
            Request::RightRead => RIGHT_READ,
            Request::CaseRead => CASE_READ,
            Request::Gaia(feature, command, _) => gaia::word(feature, gaia::COMMAND, command),
        }
    }

    fn packet(self) -> Vec<u8> {
        if let Request::Gaia(feature, command, arg) = self {
            return match arg {
                GaiaArg::None => gaia::packet(feature, command, &[]),
                GaiaArg::Byte(b) => gaia::packet(feature, command, &[b]),
                GaiaArg::Bands(n) => gaia::packet(feature, command, &[0, n.saturating_sub(1)]),
            };
        }
        let payload: &[u8] = match self {
            Request::Ldac(true) => &[ON],
            Request::Ldac(false) => &[OFF],
            Request::Noise(value) => &[value],
            _ => &[],
        };
        let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
        p.extend(VENDOR.to_be_bytes());
        p.extend(self.command().to_be_bytes());
        p.extend(payload);
        p
    }

    /// A read: the only kind ever sent again
    fn is_read(self) -> bool {
        !matches!(self, Request::Ldac(_) | Request::Noise(_) | Request::Gaia(gaia::BASIC, NOTICES, _))
    }
}

/// A packet read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    vendor: u16,
    command: u16,
    payload: Vec<u8>,
}

/// Cuts the bytes received into packets: one may come in pieces, one piece
/// may hold several
#[derive(Default)]
struct Packets {
    buf: Vec<u8>,
}

impl Packets {
    fn feed(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == START) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            if b.len() < 8 {
                break;
            }
            // A stray FF: no packet starts there
            if !matches!(b[1], 0x03 | 0x04) || b[2] != 0x00 {
                self.buf.remove(0);
                continue;
            }
            let total = 8 + usize::from(b[3]);
            if b.len() < total {
                break;
            }
            out.push(Packet {
                vendor: u16::from_be_bytes([b[4], b[5]]),
                command: u16::from_be_bytes([b[6], b[7]]),
                payload: b[8..total].to_vec(),
            });
            self.buf.drain(..total);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }

    /// The packet begun in the buffer, taken as it is once its last bytes
    /// were waited for long enough: some firmware announces a length 1 or 2
    /// bytes longer than it sends. None when more is missing, or no packet
    /// is begun.
    fn short(&mut self) -> Option<Packet> {
        let b = &self.buf;
        // `feed` left a valid header at the start, if 8 bytes are there
        if b.len() < 8 {
            return None;
        }
        let missing = (8 + usize::from(b[3])).checked_sub(b.len())?;
        if !(1..=MAX_SHORT).contains(&missing) {
            return None;
        }
        let p = Packet {
            vendor: u16::from_be_bytes([b[4], b[5]]),
            command: u16::from_be_bytes([b[6], b[7]]),
            payload: b[8..].to_vec(),
        };
        self.buf.clear();
        Some(p)
    }
}

/// What an answer to a command says
#[derive(Debug, Clone, PartialEq, Eq)]
enum Reply {
    /// Status 0, and what follows it
    Done(Vec<u8>),
    /// A status other than 0
    Refused(u8),
    /// No status in it
    Empty,
}

/// The packet as the answer to `command`: SoundPEATS' vendor id and the
/// command with the top bit set, nothing else
fn reply(p: &Packet, command: u16) -> Option<Reply> {
    answer(p, command, false)
}

/// The packet as the answer to the read `command`, sent and not answered
/// yet: as [`reply`], or the command without the top bit (some firmware
/// answers so) with something in it. A read carries no payload, so the read
/// itself, echoed, is never taken for its answer. Only for reads: a write's
/// own bytes would pass for a status.
fn read_reply(p: &Packet, command: u16) -> Option<Reply> {
    answer(p, command, true)
}

/// [`reply`], or with `waiting` [`read_reply`]. The firmware string comes
/// with a status before it or without one: it is always [`Reply::Done`]
/// with the status taken off, if there was one.
fn answer(p: &Packet, command: u16, waiting: bool) -> Option<Reply> {
    let ours = p.vendor == VENDOR
        && (p.command == command | ANSWER || (waiting && p.command == command && !p.payload.is_empty()));
    if !ours {
        return None;
    }
    if command == FIRMWARE_READ {
        let text = p.payload.strip_prefix(&[0x00]).unwrap_or(&p.payload);
        return Some(Reply::Done(text.to_vec()));
    }
    Some(status(&p.payload))
}

fn status(payload: &[u8]) -> Reply {
    match *payload {
        [0x00, ref rest @ ..] => Reply::Done(rest.to_vec()),
        [status, ..] => Reply::Refused(status),
        [] => Reply::Empty,
    }
}

/// An on/off value: exactly one byte, 00 or 01
fn switch_value(r: &Reply) -> Option<bool> {
    match r {
        Reply::Done(v) if v.as_slice() == [OFF] => Some(false),
        Reply::Done(v) if v.as_slice() == [ON] => Some(true),
        _ => None,
    }
}

/// The model code of a firmware string `<model>_<yyyymmdd>_V<x.y.z>`; None
/// when the string is not of that shape. The model code may hold `_` and
/// `-` itself (`T28_Pro`, EarFun's `TW500_3072`).
pub(super) fn model_code(firmware: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(firmware).ok()?.trim_end_matches(['\0', ' ']);
    let mut parts = text.rsplitn(3, '_');
    let (version, date, model) = (parts.next()?, parts.next()?, parts.next()?);
    let model_ok = model.len() <= 32
        && model.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let date_ok = date.len() == 8 && digits(date) && {
        let n = |r: std::ops::Range<usize>| date[r].parse::<u32>().unwrap_or(0);
        (2000..2100).contains(&n(0..4)) && (1..=12).contains(&n(4..6)) && (1..=31).contains(&n(6..8))
    };
    let version_ok =
        version.strip_prefix(['V', 'v']).is_some_and(|v| v.split('.').count() >= 2 && v.split('.').all(digits));
    (model_ok && date_ok && version_ok).then_some(model)
}

/// Whose earbuds a firmware string's model code names. SoundPEATS' and
/// EarFun's earbuds answer the same firmware read in the same shape: only
/// the code tells them apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Maker {
    SoundPeats,
    EarFun,
    /// Neither code known: another maker's earbuds, or a model not known
    Other,
}

/// SoundPEATS' model codes that follow no pattern of [`maker_of`]
const SOUNDPEATS_CODES: [&str; 60] = [
    "AIR4-BS590R2E",
    "AIR4PRO-BS588R2E",
    "Air3Pro",
    "BS343RB",
    "BS390RB",
    "BS519W2D",
    "BT5106-3040",
    "BT5107",
    "BT893X",
    "BT893XPro",
    "QCC3040",
    "QCC3040Q30HD",
    "QCC3046Q30HD",
    "QCC3046Q35HD",
    "QCC3046FORCEPRO",
    "QCC3091AIR5",
    "Q35HD",
    "HILISTENING",
    "ECHO7018",
    "JIELILIFE3",
    "JL6973Clear",
    "JL6973D8C1",
    "JL6973D8ClearPods",
    "JEILIClearDot",
    "JLLinkFree",
    "JLChatFree",
    "JLSPACELITE",
    "R1292A7018F",
    "TS03WINGS2",
    "ATS3019DK12",
    "JULI3025Lite2",
    "JULIRUNFREE",
    "JULIATS3025HearFit",
    "3007AGOFREE",
    "7034MXGOFREE",
    "7034MXGoFree2S",
    "NEW-WQ7034MXGoFree2",
    "WQ7034MXGoFree2",
    "WQT7033",
    "WUQIAIRLITE",
    "WUQIMINIHS",
    "WuQi7034MXF2",
    "WuQiEngine4",
    "WUQIRFLite2",
    "WUQIGoFree2J",
    "FREELITE",
    "RUNFREEHS",
    "OPERA03",
    "OPERA05",
    "AIR3DELUXEHSW53D",
    "CAPSULE3_PROV2",
    "CAPSULE3_PRO",
    "WINGS2",
    "SPACE_PRO",
    "AIR5_LLITE",
    "PearClipPro_Ldac",
    "T28Pro",
    "T28_Pro",
    "T57",
    "T2",
];

/// The maker a model code names: SoundPEATS' `S<n>` and `T<n>` codes, their
/// `ZKLX...` ones and those listed; EarFun's start `TW`, `HP1000` or
/// `ATVEL_` ([`super::earfun`] takes only those it knows)
pub(super) fn maker_of(code: &str) -> Maker {
    let number_after = |prefix: char| {
        code.strip_prefix(prefix).is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    if number_after('S') || number_after('T') || code.starts_with("ZKLX") || SOUNDPEATS_CODES.contains(&code) {
        Maker::SoundPeats
    } else if code.starts_with("TW") || code.starts_with("HP1000") || code.starts_with("ATVEL_") {
        Maker::EarFun
    } else {
        Maker::Other
    }
}

/// The model code when a firmware string is SoundPEATS'; logs why not
fn soundpeats_code(firmware: &[u8]) -> Option<&str> {
    let Some(code) = model_code(firmware) else {
        tracing::info!("SoundPEATS: the firmware string is not in SoundPEATS' format, nothing written");
        return None;
    };
    match maker_of(code) {
        Maker::SoundPeats => Some(code),
        Maker::EarFun => {
            tracing::info!("SoundPEATS: model code {code} is EarFun's, nothing written");
            None
        }
        Maker::Other => {
            tracing::info!("SoundPEATS: model code not known as SoundPEATS', nothing written");
            None
        }
    }
}

/// What the read of LDAC and multipoint says to do for LDAC on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    AlreadySet,
    Write,
    /// Multipoint on: LDAC is left off
    Leave,
}

fn step(ldac: bool, multipoint: bool) -> Step {
    match (ldac, multipoint) {
        (true, _) => Step::AlreadySet,
        (false, true) => Step::Leave,
        (false, false) => Step::Write,
    }
}

/// [`Asked::Written`]'s value: LDAC was off. The only value set back.
const BEFORE_OFF: u32 = OFF as u32;

fn valid_before(before: u32) -> bool {
    before == BEFORE_OFF
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// What came of a write
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// LDAC reads back as written, or the write was answered with status 0
    Accepted,
    /// Answered with a status other than 0
    Refused,
    /// LDAC still reads as before; it may change with a new connection
    Unchanged,
    /// No answer and no read back: taken as written
    NoAnswer,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// The control channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    packets: Packets,
}

/// What came of the firmware read at one place
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Identified {
    /// SoundPEATS' firmware string
    Yes,
    /// No answer, or not SoundPEATS' answer: the next place may have it
    No,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

impl<'a> Link<'a> {
    /// Opens the channel, gives the earbuds a moment, and reads the firmware
    /// string: None unless it is of SoundPEATS' shape. A place where nothing
    /// answers so is closed, and the places after it are tried, each once.
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let mut first = 0;
        loop {
            let (at, channel) = Channel::open_from(host, addr, "SoundPEATS", &PLACES[first..])?;
            tracing::info!("SoundPEATS: control channel open ({:?})", PLACES[first + at]);
            let mut link = Link { channel, packets: Packets::default() };
            match link.identify() {
                Identified::Yes => return Some(link),
                Identified::Closed => return None,
                Identified::No => {}
            }
            first += at + 1;
            if first >= PLACES.len() {
                tracing::info!("SoundPEATS: nothing answers at this place, and no other place is left");
                return None;
            }
            tracing::info!("SoundPEATS: nothing answers at this place, trying the next one");
        }
    }

    /// Gives the earbuds a moment and reads the firmware string
    fn identify(&mut self) -> Identified {
        if !self.pause(OPEN_SETTLE) {
            return Identified::Closed;
        }
        let firmware = match self.read(Request::FirmwareRead) {
            Some(Reply::Done(f)) => f,
            None if self.channel.closed() => return Identified::Closed,
            None => return Identified::No,
            Some(r) => {
                tracing::info!("SoundPEATS: the firmware string was not read ({r:?}), nothing written");
                return Identified::No;
            }
        };
        let Some(model) = soundpeats_code(&firmware) else { return Identified::No };
        tracing::info!("SoundPEATS: model code {model}");
        Identified::Yes
    }

    fn send(&mut self, request: Request) -> Result<(), Wait> {
        if self.channel.send(request.packet()) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to one of `commands` until `deadline`; other packets
    /// are passed over
    fn answer(&mut self, commands: &[u16], deadline: Instant) -> Result<(u16, Reply), Wait> {
        self.answer_by(|p| commands.iter().find_map(|&c| reply(p, c).map(|r| (c, r))), deadline)
    }

    /// The first packet `take` makes an answer of, until `deadline`; other
    /// packets are passed over
    fn answer_by(
        &mut self,
        take: impl Fn(&Packet) -> Option<(u16, Reply)>,
        deadline: Instant,
    ) -> Result<(u16, Reply), Wait> {
        loop {
            let data = match self.channel.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => {
                    // A packet shorter than it announced
                    if let Some(found) = self.packets.short().and_then(|p| take(&p)) {
                        return Ok(found);
                    }
                    return Err(Wait::Timeout);
                }
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for p in self.packets.feed(&data) {
                if let Some(found) = take(&p) {
                    return Ok(found);
                }
                others += 1;
            }
            if others > 0 {
                tracing::debug!("SoundPEATS: {others} other packets passed over");
            }
        }
    }

    /// Lets `wait` pass, passing over what comes; false when the channel
    /// closed
    fn pause(&mut self, wait: Duration) -> bool {
        let deadline = Instant::now() + wait;
        loop {
            match self.channel.receive(deadline) {
                Received::Data(d) => {
                    self.packets.feed(&d);
                }
                Received::Timeout => return true,
                Received::Closed => return false,
            }
        }
    }

    /// Sends a read, again when no answer comes; None without an answer
    fn read(&mut self, request: Request) -> Option<Reply> {
        for _ in 0..READ_TRIES {
            if self.send(request).is_err() {
                return None;
            }
            let command = request.command();
            match self.answer_by(|p| read_reply(p, command).map(|r| (command, r)), Instant::now() + ANSWER_TIMEOUT) {
                Ok((_, r)) => return Some(r),
                Err(Wait::Timeout) => {}
                Err(Wait::Closed) => return None,
            }
        }
        tracing::info!("SoundPEATS: no answer to {:#06X}", request.command());
        None
    }

    /// An on/off setting; None unless answered as SoundPEATS' earbuds do
    fn read_switch(&mut self, request: Request, name: &str) -> Option<bool> {
        let r = self.read(request)?;
        let value = switch_value(&r);
        if value.is_none() {
            tracing::info!("SoundPEATS: {name} was not read ({r:?}), nothing written");
        }
        value
    }

    /// Writes LDAC once, then reads it back while the channel is open
    fn write_ldac(&mut self, on: bool) -> Written {
        let name = on_off(on);
        let back = |now: bool| if now == on { Written::Accepted } else { Written::Unchanged };
        let written = if self.send(Request::Ldac(on)).is_err() {
            Written::Closed
        } else {
            // An answer may come under the write's command or the read's
            match self.answer(&[LDAC_WRITE, LDAC_READ], Instant::now() + WRITE_WAIT) {
                Ok((_, Reply::Refused(status))) => {
                    tracing::warn!("SoundPEATS: the earbuds refused LDAC {name} (status {status:#04X})");
                    return Written::Refused;
                }
                Ok((LDAC_READ, r)) => switch_value(&r).map_or(Written::NoAnswer, back),
                Ok(_) => Written::NoAnswer,
                Err(Wait::Closed) => Written::Closed,
                Err(Wait::Timeout) => Written::NoAnswer,
            }
        };
        // Read back unless the answer told already
        let written = match written {
            Written::NoAnswer => match self.read_switch(Request::LdacRead, "LDAC") {
                Some(now) => back(now),
                None if self.channel.closed() => Written::Closed,
                None => Written::NoAnswer,
            },
            w => w,
        };
        match written {
            Written::Unchanged => tracing::info!("SoundPEATS: LDAC {name} written, it still reads {}", on_off(!on)),
            Written::Closed => tracing::info!("SoundPEATS: LDAC {name} written, the control channel closed"),
            w => tracing::info!("SoundPEATS: LDAC {name} written ({w:?})"),
        }
        written
    }
}

/// Turns LDAC on ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = Link::open(host, addr) else { return Asked::Nothing };
    let Some(ldac) = link.read_switch(Request::LdacRead, "LDAC") else { return Asked::Nothing };
    let Some(multipoint) = link.read_switch(Request::MultipointRead, "multipoint") else { return Asked::Nothing };
    tracing::info!("SoundPEATS: LDAC {}, multipoint {}", on_off(ldac), on_off(multipoint));
    match step(ldac, multipoint) {
        Step::AlreadySet => Asked::AlreadySet,
        Step::Leave => {
            tracing::info!("SoundPEATS: multipoint is on, LDAC left off");
            Asked::Nothing
        }
        // Unchanged counts as written too: if the setting takes effect only
        // with a new connection, it is set back after it
        Step::Write => match link.write_ldac(true) {
            Written::Refused => Asked::Nothing,
            _ => Asked::Written(BEFORE_OFF),
        },
    }
}

/// Turns LDAC off again ([`CodecSwitch::set_back`]); nothing is written
/// unless LDAC reads on
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    if !valid_before(before) {
        return false;
    }
    let Some(mut link) = Link::open(host, addr) else { return false };
    match link.read_switch(Request::LdacRead, "LDAC") {
        Some(true) => link.write_ldac(false) != Written::Refused,
        _ => false,
    }
}

/// Noise control and batteries while a stream runs ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(Noise::default())
}

/// How long the answer to a read is waited for while a stream runs
const READ_WAIT: Duration = Duration::from_millis(1500);
/// How often such a read is sent when no answer comes
const CONTROL_READ_TRIES: u8 = 3;
/// When the firmware read went unanswered that often: the pauses before it
/// is read again, as the earbuds may take a while to settle once connected.
/// Then the place counts as one where nothing answers.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From an equalizer write to its read-back
const READ_BACK: Duration = Duration::from_millis(1500);
/// From a noise mode write to its read-backs, unless the earbuds reported
/// the mode before. The write has no answer of its own: the earbuds send
/// the mode in force unasked a second or two after it.
const NOISE_BACK: [Duration; 2] = [Duration::from_millis(400), Duration::from_millis(1600)];
/// Between reads of the noise mode (no notice of a change is known)
const REFRESH: Duration = Duration::from_secs(30);
/// Batteries are read every this many refreshes
const BATTERY_EVERY: u32 = 10;

/// Vendor 0x001D: the chip maker's commands (GAIA v3)
const GAIA_VENDOR: u16 = 0x001D;
/// The basic feature's command that asks for a feature's notices
const NOTICES: u8 = 7;
/// Pages of the feature list read at most
const MAX_PAGES: u8 = 8;
/// User bands taken at most
const MAX_BANDS: u8 = 10;
/// The user bands' range offered, tenths of a dB (Qualcomm's own app's)
const EQ_LIMIT: i16 = 120;

const NOISE_OFF: u8 = 0x00;
const NOISE_ANC: u8 = 0x01;
const NOISE_TRANSPARENCY: u8 = 0x02;

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        NOISE_OFF => Some(NoiseMode::Off),
        NOISE_ANC => Some(NoiseMode::NoiseCancellation),
        NOISE_TRANSPARENCY => Some(NoiseMode::Transparency),
        _ => None,
    }
}

fn noise_value(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(NOISE_OFF),
        NoiseMode::NoiseCancellation => Some(NOISE_ANC),
        NoiseMode::Transparency => Some(NOISE_TRANSPARENCY),
        NoiseMode::Adaptive => None,
    }
}

/// A battery level: exactly one byte, 0..=100
fn battery(r: &Reply) -> Option<BudBattery> {
    match r {
        Reply::Done(v) => match *v.as_slice() {
            [percent] if percent <= 100 => Some(BudBattery { percent, charging: false }),
            _ => None,
        },
        _ => None,
    }
}

/// Where noise control's protocol is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    /// The earbuds settle after the channel opened
    #[default]
    Settling,
    /// The firmware string is read
    Identifying,
    /// SoundPEATS' earbuds: reads and writes
    Ready,
    /// Not SoundPEATS' earbuds, or no answer: nothing more is sent here
    Stopped,
}

/// Noise control's state on one channel
#[derive(Default)]
struct Noise {
    packets: Packets,
    phase: Phase,
    /// Reads still to send, one at a time
    reads: VecDeque<Request>,
    /// The read sent: when, and how often
    pending: Option<(Request, Instant, u8)>,
    /// The noise mode once read as one of its values: noise control is
    /// offered
    offered: bool,
    mode: Option<NoiseMode>,
    refused: Vec<NoiseMode>,
    /// The mode written last, until the earbuds report it
    asked: Option<NoiseMode>,
    /// The settling's end, then a write's read-back
    wake: Option<Instant>,
    /// A noise mode write's second read-back
    back_again: Option<Instant>,
    /// When a packet begun is taken short of its announced length
    partial: Option<Instant>,
    refresh: Option<Instant>,
    refreshes: u32,
    left: Option<BudBattery>,
    right: Option<BudBattery>,
    case: Option<BudBattery>,
    /// Multipoint as another app's read found it (never read or shown
    /// while a stream runs: it cannot be offered)
    multipoint: Option<bool>,
    /// The chip maker's feature list as read so far, and its pages
    features: Vec<u8>,
    pages: u8,
    /// The list holds the equalizer (feature 5)
    music: bool,
    /// The preset list holds the user bands' id
    user_set: bool,
    /// The preset in force, by id
    selected: Option<u8>,
    /// The user band count, and the bands as last read
    count: Option<u8>,
    curve: Option<Curve>,
    /// The gains written (1/60 dB), until read back
    eq_asked: Option<Vec<i16>>,
    eq_back: Option<Instant>,
    /// Another app's traffic is watched: answers are taken without a read
    /// of ours
    watching: bool,
    /// The firmware read's rounds gone unanswered after the first
    /// ([`SETTLE_AGAIN`])
    rounds: u8,
    /// The firmware read found nothing of SoundPEATS' here
    wrong_place: bool,
    /// Only the firmware read tells whether the earbuds are SoundPEATS'
    /// ([`Protocol::probe`]): no pauses to read it again
    probing: bool,
}

impl Noise {
    fn queue(&mut self, r: Request) {
        if self.phase != Phase::Stopped && self.pending.is_none_or(|(p, ..)| p != r) && !self.reads.contains(&r) {
            self.reads.push_back(r);
        }
    }

    /// Sends the next read unless one is waiting for its answer
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.pending.is_none()
            && let Some(r) = self.reads.pop_front()
        {
            out.send(r.packet());
            self.pending = Some((r, now, 1));
        }
    }

    fn read_batteries(&mut self) {
        for r in [Request::LeftRead, Request::RightRead, Request::CaseRead] {
            self.queue(r);
        }
    }

    /// Identification failed: nothing more is sent on this channel, and the
    /// session moves on to the next place
    fn stop(&mut self, why: &str) {
        tracing::info!("SoundPEATS: {why}, no noise control here");
        self.phase = Phase::Stopped;
        self.wrong_place = true;
        self.reads.clear();
        self.pending = None;
        self.wake = None;
        self.refresh = None;
    }

    fn modes(&self) -> Vec<NoiseMode> {
        if !self.offered {
            return Vec::new();
        }
        let mut modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        modes.retain(|m| !self.refused.contains(m));
        modes
    }

    fn show(&self, out: &mut Out) {
        let modes = self.modes();
        out.status.noise = if modes.is_empty() { None } else { self.mode };
        out.status.noise_modes = modes;
        out.status.left = self.left;
        out.status.right = self.right;
        out.status.case = self.case;
        out.status.eq = self.eq_status();
    }

    /// The user bands with their own frequencies, once read and the preset
    /// list holds them; their gains while they are in force. No presets:
    /// the earbuds name none.
    fn eq_status(&self) -> Option<EqStatus> {
        let curve = self.curve.as_ref().filter(|_| self.music && self.user_set)?;
        Some(EqStatus {
            presets: Vec::new(),
            preset: None,
            bands: curve.eq_bands(-EQ_LIMIT, EQ_LIMIT),
            gains: if self.selected == Some(USER_SET) { curve.tenths() } else { Vec::new() },
        })
    }

    fn read_eq(&mut self) {
        self.queue(Request::Gaia(MUSIC, EQ_SELECTED, GaiaArg::None));
        if let Some(n) = self.count.filter(|_| self.curve.is_some()) {
            self.queue(Request::Gaia(MUSIC, EQ_CURVE_READ, GaiaArg::Bands(n)));
        }
    }

    /// A packet of the chip maker's commands
    fn take_gaia(&mut self, p: &Packet) {
        let (feature, kind, command) = ((p.command >> 9) as u8, ((p.command >> 7) & 3) as u8, (p.command & 0x7F) as u8);
        // Some firmware answers without the answer bit
        let ours = kind != gaia::NOTICE
            && self.pending.is_some_and(|(q, ..)| matches!(q, Request::Gaia(f, c, _) if f == feature && c == command));
        if ours {
            self.pending = None;
        }
        match kind {
            gaia::NOTICE => {
                if feature == MUSIC && self.music && !self.watching {
                    // Changed on the earbuds, or by our write
                    self.read_eq();
                }
                return;
            }
            gaia::ERROR => {
                tracing::info!("SoundPEATS: feature {feature} command {command} refused ({:02X?})", p.payload.first());
                return;
            }
            _ => {}
        }
        let answer = ours || (self.watching && kind == gaia::ANSWER);
        let payload = &p.payload[..];
        match (feature, command) {
            (gaia::BASIC, gaia::FEATURES_FIRST | gaia::FEATURES_NEXT) if answer => {
                let Some((more, page)) = gaia::feature_page(payload) else {
                    tracing::info!("SoundPEATS: the chip's feature list is not in the expected form");
                    return;
                };
                if command == gaia::FEATURES_FIRST {
                    self.features.clear();
                    self.pages = 0;
                }
                self.features.extend(page);
                self.pages += 1;
                if more && self.pages < MAX_PAGES {
                    self.queue(Request::Gaia(gaia::BASIC, gaia::FEATURES_NEXT, GaiaArg::None));
                    return;
                }
                tracing::info!("SoundPEATS: chip features {:?}", self.features);
                self.music = self.features.contains(&MUSIC);
                if self.music {
                    self.queue(Request::Gaia(gaia::BASIC, NOTICES, GaiaArg::Byte(MUSIC)));
                    self.queue(Request::Gaia(MUSIC, EQ_PRESETS, GaiaArg::None));
                    self.queue(Request::Gaia(MUSIC, EQ_SELECTED, GaiaArg::None));
                    self.queue(Request::Gaia(MUSIC, EQ_COUNT, GaiaArg::None));
                } else {
                    self.curve = None;
                }
            }
            _ if feature != MUSIC || !self.music => {}
            (_, EQ_PRESETS) if answer => match payload.split_first() {
                Some((&count, ids)) if usize::from(count) == ids.len() => {
                    tracing::info!("SoundPEATS: equalizer presets {ids:?}");
                    self.user_set = ids.contains(&USER_SET);
                }
                _ => tracing::info!("SoundPEATS: the presets answered {} bytes", payload.len()),
            },
            // The answer to a choice carries the preset chosen
            (_, EQ_SELECTED | EQ_SELECT) if answer || command == EQ_SELECT => {
                if let &[id] = payload {
                    if self.selected != Some(id) {
                        tracing::info!("SoundPEATS: equalizer preset {id}");
                    }
                    self.selected = Some(id);
                }
            }
            (_, EQ_COUNT) if answer => match *payload {
                [n] if (1..=MAX_BANDS).contains(&n) => {
                    self.count = Some(n);
                    self.queue(Request::Gaia(MUSIC, EQ_CURVE_READ, GaiaArg::Bands(n)));
                }
                _ => tracing::info!("SoundPEATS: user bands {payload:02X?}, no equalizer"),
            },
            (_, EQ_CURVE_READ) if answer => self.curve_read(payload),
            _ => {}
        }
    }

    fn curve_read(&mut self, payload: &[u8]) {
        let Some(curve) = self.count.and_then(|n| Curve::parse(payload, n)) else {
            tracing::info!("SoundPEATS: the user bands are not in the expected form ({} bytes)", payload.len());
            return;
        };
        if self.curve.is_none() {
            tracing::info!("SoundPEATS: equalizer found ({} bands)", curve.bands.len());
        }
        if let Some(asked) = self.eq_asked.take() {
            if curve.bands.iter().map(|b| b.gain).eq(asked) {
                tracing::info!("SoundPEATS: user bands written");
            } else {
                // Never written again: a repeated write may have effects
                tracing::warn!("SoundPEATS: the user bands did not take the write");
            }
        }
        self.curve = Some(curve);
    }

    fn take(&mut self, p: &Packet, now: Instant) {
        if p.vendor == GAIA_VENDOR {
            if self.phase == Phase::Ready {
                self.take_gaia(p);
            }
            return;
        }
        const COMMANDS: [u16; 7] =
            [FIRMWARE_READ, NOISE_READ, NOISE_WRITE, LEFT_READ, RIGHT_READ, CASE_READ, MULTIPOINT_READ];
        // Or the read waiting for its answer, answered without the top bit
        let bare = || {
            let (q, ..) = self.pending.filter(|(q, ..)| q.is_read())?;
            read_reply(p, q.command()).map(|r| (q.command(), r))
        };
        let Some((command, r)) = COMMANDS.iter().find_map(|&c| reply(p, c).map(|r| (c, r))).or_else(bare) else {
            return;
        };
        if self.pending.is_some_and(|(q, ..)| q.command() == command) {
            self.pending = None;
        }
        match self.phase {
            Phase::Identifying if command == FIRMWARE_READ => {
                let model = match &r {
                    Reply::Done(f) => soundpeats_code(f).map(str::to_owned),
                    _ => None,
                };
                let Some(model) = model else {
                    self.stop("the firmware string does not name SoundPEATS' earbuds");
                    return;
                };
                tracing::info!("SoundPEATS: model code {model}");
                self.phase = Phase::Ready;
                // A late answer: no read again after a pause
                self.wake = None;
                self.queue(Request::NoiseRead);
                self.read_batteries();
                // Whether the chip maker's equalizer is there
                self.queue(Request::Gaia(gaia::BASIC, gaia::FEATURES_FIRST, GaiaArg::None));
                self.refresh = Some(now + REFRESH);
            }
            Phase::Ready => self.take_ready(command, &r),
            _ => {}
        }
    }

    fn take_ready(&mut self, command: u16, r: &Reply) {
        match command {
            // The answer to a read, and to a write too
            NOISE_READ => {
                let mode = match r {
                    Reply::Done(v) => match *v.as_slice() {
                        [value] => noise_mode(value),
                        _ => None,
                    },
                    _ => None,
                };
                match mode {
                    Some(mode) => {
                        if !self.offered {
                            tracing::info!("SoundPEATS: noise control found");
                        }
                        if self.mode != Some(mode) {
                            tracing::info!("SoundPEATS: noise mode {mode:?}");
                        }
                        self.offered = true;
                        self.mode = Some(mode);
                        if self.asked == Some(mode) {
                            // Confirmed: no read-back
                            self.asked = None;
                            self.wake = None;
                            self.back_again = None;
                        }
                    }
                    None => tracing::info!("SoundPEATS: the noise mode answered {r:?}"),
                }
            }
            NOISE_WRITE => {
                if let Reply::Refused(status) = r {
                    tracing::warn!("SoundPEATS: the earbuds refused {:?} (status {status:#04X})", self.asked);
                    if let Some(m) = self.asked.take() {
                        self.refused.push(m);
                    }
                    self.wake = None;
                    self.back_again = None;
                }
            }
            LEFT_READ => self.left = battery(r),
            RIGHT_READ => self.right = battery(r),
            CASE_READ => self.case = battery(r),
            MULTIPOINT_READ => {
                if let Some(on) = switch_value(r) {
                    self.multipoint = Some(on);
                }
            }
            _ => {}
        }
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "SoundPEATS"
    }

    /// Nothing at once: the earbuds answer nothing right after the open
    fn start(&mut self, out: &mut Out) {
        self.wake = Some(Instant::now() + OPEN_SETTLE);
        self.show(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for p in self.packets.feed(data) {
            self.take(&p, now);
        }
        self.partial = (!self.packets.buf.is_empty()).then_some(now + SHORT_WAIT);
        self.pump(now, out);
        self.show(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.phase != Phase::Ready || !self.modes().contains(&mode) {
            return;
        }
        let Some(value) = noise_value(mode) else { return };
        if self.mode == Some(mode) {
            tracing::info!("SoundPEATS: {mode:?} in force already");
            return;
        }
        // Sent once, never again
        out.send(Request::Noise(value).packet());
        self.asked = Some(mode);
        let now = Instant::now();
        self.wake = Some(now + NOISE_BACK[0]);
        self.back_again = Some(now + NOISE_BACK[1]);
    }

    /// Writes the user bands' gains (the earbuds keep their frequencies),
    /// once, and reads them back. They play only while chosen as the preset
    /// in force, so that choice is written first when another preset is.
    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Some(curve) = self.curve.as_ref() else { return };
        if self.phase != Phase::Ready || !self.user_set || curve.bands.len() != gains.len() {
            return;
        }
        let wire: Vec<i16> = gains.iter().map(|&t| t.saturating_mul(6)).collect();
        let mut payload = vec![curve.first, curve.last];
        for g in &wire {
            payload.extend(g.to_be_bytes());
        }
        if self.selected != Some(USER_SET) {
            out.send(gaia::packet(MUSIC, EQ_SELECT, &[USER_SET]));
        }
        out.send(gaia::packet(MUSIC, EQ_CURVE_WRITE, &payload));
        self.eq_asked = Some(wire);
        // The earbuds take a moment to apply it
        self.eq_back = Some(Instant::now() + READ_BACK);
    }

    /// Only the earbuds' answers tell anything; the app's requests do not
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        self.watching = true;
        let now = Instant::now();
        for p in self.packets.feed(data) {
            if self.phase == Phase::Settling {
                self.phase = Phase::Identifying;
            }
            self.take(&p, now);
        }
        // Nothing is ever sent: the reads queued on the way stay unsent
        self.reads.clear();
        self.pending = None;
        self.refresh = None;
        out.status.noise = if self.offered { self.mode } else { None };
        out.status.left = self.left;
        out.status.right = self.right;
        out.status.case = self.case;
        out.status.multipoint = self.multipoint;
        out.status.eq = self.eq_status();
    }

    /// The firmware read went unanswered through every pause, or answered
    /// with something not SoundPEATS'
    fn wrong_place(&self) -> bool {
        self.wrong_place && !self.watching
    }

    /// The firmware read alone, sent up to three times 1.5 s apart, after
    /// the moment the earbuds need once the channel opened
    fn probe(&mut self) {
        self.probing = true;
    }

    fn identified(&self) -> bool {
        self.phase == Phase::Ready
    }

    fn deadline(&self) -> Option<Instant> {
        [self.pending.map(|(_, at, _)| at + READ_WAIT), self.wake, self.eq_back, self.refresh, self.partial]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        // First: a packet shorter than it announced may answer the read
        if self.partial.is_some_and(|t| t <= now) {
            self.partial = None;
            if let Some(p) = self.packets.short() {
                self.take(&p, now);
            }
        }
        if let Some((r, at, tries)) = self.pending
            && at + READ_WAIT <= now
        {
            if r.is_read() && tries < CONTROL_READ_TRIES {
                out.send(r.packet());
                self.pending = Some((r, now, tries + 1));
            } else if self.phase == Phase::Identifying {
                self.pending = None;
                match SETTLE_AGAIN.get(usize::from(self.rounds)).filter(|_| !self.probing) {
                    // Read again after a pause; a read only, never a write
                    Some(&pause) => {
                        self.rounds += 1;
                        tracing::info!(
                            "SoundPEATS: no answer to the firmware read yet, reading it again in {} s",
                            pause.as_secs()
                        );
                        self.wake = Some(now + pause);
                    }
                    None => self.stop("no answer to the firmware read"),
                }
            } else {
                tracing::info!("SoundPEATS: no answer to {:#06X}", r.command());
                self.pending = None;
            }
        }
        if self.wake.is_some_and(|t| t <= now) {
            self.wake = None;
            match self.phase {
                Phase::Settling => {
                    self.phase = Phase::Identifying;
                    self.queue(Request::FirmwareRead);
                }
                // The pause after a round without an answer
                Phase::Identifying => self.queue(Request::FirmwareRead),
                // The write's read-backs
                Phase::Ready => {
                    self.queue(Request::NoiseRead);
                    self.wake = self.back_again.take();
                }
                _ => {}
            }
        }
        if self.eq_back.is_some_and(|t| t <= now) {
            self.eq_back = None;
            self.read_eq();
        }
        if self.phase == Phase::Ready && self.refresh.is_some_and(|t| t <= now) {
            self.refresh = Some(now + REFRESH);
            self.refreshes += 1;
            self.queue(Request::NoiseRead);
            if self.curve.is_some() {
                self.queue(Request::Gaia(MUSIC, EQ_SELECTED, GaiaArg::None));
            }
            if self.refreshes.is_multiple_of(BATTERY_EVERY) {
                self.read_batteries();
            }
        }
        self.pump(now, out);
        self.show(out);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    fn one(bytes: &[u8]) -> Packet {
        let got = Packets::default().feed(bytes);
        assert_eq!(got.len(), 1, "{bytes:02X?}");
        got.into_iter().next().unwrap()
    }

    fn firmware_answer(text: &str) -> Vec<u8> {
        let mut p = vec![0xFF, 0x03, 0x00, (text.len() + 1) as u8, 0x00, 0x0A, 0x83, 0x09, 0x00];
        p.extend(text.as_bytes());
        p
    }

    fn value(bytes: &str, command: u16) -> Option<bool> {
        reply(&one(&hex(bytes)), command).and_then(|r| switch_value(&r))
    }

    #[test]
    fn request_packets() {
        // As sent on the wire to real earbuds
        assert_eq!(Request::FirmwareRead.packet(), hex("FF 04 00 00 00 0A 03 09"));
        assert_eq!(Request::LdacRead.packet(), hex("FF 04 00 00 00 0A 03 38"));
        assert_eq!(Request::MultipointRead.packet(), hex("FF 04 00 00 00 0A 03 14"));
        // The app's value, and its counterpart
        assert_eq!(Request::Ldac(true).packet(), hex("FF 04 00 01 00 0A 03 39 01"));
        assert_eq!(Request::Ldac(false).packet(), hex("FF 04 00 01 00 0A 03 39 00"));
    }

    #[test]
    fn only_these_commands_are_sent() {
        let all = [
            Request::FirmwareRead,
            Request::LdacRead,
            Request::MultipointRead,
            Request::Ldac(true),
            Request::Ldac(false),
            Request::NoiseRead,
            Request::Noise(NOISE_ANC),
            Request::LeftRead,
            Request::RightRead,
            Request::CaseRead,
        ];
        let commands = [
            FIRMWARE_READ,
            LDAC_READ,
            MULTIPOINT_READ,
            LDAC_WRITE,
            NOISE_READ,
            NOISE_WRITE,
            LEFT_READ,
            RIGHT_READ,
            CASE_READ,
        ];
        for r in all {
            let p = r.packet();
            assert_eq!(&p[4..6], [0x00, 0x0A], "{r:?}");
            let command = u16::from_be_bytes([p[6], p[7]]);
            assert!(commands.contains(&command), "{r:?}");
            assert_eq!(r.is_read(), p[3] == 0, "{r:?}");
        }
    }

    #[test]
    fn captured_answers() {
        // LDAC on, multipoint off
        assert_eq!(value("FF 03 00 02 00 0A 83 38 00 01", LDAC_READ), Some(true));
        assert_eq!(value("FF 03 00 02 00 0A 83 14 00 00", MULTIPOINT_READ), Some(false));
        // The firmware string
        let p = one(&firmware_answer("S5_20250605_V0.4.9"));
        let Some(Reply::Done(f)) = reply(&p, FIRMWARE_READ) else { panic!("{p:?}") };
        assert_eq!(model_code(&f), Some("S5"));
        // An answer with version 04
        assert_eq!(value("FF 04 00 02 00 0A 83 38 00 00", LDAC_READ), Some(false));
    }

    #[test]
    fn answers_not_taken() {
        // Without the top bit: an answer only to a read waiting for it
        // (`read_reply`)
        assert_eq!(reply(&one(&hex("FF 03 00 02 00 0A 03 38 00 01")), LDAC_READ), None);
        // Another vendor id; another command (EarFun's codec answer)
        assert_eq!(reply(&one(&hex("FF 03 00 02 00 1D 83 38 00 01")), LDAC_READ), None);
        assert_eq!(reply(&one(&hex("FF 04 00 02 00 0A 83 2F 00 08")), LDAC_READ), None);
        // An answer to the multipoint read is not one to the LDAC read
        assert_eq!(reply(&one(&hex("FF 03 00 02 00 0A 83 14 00 01")), LDAC_READ), None);
        // A status other than 0, a value not 00 or 01, too long, missing
        assert_eq!(reply(&one(&hex("FF 03 00 02 00 0A 83 38 01 00")), LDAC_READ), Some(Reply::Refused(1)));
        assert_eq!(value("FF 03 00 02 00 0A 83 38 01 00", LDAC_READ), None);
        assert_eq!(value("FF 03 00 02 00 0A 83 38 00 08", LDAC_READ), None);
        assert_eq!(value("FF 03 00 03 00 0A 83 38 00 01 00", LDAC_READ), None);
        assert_eq!(value("FF 03 00 01 00 0A 83 38 00", LDAC_READ), None);
        assert_eq!(reply(&one(&hex("FF 03 00 00 00 0A 83 38")), LDAC_READ), Some(Reply::Empty));
    }

    #[test]
    fn firmware_strings() {
        assert_eq!(model_code(b"S5_20250605_V0.4.9"), Some("S5"));
        assert_eq!(model_code(b"S28_20251231_v0.3.8"), Some("S28"));
        assert_eq!(model_code(b"AIR4PRO-BS588R2E_20241112_v0.2.1"), Some("AIR4PRO-BS588R2E"));
        assert_eq!(model_code(b"S5_20250605_V0.4.9\0\0"), Some("S5"));
        // A lower-case v; two version parts; trailing spaces
        assert_eq!(model_code(b"S27_20260811_v0.2.5"), Some("S27"));
        assert_eq!(model_code(b"S2_20250816_V1.2"), Some("S2"));
        assert_eq!(model_code(b"S1_20250410_V2.2"), Some("S1"));
        assert_eq!(model_code(b"ZKLXT3PRO_20250428_v0.0.31"), Some("ZKLXT3PRO"));
        assert_eq!(model_code(b"S19_20260713_v0.2.9 \0 "), Some("S19"));
        let bad: [&[u8]; 18] = [
            b"",
            b"S5",
            b"S5_20250605",
            b"_20250605_V0.4.9",
            b"S5_2025065_V0.4.9",
            b"S5_20251305_V0.4.9",
            b"S5_20250600_V0.4.9",
            b"S5_20250605_0.4.9",
            b"S5_20250605_V0",
            b"S5_20250605_V",
            b"S5_20250605_V1.",
            b"S5_20250605_V.1",
            b" S5_20250605_V0.4.9",
            b"S5_20250605_V0.4.x",
            b"S5_20250605_V0.4.9_x",
            b"S 5_20250605_V0.4.9",
            b"5S_20250605_V0.4.9",
            b"\xFF\xFE",
        ];
        for b in bad {
            assert_eq!(model_code(b), None, "{b:02X?}");
        }
    }

    #[test]
    fn packets_in_pieces_together_and_among_noise() {
        let mut stream = firmware_answer("S5_20250605_V0.4.9");
        stream.extend(hex("FF 03 00 02 00 0A 83 38 00 00"));
        let mut packets = Packets::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(packets.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], LDAC_READ).as_ref().and_then(switch_value), Some(false));
        // Bytes of another protocol, a stray FF, a flags byte not 00
        let mut noisy = hex("41 54 0D 0A FF FF 05 00 FF 04 02 00 00 0A");
        noisy.extend(hex("FF 03 00 02 00 0A 83 38 00 01"));
        let got = Packets::default().feed(&noisy);
        let values: Vec<_> = got.iter().filter_map(|p| reply(p, LDAC_READ)).filter_map(|r| switch_value(&r)).collect();
        assert_eq!(values, [true]);
        // Text that never makes a packet is not kept
        let mut p = Packets::default();
        assert!(p.feed(&[b'x'; 2000]).is_empty());
        assert!(p.buf.is_empty());
    }

    #[test]
    fn read_first() {
        assert_eq!(step(true, false), Step::AlreadySet);
        assert_eq!(step(true, true), Step::AlreadySet);
        assert_eq!(step(false, false), Step::Write);
        // Multipoint on: LDAC is not turned on
        assert_eq!(step(false, true), Step::Leave);
        assert_eq!(SWITCH.codecs, [CodecKind::Ldac]);
    }

    #[test]
    fn set_back_takes_only_its_own_value() {
        assert!(valid_before(BEFORE_OFF));
        for v in [1, 0x08, 0x100, u32::MAX] {
            assert!(!valid_before(v), "{v:#X}");
        }
    }

    use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};

    #[test]
    fn noise_and_battery_packets() {
        // As sent on the wire to real earbuds
        assert_eq!(Request::NoiseRead.packet(), hex("FF 04 00 00 00 0A 03 10"));
        assert_eq!(Request::Noise(NOISE_ANC).packet(), hex("FF 04 00 01 00 0A 03 11 01"));
        assert_eq!(Request::LeftRead.packet(), hex("FF 04 00 00 00 0A 03 06"));
        assert_eq!(Request::RightRead.packet(), hex("FF 04 00 00 00 0A 03 07"));
        assert_eq!(Request::CaseRead.packet(), hex("FF 04 00 00 00 0A 03 23"));
        // Captured answers
        let r = reply(&one(&hex("FF 03 00 02 00 0A 83 06 00 64")), LEFT_READ).unwrap();
        assert_eq!(battery(&r), Some(BudBattery { percent: 100, charging: false }));
        let r = reply(&one(&hex("FF 03 00 02 00 0A 83 23 00 5F")), CASE_READ).unwrap();
        assert_eq!(battery(&r).map(|b| b.percent), Some(95));
        let r = reply(&one(&hex("FF 03 00 02 00 0A 83 06 00 65")), LEFT_READ).unwrap();
        assert_eq!(battery(&r), None);
        assert_eq!(noise_value(NoiseMode::Adaptive), None);
    }

    /// A protocol past its first reads: SoundPEATS' earbuds in `mode`
    fn started(mode: &str) -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        // Nothing until the earbuds settled
        assert!(out.take_sent().is_empty());
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        n.received(&firmware_answer("S5_20250605_V0.4.9"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        n.received(&hex(mode), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 06")]);
        // The right one in pieces
        n.received(&hex("FF 03 00 02 00 0A 83 06 00 64"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 07")]);
        for b in hex("FF 03 00 02 00 0A 83 07 00 50") {
            n.received(&[b], &mut out);
        }
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 23")]);
        n.received(&hex("FF 03 00 02 00 0A 83 23 00 5F"), &mut out);
        // The chip's feature list: no equalizer
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 00 01")]);
        n.received(&hex("FF 03 00 05 00 1D 01 01 00 00 01 08 01"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq, None);
        (n, out)
    }

    #[test]
    fn mode_written_once_and_confirmed() {
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 10 00 02");
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.left.map(|b| b.percent), Some(100));
        assert_eq!(out.status.right.map(|b| b.percent), Some(80));
        assert_eq!(out.status.case.map(|b| b.percent), Some(95));
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 11 01")]);
        assert_eq!(out.status.noise, Some(Transparency));
        // As captured: the new mode under the read's command
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // Confirmed: no read-back due, only the next refresh
        assert_eq!(n.deadline(), n.refresh);
        n.set_noise(Anc, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn an_unanswered_write_is_read_back_never_sent_again() {
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 10 00 00");
        assert_eq!(out.status.noise, Some(Off));
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 11 02")]);
        let written = n.deadline().unwrap() - NOISE_BACK[0];
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        // The second read-back finds that read still waiting: nothing more
        assert_eq!(n.deadline(), Some(written + NOISE_BACK[1]));
        n.timer(written + NOISE_BACK[1], &mut out);
        assert!(out.take_sent().is_empty());
        // The read is sent again; the write never
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        n.received(&hex("FF 04 00 02 00 0A 83 10 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_refused_mode_is_dropped() {
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 10 00 01");
        n.set_noise(Transparency, &mut out);
        out.take_sent();
        n.received(&hex("FF 03 00 01 00 0A 83 11 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, Some(Anc));
        n.set_noise(Transparency, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn mode_read_again_batteries_less_often() {
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 10 00 01");
        let mut t = n.refresh.unwrap();
        for i in 1..=BATTERY_EVERY {
            n.timer(t, &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
            // A press on the earbuds
            n.received(&hex("FF 03 00 02 00 0A 83 10 00 00"), &mut out);
            let more = out.take_sent();
            assert_eq!(more.len(), usize::from(i == BATTERY_EVERY), "{i}");
            t += REFRESH;
        }
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn other_earbuds_get_nothing() {
        // A firmware string not of SoundPEATS' shape
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        n.timer(n.deadline().unwrap(), &mut out);
        out.take_sent();
        assert!(!n.wrong_place());
        n.received(&hex("FF 04 00 05 00 0A 83 09 00 41 42 43 44"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(n.deadline(), None);
        assert!(out.status.noise_modes.is_empty());
        // The session tries the next place
        assert!(n.wrong_place());
        // No answer at all: covered by `the_firmware_read_gives_up_after_its_pauses`
        // A noise mode refused: no noise control, batteries still read
        let (_, out) = started("FF 03 00 01 00 0A 83 10 01");
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.left.map(|b| b.percent), Some(100));
    }

    /// A fresh protocol after the settling: the firmware read sent once
    fn identifying() -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        (n, out)
    }

    /// An answer under vendor 0x000A with `command` as it is (no top bit
    /// added): status 0 and `value`
    fn bare_answer(command: u16, value: &[u8]) -> Vec<u8> {
        let mut p = vec![0xFF, 0x03, 0x00, (value.len() + 1) as u8, 0x00, 0x0A];
        p.extend(command.to_be_bytes());
        p.push(0x00);
        p.extend(value);
        p
    }

    #[test]
    fn answers_without_the_top_bit_are_taken_for_reads_only() {
        // The read's command as it is, with a status
        let p = one(&hex("FF 03 00 02 00 0A 03 38 00 01"));
        assert_eq!(read_reply(&p, LDAC_READ), Some(Reply::Done(vec![ON])));
        assert_eq!(read_reply(&one(&hex("FF 03 00 02 00 0A 83 38 00 01")), LDAC_READ), Some(Reply::Done(vec![ON])));
        // The read itself, echoed: no status, not an answer
        assert_eq!(read_reply(&one(&Request::LdacRead.packet()), LDAC_READ), None);
        assert_eq!(read_reply(&one(&Request::FirmwareRead.packet()), FIRMWARE_READ), None);
        // Another vendor id, another read's command
        assert_eq!(read_reply(&one(&hex("FF 03 00 02 00 1D 03 38 00 01")), LDAC_READ), None);
        assert_eq!(read_reply(&one(&hex("FF 03 00 02 00 0A 03 14 00 01")), LDAC_READ), None);

        // Noise control on such firmware
        let (mut n, mut out) = identifying();
        n.received(&bare_answer(FIRMWARE_READ, b"S27_20250101_V0.2.5"), &mut out);
        assert_eq!(n.phase, Phase::Ready);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        // An echo of the read is passed over: the read still waits
        n.received(&Request::NoiseRead.packet(), &mut out);
        assert!(n.pending.is_some());
        n.received(&bare_answer(NOISE_READ, &[NOISE_TRANSPARENCY]), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 06")]);
        n.received(&bare_answer(LEFT_READ, &[90]), &mut out);
        assert_eq!(out.status.left.map(|b| b.percent), Some(90));
        // A packet of no read waiting (here a noise mode nobody asked for):
        // not taken
        out.take_sent();
        n.received(&bare_answer(NOISE_READ, &[NOISE_OFF]), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        // A write's bytes, echoed, are not a refusal (the write's 01 would
        // pass for a status)
        n.pending = None;
        n.reads.clear();
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 11 01")]);
        n.received(&hex("FF 04 00 01 00 0A 03 11 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        // The read-back, answered without the top bit
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        n.received(&bare_answer(NOISE_READ, &[NOISE_ANC]), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(!n.wrong_place());
    }

    #[test]
    fn the_firmware_string_with_or_without_a_status() {
        // As the Air6 Pro sends it: a status, then the text
        let mut with = vec![0xFF, 0x03, 0x00, 0x14, 0x00, 0x0A, 0x83, 0x09, 0x00];
        with.extend(b"S27_20260811_v0.2.5");
        let Some(Reply::Done(f)) = reply(&one(&with), FIRMWARE_READ) else { panic!() };
        assert_eq!(model_code(&f), Some("S27"));
        // The text alone (no status), padded, also without the top bit
        let mut without = vec![0xFF, 0x03, 0x00, 0x13, 0x00, 0x0A, 0x83, 0x09];
        without.extend(b"S22_20250101_v1.0\0\0");
        let Some(Reply::Done(f)) = reply(&one(&without), FIRMWARE_READ) else { panic!() };
        assert_eq!(model_code(&f), Some("S22"));
        without[6] = 0x03;
        let Some(Reply::Done(f)) = read_reply(&one(&without), FIRMWARE_READ) else { panic!() };
        assert_eq!(model_code(&f), Some("S22"));
        // Only the firmware read: other commands keep the status rule
        assert_eq!(reply(&one(&hex("FF 03 00 01 00 0A 83 10 02")), NOISE_READ), Some(Reply::Refused(2)));
        // Noise control takes it
        let (mut n, mut out) = identifying();
        let mut bare = vec![0xFF, 0x03, 0x00, 0x13, 0x00, 0x0A, 0x83, 0x09];
        bare.extend(b"ZKLXT3PRO_20250428_v0.0.31");
        bare[3] = (bare.len() - 8) as u8;
        n.received(&bare, &mut out);
        assert_eq!(n.phase, Phase::Ready);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
    }

    #[test]
    fn unasked_frames_neither_answer_nor_block_a_read() {
        let (mut n, mut out) = identifying();
        // A frame nobody asked for, a few seconds after the connect, before
        // the firmware string: passed over, the read still waits
        n.received(&hex("FF 03 00 02 00 0A 83 17 00 01"), &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 01"), &mut out);
        assert!(matches!(n.pending, Some((Request::FirmwareRead, ..))));
        assert_eq!(n.phase, Phase::Identifying);
        // In one piece with the answer: the answer is taken
        let mut joined = hex("FF 03 00 02 00 0A 83 17 00 01");
        joined.extend(firmware_answer("S27_20260811_v0.2.5"));
        n.received(&joined, &mut out);
        assert_eq!(n.phase, Phase::Ready);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 06")]);
        // While the left battery's read waits: an unasked frame and an
        // unasked mode (a press on the earbuds) leave it waiting; the mode
        // shows
        n.received(&hex("FF 03 00 02 00 0A 83 17 00 01 FF 03 00 02 00 0A 83 10 00 02"), &mut out);
        assert!(matches!(n.pending, Some((Request::LeftRead, ..))));
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.take_sent().is_empty());
        n.received(&hex("FF 03 00 02 00 0A 83 06 00 64"), &mut out);
        assert_eq!(out.status.left.map(|b| b.percent), Some(100));
    }

    #[test]
    fn a_mode_write_is_read_back_twice_unless_reported_before() {
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 10 00 00");
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 11 01")]);
        let written = n.deadline().unwrap() - NOISE_BACK[0];
        // The first read-back is answered with the old mode (not switched yet)
        n.timer(written + NOISE_BACK[0], &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // The second, at its time
        assert_eq!(n.deadline(), Some(written + NOISE_BACK[1]));
        n.timer(written + NOISE_BACK[1], &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        // Before its answer, the earbuds' own report: the result
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(n.asked, None);
        // Reported unasked before any read-back: none is sent
        n.set_noise(Transparency, &mut out);
        out.take_sent();
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(n.wake, None);
        assert_eq!(n.back_again, None);
        // The write was never sent again in all this
        while let Some(t) = n.deadline().filter(|&t| t < written + Duration::from_secs(20)) {
            n.timer(t, &mut out);
            assert!(out.take_sent().iter().all(|p| p[3] == 0), "a write sent again");
        }
    }

    #[test]
    fn a_frame_shorter_than_it_announces() {
        // The length byte 2 too large; nothing follows
        let mut p = Packets::default();
        assert!(p.feed(&hex("FF 03 00 04 00 0A 83 10 00 01")).is_empty());
        assert_eq!(p.short(), Some(Packet { vendor: VENDOR, command: 0x8310, payload: vec![0x00, 0x01] }));
        assert!(p.buf.is_empty());
        // 3 too large, or no packet begun: nothing taken
        assert!(p.feed(&hex("FF 03 00 05 00 0A 83 10 00 01")).is_empty());
        assert_eq!(p.short(), None);
        let mut p = Packets::default();
        assert!(p.feed(&hex("FF 03 00 02")).is_empty());
        assert_eq!(p.short(), None);
        // Noise control takes it once a moment passed without the rest
        let (mut n, mut out) = identifying();
        let mut long = firmware_answer("S27_20260811_v0.2.5");
        long[3] += 1;
        n.received(&long, &mut out);
        assert_eq!(n.phase, Phase::Identifying);
        let t = n.deadline().unwrap();
        assert!(t < n.pending.unwrap().1 + READ_WAIT);
        n.timer(t, &mut out);
        assert_eq!(n.phase, Phase::Ready);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
    }

    #[test]
    fn the_firmware_read_waits_for_the_earbuds_to_settle() {
        let (mut n, mut out) = identifying();
        let opened = n.deadline().unwrap() - READ_WAIT;
        // Two more tries, then a pause before the next round
        for _ in 0..2 {
            n.timer(n.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        }
        let last = n.deadline().unwrap();
        n.timer(last, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(n.deadline(), Some(last + SETTLE_AGAIN[0]));
        assert!(!n.wrong_place());
        // Read again: a read only
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        // Answered now: noise control as usual, no pause left due
        n.received(&firmware_answer("S27_20250101_V0.2.5"), &mut out);
        assert_eq!(n.phase, Phase::Ready);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
        assert!(n.wake.is_none());
        assert!(!n.wrong_place());
        assert!(n.deadline().unwrap() < opened + Duration::from_secs(60));
    }

    #[test]
    fn the_firmware_read_gives_up_after_its_pauses() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        let begin = n.deadline().unwrap() - OPEN_SETTLE;
        let mut sent = Vec::new();
        let mut end = begin;
        while let Some(t) = n.deadline() {
            n.timer(t, &mut out);
            sent.extend(out.take_sent());
            end = t;
        }
        // Every round's tries, all of them the firmware read
        assert_eq!(sent.len(), (SETTLE_AGAIN.len() + 1) * usize::from(CONTROL_READ_TRIES));
        assert!(sent.iter().all(|p| *p == hex("FF 04 00 00 00 0A 03 09")));
        // Bounded: under 45 seconds from the open
        let total = end - begin;
        assert!(total > Duration::from_secs(20) && total < Duration::from_secs(45), "{total:?}");
        assert_eq!(n.phase, Phase::Stopped);
        assert!(n.wrong_place());
        assert!(out.status.noise_modes.is_empty());
        // Nothing more is sent here, not even a setting
        n.set_noise(Anc, &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 01"), &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_traffic_shows_mode_and_batteries() {
        let mut n = Noise::default();
        let mut out = Out::default();
        let mut see = |n: &mut Noise, from_earbuds: bool, bytes: &[u8]| {
            n.observe(bytes, from_earbuds, &mut out);
            assert!(out.take_sent().is_empty());
            assert!(out.status.noise_modes.is_empty());
            (out.status.noise, out.status.left.map(|b| b.percent), out.status.case.map(|b| b.percent))
        };
        // Answers before the firmware string: taken for nothing
        assert_eq!(see(&mut n, true, &hex("FF 03 00 02 00 0A 83 10 00 02")), (None, None, None));
        // The app's reads in one piece; the answers in pieces between them
        see(&mut n, false, &hex("FF 04 00 00 00 0A 03 09 FF 04 00 00 00 0A 03 10 FF 04 00 00 00 0A 03 06"));
        let firmware = firmware_answer("S5_20250605_V0.4.9");
        see(&mut n, true, &firmware[..7]);
        see(&mut n, false, &hex("FF 04 00 00"));
        see(&mut n, true, &firmware[7..]);
        see(&mut n, false, &hex("00 0A 03 23"));
        let mut answers = hex("FF 03 00 02 00 0A 83 10 00 02");
        answers.extend(hex("FF 03 00 02 00 0A 83 06 00 64 FF 03 00 02 00 0A 83 23"));
        assert_eq!(see(&mut n, true, &answers), (Some(Transparency), Some(100), None));
        assert_eq!(see(&mut n, true, &hex("00 5F")), (Some(Transparency), Some(100), Some(95)));
        // The app's write alone: no change; the earbuds' answer carries the mode
        assert_eq!(see(&mut n, false, &hex("FF 04 00 01 00 0A 03 11 01")).0, Some(Transparency));
        assert_eq!(see(&mut n, true, &hex("FF 03 00 02 00 0A 83 10 00 01")).0, Some(Anc));
        // A change made on the earbuds, seen at the app's next read
        assert_eq!(see(&mut n, true, &hex("FF 03 00 02 00 0A 83 10 00 00")).0, Some(Off));
        // A refused write, a refused read, a value not known, garbage: no change
        for bytes in [
            "FF 03 00 01 00 0A 83 11 01",
            "FF 03 00 01 00 0A 83 10 01",
            "FF 03 00 02 00 0A 83 10 00 07",
            "FF 03 00 02 00 0A 03 10 00 02",
            "FF 03 00 02 00 1D 83 10 00 02",
            "41 54 0D 0A FF FF 05 00",
        ] {
            assert_eq!(see(&mut n, true, &hex(bytes)), (Some(Off), Some(100), Some(95)), "{bytes}");
        }
        assert_eq!(n.deadline(), None);
    }

    #[test]
    fn another_apps_multipoint_reads_show_multipoint() {
        let mut n = Noise::default();
        let mut out = Out::default();
        // Before the firmware string: not taken
        n.observe(&hex("FF 03 00 02 00 0A 83 14 00 01"), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        n.observe(&firmware_answer("S5_20250605_V0.4.9"), true, &mut out);
        // The app's read alone tells nothing; the captured answer: off
        n.observe(&hex("FF 04 00 00 00 0A 03 14"), false, &mut out);
        assert_eq!(out.status.multipoint, None);
        n.observe(&hex("FF 03 00 02 00 0A 83 14 00 00"), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // The app's write (no answer known), then its read-back: on
        n.observe(&hex("FF 04 00 01 00 0A 03 15 01"), false, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        n.observe(&hex("FF 03 00 02 00 0A 83 14 00 01"), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // Refused, a value not known, the write's command: no change
        for bytes in ["FF 03 00 01 00 0A 83 14 01", "FF 03 00 02 00 0A 83 14 00 02", "FF 03 00 02 00 0A 83 15 00 00"] {
            n.observe(&hex(bytes), true, &mut out);
            assert_eq!(out.status.multipoint, Some(true), "{bytes}");
        }
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn multipoint_not_offered_while_streaming() {
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 10 00 01");
        // Even an answer to a multipoint read nobody sent
        n.received(&hex("FF 03 00 02 00 0A 83 14 00 01"), &mut out);
        assert_eq!(out.status.multipoint, None);
        n.set_multipoint(false, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_traffic_with_other_earbuds() {
        // Another maker's firmware string: nothing taken after it
        let mut n = Noise::default();
        let mut out = Out::default();
        n.observe(&hex("FF 04 00 05 00 0A 83 09 00 41 42 43 44"), true, &mut out);
        n.observe(&hex("FF 03 00 02 00 0A 83 10 00 01 FF 03 00 02 00 0A 83 06 00 64"), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        // No firmware read seen: nothing either
        let mut n = Noise::default();
        n.observe(&hex("FF 04 00 00 00 0A 03 10"), false, &mut out);
        n.observe(&hex("FF 03 00 02 00 0A 83 10 00 01"), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        for b in 0..=255u8 {
            n.observe(&[0xFF, b, 0x00, b], b % 2 == 0, &mut out);
        }
        assert_eq!(out.status, ipc::BudsStatus::default());
        assert!(out.take_sent().is_empty());
    }

    /// The user bands of an earbud with Qualcomm's chip: 120 Hz +3 dB, 500,
    /// 1500, 5000 and 12000 Hz at 0, Q 0.7, parametric
    const BANDS: &str = "00 04 00 78 0B 33 0D 00 B4 01 F4 0B 33 0D 00 00 05 DC 0B 33 0D 00 00 13 88 0B 33 0D 00 00 2E E0 0B 33 0D 00 00";

    /// An answer under vendor 0x001D: the music feature's `command`
    fn music_answer(command: u8, payload: &str) -> Vec<u8> {
        let payload = hex(payload);
        let mut p = vec![0xFF, 0x03, 0x00, payload.len() as u8, 0x00, 0x1D, 0x0B, command];
        p.extend(payload);
        p
    }

    #[test]
    fn equalizer_packets() {
        let g = |f, c, a| Request::Gaia(f, c, a).packet();
        assert_eq!(g(gaia::BASIC, gaia::FEATURES_FIRST, GaiaArg::None), hex("FF 04 00 00 00 1D 00 01"));
        assert_eq!(g(gaia::BASIC, NOTICES, GaiaArg::Byte(MUSIC)), hex("FF 04 00 01 00 1D 00 07 05"));
        assert_eq!(g(MUSIC, EQ_PRESETS, GaiaArg::None), hex("FF 04 00 00 00 1D 0A 01"));
        assert_eq!(g(MUSIC, EQ_SELECTED, GaiaArg::None), hex("FF 04 00 00 00 1D 0A 02"));
        assert_eq!(g(MUSIC, EQ_COUNT, GaiaArg::None), hex("FF 04 00 00 00 1D 0A 04"));
        assert_eq!(g(MUSIC, EQ_CURVE_READ, GaiaArg::Bands(5)), hex("FF 04 00 02 00 1D 0A 05 00 04"));
        assert!(Request::Gaia(MUSIC, EQ_COUNT, GaiaArg::None).is_read());
        assert!(!Request::Gaia(gaia::BASIC, NOTICES, GaiaArg::Byte(MUSIC)).is_read());
    }

    /// A run up to the user bands read: `count` bands `bands`, preset
    /// `selected` in force
    fn with_eq(count: &str, bands: &str, selected: &str) -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        n.timer(n.deadline().unwrap(), &mut out);
        n.received(&firmware_answer("S27_20250101_V0.2.5"), &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 10 00 00"), &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 06 00 64"), &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 07 00 64"), &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 23 00 64"), &mut out);
        assert_eq!(out.take_sent().last(), Some(&hex("FF 04 00 00 00 1D 00 01")));
        n.received(&hex("FF 03 00 07 00 1D 01 01 00 00 01 05 01 0D 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 05")]);
        n.received(&hex("FF 03 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 01")]);
        n.received(&music_answer(1, "08 00 01 02 03 06 08 09 3F"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 02")]);
        n.received(&music_answer(2, selected), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 04")]);
        n.received(&music_answer(4, count), &mut out);
        assert_eq!(out.take_sent().len(), 1);
        assert_eq!(out.status.eq, None);
        n.received(&music_answer(5, bands), &mut out);
        assert!(out.take_sent().is_empty());
        (n, out)
    }

    #[test]
    fn user_band_gains_written_once_and_read_back() {
        let (mut n, mut out) = with_eq("05", BANDS, "01");
        let eq = out.status.eq.clone().unwrap();
        assert!(eq.presets.is_empty());
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [120, 500, 1500, 5000, 12000]);
        assert_eq!(eq.bands[1], ipc::EqBand { hz: 500, min: -120, max: 120, step: 1 });
        // Another preset in force
        assert!(eq.gains.is_empty());
        n.set_eq_gains(&[30, 0, 0, 0, -60], &mut out);
        assert_eq!(
            out.take_sent(),
            [hex("FF 04 00 01 00 1D 0A 03 3F"), hex("FF 04 00 0C 00 1D 0A 06 00 04 00 B4 00 00 00 00 00 00 FE 98"),]
        );
        // The choice answered: the bands read before show
        n.received(&music_answer(3, "3F"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, 0, 0, 0]);
        // Read back after a pause
        n.received(&music_answer(6, ""), &mut out);
        assert!(out.take_sent().is_empty());
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 02")]);
        n.received(&music_answer(2, "3F"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 02 00 1D 0A 05 00 04")]);
        n.received(&music_answer(5, &BANDS.replace("2E E0 0B 33 0D 00 00", "2E E0 0B 33 0D FE 98")), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, 0, 0, -60]);
        // In force already: only the gains; one that did not take is never
        // written again
        n.set_eq_gains(&[0; 5], &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 0C 00 1D 0A 06 00 04 00 00 00 00 00 00 00 00 00 00")]);
        n.timer(n.deadline().unwrap(), &mut out);
        n.received(&music_answer(2, "3F"), &mut out);
        out.take_sent();
        n.received(&music_answer(5, BANDS), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, 0, 0, 0]);
        assert_eq!(n.eq_asked, None);
        // Not one gain per band
        n.set_eq_gains(&[0; 4], &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn one_band_as_the_earbuds_take_it() {
        let (mut n, mut out) = with_eq("01", "00 00 00 78 0B 33 0D 00 00", "3F");
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0]);
        n.set_eq_gains(&[30], &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 04 00 1D 0A 06 00 00 00 B4")]);
        // A notice: read again
        n.received(&hex("FF 03 00 01 00 1D 0A 81 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 02")]);
        n.received(&music_answer(2, "01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 02 00 1D 0A 05 00 00")]);
        // Answered without the answer bit
        n.received(&hex("FF 03 00 09 00 1D 0A 05 00 00 00 78 0B 33 0D 00 B4"), &mut out);
        let eq = out.status.eq.unwrap();
        assert!(eq.gains.is_empty());
        assert_eq!(n.curve.as_ref().unwrap().tenths(), [30]);
    }

    #[test]
    fn no_equalizer_without_feature_5_or_the_user_bands() {
        // The list without feature 5: covered by `started`. No user bands in
        // the presets, a layout not known, a refused count
        for (presets, count, bands) in [
            ("07 00 01 02 03 06 08 09", "05", BANDS),
            ("08 00 01 02 03 06 08 09 3F", "05", "00 04 00 00"),
            ("08 00 01 02 03 06 08 09 3F", "00", BANDS),
        ] {
            let mut n = Noise::default();
            let mut out = Out::default();
            n.phase = Phase::Ready;
            n.pending = Some((Request::Gaia(gaia::BASIC, gaia::FEATURES_FIRST, GaiaArg::None), Instant::now(), 1));
            n.received(&hex("FF 03 00 03 00 1D 01 01 00 05 01"), &mut out);
            n.received(&hex("FF 03 00 00 00 1D 01 07"), &mut out);
            n.received(&music_answer(1, presets), &mut out);
            n.received(&music_answer(2, "3F"), &mut out);
            n.received(&music_answer(4, count), &mut out);
            n.received(&music_answer(5, bands), &mut out);
            out.take_sent();
            assert_eq!(out.status.eq, None, "{presets} {count}");
            n.set_eq_gains(&[0; 5], &mut out);
            assert!(out.take_sent().is_empty());
        }
        // Answers no read asked for are not taken
        let mut n = Noise::default();
        let mut out = Out::default();
        n.phase = Phase::Ready;
        n.received(&hex("FF 03 00 03 00 1D 01 01 00 05 01"), &mut out);
        assert!(!n.music);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_equalizer_reads_show_the_user_bands() {
        let mut n = Noise::default();
        let mut out = Out::default();
        let traffic = [
            hex("FF 03 00 07 00 1D 01 01 00 00 01 05 01 0D 01"),
            music_answer(1, "08 00 01 02 03 06 08 09 3F"),
            music_answer(4, "05"),
            music_answer(5, BANDS),
            music_answer(2, "3F"),
        ];
        // Before SoundPEATS' firmware string: nothing
        for t in &traffic {
            n.observe(t, true, &mut out);
        }
        assert_eq!(out.status.eq, None);
        n.observe(&firmware_answer("S27_20250101_V0.2.5"), true, &mut out);
        for t in &traffic {
            n.observe(t, true, &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, 0, 0, 0]);
        // The app's own write: nothing; a notice: no read of ours
        n.observe(&hex("FF 04 00 0C 00 1D 0A 06 00 04 00 00 00 00 00 00 00 00 00 00"), false, &mut out);
        n.observe(&hex("FF 03 00 01 00 1D 0A 81 01"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 0, 0, 0, 0]);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn model_codes_tell_soundpeats_from_earfun() {
        for code in ["S5", "S27", "S2", "T2", "T57", "T28_Pro", "ZKLXT3PRO", "AIR4PRO-BS588R2E", "QCC3091AIR5"] {
            assert_eq!(maker_of(code), Maker::SoundPeats, "{code}");
        }
        for code in ["TW600-3091", "TW700", "TW500_3072", "TW230", "ATVEL_TW201", "HP1000"] {
            assert_eq!(maker_of(code), Maker::EarFun, "{code}");
        }
        for code in ["F3-3071", "QCC3091", "S", "SX5", "T", "Tw600", "AIR6PRO"] {
            assert_eq!(maker_of(code), Maker::Other, "{code}");
        }
        // Codes with `_` in them, as EarFun's and some of SoundPEATS' have
        assert_eq!(model_code(b"TW500_3072_20250101_v1.0.2"), Some("TW500_3072"));
        assert_eq!(model_code(b"ATVEL_TW201_20250101_v1.0"), Some("ATVEL_TW201"));
        assert_eq!(model_code(b"T28_Pro_20250101_V1.0"), Some("T28_Pro"));
        assert_eq!(model_code(b"TW600-3091_20250919_v0.4.1"), Some("TW600-3091"));
    }

    #[test]
    fn earfuns_firmware_string_is_not_soundpeats() {
        // EarFun's Air Pro 4 answers the same read in the same shape
        for text in ["TW600-3091_20250919_v0.4.1", "TW700_20260805_v1.3.7", "F3-3071_20240101_v1.0.0"] {
            let (mut n, mut out) = identifying();
            n.received(&firmware_answer(text), &mut out);
            assert!(n.wrong_place(), "{text}");
            assert!(!n.identified());
            assert!(out.take_sent().is_empty(), "{text}");
            assert!(out.status.noise_modes.is_empty());
        }
    }

    /// A protocol probing, its firmware read sent
    fn probing() -> (Noise, Out) {
        let mut n = Noise::default();
        n.probe();
        let mut out = Out::default();
        n.start(&mut out);
        assert!(out.take_sent().is_empty());
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        (n, out)
    }

    #[test]
    fn a_probe_reads_the_firmware_three_times_at_most() {
        let (mut n, mut out) = probing();
        let first = n.deadline().unwrap() - READ_WAIT;
        let mut sent = 1;
        let mut last = first;
        while let Some(t) = n.deadline() {
            n.timer(t, &mut out);
            sent += out.take_sent().len();
            last = t;
        }
        // 1.5 s apart, no pauses after them: the place is given up 4.5 s
        // after the first
        assert_eq!(sent, 3);
        assert_eq!(last - first, READ_WAIT * 3);
        assert!(n.wrong_place() && !n.identified());
        // A refusal (status 01), as stock firmware answers a command it does not have
        let (mut n, mut out) = probing();
        n.received(&hex("FF 03 00 01 00 0A 83 09 01"), &mut out);
        assert!(n.wrong_place());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_probe_answered_by_soundpeats_goes_on() {
        let (mut n, mut out) = probing();
        // Unasked frames before the answer change nothing
        n.received(&hex("FF 03 00 02 00 0A 83 17 00 01"), &mut out);
        assert!(out.take_sent().is_empty() && !n.identified());
        n.received(&firmware_answer("S27_20260811_v0.2.5"), &mut out);
        assert!(n.identified() && !n.wrong_place());
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 10")]);
    }
}

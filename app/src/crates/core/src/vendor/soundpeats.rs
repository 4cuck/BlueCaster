//! SoundPEATS earbuds with LDAC have a setting in SoundPEATS' app that turns
//! LDAC on and off. A profile that asks for LDAC turns it on the same way
//! ([`super::CodecSwitch`]), and turns it off again when LDAC still did not
//! come of it.
//!
//! The app speaks to the earbuds over their serial port service, which has no
//! service class of SoundPEATS' own. The earbuds of one model answered on
//! RFCOMM channel 11 and the same on 12, so those two are tried when the
//! service is not found. A packet is `FF | version | flags (00: no checksum) |
//! payload length | vendor (2 bytes) | command (2 bytes) | payload`, big
//! endian. A request has version 04; an answer was seen with 03 and with 04.
//! The commands are under vendor 0x000A. An answer carries the request's
//! command with the top bit set, and its payload starts with a status (0: done)
//! followed by the value. Commands sent right after the channel opens go
//! unanswered, so the first one waits a moment. Answers do not always come, so
//! a read is sent again when none does; a write is never sent twice.
//!
//! Commands used, and nothing else:
//!
//! - 0x0309 reads the firmware string, `<model>_<yyyymmdd>_V<x.y.z>`;
//! - 0x0338 reads LDAC (00 off, 01 on), 0x0339 writes it;
//! - 0x0314 reads multipoint (00 off, 01 on). It is never written.
//!
//! Turning multipoint on turns LDAC off. What turning LDAC on does to
//! multipoint is not known, and multipoint is never written back: so LDAC is
//! not turned on while multipoint reads on.
//!
//! The vendor id 0x000A is not SoundPEATS' own: other makers' earbuds (EarFun's
//! among them, see [`super::earfun`]) use it on the same service with commands
//! of their own. So nothing is written unless the earbuds first answer the
//! firmware read with a string of that shape, then the LDAC and multipoint
//! reads with exactly a status of 0 and a value of 00 or 01, each answer with
//! the top bit set.
//!
//! No Device ID record or service of SoundPEATS' own is known: only developer
//! mode's "Always" uses the protocol. Not tried with real earbuds yet
//! ([`super::Vendor::untested`]); the LDAC write was never seen on the wire.

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
use super::{Asked, CodecSwitch};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 3] = [Place::Service(SERIAL_PORT), Place::Channel(11), Place::Channel(12)];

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

/// Everything ever sent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    FirmwareRead,
    LdacRead,
    MultipointRead,
    Ldac(bool),
}

impl Request {
    fn command(self) -> u16 {
        match self {
            Request::FirmwareRead => FIRMWARE_READ,
            Request::LdacRead => LDAC_READ,
            Request::MultipointRead => MULTIPOINT_READ,
            Request::Ldac(_) => LDAC_WRITE,
        }
    }

    fn packet(self) -> Vec<u8> {
        let payload: &[u8] = match self {
            Request::Ldac(true) => &[ON],
            Request::Ldac(false) => &[OFF],
            _ => &[],
        };
        let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
        p.extend(VENDOR.to_be_bytes());
        p.extend(self.command().to_be_bytes());
        p.extend(payload);
        p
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
    if p.vendor != VENDOR || p.command != command | ANSWER {
        return None;
    }
    Some(match *p.payload.as_slice() {
        [0x00, ref rest @ ..] => Reply::Done(rest.to_vec()),
        [status, ..] => Reply::Refused(status),
        [] => Reply::Empty,
    })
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
/// when the string is not of that shape
fn model_code(firmware: &[u8]) -> Option<&str> {
    let text = std::str::from_utf8(firmware).ok()?.trim_end_matches('\0');
    let mut parts = text.split('_');
    let (model, date, version) = (parts.next()?, parts.next()?, parts.next()?);
    if parts.next().is_some() {
        return None;
    }
    let model_ok = model.len() <= 32
        && model.bytes().next().is_some_and(|b| b.is_ascii_alphabetic())
        && model.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let date_ok = date.len() == 8 && digits(date) && {
        let n = |r: std::ops::Range<usize>| date[r].parse::<u32>().unwrap_or(0);
        (2000..2100).contains(&n(0..4)) && (1..=12).contains(&n(4..6)) && (1..=31).contains(&n(6..8))
    };
    let version_ok =
        version.strip_prefix(['V', 'v']).is_some_and(|v| v.split('.').count() == 3 && v.split('.').all(digits));
    (model_ok && date_ok && version_ok).then_some(model)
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

impl<'a> Link<'a> {
    /// Opens the channel, gives the earbuds a moment, and reads the firmware
    /// string: None unless it is of SoundPEATS' shape
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "SoundPEATS", &PLACES)?;
        let mut link = Link { channel, packets: Packets::default() };
        if !link.pause(OPEN_SETTLE) {
            return None;
        }
        let firmware = match link.read(Request::FirmwareRead)? {
            Reply::Done(f) => f,
            r => {
                tracing::info!("SoundPEATS: the firmware string was not read ({r:?}), nothing written");
                return None;
            }
        };
        let Some(model) = model_code(&firmware) else {
            tracing::info!("SoundPEATS: the firmware string is not in SoundPEATS' format, nothing written");
            return None;
        };
        tracing::info!("SoundPEATS: model code {model}");
        Some(link)
    }

    fn send(&mut self, request: Request) -> Result<(), Wait> {
        if self.channel.send(request.packet()) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to one of `commands` until `deadline`; other packets
    /// are passed over
    fn answer(&mut self, commands: &[u16], deadline: Instant) -> Result<(u16, Reply), Wait> {
        loop {
            let data = match self.channel.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for p in self.packets.feed(&data) {
                if let Some(found) = commands.iter().find_map(|&c| reply(&p, c).map(|r| (c, r))) {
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
            match self.answer(&[request.command()], Instant::now() + ANSWER_TIMEOUT) {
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
        ];
        for r in all {
            let p = r.packet();
            assert_eq!(&p[4..6], [0x00, 0x0A], "{r:?}");
            let command = u16::from_be_bytes([p[6], p[7]]);
            assert!([FIRMWARE_READ, LDAC_READ, MULTIPOINT_READ, LDAC_WRITE].contains(&command), "{r:?}");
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
        // Without the top bit: not an answer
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
        let bad: [&[u8]; 14] = [
            b"",
            b"S5",
            b"S5_20250605",
            b"_20250605_V0.4.9",
            b"S5_2025065_V0.4.9",
            b"S5_20251305_V0.4.9",
            b"S5_20250600_V0.4.9",
            b"S5_20250605_0.4.9",
            b"S5_20250605_V0.4",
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
}

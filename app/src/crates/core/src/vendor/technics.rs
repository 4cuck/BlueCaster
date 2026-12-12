//! Technics earbuds offer LDAC only when their connection mode includes it.
//! Technics' app sets that mode over the earbuds' control service. A profile
//! that asks for LDAC of such earbuds sets it the same way
//! ([`super::CodecSwitch`]); earbuds that had another mode get it back when no
//! LDAC came of it.
//!
//! The control service is the one their chip maker's firmware lists for its
//! settings protocol, so other makers' earbuds list it too. A frame is
//! `05 | type | length (2 bytes) | command (2 bytes) | payload`, little
//! endian, where the length counts the command and the payload. Type 5A is a
//! command that gets an answer, 5B its answer and 5D a notice the earbuds send
//! (some reads answer with a 5B that holds only the status, and the value
//! follows in a 5D). An answer's payload starts with a status, 00 for
//! success; the value follows. There is no checksum and no sequence number:
//! answers are matched by command, so one command is in flight at a time.
//!
//! Technics' commands share their numbers with other commands of the chip
//! maker's firmware, so nothing but the model read (0x0000) is sent until the
//! earbuds answered it with a Technics model id: 0x00A0 to 0x00A3, and 0x0070
//! (one reading only). The connection mode is read with 0x0010 and written
//! with 0x0011, one byte: 0x00 connection priority, 0x01 sound quality
//! priority, 0x10 and 0x11 the same with LDAC. LDAC is asked for as 0x11, the
//! value read from earbuds playing LDAC; 0x10 is left as it is, as LDAC is in
//! it. A change is expected to drop the link.
//!
//! Connected to three devices, the earbuds are thought to leave LDAC out
//! whatever the mode. Multipoint (0x0032) is therefore read, but never
//! written: with three devices, the mode is left as it is and the log says
//! why. The LE Audio switch, which removes every pairing, and everything else
//! is never sent.
//!
//! Panasonic's company id in a Device ID record is assumed, not seen: some
//! models give the chip maker's id instead, and then only developer mode's
//! "Always" uses the protocol.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
use super::{Asked, CodecSwitch};

/// The control service (shared with other earbuds of the same chip maker)
pub const SERVICE: &str = "00000000-0000-0000-0099-aabbccddeeff";
const PLACES: [Place; 1] = [Place::Service(SERVICE)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const HEAD: u8 = 0x05;
const COMMAND: u8 = 0x5A;
const ANSWER: u8 = 0x5B;
const NOTICE: u8 = 0x5D;

const MODEL_READ: u16 = 0x0000;
const MODE_READ: u16 = 0x0010;
const MODE_WRITE: u16 = 0x0011;
const MULTIPOINT_READ: u16 = 0x0032;

/// Model ids Technics earbuds answer the model read with
const MODELS: [u16; 5] = [0x0070, 0x00A0, 0x00A1, 0x00A2, 0x00A3];

const CONNECTION: u8 = 0x00;
const QUALITY: u8 = 0x01;
const CONNECTION_LDAC: u8 = 0x10;
const QUALITY_LDAC: u8 = 0x11;
/// The bit of the mode that brings LDAC
const LDAC_BIT: u8 = 0x10;

/// Multipoint with three devices
const THREE_DEVICES: u8 = 0x02;

/// How long an answer to a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2000);
/// How long the earbuds are given to answer a write, or to drop the link for it
const WRITE_WAIT: Duration = Duration::from_secs(4);
/// Kept between the reads and a write, as Technics' app does
const BEFORE_WRITE: Duration = Duration::from_millis(500);
/// Bytes kept while no frame fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

fn frame(command: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![HEAD, COMMAND];
    f.extend((payload.len() as u16 + 2).to_le_bytes());
    f.extend(command.to_le_bytes());
    f.extend(payload);
    f
}

/// A frame read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    kind: u8,
    command: u16,
    payload: Vec<u8>,
}

/// Cuts the bytes received into frames: one may come in pieces, one piece
/// may hold several
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == HEAD) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            if b.len() < 4 {
                break;
            }
            let len = usize::from(u16::from_le_bytes([b[2], b[3]]));
            // A stray 05: no frame starts there
            if !(0x5A..=0x5D).contains(&b[1]) || !(2..=MAX_BUFFER).contains(&len) {
                self.buf.remove(0);
                continue;
            }
            let total = 4 + len;
            if b.len() < total {
                break;
            }
            out.push(Frame { kind: b[1], command: u16::from_le_bytes([b[4], b[5]]), payload: b[6..total].to_vec() });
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
    /// Success, and what follows the status
    Value(Vec<u8>),
    /// Success with no value: the value may follow in a notice
    Status,
    /// A status other than 0
    Refused(u8),
    /// No status in it
    Empty,
}

/// The frame as an answer to `command`
fn reply(f: &Frame, command: u16) -> Option<Reply> {
    if f.command != command || !matches!(f.kind, ANSWER | NOTICE) {
        return None;
    }
    Some(match *f.payload.as_slice() {
        [] => Reply::Empty,
        [status, ..] if status != 0x00 => Reply::Refused(status),
        [_] => Reply::Status,
        [_, ref value @ ..] => Reply::Value(value.to_vec()),
    })
}

/// The model id in an answer to the model read, when it is a Technics one
fn technics_model(value: &[u8]) -> Option<u16> {
    match *value {
        [lo, hi, ..] => Some(u16::from_le_bytes([lo, hi])).filter(|m| MODELS.contains(m)),
        _ => None,
    }
}

/// The connection mode in an answer to its read; None for a value not known
fn mode(value: &[u8]) -> Option<u8> {
    value.first().copied().filter(|&v| mode_name(v).is_some())
}

/// The modes known; others are not written over (or back)
fn mode_name(mode: u8) -> Option<&'static str> {
    match mode {
        CONNECTION => Some("connection priority"),
        QUALITY => Some("sound quality priority"),
        CONNECTION_LDAC => Some("connection priority with LDAC"),
        QUALITY_LDAC => Some("sound quality priority with LDAC"),
        _ => None,
    }
}

/// What to do with the connection mode read
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// LDAC is in it already
    AlreadySet,
    /// Left as it is: connected to three devices
    Hold,
    Write(u8),
}

fn step(mode: u8, multipoint: Option<u8>) -> Step {
    if mode & LDAC_BIT != 0 {
        Step::AlreadySet
    } else if multipoint == Some(THREE_DEVICES) {
        Step::Hold
    } else {
        Step::Write(QUALITY_LDAC)
    }
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or drop the link
    Closed,
}

/// The control channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    frames: Frames,
}

impl<'a> Link<'a> {
    /// The channel, once the earbuds answered the model read with a
    /// Technics model id; None before anything else is sent otherwise
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "Technics", &PLACES)?;
        let mut link = Link { channel, frames: Frames::default() };
        match link.read(MODEL_READ) {
            Some(value) => match technics_model(&value) {
                Some(model) => {
                    tracing::info!("Technics: model {model:#06X}");
                    Some(link)
                }
                None => {
                    tracing::info!("Technics: the model read gave no Technics model id, nothing more is sent");
                    None
                }
            },
            None => {
                tracing::info!("Technics: the model was not read, nothing more is sent");
                None
            }
        }
    }

    fn send(&mut self, command: u16, payload: &[u8]) -> Result<(), Wait> {
        if self.channel.send(frame(command, payload)) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` until `deadline`; other frames are
    /// passed over
    fn answer(&mut self, command: u16, deadline: Instant) -> Result<Reply, Wait> {
        loop {
            let data = match self.channel.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for f in self.frames.feed(&data) {
                if let Some(r) = reply(&f, command) {
                    return Ok(r);
                }
                others += 1;
            }
            if others > 0 {
                tracing::debug!("Technics: {others} other frames passed over");
            }
        }
    }

    /// The value a read answers with; None when it was refused or not answered
    fn read(&mut self, command: u16) -> Option<Vec<u8>> {
        self.send(command, &[]).ok()?;
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        loop {
            match self.answer(command, deadline) {
                Ok(Reply::Value(v)) => return Some(v),
                // The value may follow in a notice
                Ok(Reply::Status) => {}
                Ok(r) => {
                    tracing::info!("Technics: read {command:#06X} answered {r:?}");
                    return None;
                }
                Err(Wait::Timeout) => {
                    tracing::info!("Technics: no answer to read {command:#06X}");
                    return None;
                }
                Err(Wait::Closed) => return None,
            }
        }
    }

    /// The connection mode; None when not read as Technics earbuds answer
    fn read_mode(&mut self) -> Option<u8> {
        let value = self.read(MODE_READ)?;
        let m = mode(&value);
        if m.is_none() {
            tracing::info!("Technics: connection mode {value:02X?} is not one known, left as it is");
        }
        m
    }

    /// Writes the connection mode. True unless the earbuds refused it: they
    /// may drop the link for it (the channel closes) or answer it, and a new
    /// connection tells what they offer.
    fn write_mode(&mut self, value: u8) -> bool {
        let name = mode_name(value).unwrap_or("not known");
        std::thread::sleep(BEFORE_WRITE);
        if self.send(MODE_WRITE, &[value]).is_err() {
            tracing::info!("Technics: the control channel closed at the write");
            return true;
        }
        let deadline = Instant::now() + WRITE_WAIT;
        let mut answered = false;
        loop {
            match self.answer(MODE_WRITE, deadline) {
                Ok(Reply::Refused(status)) => {
                    tracing::warn!("Technics: the earbuds refused connection mode {name} (status {status:#04X})");
                    return false;
                }
                // Answered: they may still drop the link
                Ok(_) => answered = true,
                Err(Wait::Closed) => {
                    tracing::info!("Technics: connection mode {name} written, the earbuds dropped the channel");
                    return true;
                }
                Err(Wait::Timeout) => {
                    tracing::info!(
                        "Technics: connection mode {name} written ({})",
                        if answered { "answered" } else { "no answer" }
                    );
                    return true;
                }
            }
        }
    }
}

/// Asks for the connection mode that brings LDAC ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = Link::open(host, addr) else { return Asked::Nothing };
    let Some(value) = link.read_mode() else { return Asked::Nothing };
    tracing::info!("Technics: connection mode is {}", mode_name(value).unwrap_or("not known"));
    let multipoint = link.read(MULTIPOINT_READ).and_then(|v| v.first().copied());
    match step(value, multipoint) {
        Step::AlreadySet => {
            if multipoint == Some(THREE_DEVICES) {
                tracing::info!("Technics: multipoint is set to three devices, which may leave LDAC out");
            }
            Asked::AlreadySet
        }
        Step::Hold => {
            tracing::info!(
                "Technics: multipoint is set to three devices, which may leave LDAC out; \
                 the connection mode and multipoint are left as they are"
            );
            Asked::Nothing
        }
        Step::Write(wanted) => {
            if link.write_mode(wanted) {
                Asked::Written(u32::from(value))
            } else {
                Asked::Nothing
            }
        }
    }
}

/// Sets the mode read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(before) = u8::try_from(before).ok().filter(|&b| mode_name(b).is_some()) else { return false };
    let Some(mut link) = Link::open(host, addr) else { return false };
    let Some(value) = link.read_mode() else { return false };
    if value == before {
        return false;
    }
    link.write_mode(before)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    fn one(bytes: &[u8]) -> Frame {
        let got = Frames::default().feed(bytes);
        assert_eq!(got.len(), 1, "{bytes:02X?}");
        got.into_iter().next().unwrap()
    }

    #[test]
    fn command_frames() {
        assert_eq!(frame(MODEL_READ, &[]), hex("05 5A 02 00 00 00"));
        assert_eq!(frame(MODE_READ, &[]), hex("05 5A 02 00 10 00"));
        assert_eq!(frame(MODE_WRITE, &[QUALITY_LDAC]), hex("05 5A 03 00 11 00 11"));
        assert_eq!(frame(MODE_WRITE, &[CONNECTION]), hex("05 5A 03 00 11 00 00"));
        assert_eq!(frame(MULTIPOINT_READ, &[]), hex("05 5A 02 00 32 00"));
    }

    #[test]
    fn model_answers() {
        // Two models' answers: status, model id, then more
        let az100 = one(&hex("05 5B 09 00 00 00 00 A1 00 00 FA F9 01"));
        let Some(Reply::Value(v)) = reply(&az100, MODEL_READ) else { panic!() };
        assert_eq!(technics_model(&v), Some(0x00A1));
        let az80 = one(&hex("05 5B 09 00 00 00 00 70 00 03 FB 19 02"));
        let Some(Reply::Value(v)) = reply(&az80, MODEL_READ) else { panic!() };
        assert_eq!(technics_model(&v), Some(0x0070));
        // Another model id, too short, refused: not Technics earbuds
        assert_eq!(technics_model(&hex("34 12 00")), None);
        assert_eq!(technics_model(&hex("A1")), None);
        assert_eq!(reply(&one(&hex("05 5B 03 00 00 00 FF")), MODEL_READ), Some(Reply::Refused(0xFF)));
    }

    #[test]
    fn mode_answers() {
        let p = one(&hex("05 5B 04 00 10 00 00 11"));
        assert_eq!(reply(&p, MODE_READ), Some(Reply::Value(vec![QUALITY_LDAC])));
        assert_eq!(mode(&[QUALITY_LDAC]), Some(QUALITY_LDAC));
        assert_eq!(mode(&[CONNECTION]), Some(CONNECTION));
        // Values not known, nothing
        assert_eq!(mode(&[0x02]), None);
        assert_eq!(mode(&[0x12]), None);
        assert_eq!(mode(&[]), None);
        // The write answered, refused (failed, not available)
        assert_eq!(reply(&one(&hex("05 5B 03 00 11 00 00")), MODE_WRITE), Some(Reply::Status));
        assert_eq!(reply(&one(&hex("05 5B 03 00 11 00 01")), MODE_WRITE), Some(Reply::Refused(1)));
        assert_eq!(reply(&one(&hex("05 5B 03 00 11 00 06")), MODE_WRITE), Some(Reply::Refused(6)));
        // Another command, a command frame, no status
        assert_eq!(reply(&one(&hex("05 5B 04 00 3A 00 00 00")), MODE_READ), None);
        assert_eq!(reply(&one(&hex("05 5A 03 00 10 00 00")), MODE_READ), None);
        assert_eq!(reply(&one(&hex("05 5B 02 00 10 00")), MODE_READ), Some(Reply::Empty));
    }

    #[test]
    fn a_value_in_a_notice_after_the_status() {
        // A read answered in two stages (the earbuds' battery read)
        let got = Frames::default().feed(&hex("05 5B 03 00 D6 0C 00 05 5D 05 00 D6 0C 00 00 46"));
        let replies: Vec<_> = got.iter().filter_map(|f| reply(f, 0x0CD6)).collect();
        assert_eq!(replies, [Reply::Status, Reply::Value(vec![0x00, 0x46])]);
    }

    #[test]
    fn frames_in_pieces_together_and_among_noise() {
        let mut stream = hex("05 5D 05 00 0A 00 00 01 32");
        stream.extend(hex("05 5B 04 00 10 00 00 01"));
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], MODE_READ), Some(Reply::Value(vec![QUALITY])));
        // Text, a stray 05, a head of the update frames, a length too short
        let mut noisy = hex("41 54 0D 0A 05 05 15 5B 03 00 10 00 00 05 5B 01 00");
        noisy.extend(hex("05 5B 04 00 10 00 00 10"));
        let got = Frames::default().feed(&noisy);
        let replies: Vec<_> = got.iter().filter_map(|f| reply(f, MODE_READ)).collect();
        assert_eq!(replies, [Reply::Value(vec![CONNECTION_LDAC])]);
        // Bytes that never make a frame are not kept
        let mut f = Frames::default();
        assert!(f.feed(&[b'x'; 2000]).is_empty());
        assert!(f.buf.is_empty());
        assert!(f.feed(&hex("05 5B FF FF")).is_empty());
        assert!(f.buf.is_empty());
    }

    #[test]
    fn written_only_when_ldac_is_not_in_the_mode() {
        assert_eq!(step(QUALITY_LDAC, Some(1)), Step::AlreadySet);
        assert_eq!(step(CONNECTION_LDAC, None), Step::AlreadySet);
        assert_eq!(step(QUALITY_LDAC, Some(THREE_DEVICES)), Step::AlreadySet);
        assert_eq!(step(CONNECTION, None), Step::Write(QUALITY_LDAC));
        assert_eq!(step(QUALITY, Some(0)), Step::Write(QUALITY_LDAC));
        assert_eq!(step(QUALITY, Some(1)), Step::Write(QUALITY_LDAC));
        // Three devices: multipoint is never written, nor the mode
        assert_eq!(step(QUALITY, Some(THREE_DEVICES)), Step::Hold);
    }
}

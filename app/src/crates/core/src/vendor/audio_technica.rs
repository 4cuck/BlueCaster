//! Audio-Technica's app has a codec preference: auto, AAC, SBC or LDAC.
//! Headphones set to AAC or SBC no longer offer LDAC. A profile that asks
//! for LDAC sets the preference the same way ([`super::CodecSwitch`]);
//! headphones that had another preference get it back when the codec did not
//! come of it. The headphones use a new preference from their next
//! connection.
//!
//! Audio-Technica builds its headphones on several chip families, each with
//! its own protocol. Only the one of the Realtek-based models is spoken here.
//! Its control service is either a Realtek service of its own or the plain
//! serial port service. The other families get nothing written: their values
//! are not known.
//!
//! A frame is `AA | sequence | length (2 bytes) | opcode (2 bytes) |
//! parameters`, little endian, without a checksum. The length counts the
//! opcode and the parameters. The sequence number runs from 1 to 255 and
//! wraps to 1; every frame sent takes the next one, acknowledgements too.
//! Each side acknowledges every frame other than an acknowledgement (except
//! opcode 0x0301) with opcode 0x0000 and the parameters `opcode (2 bytes) |
//! status`: 0 done, 1 not allowed, 2 unknown command, 3 bad parameters,
//! 4 busy, 5 failed. A frame not acknowledged within a second is sent again,
//! twice at most, with the same sequence number; a frame that repeats the
//! sequence number before it is acknowledged again and otherwise passed
//! over.
//!
//! Audio-Technica's commands go through opcode 0x0800 with a sub-command of
//! two bytes, big endian, before the payload. The headphones answer with
//! opcode 0x8800, the sub-command, a status and the payload. The codec
//! preference is read with sub-command 0x0015 and written with 0x0016; its
//! values are 0 auto, 2 AAC, 3 SBC and 4 LDAC. Other values are not known
//! and are never written over (or back). That auto offers LDAC and AAC, and
//! that a preference for one codec holds back the others, is our reading.
//!
//! Nothing else is ever written: not multipoint, not low latency.
//!
//! Audio-Technica's company id in a Device ID record is assumed, not seen:
//! their record may name the chip's maker instead, and then only developer
//! mode's "Always" uses the protocol. As the serial port service is common,
//! nothing is written to headphones that do not answer the read in this
//! format.
//!
//! Not tried with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
use super::{Asked, CodecSwitch};

/// Realtek's control service
const REALTEK_SERVICE: &str = "6a24eeab-4b65-4693-986b-3c26c352264f";
/// The serial port service: some models list no Realtek service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 2] = [Place::Service(REALTEK_SERVICE), Place::Service(SERIAL_PORT)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const START: u8 = 0xAA;
const ACK: u16 = 0x0000;
/// Not acknowledged by either side
const NOT_ACKED: u16 = 0x0301;
const COMMAND: u16 = 0x0800;
const ANSWER: u16 = 0x8800;
const PREFERENCE_READ: u16 = 0x0015;
const PREFERENCE_WRITE: u16 = 0x0016;

const AUTO: u8 = 0;
const AAC: u8 = 2;
const SBC: u8 = 3;
const LDAC: u8 = 4;

/// How long an acknowledgement is waited for before the frame is sent again
const ACK_TIMEOUT: Duration = Duration::from_secs(1);
/// How often a frame not acknowledged is sent again
const RESENDS: usize = 2;
/// How long the answer is waited for once the command was acknowledged
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2000);
/// Longest length field taken as a frame (more: a stray AA)
const MAX_LENGTH: usize = 512;
/// Bytes kept while no frame fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

/// The sequence number sent last, kept over channels: the headphones pass
/// over a frame that repeats the one before
static SEQUENCE: AtomicU8 = AtomicU8::new(0);

/// The sequence number after `n`: 1 to 255, never 0
fn after(n: u8) -> u8 {
    n.checked_add(1).unwrap_or(1)
}

fn next_sequence() -> u8 {
    let mut n = SEQUENCE.load(Ordering::Relaxed);
    loop {
        match SEQUENCE.compare_exchange_weak(n, after(n), Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => return after(n),
            Err(now) => n = now,
        }
    }
}

fn frame(sequence: u8, opcode: u16, params: &[u8]) -> Vec<u8> {
    let length = (2 + params.len()) as u16;
    let mut f = vec![START, sequence];
    f.extend(length.to_le_bytes());
    f.extend(opcode.to_le_bytes());
    f.extend(params);
    f
}

/// An Audio-Technica command: the sub-command before the payload
fn command(sequence: u8, sub: u16, payload: &[u8]) -> Vec<u8> {
    let mut params = sub.to_be_bytes().to_vec();
    params.extend(payload);
    frame(sequence, COMMAND, &params)
}

fn ack(sequence: u8, opcode: u16, status: u8) -> Vec<u8> {
    let [lo, hi] = opcode.to_le_bytes();
    frame(sequence, ACK, &[lo, hi, status])
}

/// A frame read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    sequence: u8,
    opcode: u16,
    params: Vec<u8>,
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
            let Some(start) = self.buf.iter().position(|&b| b == START) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            if b.len() < 6 {
                break;
            }
            let length = usize::from(u16::from_le_bytes([b[2], b[3]]));
            // A stray AA: no frame starts there
            if b[1] == 0 || !(2..=MAX_LENGTH).contains(&length) {
                self.buf.remove(0);
                continue;
            }
            let total = 4 + length;
            if b.len() < total {
                break;
            }
            out.push(Frame { sequence: b[1], opcode: u16::from_le_bytes([b[4], b[5]]), params: b[6..total].to_vec() });
            self.buf.drain(..total);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// What the headphones said to a command
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    /// The value read
    Value(u8),
    /// The write was taken
    Done,
    /// A status other than 0, in the acknowledgement or the answer
    Refused(u8),
}

/// What a frame is to the command `sub` waiting for its answer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    /// The command was acknowledged with status 0
    Acked,
    /// The answer, or a refusal
    Reply(Reply),
    /// Something else
    Other,
}

/// What `f` is to the command `sub`. A read's answer carries the status and
/// one value byte; a notification of the same sub-command, without a status,
/// is passed over.
fn seen(f: &Frame, sub: u16, read: bool) -> Seen {
    match (f.opcode, f.params.as_slice()) {
        (ACK, &[lo, hi, status, ..]) if u16::from_le_bytes([lo, hi]) == COMMAND => match status {
            0 => Seen::Acked,
            s => Seen::Reply(Reply::Refused(s)),
        },
        (ANSWER, &[hi, lo, ref rest @ ..]) if u16::from_be_bytes([hi, lo]) == sub => match (read, rest) {
            (_, &[status, ..]) if status != 0 && (!read || rest.len() == 2) => Seen::Reply(Reply::Refused(status)),
            (true, &[_, value]) => Seen::Reply(Reply::Value(value)),
            (false, &[_, ..]) => Seen::Reply(Reply::Done),
            _ => Seen::Other,
        },
        _ => Seen::Other,
    }
}

fn status_name(status: u8) -> &'static str {
    match status {
        1 => "not allowed",
        2 => "unknown command",
        3 => "bad parameters",
        4 => "busy",
        5 => "failed",
        _ => "not known",
    }
}

/// The preference that makes the headphones offer `codec`
fn value_for(codec: CodecKind) -> Option<u8> {
    match codec {
        CodecKind::Ldac => Some(LDAC),
        // Not asked for: whether an LDAC preference hides AAC is not known
        CodecKind::Aac => Some(AAC),
        _ => None,
    }
}

/// The values known; others are not written over (or back)
fn value_name(value: u8) -> Option<&'static str> {
    match value {
        AUTO => Some("auto"),
        AAC => Some("AAC"),
        SBC => Some("SBC"),
        LDAC => Some("LDAC"),
        _ => None,
    }
}

/// Whether the preference `value` (a known one) holds back the codec that
/// `wanted` brings: a preference for another codec does, auto does not
fn holds_back(value: u8, wanted: u8) -> bool {
    value != AUTO && value != wanted
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the headphones went away
    Closed,
}

/// Where frames go and come from: the control channel, or a test's script
trait Wire {
    /// False: not sent
    fn send(&mut self, data: Vec<u8>) -> bool;
    fn receive(&mut self, deadline: Instant) -> Received;
}

impl Wire for Channel<'_> {
    fn send(&mut self, data: Vec<u8>) -> bool {
        Channel::send(self, data)
    }

    fn receive(&mut self, deadline: Instant) -> Received {
        Channel::receive(self, deadline)
    }
}

/// The control channel to the headphones
struct Link<W: Wire> {
    wire: W,
    frames: Frames,
    /// Frames read and not looked at yet
    pending: VecDeque<Frame>,
    /// The headphones' last sequence number
    last_in: Option<u8>,
}

impl<W: Wire> Link<W> {
    fn new(wire: W) -> Link<W> {
        Link { wire, frames: Frames::default(), pending: VecDeque::new(), last_in: None }
    }

    /// The next frame from the headphones until `deadline`, acknowledged;
    /// repeated frames are acknowledged and passed over
    fn next_frame(&mut self, deadline: Instant) -> Result<Frame, Wait> {
        loop {
            while let Some(f) = self.pending.pop_front() {
                if f.opcode == ACK {
                    return Ok(f);
                }
                if f.opcode != NOT_ACKED && !self.wire.send(ack(next_sequence(), f.opcode, 0)) {
                    return Err(Wait::Closed);
                }
                if self.last_in == Some(f.sequence) {
                    continue;
                }
                self.last_in = Some(f.sequence);
                return Ok(f);
            }
            match self.wire.receive(deadline) {
                Received::Data(d) => self.pending.extend(self.frames.feed(&d)),
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            }
        }
    }

    /// The first acknowledgement of, or answer to, the command `sub` until
    /// `deadline`; other frames are passed over
    fn wait(&mut self, sub: u16, read: bool, deadline: Instant) -> Result<Seen, Wait> {
        let mut others = 0;
        let seen = loop {
            match self.next_frame(deadline) {
                Ok(f) => match seen(&f, sub, read) {
                    Seen::Other => others += 1,
                    s => break Ok(s),
                },
                Err(e) => break Err(e),
            }
        };
        if others > 0 {
            tracing::debug!("Audio-Technica: {others} other frames passed over");
        }
        seen
    }

    /// Sends the command `sub` (again while not acknowledged) and waits for
    /// its answer
    fn request(&mut self, sub: u16, payload: &[u8]) -> Result<Reply, Wait> {
        let read = payload.is_empty();
        let sent = command(next_sequence(), sub, payload);
        let mut acked = false;
        for _ in 0..=RESENDS {
            if !self.wire.send(sent.clone()) {
                return Err(Wait::Closed);
            }
            match self.wait(sub, read, Instant::now() + ACK_TIMEOUT) {
                Ok(Seen::Reply(r)) => return Ok(r),
                Ok(Seen::Acked | Seen::Other) => {
                    acked = true;
                    break;
                }
                Err(Wait::Timeout) => tracing::debug!("Audio-Technica: no acknowledgement, sending again"),
                Err(e) => return Err(e),
            }
        }
        if !acked {
            return Err(Wait::Timeout);
        }
        match self.wait(sub, read, Instant::now() + ANSWER_TIMEOUT)? {
            Seen::Reply(r) => Ok(r),
            _ => Err(Wait::Timeout),
        }
    }

    /// The codec preference; None when not read as these headphones answer
    fn read_preference(&mut self) -> Option<u8> {
        match self.request(PREFERENCE_READ, &[]) {
            Ok(Reply::Value(v)) if value_name(v).is_some() => Some(v),
            Ok(Reply::Value(v)) => {
                tracing::info!("Audio-Technica: codec preference {v:#04X} is not one known, left as it is");
                None
            }
            Ok(Reply::Refused(s)) => {
                tracing::info!("Audio-Technica: codec preference not read ({})", status_name(s));
                None
            }
            Ok(Reply::Done) => None,
            Err(Wait::Timeout) => {
                tracing::info!("Audio-Technica: no answer to the codec preference read");
                None
            }
            Err(Wait::Closed) => None,
        }
    }

    /// Writes the codec preference. True unless the headphones refused it:
    /// when they did not answer, it may have been taken.
    fn write_preference(&mut self, value: u8) -> bool {
        let name = value_name(value).unwrap_or("not known");
        match self.request(PREFERENCE_WRITE, &[value]) {
            Ok(Reply::Refused(s)) => {
                tracing::warn!("Audio-Technica: the headphones refused codec preference {name} ({})", status_name(s));
                false
            }
            Ok(_) => {
                tracing::info!("Audio-Technica: codec preference {name} written");
                true
            }
            Err(Wait::Timeout) => {
                tracing::info!("Audio-Technica: codec preference {name} written (no answer)");
                true
            }
            Err(Wait::Closed) => {
                tracing::info!("Audio-Technica: the control channel closed at the write");
                true
            }
        }
    }
}

fn open(host: &BtHost, addr: [u8; 6]) -> Option<Link<Channel<'_>>> {
    Channel::open(host, addr, "Audio-Technica", &PLACES).map(Link::new)
}

/// Asks for the codec preference that brings `codec` ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    let Some(wanted) = value_for(codec) else { return Asked::Nothing };
    let Some(link) = open(host, addr) else { return Asked::Nothing };
    ask_on(link, wanted)
}

fn ask_on<W: Wire>(mut link: Link<W>, wanted: u8) -> Asked {
    let Some(value) = link.read_preference() else {
        tracing::info!("Audio-Technica: nothing written (only the protocol of Realtek-based models is known)");
        return Asked::Nothing;
    };
    let name = |v| value_name(v).unwrap_or("not known");
    tracing::info!("Audio-Technica: codec preference is {}", name(value));
    if !holds_back(value, wanted) {
        return Asked::AlreadySet;
    }
    if link.write_preference(wanted) { Asked::Written(u32::from(value)) } else { Asked::Nothing }
}

/// Sets the preference read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(before) = u8::try_from(before).ok().filter(|&b| value_name(b).is_some()) else { return false };
    let Some(link) = open(host, addr) else { return false };
    set_back_on(link, before)
}

fn set_back_on<W: Wire>(mut link: Link<W>, before: u8) -> bool {
    let Some(value) = link.read_preference() else { return false };
    if value == before {
        return false;
    }
    link.write_preference(before)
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
    fn frames_sent() {
        assert_eq!(command(0x01, PREFERENCE_READ, &[]), hex("AA 01 04 00 00 08 00 15"));
        assert_eq!(command(0x02, PREFERENCE_WRITE, &[AUTO]), hex("AA 02 05 00 00 08 00 16 00"));
        assert_eq!(command(0x03, PREFERENCE_WRITE, &[AAC]), hex("AA 03 05 00 00 08 00 16 02"));
        assert_eq!(command(0x04, PREFERENCE_WRITE, &[SBC]), hex("AA 04 05 00 00 08 00 16 03"));
        assert_eq!(command(0x05, PREFERENCE_WRITE, &[LDAC]), hex("AA 05 05 00 00 08 00 16 04"));
        // The acknowledgement of an answer
        assert_eq!(ack(0x0E, ANSWER, 0), hex("AA 0E 05 00 00 00 00 88 00"));
    }

    #[test]
    fn sequence_numbers_wrap_to_one() {
        assert_eq!(after(0), 1);
        assert_eq!(after(1), 2);
        assert_eq!(after(254), 255);
        assert_eq!(after(255), 1);
        for _ in 0..3 {
            assert_ne!(next_sequence(), 0);
        }
    }

    #[test]
    fn acknowledgements_and_answers() {
        let f = one(&hex("AA 07 05 00 00 00 00 08 00"));
        assert_eq!(f, Frame { sequence: 7, opcode: ACK, params: vec![0x00, 0x08, 0x00] });
        assert_eq!(seen(&f, PREFERENCE_READ, true), Seen::Acked);
        // Refused in the acknowledgement
        let f = one(&hex("AA 07 05 00 00 00 00 08 02"));
        assert_eq!(seen(&f, PREFERENCE_READ, true), Seen::Reply(Reply::Refused(2)));
        // The acknowledgement of another opcode
        assert_eq!(seen(&one(&hex("AA 07 05 00 00 00 18 00 00")), PREFERENCE_READ, true), Seen::Other);
        // The answer to the read: status 0, value
        let f = one(&hex("AA 08 06 00 00 88 00 15 00 04"));
        assert_eq!(seen(&f, PREFERENCE_READ, true), Seen::Reply(Reply::Value(LDAC)));
        // Refused in the answer
        let f = one(&hex("AA 08 06 00 00 88 00 15 01 00"));
        assert_eq!(seen(&f, PREFERENCE_READ, true), Seen::Reply(Reply::Refused(1)));
        // A notification without a status, a longer answer, another
        // sub-command: not the read's answer
        assert_eq!(seen(&one(&hex("AA 08 05 00 00 88 00 15 03")), PREFERENCE_READ, true), Seen::Other);
        assert_eq!(seen(&one(&hex("AA 08 07 00 00 88 00 15 00 04 00")), PREFERENCE_READ, true), Seen::Other);
        assert_eq!(seen(&one(&hex("AA 08 06 00 00 88 00 17 00 06")), PREFERENCE_READ, true), Seen::Other);
        // The answer to a write
        assert_eq!(seen(&one(&hex("AA 09 05 00 00 88 00 16 00")), PREFERENCE_WRITE, false), Seen::Reply(Reply::Done));
        assert_eq!(
            seen(&one(&hex("AA 09 05 00 00 88 00 16 03")), PREFERENCE_WRITE, false),
            Seen::Reply(Reply::Refused(3))
        );
    }

    #[test]
    fn frames_in_pieces_together_and_among_noise() {
        let mut stream = hex("AA 01 05 00 00 00 00 08 00");
        stream.extend(hex("AA 02 06 00 00 88 00 15 00 03"));
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(seen(&got[1], PREFERENCE_READ, true), Seen::Reply(Reply::Value(SBC)));
        // Text, a stray AA with sequence 0, one with a length too short
        let mut noisy = hex("41 54 0D 0A AA 00 04 00 AA 05 01 00");
        noisy.extend(hex("AA 02 06 00 00 88 00 15 00 02"));
        let got = Frames::default().feed(&noisy);
        let replies: Vec<_> = got.iter().map(|f| seen(f, PREFERENCE_READ, true)).collect();
        assert_eq!(replies, [Seen::Reply(Reply::Value(AAC))]);
        // Bytes that never make a frame are not kept
        let mut f = Frames::default();
        assert!(f.feed(&[b'x'; 2000]).is_empty());
        assert!(f.buf.is_empty());
    }

    #[test]
    fn values_for_codecs() {
        assert_eq!(value_for(CodecKind::Ldac), Some(LDAC));
        assert_eq!(value_for(CodecKind::Aac), Some(AAC));
        assert_eq!(value_for(CodecKind::Sbc), None);
        assert_eq!(value_for(CodecKind::Aptx), None);
        for &k in SWITCH.codecs {
            assert!(value_for(k).is_some(), "{k:?}");
        }
        assert_eq!(value_name(1), None);
        assert!(holds_back(AAC, LDAC) && holds_back(SBC, LDAC) && holds_back(LDAC, AAC));
        assert!(!holds_back(AUTO, LDAC) && !holds_back(LDAC, LDAC));
    }

    /// The bytes sent back to a frame
    type Answer = Box<dyn FnMut(&Frame) -> Vec<Vec<u8>>>;

    /// Headphones played by a script: what they send back to each frame
    struct Script {
        answer: Answer,
        inbox: VecDeque<Vec<u8>>,
        sent: Vec<Frame>,
    }

    impl Script {
        fn new(answer: impl FnMut(&Frame) -> Vec<Vec<u8>> + 'static) -> Script {
            Script { answer: Box::new(answer), inbox: VecDeque::new(), sent: Vec::new() }
        }

        fn commands(&self) -> Vec<Vec<u8>> {
            self.sent.iter().filter(|f| f.opcode == COMMAND).map(|f| f.params.clone()).collect()
        }
    }

    impl Wire for &mut Script {
        fn send(&mut self, data: Vec<u8>) -> bool {
            let f = one(&data);
            self.inbox.extend((self.answer)(&f));
            self.sent.push(f);
            true
        }

        fn receive(&mut self, _: Instant) -> Received {
            self.inbox.pop_front().map_or(Received::Timeout, Received::Data)
        }
    }

    /// Headphones that acknowledge and answer as expected, with the
    /// preference `value`; `write_status` for a write
    fn headphones(value: u8, write_status: u8) -> Script {
        let mut seq = 0x40;
        Script::new(move |f| {
            if f.opcode != COMMAND {
                return Vec::new();
            }
            seq += 2;
            let acked = ack(seq, COMMAND, 0);
            let answer = match f.params[1] {
                0x15 => frame(seq + 1, ANSWER, &[0x00, 0x15, 0x00, value]),
                0x16 => frame(seq + 1, ANSWER, &[0x00, 0x16, write_status]),
                _ => return vec![ack(seq, COMMAND, 2)],
            };
            vec![acked, answer]
        })
    }

    #[test]
    fn written_only_when_the_preference_holds_the_codec_back() {
        // SBC holds LDAC back: read, then write LDAC, and SBC is kept
        let mut h = headphones(SBC, 0);
        assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::Written(u32::from(SBC)));
        assert_eq!(h.commands(), [vec![0x00, 0x15], vec![0x00, 0x16, LDAC]]);
        // Every answer acknowledged
        assert_eq!(h.sent.iter().filter(|f| f.opcode == ACK).count(), 2);
        // Auto and LDAC itself: nothing written
        for value in [AUTO, LDAC] {
            let mut h = headphones(value, 0);
            assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::AlreadySet);
            assert_eq!(h.commands(), [vec![0x00, 0x15]]);
        }
        // A value not known: nothing written
        let mut h = headphones(1, 0);
        assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::Nothing);
        assert_eq!(h.commands(), [vec![0x00, 0x15]]);
    }

    #[test]
    fn nothing_written_without_an_answer_in_the_format() {
        // No answer at all: the read is sent three times, nothing written
        let mut silent = Script::new(|_| Vec::new());
        assert_eq!(ask_on(Link::new(&mut silent), LDAC), Asked::Nothing);
        assert_eq!(silent.commands(), vec![vec![0x00, 0x15]; 3]);
        // Another protocol's bytes on the serial port
        let mut other = Script::new(|_| vec![hex("FF 01 00 00 00 0A 80 15 00")]);
        assert_eq!(ask_on(Link::new(&mut other), LDAC), Asked::Nothing);
        assert!(other.commands().iter().all(|c| c == &[0x00, 0x15]));
        // The read refused, as an unknown command
        let mut refused = Script::new(|f| if f.opcode == COMMAND { vec![ack(0x30, COMMAND, 2)] } else { Vec::new() });
        assert_eq!(ask_on(Link::new(&mut refused), LDAC), Asked::Nothing);
        assert_eq!(refused.commands(), [vec![0x00, 0x15]]);
        // Acknowledged, then only a notification without a status
        let mut notified = Script::new(|f| {
            if f.opcode == COMMAND {
                vec![ack(0x31, COMMAND, 0), frame(0x32, ANSWER, &[0x00, 0x15, SBC])]
            } else {
                Vec::new()
            }
        });
        assert_eq!(ask_on(Link::new(&mut notified), LDAC), Asked::Nothing);
        assert_eq!(notified.commands(), [vec![0x00, 0x15]]);
    }

    #[test]
    fn a_refused_write_is_not_set_back() {
        let mut h = headphones(AAC, 1);
        assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::Nothing);
        assert_eq!(h.commands(), [vec![0x00, 0x15], vec![0x00, 0x16, LDAC]]);
    }

    #[test]
    fn set_back_reads_first() {
        // Still LDAC: SBC written back
        let mut h = headphones(LDAC, 0);
        assert!(set_back_on(Link::new(&mut h), SBC));
        assert_eq!(h.commands(), [vec![0x00, 0x15], vec![0x00, 0x16, SBC]]);
        // Already back, or not read: nothing written
        let mut h = headphones(SBC, 0);
        assert!(!set_back_on(Link::new(&mut h), SBC));
        assert_eq!(h.commands(), [vec![0x00, 0x15]]);
        let mut silent = Script::new(|_| Vec::new());
        assert!(!set_back_on(Link::new(&mut silent), SBC));
        assert!(silent.commands().iter().all(|c| c == &[0x00, 0x15]));
    }

    #[test]
    fn repeated_frames_acknowledged_and_passed_over() {
        // The answer comes twice with the same sequence number, the second
        // time with another value: the first counts, both are acknowledged
        let mut h = Script::new(|f| {
            if f.opcode == COMMAND && f.params[1] == 0x15 {
                vec![
                    ack(0x50, COMMAND, 0),
                    frame(0x51, ANSWER, &[0x00, 0x15, 0x00, AUTO]),
                    frame(0x51, ANSWER, &[0x00, 0x15, 0x00, SBC]),
                ]
            } else {
                Vec::new()
            }
        });
        let mut link = Link::new(&mut h);
        assert_eq!(link.read_preference(), Some(AUTO));
        let deadline = Instant::now();
        assert_eq!(link.next_frame(deadline), Err(Wait::Timeout));
        drop(link);
        assert_eq!(h.sent.iter().filter(|f| f.opcode == ACK).count(), 2);
        assert!(h.sent.iter().filter(|f| f.opcode == ACK).all(|f| f.params == [0x00, 0x88, 0x00]));
        // Sequence numbers we sent: never 0
        assert!(h.sent.iter().all(|f| f.sequence != 0));
    }
}

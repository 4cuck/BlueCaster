//! Audio-Technica's app has a codec preference: auto, one codec, or LDAC or
//! LHDC together with AAC. Headphones set to a codec other than LDAC no
//! longer offer LDAC. A profile that asks for LDAC sets the preference the
//! same way ([`super::CodecSwitch`]); headphones that had another preference
//! get it back when the codec did not come of it. The headphones use a new
//! preference from their next connection.
//!
//! While a stream runs, the control channel shows the battery and whether
//! the headphones connect to two devices at once (multipoint), which the
//! user may change ([`CONTROL`]).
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
//! values are 0 auto, 1 aptX, 2 AAC, 3 SBC, 4 LDAC, 5 aptX HD, 6 aptX
//! Adaptive, 7 LHDC, 8 LDAC and AAC, 9 LHDC and AAC. Only LDAC is ever
//! written, and later the value read before it, when LDAC did not come; a
//! value above 9 is not known and never written over. That auto offers LDAC
//! and AAC, and that a preference for other codecs holds LDAC back, is our
//! reading. Multipoint is read with sub-command 0x0036 and written with
//! 0x0037 (0 off, 1 on). The battery is read with opcode 0x0018 and the
//! index 2; the answer, opcode 0x0019, repeats the index before the
//! percentage.
//!
//! Only the frames [`allowed`] lets through are ever sent: these reads, the
//! codec preference and multipoint. Multipoint is written only when the user
//! changes it; nothing is written when the channel opens.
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
use ipc::{BudBattery, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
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
const MULTIPOINT_READ: u16 = 0x0036;
const MULTIPOINT_WRITE: u16 = 0x0037;
/// The battery read (with [`BATTERY_PERCENT`]) and its answer: opcodes of
/// their own, not sub-commands
const BATTERY_READ: u16 = 0x0018;
const BATTERY_ANSWER: u16 = 0x0019;
const BATTERY_PERCENT: u8 = 0x02;

// The codec preference's values
const AUTO: u8 = 0;
const APTX: u8 = 1;
const AAC: u8 = 2;
const SBC: u8 = 3;
const LDAC: u8 = 4;
const APTX_HD: u8 = 5;
const APTX_ADAPTIVE: u8 = 6;
const LHDC: u8 = 7;
const LDAC_AAC: u8 = 8;
const LHDC_AAC: u8 = 9;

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
        APTX => Some("aptX"),
        AAC => Some("AAC"),
        SBC => Some("SBC"),
        LDAC => Some("LDAC"),
        APTX_HD => Some("aptX HD"),
        APTX_ADAPTIVE => Some("aptX Adaptive"),
        LHDC => Some("LHDC"),
        LDAC_AAC => Some("LDAC and AAC"),
        LHDC_AAC => Some("LHDC and AAC"),
        _ => None,
    }
}

/// Whether the preference `value` (a known one) holds back the codec that
/// the preference `wanted` brings: a preference for other codecs does;
/// auto, `wanted` itself and a pair with `wanted` in it do not
fn holds_back(value: u8, wanted: u8) -> bool {
    let brings = match value {
        AUTO => [LDAC, AAC].contains(&wanted),
        LDAC_AAC => [LDAC, AAC].contains(&wanted),
        LHDC_AAC => wanted == AAC,
        v => v == wanted,
    };
    !brings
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

    /// Sends `data` if [`allowed`]; false: not sent
    fn send(&mut self, data: Vec<u8>) -> bool {
        guarded(&data) && self.wire.send(data)
    }

    /// The next frame from the headphones until `deadline`, acknowledged;
    /// repeated frames are acknowledged and passed over
    fn next_frame(&mut self, deadline: Instant) -> Result<Frame, Wait> {
        loop {
            while let Some(f) = self.pending.pop_front() {
                if f.opcode == ACK {
                    return Ok(f);
                }
                if f.opcode != NOT_ACKED && !self.send(ack(next_sequence(), f.opcode, 0)) {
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
            if !self.send(sent.clone()) {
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

/// Whether `frame` is one this module may send: an acknowledgement, the
/// battery read, the codec preference and multipoint (reads, and writes of
/// a known value). Nothing else ever goes out: not the resets, pairing,
/// power or firmware update commands of the same protocol.
fn allowed(frame: &[u8]) -> bool {
    let &[START, sequence, lo, hi, op_lo, op_hi, ref params @ ..] = frame else { return false };
    if sequence == 0 || usize::from(u16::from_le_bytes([lo, hi])) != 2 + params.len() {
        return false;
    }
    match (u16::from_le_bytes([op_lo, op_hi]), params) {
        (ACK, &[_, _, _]) => true,
        (BATTERY_READ, &[BATTERY_PERCENT]) => true,
        (COMMAND, &[sub_hi, sub_lo, ref payload @ ..]) => match (u16::from_be_bytes([sub_hi, sub_lo]), payload) {
            (PREFERENCE_READ | MULTIPOINT_READ, []) => true,
            (PREFERENCE_WRITE, &[value]) => value_name(value).is_some(),
            (MULTIPOINT_WRITE, &[on]) => on <= 1,
            _ => false,
        },
        _ => false,
    }
}

/// [`allowed`], with a line in the log when not
fn guarded(frame: &[u8]) -> bool {
    let ok = allowed(frame);
    if !ok {
        tracing::error!("Audio-Technica: a frame this module never sends was held back");
    }
    ok
}

/// Battery and multipoint over the control service
/// ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Tunnel::new()) };

/// Between two battery reads while the channel is open
const BATTERY_EVERY: Duration = Duration::from_secs(60);

/// A request of the control channel
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ask {
    /// The codec preference read: whether this protocol answers here
    Preference,
    Battery,
    Multipoint,
    SetMultipoint(bool),
}

impl Ask {
    fn frame(self, sequence: u8) -> Vec<u8> {
        match self {
            Ask::Preference => command(sequence, PREFERENCE_READ, &[]),
            Ask::Battery => frame(sequence, BATTERY_READ, &[BATTERY_PERCENT]),
            Ask::Multipoint => command(sequence, MULTIPOINT_READ, &[]),
            Ask::SetMultipoint(on) => command(sequence, MULTIPOINT_WRITE, &[u8::from(on)]),
        }
    }

    /// The sub-command; None: the battery read, an opcode of its own
    fn sub(self) -> Option<u16> {
        match self {
            Ask::Preference => Some(PREFERENCE_READ),
            Ask::Battery => None,
            Ask::Multipoint => Some(MULTIPOINT_READ),
            Ask::SetMultipoint(_) => Some(MULTIPOINT_WRITE),
        }
    }

    fn read(self) -> bool {
        !matches!(self, Ask::SetMultipoint(_))
    }
}

/// The request sent and not answered yet
struct InFlight {
    ask: Ask,
    /// As sent: a resend keeps its sequence number
    frame: Vec<u8>,
    sends: usize,
    acked: bool,
    /// When it is sent again, or given up on
    until: Instant,
}

/// The percentage in a battery answer; None: another index, or not a
/// percentage
fn battery_percent(f: &Frame) -> Option<u8> {
    match (f.opcode, f.params.as_slice()) {
        (BATTERY_ANSWER, &[BATTERY_PERCENT, percent, ..]) if percent <= 100 => Some(percent),
        _ => None,
    }
}

/// Multipoint as a value read gives it; None: not a value known
fn multipoint_value(value: u8) -> Option<bool> {
    match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn show_battery(out: &mut Out, percent: u8) {
    let level = Some(BudBattery { percent, charging: false });
    // Headphones: one battery, shown for both sides as other makers' are
    out.status.left = level;
    out.status.right = level;
}

/// The control channel's protocol: one request at a time, each frame from
/// the headphones acknowledged
struct Tunnel {
    frames: Frames,
    /// The headphones' last sequence number
    last_in: Option<u8>,
    queue: VecDeque<Ask>,
    flight: Option<InFlight>,
    /// Something of this protocol answered
    heard: bool,
    wrong_place: bool,
    /// The headphones did not refuse the battery read
    battery: bool,
    battery_at: Option<Instant>,
}

impl Tunnel {
    fn new() -> Tunnel {
        Tunnel {
            frames: Frames::default(),
            last_in: None,
            queue: VecDeque::new(),
            flight: None,
            heard: false,
            wrong_place: false,
            battery: true,
            battery_at: None,
        }
    }

    fn send(out: &mut Out, frame: Vec<u8>) {
        if guarded(&frame) {
            out.send(frame);
        }
    }

    /// Sends the next request queued once none is waiting; with none left,
    /// the next battery read is due in a while
    fn next(&mut self, now: Instant, out: &mut Out) {
        if self.flight.is_some() || self.wrong_place {
            return;
        }
        match self.queue.pop_front() {
            Some(ask) => {
                let frame = ask.frame(next_sequence());
                Tunnel::send(out, frame.clone());
                self.flight = Some(InFlight { ask, frame, sends: 1, acked: false, until: now + ACK_TIMEOUT });
            }
            None if self.battery && self.battery_at.is_none() => self.battery_at = Some(now + BATTERY_EVERY),
            None => {}
        }
    }

    fn done(&mut self, now: Instant, out: &mut Out) {
        self.flight = None;
        self.next(now, out);
    }

    /// The request waiting got no answer in time
    fn given_up(&mut self, ask: Ask, now: Instant, out: &mut Out) {
        self.flight = None;
        if ask == Ask::Preference && !self.heard {
            tracing::info!("Audio-Technica: nothing of the protocol answers here");
            self.queue.clear();
            self.wrong_place = true;
            return;
        }
        tracing::info!("Audio-Technica: no answer to the {}", ask_name(ask));
        self.next(now, out);
    }

    fn frame_in(&mut self, f: &Frame, now: Instant, out: &mut Out) {
        // The battery answer names its index: taken whenever it comes
        if let Some(percent) = battery_percent(f) {
            show_battery(out, percent);
            if self.flight.as_ref().is_some_and(|fl| fl.ask == Ask::Battery) {
                self.heard = true;
                self.done(now, out);
            }
            return;
        }
        let Some(fl) = self.flight.as_mut() else { return };
        let ask = fl.ask;
        let seen = match ask.sub() {
            Some(sub) => seen(f, sub, ask.read()),
            None => match (f.opcode, f.params.as_slice()) {
                (ACK, &[lo, hi, status, ..]) if u16::from_le_bytes([lo, hi]) == BATTERY_READ => match status {
                    0 => Seen::Acked,
                    s => Seen::Reply(Reply::Refused(s)),
                },
                _ => Seen::Other,
            },
        };
        match seen {
            Seen::Other => {}
            Seen::Acked => {
                self.heard = true;
                if !fl.acked {
                    fl.acked = true;
                    fl.until = now + ANSWER_TIMEOUT;
                }
            }
            Seen::Reply(reply) => {
                self.heard = true;
                self.replied(ask, reply, out);
                self.done(now, out);
            }
        }
    }

    fn replied(&mut self, ask: Ask, reply: Reply, out: &mut Out) {
        match (ask, reply) {
            (Ask::Preference, Reply::Value(v)) => {
                tracing::info!("Audio-Technica: codec preference is {}", value_name(v).unwrap_or("not known"));
            }
            (Ask::Multipoint, Reply::Value(v)) => match multipoint_value(v) {
                Some(on) => {
                    if out.status.multipoint != Some(on) {
                        tracing::info!("Audio-Technica: multipoint {}", if on { "on" } else { "off" });
                    }
                    out.status.multipoint = Some(on);
                }
                None => tracing::info!("Audio-Technica: multipoint value {v:#04X} is not one known"),
            },
            (Ask::SetMultipoint(on), Reply::Done) => {
                tracing::info!("Audio-Technica: multipoint {} written", if on { "on" } else { "off" });
            }
            (Ask::Battery, Reply::Refused(s)) => {
                tracing::info!("Audio-Technica: battery not read ({})", status_name(s));
                self.battery = false;
            }
            (ask, Reply::Refused(s)) => {
                tracing::info!("Audio-Technica: {} refused ({})", ask_name(ask), status_name(s));
            }
            _ => {}
        }
    }
}

fn ask_name(ask: Ask) -> &'static str {
    match ask {
        Ask::Preference => "codec preference read",
        Ask::Battery => "battery read",
        Ask::Multipoint => "multipoint read",
        Ask::SetMultipoint(_) => "multipoint write",
    }
}

impl Protocol for Tunnel {
    fn name(&self) -> &'static str {
        "Audio-Technica"
    }

    /// Reads only: the codec preference first, which tells whether the
    /// protocol answers here at all
    fn start(&mut self, out: &mut Out) {
        self.queue.extend([Ask::Preference, Ask::Battery, Ask::Multipoint]);
        self.next(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for f in self.frames.feed(data) {
            if f.opcode != ACK {
                if f.opcode != NOT_ACKED {
                    Tunnel::send(out, ack(next_sequence(), f.opcode, 0));
                }
                if self.last_in == Some(f.sequence) {
                    continue;
                }
                self.last_in = Some(f.sequence);
            }
            self.frame_in(&f, now, out);
        }
    }

    fn set_noise(&mut self, _: NoiseMode, _: &mut Out) {}

    /// Written, then read back: shown once the read gives it
    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if out.status.multipoint.is_none() {
            return;
        }
        self.queue.retain(|&a| !matches!(a, Ask::SetMultipoint(_) | Ask::Multipoint));
        self.queue.extend([Ask::SetMultipoint(on), Ask::Multipoint]);
        self.next(Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        match &self.flight {
            Some(fl) => Some(fl.until),
            None => self.battery_at,
        }
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some(fl) = self.flight.as_mut()
            && fl.until <= now
        {
            if !fl.acked && fl.sends <= RESENDS {
                tracing::debug!("Audio-Technica: no acknowledgement, sending again");
                fl.sends += 1;
                fl.until = now + ACK_TIMEOUT;
                Tunnel::send(out, fl.frame.clone());
            } else {
                let ask = fl.ask;
                self.given_up(ask, now, out);
            }
        }
        if self.flight.is_none()
            && let Some(at) = self.battery_at
            && at <= now
        {
            self.battery_at = None;
            if self.battery && !self.queue.contains(&Ask::Battery) {
                self.queue.push_back(Ask::Battery);
            }
            self.next(now, out);
        }
    }

    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    /// Only the headphones' answers are read: the battery, and multipoint
    /// as a read's answer gives it. Nothing is acknowledged or sent.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for f in self.frames.feed(data) {
            if let Some(percent) = battery_percent(&f) {
                show_battery(out, percent);
            } else if f.opcode == ANSWER
                && let Seen::Reply(Reply::Value(v)) = seen(&f, MULTIPOINT_READ, true)
                && let Some(on) = multipoint_value(v)
            {
                out.status.multipoint = Some(on);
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
        assert_eq!(value_name(10), None);
        assert_eq!(value_name(0xFF), None);
        for v in [APTX, AAC, SBC, APTX_HD, APTX_ADAPTIVE, LHDC, LHDC_AAC] {
            assert!(holds_back(v, LDAC), "{v}");
        }
        for v in [AUTO, LDAC, LDAC_AAC] {
            assert!(!holds_back(v, LDAC), "{v}");
        }
        // AAC: brought by auto and both pairs, held back by LDAC alone
        assert!(holds_back(LDAC, AAC) && holds_back(SBC, AAC));
        assert!(!holds_back(AUTO, AAC) && !holds_back(LDAC_AAC, AAC) && !holds_back(LHDC_AAC, AAC));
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

    impl Script {
        /// A frame sent to the headphones: their answer goes to the inbox
        fn push(&mut self, data: Vec<u8>) {
            let f = one(&data);
            self.inbox.extend((self.answer)(&f));
            self.sent.push(f);
        }
    }

    impl Wire for &mut Script {
        fn send(&mut self, data: Vec<u8>) -> bool {
            self.push(data);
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
        // Auto, LDAC itself and LDAC with AAC: nothing written
        for value in [AUTO, LDAC, LDAC_AAC] {
            let mut h = headphones(value, 0);
            assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::AlreadySet);
            assert_eq!(h.commands(), [vec![0x00, 0x15]]);
        }
        // A value above the known ones: nothing written
        for value in [10, 0x80, 0xFF] {
            let mut h = headphones(value, 0);
            assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::Nothing);
            assert_eq!(h.commands(), [vec![0x00, 0x15]]);
        }
    }

    #[test]
    fn every_known_preference_is_put_back() {
        // Values the app has besides auto, AAC, SBC and LDAC: LDAC written,
        // and the value read written back when LDAC did not come
        for before in [APTX, APTX_HD, APTX_ADAPTIVE, LHDC, LHDC_AAC] {
            let mut h = headphones(before, 0);
            assert_eq!(ask_on(Link::new(&mut h), LDAC), Asked::Written(u32::from(before)), "{before}");
            assert_eq!(h.commands(), [vec![0x00, 0x15], vec![0x00, 0x16, LDAC]]);
            let mut h = headphones(LDAC, 0);
            assert!(set_back_on(Link::new(&mut h), before), "{before}");
            assert_eq!(h.commands(), [vec![0x00, 0x15], vec![0x00, 0x16, before]]);
            // The value as it goes through Asked::Written and back
            assert_eq!(u8::try_from(u32::from(before)).ok().filter(|&b| value_name(b).is_some()), Some(before));
        }
        // Frames of the writes back
        assert_eq!(command(0x10, PREFERENCE_WRITE, &[APTX]), hex("AA 10 05 00 00 08 00 16 01"));
        assert_eq!(command(0x11, PREFERENCE_WRITE, &[LHDC_AAC]), hex("AA 11 05 00 00 08 00 16 09"));
        // A value not known is never written back
        for before in [10u32, 0xFF, 0x1_0004] {
            assert!(u8::try_from(before).ok().filter(|&b| value_name(b).is_some()).is_none(), "{before}");
        }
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

    #[test]
    fn only_the_frames_of_this_module_go_out() {
        for f in [
            "AA 01 04 00 00 08 00 15",
            "AA 02 05 00 00 08 00 16 00",
            "AA 05 05 00 00 08 00 16 04",
            "AA 05 05 00 00 08 00 16 09",
            "AA 07 04 00 00 08 00 36",
            "AA 08 05 00 00 08 00 37 01",
            "AA 09 05 00 00 08 00 37 00",
            "AA 0D 03 00 18 00 02",
            "AA 0E 05 00 00 00 00 88 00",
        ] {
            assert!(allowed(&hex(f)), "{f}");
        }
        // Resets, pairing, power, firmware update, keys, registers, test
        // modes, device management, and what is not used (low latency, LE
        // mode, the codec in use, the product id): never
        let denied_subs = [
            0x17, 0x39, 0x3A, 0x3D, 0x40, 0x41, 0x4C, 0x4D, 0x50, 0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x59, 0x5B,
            0x61, 0x6C, 0x7B, 0x80, 0x82, 0x90, 0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x99, 0x9A, 0xA9, 0xAA, 0xC4, 0xD7,
            0xD8, 0xE8, 0xE9, 0xEA, 0xEC, 0xED, 0xEE, 0xF2, 0xF9,
        ];
        for sub in denied_subs {
            for payload in [&[][..], &[0x00], &[0x01]] {
                assert!(!allowed(&command(1, sub, payload)), "{sub:#04X} {payload:02X?}");
            }
        }
        for sub in 0..=0xFFu16 {
            let allowed_any = [&[][..], &[0x00], &[0x01]].iter().any(|p| allowed(&command(1, sub, p)));
            assert_eq!(
                allowed_any,
                [PREFERENCE_READ, PREFERENCE_WRITE, MULTIPOINT_READ, MULTIPOINT_WRITE].contains(&sub)
            );
        }
        // Other opcodes: the update service, equaliser writes, firmware,
        // any other
        for op in [0x0600, 0x0601, 0x0602, 0x06FF, 0x0203, 0x0205, 0x0308, 0x0021, 0x0C3B, 0x0001, 0x8800] {
            for params in [&[][..], &[0x02], &[0x00, 0x00, 0x00]] {
                assert!(!allowed(&frame(1, op, params)), "{op:#06X} {params:02X?}");
            }
        }
        // A known command with a value not known, a battery index other
        // than the percentage, a wrong length, sequence 0, a short frame
        assert!(!allowed(&command(1, PREFERENCE_WRITE, &[10])));
        assert!(!allowed(&command(1, MULTIPOINT_WRITE, &[2])));
        assert!(!allowed(&command(1, MULTIPOINT_READ, &[0])));
        assert!(!allowed(&command(1, PREFERENCE_WRITE, &[LDAC, 0])));
        assert!(!allowed(&frame(1, BATTERY_READ, &[0x01])));
        assert!(!allowed(&hex("AA 01 05 00 00 08 00 15")));
        assert!(!allowed(&hex("AA 00 04 00 00 08 00 15")));
        assert!(!allowed(&hex("AA 01 04 00 00")));
        assert!(!allowed(&hex("AB 01 04 00 00 08 00 15")));
        assert!(!allowed(&[]));
    }

    #[test]
    fn the_codec_switch_never_sends_a_frame_not_allowed() {
        let mut h = headphones(AUTO, 0);
        let mut link = Link::new(&mut h);
        for sub in [0x7B, 0x39, 0x90, 0xF2, 0x59] {
            assert_eq!(link.request(sub, &[]), Err(Wait::Closed));
            assert_eq!(link.request(sub, &[0x01]), Err(Wait::Closed));
        }
        assert_eq!(link.request(PREFERENCE_WRITE, &[0x0A]), Err(Wait::Closed));
        drop(link);
        assert!(h.sent.is_empty());
    }

    /// Runs `t` against the headphones `h` until nothing more goes either way
    fn pump(t: &mut Tunnel, out: &mut Out, h: &mut Script) {
        loop {
            let sent = out.take_sent();
            if sent.is_empty() && h.inbox.is_empty() {
                return;
            }
            for f in sent {
                assert!(allowed(&f), "{f:02X?}");
                h.push(f);
            }
            while let Some(d) = h.inbox.pop_front() {
                t.received(&d, out);
            }
        }
    }

    /// Headphones that answer the preference read, the battery (`percent`)
    /// and multipoint (kept as written; None: refused)
    fn control_headphones(percent: u8, multipoint: Option<u8>) -> Script {
        let mut seq = 0x60u8;
        let mut multipoint = multipoint;
        Script::new(move |f| {
            seq = seq.wrapping_add(2).max(1);
            match (f.opcode, f.params.as_slice()) {
                (BATTERY_READ, [BATTERY_PERCENT]) => {
                    vec![ack(seq, BATTERY_READ, 0), frame(seq + 1, BATTERY_ANSWER, &[BATTERY_PERCENT, percent, 0])]
                }
                (COMMAND, [0x00, 0x15]) => {
                    vec![ack(seq, COMMAND, 0), frame(seq + 1, ANSWER, &[0x00, 0x15, 0x00, AUTO])]
                }
                (COMMAND, [0x00, 0x36]) => match multipoint {
                    Some(v) => vec![ack(seq, COMMAND, 0), frame(seq + 1, ANSWER, &[0x00, 0x36, 0x00, v])],
                    None => vec![ack(seq, COMMAND, 2)],
                },
                (COMMAND, &[0x00, 0x37, v]) => {
                    multipoint = Some(v);
                    vec![ack(seq, COMMAND, 0), frame(seq + 1, ANSWER, &[0x00, 0x37, 0x00])]
                }
                (ACK, _) => Vec::new(),
                _ => vec![ack(seq, f.opcode, 2)],
            }
        })
    }

    fn started(h: &mut Script) -> (Tunnel, Out) {
        let mut t = Tunnel::new();
        let mut out = Out::default();
        t.start(&mut out);
        pump(&mut t, &mut out, h);
        (t, out)
    }

    #[test]
    fn reads_the_battery_and_multipoint_and_writes_nothing() {
        let mut h = control_headphones(80, Some(1));
        let (t, out) = started(&mut h);
        assert_eq!(out.status.left.map(|b| b.percent), Some(80));
        assert_eq!(out.status.right.map(|b| b.percent), Some(80));
        assert_eq!(out.status.case, None);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(out.status.noise_modes.is_empty() && out.status.eq.is_none() && out.status.low_latency.is_none());
        assert!(!t.wrong_place() && t.flight.is_none());
        // Reads only, in order, as the frames of the examples
        let reads: Vec<_> = h.sent.iter().filter(|f| f.opcode != ACK).map(|f| (f.opcode, f.params.clone())).collect();
        assert_eq!(
            reads,
            [(COMMAND, vec![0x00, 0x15]), (BATTERY_READ, vec![BATTERY_PERCENT]), (COMMAND, vec![0x00, 0x36])]
        );
        // Every answer acknowledged with its opcode, none of the acknowledgements
        let acks: Vec<_> = h.sent.iter().filter(|f| f.opcode == ACK).map(|f| f.params.clone()).collect();
        assert_eq!(acks, [vec![0x00, 0x88, 0x00], vec![0x19, 0x00, 0x00], vec![0x00, 0x88, 0x00]]);
        // Next battery read in a minute
        assert!(t.battery_at.is_some() && t.deadline() == t.battery_at);
    }

    #[test]
    fn the_battery_is_read_again_now_and_then() {
        let mut h = control_headphones(80, Some(0));
        let (mut t, mut out) = started(&mut h);
        assert_eq!(out.status.multipoint, Some(false));
        let before = h.sent.len();
        h.answer = control_headphones(55, Some(0)).answer;
        let at = t.deadline().unwrap();
        t.timer(at, &mut out);
        pump(&mut t, &mut out, &mut h);
        assert_eq!(out.status.left.map(|b| b.percent), Some(55));
        let reads: Vec<_> = h.sent[before..].iter().filter(|f| f.opcode != ACK).map(|f| f.opcode).collect();
        assert_eq!(reads, [BATTERY_READ]);
        // Refused: not asked again
        h.answer = Box::new(|f| if f.opcode == BATTERY_READ { vec![ack(0x20, BATTERY_READ, 2)] } else { Vec::new() });
        let at = t.deadline().unwrap();
        t.timer(at, &mut out);
        pump(&mut t, &mut out, &mut h);
        assert!(!t.battery && t.deadline().is_none());
        assert_eq!(out.status.left.map(|b| b.percent), Some(55));
    }

    #[test]
    fn multipoint_shows_once_read_back() {
        let mut h = control_headphones(70, Some(0));
        let (mut t, mut out) = started(&mut h);
        let before = h.sent.len();
        t.set_multipoint(true, &mut out);
        // Sent, not shown yet
        assert_eq!(out.status.multipoint, Some(false));
        pump(&mut t, &mut out, &mut h);
        assert_eq!(out.status.multipoint, Some(true));
        let commands: Vec<_> =
            h.sent[before..].iter().filter(|f| f.opcode == COMMAND).map(|f| f.params.clone()).collect();
        assert_eq!(commands, [vec![0x00, 0x37, 0x01], vec![0x00, 0x36]]);
        // Turned off again
        t.set_multipoint(false, &mut out);
        pump(&mut t, &mut out, &mut h);
        assert_eq!(out.status.multipoint, Some(false));
        // Written but kept as it was: the read-back shows what is
        h.answer = Box::new(|f| match f.params.as_slice() {
            [0x00, 0x37, _] => vec![ack(0x30, COMMAND, 0), frame(0x31, ANSWER, &[0x00, 0x37, 0x01])],
            [0x00, 0x36] => vec![ack(0x32, COMMAND, 0), frame(0x33, ANSWER, &[0x00, 0x36, 0x00, 0x00])],
            _ => Vec::new(),
        });
        t.set_multipoint(true, &mut out);
        pump(&mut t, &mut out, &mut h);
        assert_eq!(out.status.multipoint, Some(false));
    }

    #[test]
    fn multipoint_not_offered_when_its_read_is_refused_or_odd() {
        let mut h = control_headphones(70, None);
        let (mut t, mut out) = started(&mut h);
        assert_eq!(out.status.multipoint, None);
        assert_eq!(out.status.left.map(|b| b.percent), Some(70));
        // Not offered: never written
        let before = h.sent.len();
        t.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(h.sent.len(), before);
        // A value other than 0 or 1: not shown
        let mut h = control_headphones(70, Some(2));
        let (_, out) = started(&mut h);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn malformed_and_truncated_answers_show_nothing() {
        let f = |b: &str| one(&hex(b));
        // Battery: another index, above 100, no value
        assert_eq!(battery_percent(&f("AA 01 05 00 19 00 02 50 00")), Some(80));
        assert_eq!(battery_percent(&f("AA 01 04 00 19 00 02 50")), Some(80));
        assert_eq!(battery_percent(&f("AA 01 05 00 19 00 01 50 00")), None);
        assert_eq!(battery_percent(&f("AA 01 05 00 19 00 02 65 00")), None);
        assert_eq!(battery_percent(&f("AA 01 03 00 19 00 02")), None);
        assert_eq!(battery_percent(&f("AA 01 02 00 19 00")), None);
        // Another opcode with the same bytes
        assert_eq!(battery_percent(&f("AA 01 05 00 18 00 02 50 00")), None);
        // Multipoint: a notification without a status, a longer answer
        assert_eq!(seen(&f("AA 01 05 00 00 88 00 36 01"), MULTIPOINT_READ, true), Seen::Other);
        assert_eq!(seen(&f("AA 01 07 00 00 88 00 36 00 01 00"), MULTIPOINT_READ, true), Seen::Other);
        assert_eq!(seen(&f("AA 01 06 00 00 88 00 36 00 01"), MULTIPOINT_READ, true), Seen::Reply(Reply::Value(1)));
        // The answers in pieces, a truncated one, noise between them
        let mut h = Script::new(|f| match (f.opcode, f.params.as_slice()) {
            (COMMAND, [0x00, 0x15]) => {
                vec![hex("AA 41 05"), hex("00 00 00 00 08 00 AA 42 06 00 00 88"), hex("00 15 00 00")]
            }
            (BATTERY_READ, _) => vec![hex("AA 43 05 00 00 00 18 00 00 AA 44 05 00 19"), hex("00 02 FF 00")],
            (COMMAND, [0x00, 0x36]) => {
                vec![hex("41 54 0D AA 00 04 AA 45 05 00 00 00 00 08 00 AA 46 06 00 00 88 00 36 00 05")]
            }
            _ => Vec::new(),
        });
        let (mut t, mut out) = started(&mut h);
        assert!(!t.wrong_place());
        assert_eq!(out.status.left, None);
        assert_eq!(out.status.multipoint, None);
        // The battery read was answered with a level above 100: given up
        // on after the answer wait, the next read goes out
        while let Some(at) = t.deadline().filter(|_| t.flight.is_some()) {
            t.timer(at, &mut out);
            pump(&mut t, &mut out, &mut h);
        }
        assert_eq!(out.status.multipoint, None);
        assert!(!t.wrong_place());
        assert!(h.sent.iter().all(|f| f.sequence != 0));
    }

    #[test]
    fn nothing_but_the_read_where_the_protocol_does_not_answer() {
        // Silence: the preference read three times, then the wrong place
        let mut silent = Script::new(|_| Vec::new());
        let (mut t, mut out) = started(&mut silent);
        while let Some(at) = t.deadline() {
            t.timer(at, &mut out);
            pump(&mut t, &mut out, &mut silent);
        }
        assert!(t.wrong_place());
        assert_eq!(silent.sent.len(), 3);
        assert!(silent.sent.iter().all(|f| f.params == [0x00, 0x15] && f.sequence == silent.sent[0].sequence));
        // Another protocol's bytes on the serial port
        let mut other = Script::new(|_| vec![hex("FF 01 00 00 00 0A 80 15 00"), b"OK\r\n".to_vec()]);
        let (mut t, mut out) = started(&mut other);
        while let Some(at) = t.deadline() {
            t.timer(at, &mut out);
            pump(&mut t, &mut out, &mut other);
        }
        assert!(t.wrong_place());
        assert!(other.sent.iter().all(|f| f.opcode == COMMAND && f.params == [0x00, 0x15]));
        assert_eq!(out.status, ipc::BudsStatus::default());
        // Refused as an unknown command: this protocol, the next reads go on
        let mut refused = Script::new(|f| if f.opcode == ACK { Vec::new() } else { vec![ack(0x30, f.opcode, 2)] });
        let (t, _) = started(&mut refused);
        assert!(!t.wrong_place());
        assert_eq!(refused.sent.len(), 3);
    }

    #[test]
    fn acknowledged_but_not_answered_moves_on() {
        let mut h = Script::new(|f| if f.opcode == ACK { Vec::new() } else { vec![ack(0x30, f.opcode, 0)] });
        let (mut t, mut out) = started(&mut h);
        while let Some(at) = t.deadline().filter(|_| t.flight.is_some()) {
            t.timer(at, &mut out);
            pump(&mut t, &mut out, &mut h);
        }
        // Each read once (acknowledged: not sent again), not the wrong place
        assert!(!t.wrong_place());
        let reads: Vec<_> = h.sent.iter().map(|f| f.opcode).collect();
        assert_eq!(reads, [COMMAND, BATTERY_READ, COMMAND]);
    }

    #[test]
    fn repeated_answers_are_acknowledged_and_passed_over() {
        let mut h = Script::new(|f| match (f.opcode, f.params.as_slice()) {
            (COMMAND, [0x00, 0x15]) => vec![ack(0x50, COMMAND, 0), frame(0x51, ANSWER, &[0x00, 0x15, 0x00, AUTO])],
            (BATTERY_READ, _) => vec![
                ack(0x52, BATTERY_READ, 0),
                frame(0x53, BATTERY_ANSWER, &[0x02, 40, 0]),
                frame(0x53, BATTERY_ANSWER, &[0x02, 90, 0]),
            ],
            _ => Vec::new(),
        });
        let (_, out) = started(&mut h);
        assert_eq!(out.status.left.map(|b| b.percent), Some(40));
        assert_eq!(h.sent.iter().filter(|f| f.opcode == ACK && f.params == [0x19, 0x00, 0x00]).count(), 2);
        // Opcode 0x0301 is not acknowledged
        let mut t = Tunnel::new();
        let mut out = Out::default();
        t.received(&frame(0x10, NOT_ACKED, &[0x00]), &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_traffic_is_only_read() {
        let mut t = Tunnel::new();
        let mut out = Out::default();
        // The app's requests tell nothing
        t.observe(&hex("AA 01 05 00 00 08 00 37 01"), false, &mut out);
        t.observe(&hex("AA 02 04 00 00 08 00 36"), false, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        // The headphones' answers do, also in pieces
        t.observe(&hex("AA 11 05 00 00 00 00 08 00 AA 12 06 00 00 88"), true, &mut out);
        t.observe(&hex("00 36 00 01 AA 13 05 00 19 00 02 3C 00"), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.status.left.map(|b| b.percent), Some(60));
        // A write's answer, a notification, an odd value: no change
        t.observe(&hex("AA 14 05 00 00 88 00 37 00"), true, &mut out);
        t.observe(&hex("AA 15 05 00 00 88 00 36 00"), true, &mut out);
        t.observe(&hex("AA 16 06 00 00 88 00 36 00 07"), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // Nothing sent, not even an acknowledgement
        assert!(out.take_sent().is_empty());
    }
}

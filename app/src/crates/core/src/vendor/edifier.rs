//! Edifier headphones list LDAC only while LDAC is turned on in Edifier's
//! app; otherwise they offer AAC and SBC. The app sets it over the
//! headphones' own RFCOMM service. A profile that asks for LDAC of such
//! headphones sets it the same way ([`super::CodecSwitch`]); headphones that
//! had it off get it back off when no LDAC came of it. That matters more
//! than elsewhere: with LDAC on, the headphones may play nothing from a
//! source that does not send LDAC.
//!
//! The service has a UUID of Edifier's own, which tells the headphones
//! apart. Some models are said to answer on the Serial Port service instead,
//! tried when that UUID is not found.
//!
//! The protocol comes in two framings with the same commands:
//!
//! - older models: `AA | length | command | data | sum (2 bytes, big
//!   endian)`, where the length counts the command and the data, and the sum
//!   is 0x2019 plus every byte before it, kept to 16 bits;
//! - newer models: `AA | EC | command | length (2 bytes, big endian) | data
//!   | sum`, where the length counts the data only and the sum is the low
//!   byte of the sum of every byte before it. Some of them XOR every data
//!   byte with 0xA5, in both directions (the header and the sum are not
//!   XORed; the sum is taken over the bytes as sent).
//!
//! The headphones answer with `BB` (a value) or `CC` (a bare acknowledgement)
//! in place of `AA`, under the command of the request. A command they do not
//! know gets no answer at all. Nothing on the RFCOMM channel tells the
//! framing, so the LDAC read is sent in the newer framing first and, without
//! an answer, in the older one on a new channel (a request the headphones did
//! not take as a frame could hold up their reading of the next one). Some
//! headphones in the newer framing drop the connection soon after a frame in
//! the older one: when they answer nothing to the LDAC read but answer the
//! capability read (or anything else) in the newer framing, or did so before,
//! nothing in the older framing follows. Which newer framing is in use, plain
//! or XORed, shows in the answer's value.
//!
//! The LDAC setting is read with 0x48 and written with 0x49 plus a byte: 0
//! off, 1 on up to 48 kHz, 2 on up to 96 kHz. 2 is written: it covers 48 kHz
//! as well, so the stream keeps its own sample rate choice. 1 counts as on
//! already. The headphones store the value; they may restart for it, or drop
//! the connection, sometimes without an answer. A new connection tells what
//! they offer.
//!
//! Their LHDC setting is not written: its values are not known. Neither are
//! the combined hi-res codec setting of some models and their dual
//! connection switch.
//!
//! Noise control ([`CONTROL`]) asks in the newer framing first, with reads
//! only (the capabilities, then the LDAC setting): some headphones in it drop
//! the whole connection soon after a frame in the older framing. Headphones
//! that answer any frame in the newer framing are never sent one in the older
//! framing. Only headphones that answer nothing there get the older framing's
//! reads.
//!
//! In the newer framing the capabilities come first, as the headphones send
//! them; whether the data is XORed is then read from the firmware version
//! (0xC6: three small numbers, every byte below 0x80 when plain, every byte
//! 0x80 or above when XORed; a mix tells nothing), else from the LDAC setting.
//! The advertisement that names it is not seen here. The low half of the
//! first capability byte, unmasked, is 0 on headphones without noise control:
//! the mode is not read then, as some headphones drop the connection on that
//! read. The mode read (0xCC) answers with a group, which names the list of
//! modes the headphones use, and the mode's place in it (from 1), followed by
//! the ambient sound level (3 to 9) while that mode is in force. Only groups
//! seen on real headphones are used (0x10, 0x17 and 0x1B); headphones with
//! another group get no noise control. A write (0xC1) sends the group and the
//! mode's place: the strongest noise cancelling for noise cancelling, ambient
//! sound with its level as last read (none while not known, as Edifier's app
//! does) for transparency. The other noise cancelling strengths show as noise
//! cancelling; wind noise reduction shows as no mode. The headphones answer
//! the write and send the mode by themselves soon after, as they do when it
//! is changed on them; the mode shows from those, or from a read-back.
//!
//! In the older framing the capability read (0xD8) comes first: the low
//! half of its first data byte is 0 on headphones without noise control.
//! Without an answer, the next place is tried. The mode is read with 0xCC
//! (first data byte: 1 off, 2 noise cancelling, 3 ambient sound) and written
//! with 0xC1 plus the mode. A write is answered under 0xC1, but only a
//! read-back tells the mode in force: the new mode shows once a read gives
//! it. Writes are spaced: the headphones may pass over a second one that
//! comes too soon. The capabilities do not tell which modes there are, so
//! the three are offered once a read gives one of them; a mode the
//! headphones did not take on two writes in a row is dropped. The battery
//! is one value for both sides: not read.
//!
//! The equalizer preset, in the older framing too, is read with 0xD5 (one
//! data byte: the preset's place in a list) and written with 0xC4 plus that
//! byte. The headphones echo the value, and the preset is read back (twice
//! at most, as a mode is) before it shows; they also send 0xD5 by
//! themselves when the preset changed. They
//! take any value without a check, so only a preset of the list is written.
//! The list comes from byte 13 of the capability read, not from the model;
//! a list not known gets no presets. The custom curve that ends most lists
//! is left out: the gain scale of the custom bands is not known, so they
//! are neither shown nor set. The dual connection switch is not offered:
//! its values are not known either.
//!
//! While another app controls the headphones, the mode and the preset show
//! from their answers in the older framing ([`Protocol::observe`]), and the
//! mode from their mode frames in the newer framing when the group is one
//! used here (its value, plain or XORed, tells the XOR as well).
//!
//! Not tried with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::ops::RangeInclusive;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudsStatus, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The control service (RFCOMM) ([`super::Vendor::services`])
pub const SERVICE: &str = "edf00000-edfe-dfed-fedf-edfedfedfedf";
/// The Serial Port service, for models without their own
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 2] = [Place::Service(SERVICE), Place::Service(SERIAL_PORT)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const REQUEST: u8 = 0xAA;
const VALUE: u8 = 0xBB;
const ACK: u8 = 0xCC;
/// The second byte of the newer framing
const APP: u8 = 0xEC;
/// Where the older framing's sum starts
const OLD_SUM_BASE: u16 = 0x2019;
/// The data mask of the newer framing's XOR variant
const MASK: u8 = 0xA5;

const LDAC_READ: u8 = 0x48;
const LDAC_WRITE: u8 = 0x49;

const LDAC_OFF: u8 = 0x00;
const LDAC_48K: u8 = 0x01;
const LDAC_96K: u8 = 0x02;
/// Written for LDAC: on up to 96 kHz, 48 kHz included
const LDAC_ON: u8 = LDAC_96K;

/// How long the answer to a read is waited for, in each framing
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1500);
/// How long the headphones are given to answer a write, or to restart for it
const WRITE_WAIT: Duration = Duration::from_secs(4);
/// Longest data accepted in the newer framing (more: not a frame)
const MAX_DATA: usize = 512;
/// Bytes kept while no frame fits
const MAX_BUFFER: usize = 2048;

/// How the frames are laid out
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Framing {
    Old,
    New,
    /// The newer framing, its data XORed with [`MASK`]
    NewMasked,
}

impl Framing {
    fn name(self) -> &'static str {
        match self {
            Framing::Old => "older framing",
            Framing::New => "newer framing",
            Framing::NewMasked => "newer framing, masked",
        }
    }

    fn old(self) -> bool {
        self == Framing::Old
    }

    fn mask(self) -> u8 {
        if self == Framing::NewMasked { MASK } else { 0 }
    }

    /// For [`Asked::Written`]: the framing goes with the value
    fn code(self) -> u32 {
        match self {
            Framing::Old => 1,
            Framing::New => 2,
            Framing::NewMasked => 3,
        }
    }

    fn of_code(code: u32) -> Option<Framing> {
        match code {
            1 => Some(Framing::Old),
            2 => Some(Framing::New),
            3 => Some(Framing::NewMasked),
            _ => None,
        }
    }
}

/// The value [`Asked::Written`] carries: the setting read and its framing
fn pack(framing: Framing, value: u8) -> u32 {
    (framing.code() << 8) | u32::from(value)
}

fn unpack(before: u32) -> Option<(Framing, u8)> {
    let value = u8::try_from(before & 0xFF).ok().filter(|&v| value_name(v).is_some())?;
    Some((Framing::of_code(before >> 8)?, value))
}

fn old_sum(bytes: &[u8]) -> u16 {
    bytes.iter().fold(OLD_SUM_BASE, |sum, &b| sum.wrapping_add(u16::from(b)))
}

fn new_sum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, &b| sum.wrapping_add(b))
}

/// A request to the headphones
fn frame(framing: Framing, command: u8, data: &[u8]) -> Vec<u8> {
    if framing.old() {
        let mut f = vec![REQUEST, (data.len() + 1) as u8, command];
        f.extend(data);
        f.extend(old_sum(&f).to_be_bytes());
        f
    } else {
        let mut f = vec![REQUEST, APP, command];
        f.extend((data.len() as u16).to_be_bytes());
        f.extend(data.iter().map(|&b| b ^ framing.mask()));
        f.push(new_sum(&f));
        f
    }
}

/// A frame from the headphones; its data as received (still masked)
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    /// [`VALUE`] or [`ACK`]
    kind: u8,
    command: u8,
    data: Vec<u8>,
}

/// What the bytes at the start of a buffer are
enum Parse {
    /// A frame, and its length
    Frame(Frame, usize),
    /// Maybe a frame, not all of it here yet
    Short,
    /// No frame starts here
    Invalid,
}

/// The frame at the start of `b`, in the older framing or the newer one
fn parse(b: &[u8], old: bool) -> Parse {
    if !matches!(b.first(), Some(&(VALUE | ACK))) {
        return Parse::Invalid;
    }
    if old {
        let Some(&length) = b.get(1) else { return Parse::Short };
        let length = usize::from(length);
        if length == 0 {
            return Parse::Invalid;
        }
        let total = length + 4;
        if b.len() < total {
            return Parse::Short;
        }
        if old_sum(&b[..total - 2]) != u16::from_be_bytes([b[total - 2], b[total - 1]]) {
            return Parse::Invalid;
        }
        Parse::Frame(Frame { kind: b[0], command: b[2], data: b[3..total - 2].to_vec() }, total)
    } else {
        if b.len() < 5 {
            return if b.get(1).is_some_and(|&x| x != APP) { Parse::Invalid } else { Parse::Short };
        }
        let length = usize::from(u16::from_be_bytes([b[3], b[4]]));
        if b[1] != APP || length > MAX_DATA {
            return Parse::Invalid;
        }
        let total = length + 6;
        if b.len() < total {
            return Parse::Short;
        }
        if new_sum(&b[..total - 1]) != b[total - 1] {
            return Parse::Invalid;
        }
        Parse::Frame(Frame { kind: b[0], command: b[2], data: b[5..total - 1].to_vec() }, total)
    }
}

/// Cuts the bytes received into frames: one may come in pieces, one piece
/// may hold several. A frame's data may hold a start byte: a start that
/// waits for more bytes gives way to a whole valid frame further on.
struct Frames {
    old: bool,
    buf: Vec<u8>,
}

impl Frames {
    fn new(framing: Framing) -> Frames {
        Frames { old: framing.old(), buf: Vec::new() }
    }

    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == VALUE || b == ACK) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            match parse(&self.buf, self.old) {
                Parse::Frame(f, total) => {
                    out.push(f);
                    self.buf.drain(..total);
                }
                Parse::Invalid => {
                    self.buf.remove(0);
                }
                Parse::Short => {
                    // A whole frame further on: the start here was none
                    let later =
                        (1..self.buf.len()).find(|&i| matches!(parse(&self.buf[i..], self.old), Parse::Frame(..)));
                    match later {
                        Some(i) => drop(self.buf.drain(..i)),
                        None => break,
                    }
                }
            }
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// What an answer to `command` says
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    /// The first data byte, unmasked
    Value(u8),
    /// A bare acknowledgement
    Ack,
    /// A value frame without data
    Empty,
}

/// The frame as an answer to `command`
fn reply(f: &Frame, command: u8, framing: Framing) -> Option<Reply> {
    if f.command != command {
        return None;
    }
    Some(match (f.kind, f.data.first()) {
        (ACK, _) => Reply::Ack,
        (_, Some(&b)) => Reply::Value(b ^ framing.mask()),
        (_, None) => Reply::Empty,
    })
}

/// The LDAC setting in the first data byte of a read's answer, as received,
/// and the framing it shows: in the newer framing, a masked value tells the
/// masked variant
fn ldac_value(raw: u8, framing: Framing) -> Option<(u8, Framing)> {
    if value_name(raw).is_some() {
        let framing = if framing.old() { Framing::Old } else { Framing::New };
        Some((raw, framing))
    } else if !framing.old() && value_name(raw ^ MASK).is_some() {
        Some((raw ^ MASK, Framing::NewMasked))
    } else {
        None
    }
}

/// The values known; others are not written over (or back)
fn value_name(value: u8) -> Option<&'static str> {
    match value {
        LDAC_OFF => Some("off"),
        LDAC_48K => Some("on up to 48 kHz"),
        LDAC_96K => Some("on up to 96 kHz"),
        _ => None,
    }
}

/// The value to write for LDAC, read `value` before: none when LDAC is on
/// already
fn to_write(value: u8) -> Option<u8> {
    (value == LDAC_OFF).then_some(LDAC_ON)
}

/// The value to write back, `value` read now: none when it is `before`
/// already
fn to_set_back(value: u8, before: u8) -> Option<u8> {
    (value != before).then_some(before)
}

/// What an answer to a write of `written` says
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Taken {
    Yes,
    /// The headphones answered with another value: they kept it
    Kept(u8),
}

fn taken(r: Reply, written: u8) -> Taken {
    match r {
        Reply::Value(v) if v != written => Taken::Kept(v),
        _ => Taken::Yes,
    }
}

/// What came of a read
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// The setting (the link's framing is the one it tells)
    Value(u8),
    /// No answer: maybe the other framing
    NoAnswer,
    /// The channel closed, or the answer was not one to use
    Failed,
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the headphones went away, or restart
    Closed,
}

/// The control channel to the headphones; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    framing: Framing,
    frames: Frames,
    /// Any frame of the link's framing came
    heard: bool,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6], framing: Framing) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "Edifier", &PLACES)?;
        Some(Link { channel, framing, frames: Frames::new(framing), heard: false })
    }

    /// Whether the headphones answer the capability read (or send any
    /// frame) in the link's framing; None: the channel closed
    fn answers_capabilities(&mut self) -> Option<bool> {
        if self.send(CAPABILITIES, &[]).is_err() {
            return None;
        }
        match self.answer(CAPABILITIES, Instant::now() + ANSWER_TIMEOUT) {
            Ok(_) => Some(true),
            Err(Wait::Timeout) => Some(self.heard),
            Err(Wait::Closed) => None,
        }
    }

    fn send(&mut self, command: u8, data: &[u8]) -> Result<(), Wait> {
        if self.channel.send(frame(self.framing, command, data)) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` until `deadline`; other frames are
    /// passed over
    fn answer(&mut self, command: u8, deadline: Instant) -> Result<Reply, Wait> {
        loop {
            let data = match self.channel.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for f in self.frames.feed(&data) {
                self.heard = true;
                if let Some(r) = reply(&f, command, self.framing) {
                    return Ok(r);
                }
                others += 1;
            }
            if others > 0 {
                tracing::debug!("Edifier: {others} other frames passed over");
            }
        }
    }

    /// The LDAC setting. A masked value read in the newer framing turns the
    /// link to the masked variant.
    fn read_ldac(&mut self) -> Read {
        // Read as received: the value tells the mask
        if !self.framing.old() {
            self.framing = Framing::New;
        }
        if self.send(LDAC_READ, &[]).is_err() {
            return Read::Failed;
        }
        match self.answer(LDAC_READ, Instant::now() + ANSWER_TIMEOUT) {
            Ok(Reply::Value(raw)) => match ldac_value(raw, self.framing) {
                Some((value, framing)) => {
                    self.framing = framing;
                    Read::Value(value)
                }
                None => {
                    tracing::info!("Edifier: LDAC setting {raw:#04X} is not one known, left as it is");
                    Read::Failed
                }
            },
            Ok(r) => {
                tracing::info!("Edifier: the LDAC setting was not read ({r:?})");
                Read::Failed
            }
            Err(Wait::Timeout) => Read::NoAnswer,
            Err(Wait::Closed) => Read::Failed,
        }
    }

    /// Writes the LDAC setting. True unless the headphones kept another
    /// value: they may restart for it (the channel closes), answer it, or
    /// store it without an answer, and a new connection tells what they
    /// offer.
    fn write_ldac(&mut self, value: u8) -> bool {
        let name = value_name(value).unwrap_or("not known");
        if self.send(LDAC_WRITE, &[value]).is_err() {
            tracing::info!("Edifier: the control channel closed at the write");
            return true;
        }
        let deadline = Instant::now() + WRITE_WAIT;
        let mut answered = false;
        loop {
            match self.answer(LDAC_WRITE, deadline) {
                Ok(r) => match taken(r, value) {
                    // Answered: they may still restart
                    Taken::Yes => answered = true,
                    Taken::Kept(v) => {
                        let kept = value_name(v).unwrap_or("not known");
                        tracing::warn!("Edifier: the headphones kept LDAC {kept}, not {name}");
                        return false;
                    }
                },
                Err(Wait::Closed) => {
                    tracing::info!("Edifier: LDAC {name} written, the headphones restart");
                    return true;
                }
                Err(Wait::Timeout) => {
                    tracing::info!(
                        "Edifier: LDAC {name} written ({})",
                        if answered { "answered" } else { "no answer" }
                    );
                    return true;
                }
            }
        }
    }
}

/// Headphones that answered in the newer framing since the app started:
/// never sent a frame in the older one
static NEWER_SEEN: Mutex<Vec<[u8; 6]>> = Mutex::new(Vec::new());

fn newer_seen(addr: [u8; 6]) -> bool {
    NEWER_SEEN.lock().unwrap_or_else(|e| e.into_inner()).contains(&addr)
}

fn remember_newer(addr: [u8; 6]) {
    let mut seen = NEWER_SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&addr) {
        seen.push(addr);
    }
}

/// Whether the LDAC read goes on in the older framing after the newer
/// framing's link: only when nothing ever answered in the newer one
fn older_after(heard_newer: bool, seen_before: bool) -> bool {
    !heard_newer && !seen_before
}

/// Reads the LDAC setting in the newer framing, then, without an answer, in
/// the older one; each on a channel of its own. Headphones that answer
/// anything in the newer framing, now or before, never get the older one.
fn probe(host: &BtHost, addr: [u8; 6]) -> Option<(Link<'_>, u8)> {
    let mut link = Link::open(host, addr, Framing::New)?;
    match link.read_ldac() {
        Read::Value(value) => {
            remember_newer(addr);
            return Some((link, value));
        }
        Read::NoAnswer => tracing::info!("Edifier: no answer to the LDAC read in the {}", Framing::New.name()),
        Read::Failed => {
            if link.heard {
                remember_newer(addr);
            }
            return None;
        }
    }
    let heard = if link.heard { Some(true) } else { link.answers_capabilities() };
    drop(link);
    let heard = heard?;
    if heard {
        remember_newer(addr);
    }
    if !older_after(heard, newer_seen(addr)) {
        tracing::info!("Edifier: the headphones answer in the newer framing, not to the LDAC read: left as it is");
        return None;
    }
    let mut link = Link::open(host, addr, Framing::Old)?;
    match link.read_ldac() {
        Read::Value(value) => Some((link, value)),
        Read::NoAnswer => {
            tracing::info!("Edifier: no answer to the LDAC read in the {}", Framing::Old.name());
            None
        }
        Read::Failed => None,
    }
}

/// Turns LDAC on unless it is ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some((mut link, value)) = probe(host, addr) else { return Asked::Nothing };
    tracing::info!("Edifier: LDAC is {} ({})", value_name(value).unwrap_or("not known"), link.framing.name());
    let Some(wanted) = to_write(value) else { return Asked::AlreadySet };
    if link.write_ldac(wanted) { Asked::Written(pack(link.framing, value)) } else { Asked::Nothing }
}

/// Sets the value read before back, in the framing it was read in
/// ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some((framing, before)) = unpack(before) else { return false };
    let Some(mut link) = Link::open(host, addr, framing) else { return false };
    let Read::Value(value) = link.read_ldac() else {
        tracing::info!("Edifier: the LDAC setting was not read again, left as it is");
        return false;
    };
    match to_set_back(value, before) {
        Some(v) => link.write_ldac(v),
        None => false,
    }
}

/// Noise control and the equalizer preset over the control service
/// ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Noise::new()) };

const CAPABILITIES: u8 = 0xD8;
/// The firmware version: three small numbers, which tell the XOR
const FIRMWARE: u8 = 0xC6;
const NOISE_READ: u8 = 0xCC;
const NOISE_WRITE: u8 = 0xC1;
const EQ_READ: u8 = 0xD5;
const EQ_WRITE: u8 = 0xC4;
/// The capability byte that names the equalizer's preset list
const CAPABILITY_EQ: usize = 13;

const NOISE_OFF: u8 = 0x01;
const NOISE_CANCELLING: u8 = 0x02;
const NOISE_AMBIENT: u8 = 0x03;

/// The modes offered once a read gives one of them, in this order
const NOISE_MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
/// Reads sent before the headphones count as not answering
const READ_TRIES: u32 = 2;
/// The reads that ask whether the headphones use the newer framing, in
/// order; any frame of it in return tells
const NEWER_PROBES: [u8; 2] = [CAPABILITIES, LDAC_READ];
/// From a write to its read-backs, unless a read gave the value written
/// before. An answer to the write does not tell what the headphones keep.
const READ_BACKS: [Duration; 2] = [Duration::from_millis(1000), Duration::from_millis(2500)];
/// Writes of a mode in a row that were not taken before it is dropped: one
/// may have been passed over
const MISSES_TO_DROP: usize = 2;
/// Between two writes: the headphones pass over a write that comes sooner
/// after another (within a second or so)
const WRITE_GAP: Duration = Duration::from_millis(1500);
/// The reads that tell whether the newer framing's data is XORed, in order
const MASK_READS: [u8; 2] = [FIRMWARE, LDAC_READ];
/// The ambient sound levels written back (6 is the middle)
const AMBIENT_LEVELS: RangeInclusive<u8> = 3..=9;

/// A mode in a noise control group of the newer framing
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Slot {
    Off,
    /// The strongest noise cancelling: what noise cancelling writes
    Cancelling,
    /// Another noise cancelling strength
    OtherCancelling,
    /// Wind noise reduction: no mode of ours
    Wind,
    /// Ambient sound, its level adjustable
    Ambient,
}

/// The groups seen on real headphones: their modes, the first at value 1
const GROUPS: [(u8, &[Slot]); 3] = {
    use Slot::{Ambient, Cancelling, Off, OtherCancelling, Wind};
    [
        (0x10, &[Cancelling, OtherCancelling, Wind, Ambient, Off]),
        (0x17, &[Cancelling, Ambient, Off]),
        (0x1B, &[Cancelling, OtherCancelling, OtherCancelling, Wind, Ambient, Off]),
    ]
};

/// The modes of `group`; None: not a group used here
fn group_slots(group: u8) -> Option<&'static [Slot]> {
    GROUPS.iter().find(|(g, _)| *g == group).map(|(_, s)| *s)
}

/// The mode at `value` (from 1) of a group
fn slot_at(slots: &[Slot], value: u8) -> Option<Slot> {
    slots.get(usize::from(value.checked_sub(1)?)).copied()
}

fn slot_mode(slot: Slot) -> Option<NoiseMode> {
    match slot {
        Slot::Off => Some(NoiseMode::Off),
        Slot::Cancelling | Slot::OtherCancelling => Some(NoiseMode::NoiseCancellation),
        Slot::Ambient => Some(NoiseMode::Transparency),
        Slot::Wind => None,
    }
}

/// The value written for `mode` in a group; None: not in it
fn group_value(slots: &[Slot], mode: NoiseMode) -> Option<u8> {
    let slot = match mode {
        NoiseMode::Off => Slot::Off,
        NoiseMode::NoiseCancellation => Slot::Cancelling,
        NoiseMode::Transparency => Slot::Ambient,
        NoiseMode::Adaptive => return None,
    };
    slots.iter().position(|&s| s == slot).and_then(|i| u8::try_from(i + 1).ok())
}

/// The XOR the firmware version's data tells: every byte below 0x80 plain,
/// every one 0x80 or above XORed; None: empty or a mix
fn mask_of_firmware(data: &[u8]) -> Option<u8> {
    if data.is_empty() {
        None
    } else if data.iter().all(|&b| b < 0x80) {
        Some(0)
    } else if data.iter().all(|&b| b >= 0x80) {
        Some(MASK)
    } else {
        None
    }
}

/// The group and mode in a mode frame of the newer framing seen from
/// outside, its XOR told by the group: a group used here, plain or XORed
fn watched_mode(data: &[u8]) -> Option<Slot> {
    let (&group, &value) = (data.first()?, data.get(1)?);
    let mask = if group_slots(group).is_some() { 0 } else { MASK };
    slot_at(group_slots(group ^ mask)?, value ^ mask)
}

/// The preset lists, by the capability byte [`CAPABILITY_EQ`]; a preset's
/// value is its place in the list. Edifier's app ends most lists with the
/// custom curve, left out here: custom bands are not set. Lists with a name
/// not known are left out too.
const PRESET_LISTS: [(u8, &[&str]); 23] = [
    (0x01, &["Classic", "Pop", "Classical", "Rock"]),
    (0x03, &["Classic", "Pop", "Rock"]),
    (0x04, &["Classic", "Pop", "Classical", "Rock"]),
    (0x06, &["Classic", "Surround", "Gaming"]),
    (0x07, &["Classic", "Dynamic"]),
    (0x08, &["Classic", "Dynamic", "Surround"]),
    (0x09, &["Classic", "Hi-Fi", "Stax"]),
    (0x0A, &["Classic", "Monitor", "Dynamic", "Vocal"]),
    (0x0B, &["Classic", "Gaming", "Classical", "Dynamic"]),
    (0x0C, &["Music", "Gaming", "Movie"]),
    (0x0D, &["Music", "Gaming"]),
    (0x0E, &["Music", "Gaming", "Movie"]),
    (0x0F, &["Music", "Gaming", "Movie"]),
    (0x10, &["Classic", "Monitor", "Dynamic", "Vocal"]),
    (0x11, &["Classic", "Monitor", "Gaming", "Vocal"]),
    (0x12, &["Music", "Monitor", "Gaming", "Movie"]),
    (0x16, &["Original", "Dynamic", "Monitor"]),
    (0x17, &["Original", "Dynamic", "Electrostatic"]),
    (0x18, &["Classic", "Dynamic"]),
    (0x19, &["Classic", "Bassy", "Vocal"]),
    (0x1B, &["Classic", "Classical", "Bassy", "Rock"]),
    (0x1E, &["Monitor", "Music"]),
    (0x20, &["Classic", "Dynamic", "Vocal"]),
];
/// Not in [`PRESET_LISTS`] as it holds two more: Theatre and the custom curve
const PRESETS_23: &[&str] = &["Classic", "Pop", "Classical", "Rock", "Theatre"];

/// The presets of the capability byte `scheme`; None: no equalizer, or a
/// list not known
fn preset_list(scheme: u8) -> Option<&'static [&'static str]> {
    if scheme == 0x23 {
        return Some(PRESETS_23);
    }
    PRESET_LISTS.iter().find(|(s, _)| *s == scheme).map(|(_, l)| *l)
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        NOISE_OFF => Some(NoiseMode::Off),
        NOISE_CANCELLING => Some(NoiseMode::NoiseCancellation),
        NOISE_AMBIENT => Some(NoiseMode::Transparency),
        _ => None,
    }
}

fn noise_value(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(NOISE_OFF),
        NoiseMode::NoiseCancellation => Some(NOISE_CANCELLING),
        NoiseMode::Transparency => Some(NOISE_AMBIENT),
        NoiseMode::Adaptive => None,
    }
}

/// Whether the capability read's first data byte tells noise control
fn has_noise_control(first: u8) -> bool {
    first & 0x0F != 0
}

/// Shows the preset `value` of `presets` in `status`; a value past the list
/// (the custom curve, or one not known) shows as none
fn show_eq(status: &mut BudsStatus, presets: &[&str], value: u8) {
    let eq = status.eq.get_or_insert_with(|| EqStatus {
        presets: presets.iter().map(|n| n.to_string()).collect(),
        ..EqStatus::default()
    });
    eq.preset = (usize::from(value) < presets.len()).then_some(u32::from(value));
}

/// The value a write's answer gives back: a mode write's value answer; a
/// preset write's acknowledgement or value answer, which echo the preset
fn echo(f: &Frame, s: Setting) -> Option<u8> {
    match s {
        Setting::Noise(_) => match reply(f, NOISE_WRITE, Framing::Old) {
            Some(Reply::Value(v)) => Some(v),
            _ => None,
        },
        Setting::Eq(_) => f.data.first().copied(),
    }
}

/// A setting written
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Noise(NoiseMode),
    /// A preset's value
    Eq(u8),
}

impl Setting {
    fn command(self) -> u8 {
        match self {
            Setting::Noise(_) => NOISE_WRITE,
            Setting::Eq(_) => EQ_WRITE,
        }
    }

    /// The value written; None: not one written
    fn value(self) -> Option<u8> {
        match self {
            Setting::Noise(mode) => noise_value(mode),
            Setting::Eq(p) => Some(p),
        }
    }

    /// The read that shows it
    fn read(self) -> Pending {
        match self {
            Setting::Noise(_) => Pending::Mode,
            Setting::Eq(_) => Pending::Preset,
        }
    }
}

/// The answer waited for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    /// A read in the newer framing, by its command ([`NEWER_PROBES`],
    /// [`MASK_READS`])
    Newer(u8),
    Capabilities,
    Mode,
    Preset,
    Write(Setting),
}

/// The noise control protocol in either framing, and the equalizer preset
/// in the older one
struct Noise {
    frames: Frames,
    /// Frames in the newer framing, looked for until the older framing's
    /// capabilities came
    newer: Frames,
    /// The older framing's capabilities came: the headphones use it
    older: bool,
    /// A frame in the newer framing came: the headphones use it, and are
    /// never sent a frame in the older one
    newer_seen: bool,
    /// The newer framing's capability data, as received
    caps: Option<Vec<u8>>,
    /// The newer framing's XOR (0: none), once told
    mask: Option<u8>,
    /// Reads still to try for the XOR ([`MASK_READS`])
    mask_reads: Vec<u8>,
    /// The newer framing's mode read was sent (or not, without noise
    /// control): its reports are taken from then on
    mode_asked: bool,
    /// The newer framing's noise control group, once read
    group: Option<u8>,
    /// The ambient sound level last read (newer framing)
    level: Option<u8>,
    pending: Option<Pending>,
    /// When the pending answer is given up on
    until: Option<Instant>,
    tries: u32,
    /// Reads still to send after the capabilities, in order
    reads: Vec<Pending>,
    /// Asked for while another request was pending or too soon after a
    /// write, one per kind, in order
    queued: Vec<Setting>,
    last_write: Option<Instant>,
    /// Written, not read back yet
    asked: Option<Setting>,
    /// The write's read-backs still to send, by when
    backs: Vec<Instant>,
    /// Modes written and not taken, once per such write since the mode was
    /// last taken
    missed: Vec<NoiseMode>,
    /// Modes the headphones did not take [`MISSES_TO_DROP`] times
    refused: Vec<NoiseMode>,
    /// Nothing answered in either framing
    wrong_place: bool,
    /// The capabilities tell no noise control
    no_noise: bool,
    /// The equalizer presets, as the capabilities tell them
    presets: Option<&'static [&'static str]>,
    /// No noise control and no equalizer, or no answer: nothing more is sent
    done: bool,
}

impl Noise {
    fn new() -> Noise {
        Noise {
            frames: Frames::new(Framing::Old),
            newer: Frames::new(Framing::New),
            older: false,
            newer_seen: false,
            caps: None,
            mask: None,
            mask_reads: MASK_READS.to_vec(),
            mode_asked: false,
            group: None,
            level: None,
            pending: None,
            until: None,
            tries: 0,
            reads: Vec::new(),
            queued: Vec::new(),
            last_write: None,
            asked: None,
            backs: Vec::new(),
            missed: Vec::new(),
            refused: Vec::new(),
            wrong_place: false,
            no_noise: false,
            presets: None,
            done: false,
        }
    }

    /// The framing requests go in: the newer one once a frame of it came
    fn framing(&self) -> Framing {
        match (self.newer_seen, self.mask) {
            (false, _) => Framing::Old,
            (true, Some(MASK)) => Framing::NewMasked,
            (true, _) => Framing::New,
        }
    }

    /// The data a write of `s` sends; None: nothing to send for it
    fn write_data(&self, s: Setting) -> Option<Vec<u8>> {
        if !self.newer_seen {
            return s.value().map(|v| vec![v]);
        }
        let Setting::Noise(mode) = s else { return None };
        let group = self.group?;
        let mut data = vec![group, group_value(group_slots(group)?, mode)?];
        if mode == NoiseMode::Transparency
            && let Some(level) = self.level
        {
            data.push(level);
        }
        Some(data)
    }

    fn request(&mut self, pending: Pending, out: &mut Out) {
        let f = match pending {
            Pending::Newer(command) => frame(Framing::New, command, &[]),
            Pending::Capabilities => frame(Framing::Old, CAPABILITIES, &[]),
            Pending::Mode => frame(self.framing(), NOISE_READ, &[]),
            Pending::Preset => frame(Framing::Old, EQ_READ, &[]),
            Pending::Write(s) => {
                let Some(data) = self.write_data(s) else { return };
                let now = Instant::now();
                self.last_write = Some(now);
                self.asked = Some(s);
                self.backs = READ_BACKS.iter().map(|&d| now + d).collect();
                frame(self.framing(), s.command(), &data)
            }
        };
        if self.pending != Some(pending) {
            self.tries = 0;
        }
        self.tries += 1;
        self.pending = Some(pending);
        self.until = Some(Instant::now() + ANSWER_TIMEOUT);
        out.send(f);
    }

    fn settled(&mut self) {
        self.pending = None;
        self.until = None;
        self.tries = 0;
    }

    /// When a queued write may go
    fn write_at(&self, now: Instant) -> Option<Instant> {
        if self.done || self.pending.is_some() || !self.reads.is_empty() || self.queued.is_empty() {
            return None;
        }
        Some(self.last_write.map_or(now, |t| t + WRITE_GAP))
    }

    /// When the next read-back is due
    fn back_at(&self) -> Option<Instant> {
        if self.done || self.pending.is_some() { None } else { self.backs.first().copied() }
    }

    /// Once nothing is pending: the next first read, else a write's
    /// read-back once due, else the queued write once the gap passed
    fn next(&mut self, now: Instant, out: &mut Out) {
        if self.done || self.pending.is_some() {
            return;
        }
        if self.newer_seen && !self.mode_asked {
            self.newer_next(out);
        } else if !self.reads.is_empty() {
            let r = self.reads.remove(0);
            self.request(r, out);
        } else if self.back_at().is_some_and(|at| at <= now) {
            self.backs.remove(0);
            match self.asked {
                Some(s) => self.request(s.read(), out),
                None => self.backs.clear(),
            }
        } else if self.write_at(now).is_some_and(|at| at <= now) {
            let s = self.queued.remove(0);
            self.request(Pending::Write(s), out);
        }
    }

    /// Asks for `s` once nothing is pending and the gap passed
    fn queue(&mut self, s: Setting, out: &mut Out) {
        self.queued.retain(|q| std::mem::discriminant(q) != std::mem::discriminant(&s));
        self.queued.push(s);
        self.next(Instant::now(), out);
    }

    /// The modes offered: those of the group (newer framing), less those
    /// refused
    fn offer(&self, out: &mut Out) {
        let slots = self.group.and_then(group_slots);
        out.status.noise_modes = NOISE_MODES
            .iter()
            .copied()
            .filter(|m| !self.refused.contains(m))
            .filter(|&m| slots.is_none_or(|s| group_value(s, m).is_some()))
            .collect();
    }

    /// A read of the kind `kind` gave `got` (None: a value of no mode of
    /// ours). `read_back`: the answer to our read, not a push. The write
    /// asked for is taken once any read gives it; not taken once the last
    /// read-back gives something else.
    fn check(&mut self, kind: Pending, got: Option<Setting>, read_back: bool, out: &mut Out) {
        let Some(asked) = self.asked.filter(|a| a.read() == kind) else { return };
        if Some(asked) == got {
            self.asked = None;
            self.backs.clear();
            if let Setting::Noise(mode) = asked {
                self.missed.retain(|&m| m != mode);
            }
            return;
        }
        // A push, or read-backs still to come
        if !read_back || !self.backs.is_empty() {
            return;
        }
        self.asked = None;
        self.not_taken(asked, got, out);
    }

    /// The read-backs of `asked` gave `got`
    fn not_taken(&mut self, asked: Setting, got: Option<Setting>, out: &mut Out) {
        match asked {
            Setting::Noise(mode) => {
                self.missed.push(mode);
                if self.missed.iter().filter(|&&m| m == mode).count() < MISSES_TO_DROP {
                    tracing::info!("Edifier: asked for {mode:?}, the headphones keep {got:?}");
                    return;
                }
                tracing::info!("Edifier: {mode:?} not taken again, no longer offered");
                self.refused.push(mode);
                self.offer(out);
            }
            Setting::Eq(p) => tracing::info!("Edifier: asked for preset {p}, the headphones keep {got:?}"),
        }
    }

    /// The read of `pending` went unanswered: a write waiting for it stays
    /// undecided
    fn unread(&mut self, pending: Pending) {
        if self.backs.is_empty() && self.asked.is_some_and(|a| a.read() == pending) {
            tracing::info!("Edifier: {:?} not read back", self.asked);
            self.asked = None;
        }
    }

    /// A frame in the newer framing: the headphones use it, and get no frame
    /// in the older one from now on
    fn newer_frame(&mut self, f: &Frame, out: &mut Out) {
        if !self.newer_seen {
            tracing::info!("Edifier: the headphones answer in the newer framing");
            self.newer_seen = true;
        }
        if self.done {
            return;
        }
        match (self.pending, f.command) {
            (_, CAPABILITIES) if self.caps.is_none() && f.kind == VALUE => {
                if self.pending == Some(Pending::Newer(CAPABILITIES)) {
                    self.settled();
                }
                self.caps = Some(f.data.clone());
            }
            (Some(Pending::Newer(FIRMWARE)), FIRMWARE) => {
                self.settled();
                match mask_of_firmware(&f.data) {
                    Some(mask) => self.mask = Some(mask),
                    // Nothing to tell by: the next read
                    None if f.data.is_empty() => {}
                    None => {
                        tracing::info!("Edifier: the firmware version mixes small and large bytes");
                        self.mask_reads.clear();
                    }
                }
            }
            (Some(Pending::Newer(LDAC_READ)), LDAC_READ) => {
                self.settled();
                let told = f.data.first().and_then(|&raw| ldac_value(raw, Framing::New));
                if let (None, Some((_, framing))) = (self.mask, told) {
                    self.mask = Some(framing.mask());
                }
            }
            (_, NOISE_READ) if self.mode_asked => self.newer_mode(f, out),
            // Answered: the reports and read-backs tell whether it was taken
            (Some(Pending::Write(_)), NOISE_WRITE) => self.settled(),
            _ => {}
        }
    }

    /// The newer framing's steps before the mode read, once nothing is
    /// pending: the XOR, then the capabilities' word on noise control
    fn newer_next(&mut self, out: &mut Out) {
        let Some(first) = self.caps.as_ref().map(|c| c.first().copied()) else {
            tracing::info!("Edifier: no capabilities in the newer framing, no noise control");
            self.done = true;
            return;
        };
        let Some(mask) = self.mask else {
            if self.mask_reads.is_empty() {
                tracing::info!("Edifier: whether the data is XORed is not told, no noise control");
                self.done = true;
            } else {
                let command = self.mask_reads.remove(0);
                self.request(Pending::Newer(command), out);
            }
            return;
        };
        self.mode_asked = true;
        tracing::info!("Edifier: {}", self.framing().name());
        if first.is_some_and(|b| has_noise_control(b ^ mask)) {
            self.request(Pending::Mode, out);
        } else {
            tracing::info!("Edifier: no noise control");
            self.done = true;
        }
    }

    /// A mode report in the newer framing: the answer to the mode read, or
    /// sent by the headphones (after a write, or a change made on them)
    fn newer_mode(&mut self, f: &Frame, out: &mut Out) {
        let read_back = self.pending == Some(Pending::Mode);
        // The report after a write: the write's answer, if any, came before
        if read_back || matches!(self.pending, Some(Pending::Write(Setting::Noise(_)))) {
            self.settled();
        }
        let mask = self.mask.unwrap_or(0);
        let data: Vec<u8> = f.data.iter().map(|b| b ^ mask).collect();
        let (Some(&group), Some(&value)) = (data.first(), data.get(1)) else {
            tracing::info!("Edifier: noise control answered {} bytes", data.len());
            return;
        };
        let Some(slots) = group_slots(group) else {
            if self.group.is_none() {
                tracing::info!(
                    "Edifier: noise control group {group:#04X} not seen on real headphones yet, not offered"
                );
                self.done = true;
            }
            return;
        };
        match self.group {
            None => {
                tracing::info!("Edifier: noise control, group {group:#04X}");
                self.group = Some(group);
                self.offer(out);
            }
            Some(g) if g != group => return,
            Some(_) => {}
        }
        let Some(slot) = slot_at(slots, value) else {
            tracing::info!("Edifier: noise control mode {value} not known");
            return;
        };
        if slot == Slot::Ambient
            && let Some(&level) = data.get(2).filter(|l| AMBIENT_LEVELS.contains(l))
        {
            self.level = Some(level);
        }
        let mode = slot_mode(slot);
        out.status.noise = mode;
        self.check(Pending::Mode, mode.map(Setting::Noise), read_back, out);
    }

    /// The newer framing's read went unanswered: the next one, else the
    /// older framing's capability read
    fn no_newer(&mut self, command: u8, out: &mut Out) {
        let next = NEWER_PROBES.iter().skip_while(|&&c| c != command).nth(1);
        match next {
            Some(&c) => self.request(Pending::Newer(c), out),
            None => {
                tracing::info!("Edifier: no answer in the newer framing, reading in the older one");
                self.settled();
                self.request(Pending::Capabilities, out);
            }
        }
    }

    /// The capability answer: which reads follow
    fn capabilities(&mut self, data: &[u8]) {
        let Some(&first) = data.first() else {
            tracing::info!("Edifier: no capabilities");
            self.done = true;
            return;
        };
        self.no_noise = !has_noise_control(first);
        if self.no_noise {
            tracing::info!("Edifier: no noise control");
        } else {
            self.reads.push(Pending::Mode);
        }
        match data.get(CAPABILITY_EQ) {
            Some(&0) | None => {}
            Some(&scheme) => match preset_list(scheme) {
                Some(list) => {
                    self.presets = Some(list);
                    self.reads.push(Pending::Preset);
                }
                None => tracing::info!("Edifier: equalizer preset list {scheme:#04X} not known"),
            },
        }
        self.done = self.reads.is_empty();
    }

    fn frame_in(&mut self, f: &Frame, out: &mut Out) {
        // Nothing in the older framing was asked yet
        if self.done || !self.older && self.pending != Some(Pending::Capabilities) {
            return;
        }
        match (self.pending, f.command) {
            (Some(Pending::Capabilities), CAPABILITIES) => {
                self.settled();
                self.older = true;
                match f.kind {
                    VALUE => self.capabilities(&f.data),
                    _ => {
                        tracing::info!("Edifier: no capabilities");
                        self.done = true;
                    }
                }
            }
            (_, NOISE_READ) if !self.no_noise => {
                // A push while a write waits for its answer is no read-back
                let read_back = self.pending == Some(Pending::Mode);
                if read_back {
                    self.settled();
                }
                let Some(Reply::Value(value)) = reply(f, NOISE_READ, Framing::Old) else { return };
                let Some(mode) = noise_mode(value) else {
                    tracing::info!("Edifier: noise control mode {value} not known");
                    return;
                };
                if out.status.noise_modes.is_empty() && self.refused.is_empty() {
                    self.offer(out);
                    tracing::info!("Edifier: noise control, {mode:?}");
                }
                out.status.noise = Some(mode);
                self.check(Pending::Mode, Some(Setting::Noise(mode)), read_back, out);
            }
            // The answer to a read, or pushed when the preset changed
            (_, EQ_READ) => {
                let Some(presets) = self.presets else { return };
                let read_back = self.pending == Some(Pending::Preset);
                if read_back {
                    self.settled();
                }
                let Some(Reply::Value(value)) = reply(f, EQ_READ, Framing::Old) else { return };
                if out.status.eq.is_none() {
                    tracing::info!("Edifier: equalizer, {} presets, preset {value}", presets.len());
                }
                show_eq(&mut out.status, presets, value);
                self.check(Pending::Preset, Some(Setting::Eq(value)), read_back, out);
            }
            // Answered: the read-backs tell whether it was taken
            (Some(Pending::Write(s)), command) if command == s.command() => {
                self.settled();
                if let Some(v) = echo(f, s).filter(|&v| Some(v) != s.value()) {
                    tracing::info!("Edifier: {s:?} answered with {v}, read back");
                }
            }
            _ => {}
        }
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "Edifier"
    }

    /// The newer framing first: some headphones in it drop the connection
    /// after a frame in the older one
    fn start(&mut self, out: &mut Out) {
        self.request(Pending::Newer(NEWER_PROBES[0]), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        if !self.older {
            for f in self.newer.feed(data) {
                self.newer_frame(&f, out);
            }
        }
        if !self.newer_seen {
            for f in self.frames.feed(data) {
                self.frame_in(&f, out);
            }
        }
        self.next(Instant::now(), out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.done || !out.status.noise_modes.contains(&mode) {
            return;
        }
        self.queue(Setting::Noise(mode), out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let offered = self.presets.is_some_and(|l| preset < l.len()) && out.status.eq.is_some();
        if let (false, true, Ok(p)) = (self.done, offered, u8::try_from(preset)) {
            self.queue(Setting::Eq(p), out);
        }
    }

    fn deadline(&self) -> Option<Instant> {
        [self.until, self.back_at(), self.write_at(Instant::now())].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.until.is_some_and(|t| t <= now) {
            match self.pending {
                Some(p @ (Pending::Newer(_) | Pending::Capabilities | Pending::Mode | Pending::Preset))
                    if self.tries < READ_TRIES =>
                {
                    self.request(p, out)
                }
                Some(Pending::Newer(command)) if !self.newer_seen => self.no_newer(command, out),
                // Never the older framing now: the next step of the newer one
                Some(Pending::Newer(command)) => {
                    tracing::info!("Edifier: no answer to {command:#04X} in the newer framing");
                    self.settled();
                }
                Some(Pending::Capabilities) => {
                    tracing::info!("Edifier: no answer in either framing, no noise control or equalizer here");
                    self.settled();
                    self.done = true;
                    self.wrong_place = true;
                }
                Some(p @ Pending::Mode) => {
                    tracing::info!("Edifier: no answer to the noise control read");
                    self.settled();
                    self.unread(p);
                }
                Some(p @ Pending::Preset) => {
                    tracing::info!("Edifier: no answer to the equalizer read");
                    self.settled();
                    self.unread(p);
                }
                // No answer to a write: it may still be taken, never sent
                // again; the read-backs tell
                Some(Pending::Write(_)) => self.settled(),
                None => self.settled(),
            }
        }
        self.next(now, out);
    }

    /// Nothing answered in either framing: nothing of Edifier's here, the
    /// next place may answer
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    /// Only the headphones' frames are read: the app's requests (`AA`) tell
    /// nothing their answers do not. The mode shows from a mode answer or
    /// push (0xCC), the preset from a preset answer or push (0xD5), never
    /// from a write's answer. A capability answer without noise control
    /// hides it; its preset list must be known before a preset shows.
    /// Frames of each framing fail the other one's sum. In the newer
    /// framing, a mode frame shows when its group is one used here.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for f in self.newer.feed(data) {
            if f.command == NOISE_READ
                && let Some(slot) = watched_mode(&f.data)
            {
                out.status.noise = slot_mode(slot);
            }
        }
        for f in self.frames.feed(data) {
            if f.kind != VALUE {
                continue;
            }
            match (f.command, f.data.first()) {
                (CAPABILITIES, Some(&first)) => {
                    self.no_noise = !has_noise_control(first);
                    if self.no_noise {
                        out.status.noise = None;
                    }
                    self.presets = f.data.get(CAPABILITY_EQ).copied().and_then(preset_list);
                    if self.presets.is_none() {
                        out.status.eq = None;
                    }
                }
                (NOISE_READ, Some(&value)) if !self.no_noise => {
                    if let Some(mode) = noise_mode(value) {
                        out.status.noise = Some(mode);
                    }
                }
                (EQ_READ, Some(&value)) => {
                    if let Some(presets) = self.presets {
                        show_eq(&mut out.status, presets, value);
                    }
                }
                _ => {}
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

    fn one(bytes: &[u8], framing: Framing) -> Frame {
        let got = Frames::new(framing).feed(bytes);
        assert_eq!(got.len(), 1, "{bytes:02X?}");
        got.into_iter().next().unwrap()
    }

    fn answers(bytes: &[u8], framing: Framing, command: u8) -> Vec<Reply> {
        Frames::new(framing).feed(bytes).iter().filter_map(|f| reply(f, command, framing)).collect()
    }

    #[test]
    fn requests_in_the_older_framing() {
        assert_eq!(frame(Framing::Old, LDAC_READ, &[]), hex("AA 01 48 21 0C"));
        assert_eq!(frame(Framing::Old, LDAC_WRITE, &[LDAC_OFF]), hex("AA 02 49 00 21 0E"));
        assert_eq!(frame(Framing::Old, LDAC_WRITE, &[LDAC_48K]), hex("AA 02 49 01 21 0F"));
        assert_eq!(frame(Framing::Old, LDAC_WRITE, &[LDAC_96K]), hex("AA 02 49 02 21 10"));
        // The sum with and without a carry into its high byte
        assert_eq!(frame(Framing::Old, 0x08, &[]), hex("AA 01 08 20 CC"));
        assert_eq!(frame(Framing::Old, 0xD8, &[]), hex("AA 01 D8 21 9C"));
    }

    #[test]
    fn requests_in_the_newer_framing() {
        assert_eq!(frame(Framing::New, LDAC_READ, &[]), hex("AA EC 48 00 00 DE"));
        assert_eq!(frame(Framing::New, LDAC_WRITE, &[LDAC_OFF]), hex("AA EC 49 00 01 00 E0"));
        assert_eq!(frame(Framing::New, LDAC_WRITE, &[LDAC_48K]), hex("AA EC 49 00 01 01 E1"));
        assert_eq!(frame(Framing::New, LDAC_WRITE, &[LDAC_96K]), hex("AA EC 49 00 01 02 E2"));
        assert_eq!(frame(Framing::New, 0xD8, &[]), hex("AA EC D8 00 00 6E"));
        // Masked: a read without data is the same, the data byte and the
        // sum differ
        assert_eq!(frame(Framing::NewMasked, LDAC_READ, &[]), hex("AA EC 48 00 00 DE"));
        assert_eq!(frame(Framing::NewMasked, LDAC_WRITE, &[LDAC_OFF]), hex("AA EC 49 00 01 A5 85"));
        assert_eq!(frame(Framing::NewMasked, LDAC_WRITE, &[LDAC_48K]), hex("AA EC 49 00 01 A4 84"));
        assert_eq!(frame(Framing::NewMasked, LDAC_WRITE, &[LDAC_96K]), hex("AA EC 49 00 01 A7 87"));
    }

    #[test]
    fn answers_in_the_older_framing() {
        let f = one(&hex("BB 02 48 01 21 1F"), Framing::Old);
        assert_eq!(reply(&f, LDAC_READ, Framing::Old), Some(Reply::Value(LDAC_48K)));
        assert_eq!(ldac_value(LDAC_48K, Framing::Old), Some((LDAC_48K, Framing::Old)));
        for (bytes, value) in [("BB 02 49 00 21 1F", 0), ("BB 02 49 01 21 20", 1), ("BB 02 49 02 21 21", 2)] {
            assert_eq!(answers(&hex(bytes), Framing::Old, LDAC_WRITE), [Reply::Value(value)], "{bytes}");
        }
        // Other commands are frames too, not answers to the LDAC read
        let f = one(&hex("BB 02 D0 4D 21 F3"), Framing::Old);
        assert_eq!(reply(&f, LDAC_READ, Framing::Old), None);
        assert_eq!(one(&hex("BB 04 C6 03 00 02 21 A3"), Framing::Old).data, [3, 0, 2]);
        assert_eq!(one(&hex("BB 02 08 00 20 DE"), Framing::Old).command, 0x08);
        // A bare acknowledgement, a value frame without data
        let mut ack = vec![ACK, 0x01, LDAC_WRITE];
        ack.extend(old_sum(&ack).to_be_bytes());
        assert_eq!(answers(&ack, Framing::Old, LDAC_WRITE), [Reply::Ack]);
        assert_eq!(answers(&hex("BB 01 48 21 1D"), Framing::Old, LDAC_READ), [Reply::Empty]);
    }

    #[test]
    fn answers_in_the_newer_framing() {
        assert_eq!(answers(&hex("BB EC 48 00 01 01 F1"), Framing::New, LDAC_READ), [Reply::Value(LDAC_48K)]);
        assert_eq!(ldac_value(LDAC_48K, Framing::New), Some((LDAC_48K, Framing::New)));
        // Masked: the value tells the variant
        let masked = hex("BB EC 48 00 01 A4 94");
        assert_eq!(answers(&masked, Framing::New, LDAC_READ), [Reply::Value(0xA4)]);
        assert_eq!(ldac_value(0xA4, Framing::New), Some((LDAC_48K, Framing::NewMasked)));
        assert_eq!(ldac_value(0xA5, Framing::New), Some((LDAC_OFF, Framing::NewMasked)));
        assert_eq!(ldac_value(0xA7, Framing::New), Some((LDAC_96K, Framing::NewMasked)));
        // Once masked, answers are read unmasked
        assert_eq!(answers(&masked, Framing::NewMasked, LDAC_READ), [Reply::Value(LDAC_48K)]);
        // Neither, or a masked value in the older framing: not known
        assert_eq!(ldac_value(0x03, Framing::New), None);
        assert_eq!(ldac_value(0x10, Framing::New), None);
        assert_eq!(ldac_value(0xA4, Framing::Old), None);
        // Another command
        assert!(answers(&hex("BB EC 68 00 01 00 10"), Framing::New, LDAC_READ).is_empty());
        assert_eq!(one(&hex("BB EC 68 00 01 00 10"), Framing::New).command, 0x68);
    }

    #[test]
    fn frames_in_pieces_together_and_among_noise() {
        let mut stream = hex("BB EC 68 00 01 00 10");
        stream.extend(hex("BB EC 48 00 01 01 F1"));
        let mut frames = Frames::new(Framing::New);
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], LDAC_READ, Framing::New), Some(Reply::Value(LDAC_48K)));
        // A wrong sum, a stray start byte, another app code
        let mut noisy = hex("BB EC 48 00 01 01 F2 BB 00 CC ED 48 00 00 01");
        noisy.extend(hex("BB EC 48 00 01 02 F2"));
        assert_eq!(answers(&noisy, Framing::New, LDAC_READ), [Reply::Value(LDAC_96K)]);
        // A start byte that seems to begin a long frame does not hold up a
        // whole one behind it
        let mut held = hex("BB 30 48");
        held.extend(hex("BB 02 48 00 21 1E"));
        assert_eq!(answers(&held, Framing::Old, LDAC_READ), [Reply::Value(LDAC_OFF)]);
        // An older frame read as a newer one, and the other way: no frame
        assert!(Frames::new(Framing::New).feed(&hex("BB 02 48 01 21 1F")).is_empty());
        assert!(Frames::new(Framing::Old).feed(&hex("BB EC 48 00 01 01 F1")).is_empty());
        // Bytes that never make a frame are not kept
        let mut f = Frames::new(Framing::New);
        assert!(f.feed(&[b'x'; 3000]).is_empty());
        assert!(f.buf.is_empty());
    }

    #[test]
    fn read_first_and_written_only_when_off() {
        assert_eq!(to_write(LDAC_OFF), Some(LDAC_96K));
        // On already, at either rate: nothing written
        assert_eq!(to_write(LDAC_48K), None);
        assert_eq!(to_write(LDAC_96K), None);
        // Set back only when it differs
        assert_eq!(to_set_back(LDAC_96K, LDAC_OFF), Some(LDAC_OFF));
        assert_eq!(to_set_back(LDAC_OFF, LDAC_OFF), None);
        assert_eq!(SWITCH.codecs, [CodecKind::Ldac]);
    }

    #[test]
    fn refusals() {
        // The echo of the value written, or an acknowledgement: taken
        assert_eq!(taken(Reply::Value(LDAC_96K), LDAC_96K), Taken::Yes);
        assert_eq!(taken(Reply::Ack, LDAC_96K), Taken::Yes);
        assert_eq!(taken(Reply::Empty, LDAC_96K), Taken::Yes);
        // Another value: kept
        assert_eq!(taken(Reply::Value(LDAC_OFF), LDAC_96K), Taken::Kept(LDAC_OFF));
    }

    #[test]
    fn the_value_before_goes_with_its_framing() {
        for framing in [Framing::Old, Framing::New, Framing::NewMasked] {
            for value in [LDAC_OFF, LDAC_48K, LDAC_96K] {
                assert_eq!(unpack(pack(framing, value)), Some((framing, value)));
            }
        }
        // No framing, an unknown one, a value not known
        assert_eq!(unpack(0), None);
        assert_eq!(unpack(4 << 8), None);
        assert_eq!(unpack((1 << 8) | 0x07), None);
        assert_eq!(unpack(u32::MAX), None);
    }

    /// A frame from the headphones in the older framing
    fn old_answer(kind: u8, command: u8, data: &[u8]) -> Vec<u8> {
        let mut f = vec![kind, (data.len() + 1) as u8, command];
        f.extend(data);
        f.extend(old_sum(&f).to_be_bytes());
        f
    }

    /// A start where nothing answers in the newer framing, up to the older
    /// framing's capability read (sent)
    fn started() -> (Noise, Out) {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        let mut sent = out.take_sent();
        while !sent.contains(&hex("AA 01 D8 21 9C")) {
            p.timer(p.deadline().unwrap(), &mut out);
            sent.extend(out.take_sent());
        }
        let newer = [hex("AA EC D8 00 00 6E"), hex("AA EC 48 00 00 DE")];
        let mut expected: Vec<Vec<u8>> = newer.iter().flat_map(|f| [f.clone(), f.clone()]).collect();
        expected.push(hex("AA 01 D8 21 9C"));
        assert_eq!(sent, expected);
        (p, out)
    }

    /// A noise control run up to the first mode read: `first` is the
    /// capability byte, `mode` the mode read
    fn noise_run(first: u8, mode: u8) -> (Noise, Out) {
        let (mut p, mut out) = started();
        p.received(&old_answer(VALUE, CAPABILITIES, &[first, 1, 1, 1, 1, 1, 1, 1, 0]), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 CC 21 90")]);
        // In pieces
        for b in old_answer(VALUE, NOISE_READ, &[mode, 6]) {
            p.received(&[b], &mut out);
        }
        (p, out)
    }

    #[test]
    fn noise_control_requests() {
        assert_eq!(frame(Framing::Old, CAPABILITIES, &[]), hex("AA 01 D8 21 9C"));
        assert_eq!(frame(Framing::Old, NOISE_READ, &[]), hex("AA 01 CC 21 90"));
        assert_eq!(frame(Framing::Old, NOISE_WRITE, &[NOISE_OFF]), hex("AA 02 C1 01 21 87"));
        assert_eq!(frame(Framing::Old, NOISE_WRITE, &[NOISE_CANCELLING]), hex("AA 02 C1 02 21 88"));
        assert_eq!(frame(Framing::Old, NOISE_WRITE, &[NOISE_AMBIENT]), hex("AA 02 C1 03 21 89"));
        for m in NOISE_MODES {
            assert_eq!(noise_mode(noise_value(m).unwrap()), Some(m));
        }
        assert_eq!(noise_value(NoiseMode::Adaptive), None);
        assert_eq!(noise_mode(0), None);
        assert_eq!(noise_mode(4), None);
        assert!(has_noise_control(0x03));
        assert!(has_noise_control(0x81));
        assert!(!has_noise_control(0x80));
        assert!(!has_noise_control(0x00));
    }

    #[test]
    fn noise_control_run() {
        let (mut p, mut out) = noise_run(0x03, NOISE_CANCELLING);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.left, None);
        // A write, acknowledged, then read back after a moment
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 03 21 89")]);
        p.received(&old_answer(ACK, NOISE_WRITE, &[]), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), Some(p.last_write.unwrap() + READ_BACKS[0]));
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 CC 21 90")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_AMBIENT, 6]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Taken: no second read-back
        assert!(p.backs.is_empty() && p.asked.is_none());
        // Too soon after the last write: sent once the gap passed
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        let at = p.deadline().unwrap();
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 01 21 87")]);
        // The echo, then the read-back with another answer in one piece
        p.received(&old_answer(VALUE, NOISE_WRITE, &[NOISE_OFF]), &mut out);
        assert!(out.take_sent().is_empty());
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 CC 21 90")]);
        let mut both = old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]);
        both.extend(old_answer(VALUE, 0xD0, &[0x4D]));
        p.received(&both, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // A change made on the headphones
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn noise_control_refused_and_unanswered() {
        let read = hex("AA 01 CC 21 90");
        let (mut p, mut out) = noise_run(0x01, NOISE_OFF);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 02 21 88")]);
        // Answered with another value: no refusal yet, the read-backs tell
        p.received(&old_answer(VALUE, NOISE_WRITE, &[NOISE_OFF]), &mut out);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        for _ in READ_BACKS {
            p.timer(p.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent(), std::slice::from_ref(&read));
            p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), &mut out);
        }
        // Not taken once: still offered, shown as the headphones keep it
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // Asked again, no answer to the write: never sent again, read back
        // twice; not taken a second time: no longer offered
        let at = p.last_write.unwrap() + WRITE_GAP;
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 02 21 88")]);
        for _ in READ_BACKS {
            p.timer(p.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent(), std::slice::from_ref(&read));
            p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), &mut out);
        }
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        // Not offered: not sent
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(p.deadline(), None);
        // The first read-back off, the second right: taken
        let at = p.last_write.unwrap() + WRITE_GAP;
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 03 21 89")]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), std::slice::from_ref(&read));
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), std::slice::from_ref(&read));
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_AMBIENT, 6]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(p.asked.is_none() && !p.missed.contains(&NoiseMode::Transparency));
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn a_report_of_the_mode_asked_for_ends_the_read_backs() {
        let (mut p, mut out) = noise_run(0x03, NOISE_OFF);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 02 21 88")]);
        p.received(&old_answer(ACK, NOISE_WRITE, &[]), &mut out);
        // Pushed by the headphones before any read-back: another mode is
        // no verdict, the mode asked for is
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), &mut out);
        assert_eq!(p.asked, Some(Setting::Noise(NoiseMode::NoiseCancellation)));
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(p.asked.is_none() && p.backs.is_empty());
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
        // A read-back that never answers leaves the modes as they are
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.timer(p.last_write.unwrap() + WRITE_GAP, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 03 21 89")]);
        let mut sent = 0;
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent += out.take_sent().len();
        }
        assert_eq!(sent, READ_BACKS.len() * READ_TRIES as usize);
        assert!(p.asked.is_none());
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn no_noise_control() {
        // The capabilities tell none: no mode read
        let (mut p, mut out) = started();
        p.received(&old_answer(VALUE, CAPABILITIES, &[0x80, 1]), &mut out);
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(!p.wrong_place());
        // No answer in either framing: the older one's read once more,
        // then the next place
        let (mut p, mut out) = started();
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D8 21 9C")]);
        assert!(!p.wrong_place());
        p.timer(p.deadline().unwrap(), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        assert!(p.wrong_place());
        assert!(out.status.noise_modes.is_empty());
        // A mode read with a value not known: nothing offered
        let (_, out) = noise_run(0x03, 0x07);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn headphones_in_the_newer_framing_get_nothing_in_the_older_one() {
        // A capability answer in the newer framing, masked: the XOR is read
        // next (the firmware version), in the newer framing; nothing more
        // once it never answers, the LDAC read neither
        let mut answer = vec![VALUE, APP, CAPABILITIES, 0x00, 0x03, 0xA6, 0xA5, 0xA5];
        answer.push(new_sum(&answer));
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [hex("AA EC D8 00 00 6E")]);
        for piece in answer.chunks(3) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.take_sent(), [hex("AA EC C6 00 00 5C")]);
        let mut sent = Vec::new();
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent.extend(out.take_sent());
        }
        assert_eq!(sent, [hex("AA EC C6 00 00 5C"), hex("AA EC 48 00 00 DE"), hex("AA EC 48 00 00 DE")]);
        assert!(!p.wrong_place());
        p.set_noise(NoiseMode::Off, &mut out);
        p.set_eq_preset(0, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status, BudsStatus::default());
        // Any frame of the newer framing while its reads go unanswered: none
        // in the older framing follows
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&new_answer(VALUE, 0xD0, &[0x3C], MASK), &mut out);
        let mut sent = out.take_sent();
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
            sent.extend(out.take_sent());
        }
        assert_eq!(sent, [hex("AA EC D8 00 00 6E"), hex("AA EC D8 00 00 6E")]);
        assert!(!p.wrong_place());
        // Silent to the capability read, answering the LDAC read: the same
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC D8 00 00 6E"), hex("AA EC D8 00 00 6E"), hex("AA EC 48 00 00 DE")]);
        p.received(&hex("BB EC 48 00 01 A4 94"), &mut out);
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
        // Frames in the older framing before it was asked: not taken
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), &mut out);
        p.received(&old_answer(VALUE, CAPABILITIES, &[0x03, 1]), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status, BudsStatus::default());
    }

    /// Feeds `bytes` one by one, `from_earbuds` as given
    fn watch(p: &mut Noise, out: &mut Out, bytes: &[u8], from_earbuds: bool) {
        for &b in bytes {
            p.observe(&[b], from_earbuds, out);
        }
    }

    #[test]
    fn watched_in_both_directions() {
        let mut p = Noise::new();
        let mut out = Out::default();
        // The app's capability read and the answer, interleaved byte by byte
        let request = hex("AA 01 D8 21 9C");
        let answer = old_answer(VALUE, CAPABILITIES, &[0x03, 1, 1, 1, 1, 1, 1, 1, 0]);
        for (i, &b) in answer.iter().enumerate() {
            if let Some(&r) = request.get(i) {
                p.observe(&[r], false, &mut out);
            }
            p.observe(&[b], true, &mut out);
        }
        assert_eq!(out.status.noise, None);
        // The mode read and its answer
        watch(&mut p, &mut out, &hex("AA 01 CC 21 90"), false);
        watch(&mut p, &mut out, &old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), true);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A write and its answer: not enough on their own
        watch(&mut p, &mut out, &hex("AA 02 C1 03 21 89"), false);
        p.observe(&old_answer(VALUE, NOISE_WRITE, &[NOISE_AMBIENT]), true, &mut out);
        p.observe(&old_answer(ACK, NOISE_WRITE, &[]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The read-back, with another answer in the same piece
        let mut both = old_answer(VALUE, NOISE_READ, &[NOISE_AMBIENT, 6]);
        both.extend(hex("BB 02 D0 4D 21 F3"));
        p.observe(&both, true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // A change made on the headphones
        p.observe(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // A mode frame sent by the app is no report
        p.observe(&old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), false, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.left, None);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn watched_without_noise_control_or_sense() {
        // Capabilities without noise control: a mode answer is not shown
        let mut p = Noise::new();
        let mut out = Out::default();
        p.observe(&old_answer(VALUE, CAPABILITIES, &[0x80, 1]), true, &mut out);
        p.observe(&old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), true, &mut out);
        assert_eq!(out.status.noise, None);
        // Garbage, a wrong sum, the newer framing, a mode not known: no change
        let mut p = Noise::new();
        let mut out = Out::default();
        p.observe(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), true, &mut out);
        let mut bad = old_answer(VALUE, NOISE_READ, &[NOISE_AMBIENT, 6]);
        let last = bad.len() - 1;
        bad[last] ^= 0x01;
        p.observe(&bad, true, &mut out);
        p.observe(&hex("BB EC CC 00 02 10 02 B5"), true, &mut out);
        p.observe(&old_answer(VALUE, NOISE_READ, &[0x07, 6]), true, &mut out);
        p.observe(b"\r\n+CIND: 0,0\r\nOK\r\n", true, &mut out);
        p.observe(&[0xBB; 300], true, &mut out);
        p.observe(&[0xCC, 0x00, 0xFF], true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.status.noise_modes.is_empty());
    }

    /// Capability data: `first` and the preset list `scheme` at byte 13
    fn capabilities(first: u8, scheme: u8) -> Vec<u8> {
        let mut d = vec![first, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0, scheme];
        d.extend([0; 6]);
        d
    }

    /// A run up to the first preset read, answered with `preset`; noise
    /// control off
    fn eq_run(scheme: u8, preset: u8) -> (Noise, Out) {
        let (mut p, mut out) = started();
        p.received(&old_answer(VALUE, CAPABILITIES, &capabilities(0x03, scheme)), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 CC 21 90")]);
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_OFF, 6]), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
        for b in old_answer(VALUE, EQ_READ, &[preset]) {
            p.received(&[b], &mut out);
        }
        (p, out)
    }

    #[test]
    fn eq_frames_and_lists() {
        assert_eq!(frame(Framing::Old, EQ_READ, &[]), hex("AA 01 D5 21 99"));
        assert_eq!(frame(Framing::Old, EQ_WRITE, &[1]), hex("AA 02 C4 01 21 8A"));
        assert_eq!(old_answer(VALUE, EQ_READ, &[0]), hex("BB 02 D5 00 21 AB"));
        assert_eq!(old_answer(ACK, EQ_WRITE, &[1]), hex("CC 02 C4 01 21 AC"));
        assert_eq!(preset_list(0x01), Some(&["Classic", "Pop", "Classical", "Rock"][..]));
        assert_eq!(preset_list(0x0C), Some(&["Music", "Gaming", "Movie"][..]));
        assert_eq!(preset_list(0x23).map(<[_]>::len), Some(5));
        // No equalizer, names not known, a list not known
        for scheme in [0x00, 0x02, 0x1A, 0x1D, 0x2A, 0xFF] {
            assert_eq!(preset_list(scheme), None, "{scheme:#04X}");
        }
    }

    #[test]
    fn eq_run_and_pushes() {
        let (mut p, mut out) = eq_run(0x01, 0);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Classic", "Pop", "Classical", "Rock"]);
        assert_eq!(eq.preset, Some(0));
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        assert_eq!(out.status.multipoint, None);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Pop: acknowledged with the value, read back, then shown
        p.set_eq_preset(1, &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C4 01 21 8A")]);
        p.received(&hex("CC 02 C4 01 21 AC"), &mut out);
        assert!(out.take_sent().is_empty());
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        p.received(&old_answer(VALUE, EQ_READ, &[1]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        // A mode asked for right after: sent once the gap passed
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert!(out.take_sent().is_empty());
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 02 C1 02 21 88")]);
        // Pushed by the headphones
        p.received(&old_answer(VALUE, EQ_READ, &[3]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(3));
        // Not a preset of the list (the custom curve of another list): none
        p.received(&old_answer(VALUE, EQ_READ, &[4]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        assert_eq!(out.status.eq.as_ref().unwrap().presets.len(), 4);
        // Not offered: not written
        p.set_eq_preset(4, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn eq_refused_and_unanswered() {
        let (mut p, mut out) = eq_run(0x0C, 2);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.set_eq_preset(0, &mut out);
        assert_eq!(out.take_sent(), [frame(Framing::Old, EQ_WRITE, &[0])]);
        // Echoed with another value: the read-backs tell; the preset stays
        // as read, the list as it is
        p.received(&old_answer(ACK, EQ_WRITE, &[2]), &mut out);
        assert!(out.take_sent().is_empty());
        for _ in READ_BACKS {
            p.timer(p.deadline().unwrap(), &mut out);
            assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
            p.received(&old_answer(VALUE, EQ_READ, &[2]), &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert_eq!(out.status.eq.as_ref().unwrap().presets.len(), 3);
        assert!(p.asked.is_none());
        assert_eq!(p.deadline(), None);
        // No answer: read back
        p.set_eq_preset(1, &mut out);
        p.timer(p.last_write.unwrap() + WRITE_GAP, &mut out);
        assert_eq!(out.take_sent(), [frame(Framing::Old, EQ_WRITE, &[1])]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
        p.received(&old_answer(VALUE, EQ_READ, &[1]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn eq_without_noise_control_or_list() {
        // An equalizer, no noise control: the preset read comes first
        let (mut p, mut out) = started();
        p.received(&old_answer(VALUE, CAPABILITIES, &capabilities(0x80, 0x20)), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
        p.received(&old_answer(VALUE, EQ_READ, &[1]), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Classic", "Dynamic", "Vocal"]);
        assert_eq!(eq.preset, Some(1));
        // A mode push is not taken
        p.received(&old_answer(VALUE, NOISE_READ, &[NOISE_CANCELLING, 6]), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        // A list not known, no noise control: nothing more sent
        let (mut p, mut out) = started();
        p.received(&old_answer(VALUE, CAPABILITIES, &capabilities(0x80, 0x2A)), &mut out);
        assert!(out.take_sent().is_empty());
        p.received(&old_answer(VALUE, EQ_READ, &[0]), &mut out);
        p.set_eq_preset(0, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq, None);
        // The preset read never answered: one resend, then no equalizer
        let (mut p, mut out) = started();
        p.received(&old_answer(VALUE, CAPABILITIES, &capabilities(0x00, 0x01)), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA 01 D5 21 99")]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.eq, None);
        p.set_eq_preset(0, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn eq_watched() {
        let mut p = Noise::new();
        let mut out = Out::default();
        // A preset before the list is known: not shown
        p.observe(&old_answer(VALUE, EQ_READ, &[1]), true, &mut out);
        assert_eq!(out.status.eq, None);
        watch(&mut p, &mut out, &old_answer(VALUE, CAPABILITIES, &capabilities(0x03, 0x01)), true);
        watch(&mut p, &mut out, &hex("BB 02 D5 00 21 AB"), true);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // The app's write and its acknowledgement alone change nothing
        watch(&mut p, &mut out, &hex("AA 02 C4 01 21 8A"), false);
        watch(&mut p, &mut out, &hex("CC 02 C4 01 21 AC"), true);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // The read-back
        p.observe(&old_answer(VALUE, EQ_READ, &[1]), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        // Sent by the app: no report
        p.observe(&old_answer(VALUE, EQ_READ, &[2]), false, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        assert!(out.take_sent().is_empty());
    }

    /// A frame from the headphones in the newer framing, `data` plain and
    /// XORed with `mask`
    fn new_answer(kind: u8, command: u8, data: &[u8], mask: u8) -> Vec<u8> {
        let mut f = vec![kind, APP, command];
        f.extend((data.len() as u16).to_be_bytes());
        f.extend(data.iter().map(|b| b ^ mask));
        f.push(new_sum(&f));
        f
    }

    /// Capability data in the newer framing: `first`, then zeros
    fn new_caps(first: u8) -> Vec<u8> {
        let mut d = vec![first];
        d.extend([0; 25]);
        d
    }

    /// A run in the newer framing up to the mode read (sent): capabilities
    /// with `first` (plain), the firmware version telling `mask`
    fn newer_run(first: u8, mask: u8) -> (Noise, Out) {
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [hex("AA EC D8 00 00 6E")]);
        p.received(&new_answer(VALUE, CAPABILITIES, &new_caps(first), mask), &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC C6 00 00 5C")]);
        p.received(&new_answer(VALUE, FIRMWARE, &[1, 0, 1], mask), &mut out);
        (p, out)
    }

    #[test]
    fn noise_frames_in_the_newer_framing() {
        let masked = |data: &[u8]| frame(Framing::NewMasked, NOISE_WRITE, data);
        let plain = |data: &[u8]| frame(Framing::New, NOISE_WRITE, data);
        assert_eq!(frame(Framing::New, NOISE_READ, &[]), hex("AA EC CC 00 00 62"));
        assert_eq!(frame(Framing::New, FIRMWARE, &[]), hex("AA EC C6 00 00 5C"));
        // Captured from Edifier's app
        assert_eq!(masked(&[0x10, 2]), hex("AA EC C1 00 02 B5 A7 B5"));
        assert_eq!(masked(&[0x10, 3]), hex("AA EC C1 00 02 B5 A6 B4"));
        assert_eq!(masked(&[0x1B, 4]), hex("AA EC C1 00 02 BE A1 B8"));
        assert_eq!(plain(&[0x1B, 1]), hex("AA EC C1 00 02 1B 01 75"));
        // Group 0x10, modes 1 to 5; 0x1B, 1 to 6; 0x17, 1 to 3
        let g10m = ["B5 A4 B2", "B5 A7 B5", "B5 A6 B4", "B5 A1 AF", "B5 A0 AE"];
        let g10p = ["10 01 6A", "10 02 6B", "10 03 6C", "10 04 6D", "10 05 6E"];
        let g1bm = ["BE A4 BB", "BE A7 BE", "BE A6 BD", "BE A1 B8", "BE A0 B7", "BE A3 BA"];
        let g1bp = ["1B 01 75", "1B 02 76", "1B 03 77", "1B 04 78", "1B 05 79", "1B 06 7A"];
        let g17m = ["B2 A4 AF", "B2 A7 B2", "B2 A6 B1"];
        let g17p = ["17 01 71", "17 02 72", "17 03 73"];
        for (group, m, p) in [(0x10, &g10m[..], &g10p[..]), (0x1B, &g1bm[..], &g1bp[..]), (0x17, &g17m[..], &g17p[..])]
        {
            for (i, (m, p)) in m.iter().zip(p).enumerate() {
                let mode = i as u8 + 1;
                assert_eq!(masked(&[group, mode]), hex(&format!("AA EC C1 00 02 {m}")), "{group:#04X} {mode}");
                assert_eq!(plain(&[group, mode]), hex(&format!("AA EC C1 00 02 {p}")), "{group:#04X} {mode}");
            }
        }
        // Ambient sound with its level, 3 (-3), 6 (0) and 9 (+3)
        assert_eq!(masked(&[0x1B, 5, 3]), hex("AA EC C1 00 03 BE A0 A6 5E"));
        assert_eq!(masked(&[0x1B, 5, 6]), hex("AA EC C1 00 03 BE A0 A3 5B"));
        assert_eq!(masked(&[0x1B, 5, 9]), hex("AA EC C1 00 03 BE A0 AC 64"));
        assert_eq!(plain(&[0x1B, 5, 3]), hex("AA EC C1 00 03 1B 05 03 7D"));
        assert_eq!(plain(&[0x1B, 5, 6]), hex("AA EC C1 00 03 1B 05 06 80"));
        assert_eq!(plain(&[0x1B, 5, 9]), hex("AA EC C1 00 03 1B 05 09 83"));
        assert_eq!(masked(&[0x10, 4, 3]), hex("AA EC C1 00 03 B5 A1 A6 56"));
        assert_eq!(masked(&[0x10, 4, 6]), hex("AA EC C1 00 03 B5 A1 A3 53"));
        assert_eq!(masked(&[0x10, 4, 9]), hex("AA EC C1 00 03 B5 A1 AC 5C"));
        // Answers as the headphones send them
        assert_eq!(new_answer(VALUE, NOISE_READ, &[0x10, 5], MASK), hex("BB EC CC 00 02 B5 A0 CA"));
        assert_eq!(new_answer(VALUE, NOISE_READ, &[0x1B, 6], MASK), hex("BB EC CC 00 02 BE A3 D6"));
        assert_eq!(new_answer(VALUE, NOISE_READ, &[0x1B, 6], 0), hex("BB EC CC 00 02 1B 06 96"));
        assert_eq!(new_answer(VALUE, NOISE_READ, &[0x1B, 5, 6], MASK), hex("BB EC CC 00 03 BE A0 A3 77"));
        assert_eq!(new_answer(VALUE, NOISE_READ, &[0x1B, 5, 6], 0), hex("BB EC CC 00 03 1B 05 06 9C"));
        assert_eq!(new_answer(VALUE, NOISE_WRITE, &[0x10, 2, 6], MASK), hex("BB EC C1 00 03 B5 A7 A3 6A"));
    }

    #[test]
    fn groups_and_their_modes() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let g10 = group_slots(0x10).unwrap();
        assert_eq!([Off, Anc, Transparency].map(|m| group_value(g10, m)), [Some(5), Some(1), Some(4)]);
        let g17 = group_slots(0x17).unwrap();
        assert_eq!([Off, Anc, Transparency].map(|m| group_value(g17, m)), [Some(3), Some(1), Some(2)]);
        let g1b = group_slots(0x1B).unwrap();
        assert_eq!([Off, Anc, Transparency].map(|m| group_value(g1b, m)), [Some(6), Some(1), Some(5)]);
        assert_eq!(group_value(g1b, Adaptive), None);
        // Every noise cancelling strength reads as noise cancelling, wind as
        // no mode; values past the list or 0 as nothing
        let read = |slots, v| slot_at(slots, v).map(slot_mode);
        assert_eq!(
            (1..=6).map(|v| read(g1b, v)).collect::<Vec<_>>(),
            [Some(Some(Anc)), Some(Some(Anc)), Some(Some(Anc)), Some(None), Some(Some(Transparency)), Some(Some(Off))]
        );
        assert_eq!(read(g10, 3), Some(None));
        assert_eq!(read(g10, 0), None);
        assert_eq!(read(g10, 6), None);
        // Groups not seen on real headphones
        for g in [0x00, 0x01, 0x03, 0x0C, 0x11, 0x13, 0x1A, 0x1C, 0x1F, 0x33] {
            assert_eq!(group_slots(g), None, "{g:#04X}");
        }
        // The XOR from the firmware version
        assert_eq!(mask_of_firmware(&[1, 0, 1]), Some(0));
        assert_eq!(mask_of_firmware(&[0xA4, 0xA5, 0xA4]), Some(MASK));
        assert_eq!(mask_of_firmware(&[0xA4, 0x00, 0xA4]), None);
        assert_eq!(mask_of_firmware(&[]), None);
        // Seen from outside: the group tells the XOR
        assert_eq!(watched_mode(&[0xB5, 0xA0]), Some(Slot::Off));
        assert_eq!(watched_mode(&[0x1B, 0x05, 0x06]), Some(Slot::Ambient));
        assert_eq!(watched_mode(&[0xBE, 0xA4]), Some(Slot::Cancelling));
        assert_eq!(watched_mode(&[0x13, 0x01]), None);
        assert_eq!(watched_mode(&[0x10]), None);
    }

    #[test]
    fn noise_control_in_the_newer_framing_masked() {
        let (mut p, mut out) = newer_run(0x03, MASK);
        assert_eq!(out.take_sent(), [hex("AA EC CC 00 00 62")]);
        assert!(out.status.noise_modes.is_empty());
        p.received(&hex("BB EC CC 00 02 B5 A0 CA"), &mut out);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // Noise cancelling: the strongest; answered, then reported by the
        // headphones
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC C1 00 02 B5 A4 B2")]);
        p.received(&new_answer(VALUE, NOISE_WRITE, &[0x10, 1, 6], MASK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 1], MASK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(p.asked.is_none() && p.backs.is_empty());
        // Transparency too soon after: sent once the gap passed, without a
        // level while none was read
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert!(out.take_sent().is_empty());
        let at = p.deadline().unwrap();
        assert_eq!(at, p.last_write.unwrap() + WRITE_GAP);
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC C1 00 02 B5 A1 AF")]);
        // No answer, no report: read back
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC CC 00 00 62")]);
        p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 4, 8], MASK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(p.level, Some(8));
        // Wind noise reduction set on the headphones: no mode of ours
        p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 3], MASK), &mut out);
        assert_eq!(out.status.noise, None);
        // Transparency again: with the level read last
        let at = p.last_write.unwrap() + WRITE_GAP;
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [frame(Framing::NewMasked, NOISE_WRITE, &[0x10, 4, 8])]);
        // Another noise cancelling strength set on the headphones
        p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 2], MASK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Never the older framing
        assert!(out.take_sent().iter().all(|f| f[1] == APP));
    }

    #[test]
    fn noise_control_in_the_newer_framing_plain_and_its_level() {
        let (mut p, mut out) = newer_run(0x81, 0);
        assert_eq!(out.take_sent(), [hex("AA EC CC 00 00 62")]);
        p.received(&hex("BB EC CC 00 03 1B 05 06 9C"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC C1 00 02 1B 06 7A")]);
        p.received(&hex("BB EC CC 00 02 1B 06 96"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        let at = p.last_write.unwrap() + WRITE_GAP;
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC C1 00 03 1B 05 06 80")]);
        // A level outside 3..9 is not written back
        p.received(&new_answer(VALUE, NOISE_READ, &[0x1B, 5, 12], 0), &mut out);
        assert_eq!(p.level, Some(6));
        // Group 0x17
        let (mut p, mut out) = newer_run(0x01, MASK);
        out.take_sent();
        p.received(&new_answer(VALUE, NOISE_READ, &[0x17, 1], MASK), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC C1 00 02 B2 A6 B1")]);
    }

    #[test]
    fn newer_noise_control_refused_twice_is_dropped() {
        let (mut p, mut out) = newer_run(0x03, MASK);
        out.take_sent();
        p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 5], MASK), &mut out);
        let read = hex("AA EC CC 00 00 62");
        for _ in 0..MISSES_TO_DROP {
            let at = p.last_write.map_or(Instant::now(), |t| t + WRITE_GAP);
            p.set_noise(NoiseMode::NoiseCancellation, &mut out);
            p.timer(at, &mut out);
            assert_eq!(out.take_sent(), [hex("AA EC C1 00 02 B5 A4 B2")]);
            for _ in READ_BACKS {
                p.timer(p.deadline().unwrap(), &mut out);
                assert_eq!(out.take_sent(), std::slice::from_ref(&read));
                p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 5], MASK), &mut out);
            }
        }
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn newer_framing_without_noise_control_or_known_group() {
        // The capabilities, unmasked, tell no noise control: no mode read
        // (masked, the first byte's low half is 5)
        let (mut p, mut out) = newer_run(0x80, MASK);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(!p.wrong_place());
        // A group not seen on real headphones: nothing offered, nothing more
        let (mut p, mut out) = newer_run(0x03, MASK);
        out.take_sent();
        p.received(&new_answer(VALUE, NOISE_READ, &[0x13, 1], MASK), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        assert_eq!(p.deadline(), None);
        p.received(&new_answer(VALUE, NOISE_READ, &[0x10, 1], MASK), &mut out);
        assert!(out.status.noise_modes.is_empty());
        // A firmware version that mixes: no mode read
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&new_answer(VALUE, CAPABILITIES, &new_caps(0x03), MASK), &mut out);
        p.received(&new_answer(VALUE, FIRMWARE, &[0xA4, 0x00, 0xA4], 0), &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC D8 00 00 6E"), hex("AA EC C6 00 00 5C")]);
        assert_eq!(p.deadline(), None);
        // No firmware answer: the LDAC setting tells
        let mut p = Noise::new();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&new_answer(VALUE, CAPABILITIES, &new_caps(0x03), MASK), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(
            out.take_sent(),
            [hex("AA EC D8 00 00 6E"), hex("AA EC C6 00 00 5C"), hex("AA EC C6 00 00 5C"), hex("AA EC 48 00 00 DE")]
        );
        p.received(&hex("BB EC 48 00 01 A4 94"), &mut out);
        assert_eq!(out.take_sent(), [hex("AA EC CC 00 00 62")]);
        assert_eq!(p.mask, Some(MASK));
    }

    #[test]
    fn newer_framing_watched() {
        let mut p = Noise::new();
        let mut out = Out::default();
        watch(&mut p, &mut out, &hex("AA EC CC 00 00 62"), false);
        watch(&mut p, &mut out, &hex("BB EC CC 00 02 BE A3 D6"), true);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        watch(&mut p, &mut out, &hex("BB EC CC 00 03 1B 05 06 9C"), true);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // A write's answer and a group not used here: no change
        watch(&mut p, &mut out, &hex("BB EC C1 00 03 B5 A7 A3 6A"), true);
        watch(&mut p, &mut out, &new_answer(VALUE, NOISE_READ, &[0x13, 1], 0), true);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(out.status.noise_modes.is_empty());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn the_ldac_switch_keeps_to_the_newer_framing_once_answered() {
        // Nothing in the newer framing, now or before: the older one
        assert!(older_after(false, false));
        // Anything in the newer framing now, or before: never the older
        assert!(!older_after(true, false));
        assert!(!older_after(false, true));
        let addr = [0x02, 0, 0, 0, 0, 0x67];
        assert!(!newer_seen(addr));
        remember_newer(addr);
        remember_newer(addr);
        assert!(newer_seen(addr));
        assert_eq!(NEWER_SEEN.lock().unwrap().iter().filter(|&&a| a == addr).count(), 1);
    }
}

//! Soundcore earbuds and headphones (Anker) list LDAC only while LDAC is
//! turned on in the Soundcore app; otherwise they offer AAC and SBC. The app
//! sets it over the earbuds' own RFCOMM service. A profile that asks for LDAC
//! of such earbuds sets it the same way ([`super::CodecSwitch`]); earbuds that
//! had it off get it back off when no LDAC came of it.
//!
//! The service's UUID is the same for every model up to its last five digits,
//! which differ per model: the earbuds are told by that prefix, and the
//! channel is opened to the UUID their SDP records give. Older models list
//! only the Serial Port service, tried when there is no such UUID.
//!
//! A packet is `direction (5 bytes) | command (2 bytes) | length (2 bytes,
//! little endian) | body | checksum`. The direction is `08 EE 00 00 00` from
//! the host and `09 FF 00 00 01` from the earbuds; the length counts the
//! whole packet, and the checksum is the 8-bit sum of every byte before it.
//! No handshake comes first, and the host acknowledges nothing. The earbuds
//! answer each request with the same command: a read with its value, a write
//! with an empty body. They also send changes on their own (battery, LDAC).
//!
//! The LDAC setting is a byte, 0 off and 1 on. Its own read is answered by
//! few models; most report it only inside their state, at a place that
//! differs per model. So the state is asked for first (every model answers
//! it: that also tells their protocol is spoken), the setting read from it
//! for the models whose layout is known, else from its own read. Earbuds
//! that answer neither get the write all the same, as off before: they are
//! asked only when they do not list LDAC, which they do whenever it is on.
//! Turning LDAC on may end their multipoint connection: that is never
//! written back (the hint tells the user instead).
//!
//! While a stream runs, the same channel carries noise control ([`CONTROL`])
//! and, for the models whose state layout holds it, multipoint.
//! The sound mode is a few bytes whose first is the ambient mode (noise
//! cancelling, transparency, normal); the rest is laid out per model. So
//! only models whose layout is known by their digits get it, and a write
//! changes only the ambient mode and, where the model has one, the choice
//! between manual and adaptive noise cancelling: every other byte goes back
//! as the earbuds reported it. Nothing is offered until they report their
//! sound mode, in the length of the model's layout. A sub-mode of noise
//! cancelling changes only while noise cancelling is on, so that comes
//! first. A write is sent once; a report of what it wrote counts as its
//! acknowledgement. A mode whose write goes unacknowledged is read back and
//! stays offered; unacknowledged twice, it is not offered again until
//! reported. Other models' ambient mode (the first byte) is only logged,
//! from a report or, where its place is known, from the state: nothing is
//! written on a layout not known.
//!
//! The first reads may go unanswered while the earbuds settle after
//! connecting: they are sent again after longer and longer pauses. A
//! channel where nothing answers them, or on a model with nothing known to
//! control, is closed ([`Protocol::wrong_place`]).
//!
//! Multipoint is read from the state, so only models whose state layout is
//! known offer it. A write is acknowledged without its value: the state is
//! read again before the new value is shown.
//!
//! The equalizer is read from the state too: a preset id (FE FE: the custom
//! curve) and the curve in force, a byte per band (120 + tenths of a dB),
//! one or two channels. It is offered for the models whose state layout and
//! write are known and whose write carries no hearing test (HearID) data;
//! the others would need the user's HearID tuning copied from a state whose
//! layout is not known. A write carries the preset id and the whole curve:
//! for a preset its own curve (the earbuds do not look it up), the same on
//! both channels. Some models take a second, derived curve after it; it is
//! worked out from the eight bands. The two bands the app does not show go
//! back as the state reported them. The state is read again before a new
//! equalizer is shown.
//!
//! While another app controls the earbuds over a channel of its own, its
//! traffic is only watched ([`Protocol::observe`]): the mode comes from the
//! sound mode the earbuds report (only its ambient mode where the layout is
//! not known), multipoint from the state they answer, for the models whose
//! layout is known. A write they acknowledge leaves
//! that setting unknown until they report it.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::NoiseMode;

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The service, its last five digits left out ([`super::Vendor::services`])
pub const SERVICES: &str = "0cf12d31-fac3-4553-bd80-d6832e7*";
/// The Serial Port service, for models without their own
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const TO_EARBUDS: [u8; 5] = [0x08, 0xEE, 0x00, 0x00, 0x00];
const FROM_EARBUDS: [u8; 5] = [0x09, 0xFF, 0x00, 0x00, 0x01];
/// Direction, command and length
const HEADER: usize = 9;

const STATE: [u8; 2] = [0x01, 0x01];
const LDAC_READ: [u8; 2] = [0x01, 0x7F];
const LDAC_WRITE: [u8; 2] = [0x01, 0xFF];

/// Where the state of a model holds the LDAC setting: (the model's digits
/// in the service UUID, the start of its serial number in the state, the
/// setting's place in the state). The serial number starts with the
/// model's number, which confirms the layout.
const STATE_LAYOUTS: &[(u32, usize, usize)] = &[
    // Space One (A3035)
    (0xB3035, 7, 80),
];

/// Where the state of a model holds multipoint, as [`STATE_LAYOUTS`]
const MULTIPOINT_LAYOUTS: &[(u32, usize, usize)] = &[
    // Space One (A3035)
    (0xB3035, 7, 81),
    // Liberty 5 (A3957), Sport X20 (A3968): the serial number where the
    // Liberty 4 earbuds have it
    (0xB3957, 16, 130),
    (0xB3968, 16, 126),
];
const MULTIPOINT_WRITE: [u8; 2] = [0x0B, 0x84];

/// Waits for an answer, the request sent again after each
const STATE_WAITS: [Duration; 3] =
    [Duration::from_millis(500), Duration::from_millis(1000), Duration::from_millis(1500)];
/// The setting's own read: one try (no answer is common)
const LDAC_READ_WAITS: [Duration; 1] = [Duration::from_millis(1500)];
/// A write is sent once: its acknowledgement is waited for as long as a
/// read's three tries
const WRITE_WAIT: Duration = Duration::from_secs(3);
const WRITE_WAITS: [Duration; 1] = [WRITE_WAIT];
/// When the first reads of noise control went unanswered: the pauses before
/// they are sent again, as the earbuds may take a while to settle once
/// connected. Then the place counts as one where nothing answers.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// SDP records asked for while another query runs
const RECORDS_TRIES: usize = 5;
const RECORDS_RETRY: Duration = Duration::from_millis(500);
/// Longest packet accepted (the state is some 100 bytes)
const MAX_PACKET: usize = 1024;
/// Packets kept unread at most
const MAX_INBOX: usize = 32;

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, &b| sum.wrapping_add(b))
}

/// A packet to the earbuds
fn packet(command: [u8; 2], body: &[u8]) -> Vec<u8> {
    let mut out = TO_EARBUDS.to_vec();
    out.extend(command);
    out.extend(((HEADER + body.len() + 1) as u16).to_le_bytes());
    out.extend(body);
    out.push(checksum(&out));
    out
}

/// A packet from the earbuds
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    command: [u8; 2],
    body: Vec<u8>,
}

/// Cuts the bytes received into packets: one may come in pieces, one piece
/// may hold several. Bytes that start no valid packet are skipped.
#[derive(Default)]
struct Packets {
    buf: Vec<u8>,
}

impl Packets {
    fn feed(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            // To the next direction's start
            let start = self.buf.windows(2).position(|w| w == &FROM_EARBUDS[..2]);
            match start {
                Some(i) => drop(self.buf.drain(..i)),
                None => {
                    // A last byte may be the start of one
                    let keep = usize::from(self.buf.last() == Some(&FROM_EARBUDS[0]));
                    self.buf.drain(..self.buf.len() - keep);
                    return out;
                }
            }
            if self.buf.len() < HEADER {
                return out;
            }
            let length = usize::from(u16::from_le_bytes([self.buf[7], self.buf[8]]));
            if self.buf[..5] != FROM_EARBUDS || !(HEADER + 1..=MAX_PACKET).contains(&length) {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < length {
                return out;
            }
            let (bytes, sum) = (&self.buf[..length - 1], self.buf[length - 1]);
            if checksum(bytes) != sum {
                tracing::debug!("Soundcore: a packet of {length} bytes is not valid");
                self.buf.drain(..1);
                continue;
            }
            out.push(Packet { command: [bytes[5], bytes[6]], body: bytes[HEADER..].to_vec() });
            self.buf.drain(..length);
        }
    }
}

/// The setting's own read answered: one byte, 0 off
fn ldac_answer(p: &Packet) -> Option<bool> {
    match *p.body {
        [value] if p.command == LDAC_READ => Some(value != 0),
        _ => None,
    }
}

/// The model's digits in the service UUID (the last five)
fn model_digits(uuid: &str) -> Option<u32> {
    let digits = uuid.get(uuid.len().checked_sub(5)?..)?;
    u32::from_str_radix(digits, 16).ok()
}

/// The setting in the state of a model whose layout is known
fn ldac_in_state(model: Option<u32>, state: &[u8]) -> Option<bool> {
    in_state(STATE_LAYOUTS, model, state).map(|v| v != 0)
}

/// Multipoint in the state of a model whose layout is known: 1 on, 0 off
fn multipoint_in_state(model: Option<u32>, state: &[u8]) -> Option<bool> {
    match in_state(MULTIPOINT_LAYOUTS, model, state)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// The byte a layout places in the state, once the serial number confirms
/// the model
fn in_state(layouts: &[(u32, usize, usize)], model: Option<u32>, state: &[u8]) -> Option<u8> {
    let &(model, serial, at) = layouts.iter().find(|l| Some(l.0) == model)?;
    // The model's number, as the serial number starts with it
    let number = format!("{:04X}", model & 0xFFFF);
    (state.get(serial..serial + 4)? == number.as_bytes()).then_some(())?;
    state.get(at).copied()
}

/// The service UUID the records give, of the earbuds' own service
fn own_service(records: &[bt_host::SdpRecord]) -> Option<&str> {
    let prefix = SERVICES.trim_end_matches('*');
    records
        .iter()
        .flat_map(|r| &r.classes)
        .find(|c| c.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix)))
        .map(String::as_str)
}

/// Where the control channel is: the UUID of the earbuds' own service and
/// its model's digits, else the Serial Port
fn places(host: &BtHost, addr: [u8; 6]) -> (Vec<Place>, Option<u32>) {
    let mut records = None;
    for _ in 0..RECORDS_TRIES {
        match host.device_services(addr) {
            Ok(r) => {
                records = Some(r);
                break;
            }
            Err(bt_host::ServicesError::Busy) => std::thread::sleep(RECORDS_RETRY),
            Err(e) => {
                tracing::info!("Soundcore: SDP records not known ({e:?})");
                break;
            }
        }
    }
    let own = records.as_deref().and_then(own_service);
    let mut places = Vec::new();
    if let Some(uuid) = own.and_then(bt_host::parse_uuid) {
        places.push(Place::Uuid(uuid));
    }
    places.push(Place::Service(SERIAL_PORT));
    let model = own.and_then(model_digits);
    tracing::info!(
        "Soundcore: {}",
        match model {
            Some(m) => format!("their own service, model digits {m:05X}"),
            None => "no service of their own listed, trying the Serial Port".into(),
        }
    );
    (places, model)
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// The LDAC setting as read
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ldac {
    On,
    Off,
    /// The earbuds answer the state but report the setting nowhere known
    Unknown,
}

/// The control channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    packets: Packets,
    inbox: VecDeque<Packet>,
    model: Option<u32>,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let (places, model) = places(host, addr);
        let channel = Channel::open(host, addr, "Soundcore", &places)?;
        Some(Link { channel, packets: Packets::default(), inbox: VecDeque::new(), model })
    }

    /// Reads what comes until `deadline` once
    fn pump(&mut self, deadline: Instant) -> Result<(), Wait> {
        let data = match self.channel.receive(deadline) {
            Received::Data(d) => d,
            Received::Timeout => return Err(Wait::Timeout),
            Received::Closed => return Err(Wait::Closed),
        };
        for p in self.packets.feed(&data) {
            tracing::debug!("Soundcore: received {:02X?} ({} bytes)", p.command, p.body.len());
            if self.inbox.len() == MAX_INBOX {
                self.inbox.pop_front();
            }
            self.inbox.push_back(p);
        }
        Ok(())
    }

    /// Sends a packet and waits for one that `wanted` accepts; the same
    /// packet again after each wait
    fn exchange(&mut self, bytes: &[u8], wanted: impl Fn(&Packet) -> bool, waits: &[Duration]) -> Result<Packet, Wait> {
        for &wait in waits {
            if !self.channel.send(bytes.to_vec()) {
                return Err(Wait::Closed);
            }
            let deadline = Instant::now() + wait;
            loop {
                if let Some(i) = self.inbox.iter().position(&wanted) {
                    return Ok(self.inbox.remove(i).unwrap_or_else(|| unreachable!()));
                }
                match self.pump(deadline) {
                    Ok(()) => {}
                    Err(Wait::Timeout) => break,
                    Err(Wait::Closed) => return Err(Wait::Closed),
                }
            }
        }
        Err(Wait::Timeout)
    }

    /// The setting, from the state or its own read. Err: the state is not
    /// answered (not their protocol, or the channel closed).
    fn read_ldac(&mut self) -> Result<Ldac, Wait> {
        let state = match self.exchange(&packet(STATE, &[]), |p| p.command == STATE, &STATE_WAITS) {
            Ok(p) => p.body,
            Err(e) => {
                if e == Wait::Timeout {
                    tracing::info!("Soundcore: no answer to the state request");
                }
                return Err(e);
            }
        };
        if let Some(on) = ldac_in_state(self.model, &state) {
            tracing::info!("Soundcore: LDAC is {} (state of {} bytes)", on_off(on), state.len());
            return Ok(if on { Ldac::On } else { Ldac::Off });
        }
        match self.exchange(&packet(LDAC_READ, &[]), |p| ldac_answer(p).is_some(), &LDAC_READ_WAITS) {
            Ok(p) => {
                let on = ldac_answer(&p) == Some(true);
                tracing::info!("Soundcore: LDAC is {}", on_off(on));
                Ok(if on { Ldac::On } else { Ldac::Off })
            }
            Err(Wait::Timeout) => {
                tracing::info!("Soundcore: the state ({} bytes) answered, the LDAC setting not reported", state.len());
                Ok(Ldac::Unknown)
            }
            Err(Wait::Closed) => Err(Wait::Closed),
        }
    }

    /// Writes the setting. True when the earbuds took it, also when they end
    /// the link for it, or when they do not answer: a new connection tells.
    fn write_ldac(&mut self, on: bool) -> bool {
        // A change they sent before is not the answer
        self.inbox.clear();
        let wanted = |p: &Packet| p.command == LDAC_WRITE || ldac_answer(p).is_some();
        match self.exchange(&packet(LDAC_WRITE, &[u8::from(on)]), wanted, &WRITE_WAITS) {
            Ok(p) => match ldac_answer(&p) {
                Some(now) if now != on => {
                    tracing::warn!(
                        "Soundcore: the earbuds did not take LDAC {} (they report it {})",
                        on_off(on),
                        on_off(now)
                    );
                    false
                }
                _ => {
                    tracing::info!("Soundcore: LDAC set {}", on_off(on));
                    true
                }
            },
            Err(Wait::Closed) => {
                tracing::info!("Soundcore: the control channel closed at the write");
                true
            }
            Err(Wait::Timeout) => {
                tracing::info!("Soundcore: no answer to the LDAC write");
                true
            }
        }
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Asks for LDAC turned on ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = Link::open(host, addr) else { return Asked::Nothing };
    match link.read_ldac() {
        Ok(Ldac::On) => Asked::AlreadySet,
        Ok(Ldac::Off) if link.write_ldac(true) => Asked::Written(0),
        // Not read: off, since the earbuds list LDAC whenever it is on, and
        // they are asked only when they do not
        Ok(Ldac::Unknown) => {
            tracing::info!("Soundcore: LDAC taken as off, as they do not list it");
            if link.write_ldac(true) { Asked::Written(0) } else { Asked::Nothing }
        }
        Ok(Ldac::Off) | Err(_) => Asked::Nothing,
    }
}

/// Sets the value read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let before = before != 0;
    let Some(mut link) = Link::open(host, addr) else { return false };
    match link.read_ldac() {
        Ok(Ldac::On) if before => false,
        Ok(Ldac::Off) if !before => false,
        // Not read: written, it is not known to be as before
        Ok(_) => link.write_ldac(before),
        Err(_) => false,
    }
}

/// The equalizer's writes: the whole configuration, and the same with the
/// derived curve after it
const EQ_WRITE: [u8; 2] = [0x02, 0x81];
const EQ_WRITE_DRC: [u8; 2] = [0x02, 0x83];
/// The preset id of the custom curve
const EQ_CUSTOM: [u8; 2] = [0xFE, 0xFE];
/// A band's byte at 0 dB: the byte is 120 + tenths of a dB
const EQ_ZERO: i16 = 120;
/// The bands shown, low to high
const EQ_HZ: [u32; 8] = [100, 200, 400, 800, 1600, 3200, 6400, 12800];
/// The two bands a 10-band channel has beyond those, as presets carry them
const EQ_HIDDEN: [u8; 2] = [0x78, 0x00];

/// The presets, by id, as the app names them
const EQ_PRESETS: [&str; 22] = [
    "Soundcore Signature",
    "Acoustic",
    "Bass Booster",
    "Bass Reducer",
    "Classical",
    "Podcast",
    "Dance",
    "Deep",
    "Electronic",
    "Flat",
    "Hip Hop",
    "Jazz",
    "Latin",
    "Lounge",
    "Piano",
    "Pop",
    "RnB",
    "Rock",
    "Small Speakers",
    "Spoken Word",
    "Treble Booster",
    "Treble Reducer",
];

/// Each preset's curve, dB per band shown
const EQ_CURVES: [[i8; 8]; 22] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [4, 1, 2, 2, 4, 4, 4, 2],
    [4, 3, 1, 0, 0, 0, 0, 0],
    [-4, -3, -1, 0, 0, 0, 0, 0],
    [3, 3, -2, -2, 0, 2, 3, 4],
    [-3, 2, 4, 4, 3, 2, 0, -2],
    [2, -3, -1, 1, 2, 2, 1, -3],
    [2, 1, 3, 3, 2, -2, -4, -5],
    [3, 2, -2, 2, 1, 2, 3, 3],
    [-2, -2, -1, 0, 0, 0, -2, -2],
    [2, 3, -1, -1, 2, -1, 2, 3],
    [2, 2, -2, -2, 0, 2, 3, 4],
    [0, 0, -2, -2, -2, 0, 3, 5],
    [-1, 2, 4, 3, 0, -2, 2, 1],
    [0, 3, 3, 2, 4, 5, 3, 4],
    [-1, 1, 3, 3, 1, -1, -2, -3],
    [6, 2, -2, -2, 2, 3, 3, 4],
    [3, 2, -1, -1, 1, 3, 3, 3],
    [4, 3, 1, 0, -2, -3, -4, -4],
    [-3, -2, 1, 2, 2, 1, 0, -3],
    [-2, -2, -2, -1, 1, 2, 2, 4],
    [0, 0, 0, -2, -3, -4, -4, -6],
];

/// Where a model's state holds its equalizer, and how it is written
struct EqLayout {
    /// The model's digits in the service UUID
    model: u32,
    /// Where the state holds the serial number, which starts with the
    /// model's number and so confirms the layout; None: not checked
    serial: Option<usize>,
    /// Where the state holds the preset id (2 bytes), the channels after it
    at: usize,
    channels: usize,
    /// Bands per channel: the 8 shown, or 10
    bands: usize,
    /// The derived curve follows the gains ([`EQ_WRITE_DRC`])
    drc: bool,
}

const EQ_LAYOUTS: &[EqLayout] = &[
    // Life Q35 (A3027), Life Q30 (A3028), Life 2 Neo (A3033)
    EqLayout { model: 0xB3027, serial: None, at: 2, channels: 1, bands: 8, drc: false },
    EqLayout { model: 0xB3028, serial: None, at: 2, channels: 1, bands: 8, drc: false },
    EqLayout { model: 0xB3033, serial: None, at: 2, channels: 1, bands: 8, drc: false },
    // Vortex (A3031)
    EqLayout { model: 0xB3031, serial: None, at: 6, channels: 2, bands: 8, drc: false },
    // Life Dot 2 NC (A3931)
    EqLayout { model: 0xB3931, serial: None, at: 6, channels: 2, bands: 8, drc: true },
    // Q20i (A3004)
    EqLayout { model: 0xB3004, serial: Some(7), at: 23, channels: 1, bands: 10, drc: true },
];

/// An equalizer asked for: preset id, gains (tenths of a dB)
type EqAsked = ([u8; 2], [i16; 8]);

/// The equalizer as a state holds it
#[derive(Debug, Clone, PartialEq, Eq)]
struct Eq {
    preset: [u8; 2],
    /// The bands shown, tenths of a dB, of the first channel
    gains: [i16; 8],
    /// Each channel's bands beyond those shown (10-band layouts)
    hidden: Vec<[u8; 2]>,
}

impl EqLayout {
    fn of(model: Option<u32>) -> Option<&'static EqLayout> {
        EQ_LAYOUTS.iter().find(|l| Some(l.model) == model)
    }

    fn write(&self) -> [u8; 2] {
        if self.drc { EQ_WRITE_DRC } else { EQ_WRITE }
    }

    /// The equalizer in a state of this layout
    fn read(&self, state: &[u8]) -> Option<Eq> {
        if let Some(serial) = self.serial {
            let number = format!("{:04X}", self.model & 0xFFFF);
            (state.get(serial..serial + 4)? == number.as_bytes()).then_some(())?;
        }
        let bytes = state.get(self.at..self.at + 2 + self.channels * self.bands)?;
        let preset = [bytes[0], bytes[1]];
        // A preset id not known: not the layout thought
        if preset != EQ_CUSTOM && (preset[1] != 0 || usize::from(preset[0]) >= EQ_PRESETS.len()) {
            return None;
        }
        let channels: Vec<&[u8]> = bytes[2..].chunks(self.bands).collect();
        // A first channel of FF bytes: none
        if channels[0][..8].contains(&0xFF) {
            return None;
        }
        let mut gains = [0i16; 8];
        for (g, &b) in gains.iter_mut().zip(channels[0]) {
            *g = i16::from(b) - EQ_ZERO;
        }
        let hidden = channels.iter().filter(|c| c.len() == 10).map(|c| [c[8], c[9]]).collect();
        Some(Eq { preset, gains, hidden })
    }

    /// A write: `preset`, `gains` (tenths of a dB) on every channel; a
    /// 10-band channel's last two bands from `hidden`, else as presets
    /// carry them; the derived curve after it if the model takes one
    fn body(&self, preset: [u8; 2], gains: &[i16; 8], hidden: &[[u8; 2]]) -> Vec<u8> {
        let bytes = gains.map(|g| (g + EQ_ZERO).clamp(0, 254) as u8);
        let mut body = preset.to_vec();
        for c in 0..self.channels {
            body.extend(bytes);
            if self.bands == 10 {
                body.extend(hidden.get(c).copied().unwrap_or(EQ_HIDDEN));
            }
        }
        if self.drc {
            let curve = drc(gains);
            for _ in 0..self.channels {
                body.extend(curve);
                if self.bands == 10 {
                    body.extend(EQ_HIDDEN);
                }
            }
        }
        body
    }

    fn status(&self, eq: &Eq) -> ipc::EqStatus {
        ipc::EqStatus {
            presets: EQ_PRESETS.iter().map(|s| s.to_string()).collect(),
            preset: (eq.preset != EQ_CUSTOM).then_some(u32::from(eq.preset[0])),
            bands: EQ_HZ.iter().map(|&hz| ipc::EqBand { hz, min: -60, max: 60, step: 10 }).collect(),
            gains: eq.gains.to_vec(),
        }
    }
}

/// The derived curve the earbuds take after the gains: each band a mix of
/// all eight, in tenths of a dB, as a byte (120 + tenths)
fn drc(gains: &[i16; 8]) -> [u8; 8] {
    const S: f64 = 0.85;
    const L: f64 = 0.95;
    const N: f64 = -0.81 * S;
    const MIX: [[f64; 8]; 8] = [
        [1.26, -0.71 * S, 0.177, -0.0494, 0.0345, -0.0197, 0.0075, -0.00217],
        [-0.71 * S, 1.73 * L, N, 0.204, -0.068, 0.045, -0.0235, 0.0075],
        [0.177, N, 1.73 * L, N, 0.208, -0.07, 0.045, -0.0197],
        [-0.0494, 0.204, N, 1.73 * L, -0.82 * S, 0.208, -0.068, 0.0345],
        [0.0345, -0.068, 0.208, -0.82 * S, 1.73 * L, N, 0.204, -0.0494],
        [-0.0197, 0.045, -0.07, 0.208, N, 1.73 * L, N, 0.177],
        [0.0075, -0.0235, 0.045, -0.068, 0.204, N, 1.83 * L, -0.71 * S],
        [-0.00217, 0.0075, -0.0197, 0.0345, -0.0494, 0.177, -0.71 * S, 1.5],
    ];
    MIX.map(|row| {
        let tenths: f64 = row.iter().zip(gains).map(|(a, &g)| a * f64::from(g) / 10.0).sum();
        (f64::from(EQ_ZERO) + tenths.round()).clamp(0.0, 254.0) as u8
    })
}

/// A preset's curve in tenths of a dB
fn preset_gains(id: usize) -> Option<[i16; 8]> {
    Some(EQ_CURVES.get(id)?.map(|db| i16::from(db) * 10))
}

/// Noise control ([`super::Vendor::control`])
pub const CONTROL: Control =
    Control { places: control_places, protocol: |places| Box::new(Noise::new(model_of(places))) };

/// The model's digits, from their own service among the places
fn model_of(places: &[Place]) -> Option<u32> {
    places.iter().find_map(|p| match p {
        Place::Uuid(u) => model_digits(&bt_host::uuid_str(u)),
        _ => None,
    })
}

/// Where the control channel is ([`Control::places`]); their own service
/// first, which tells [`CONTROL`]'s protocol the model
fn control_places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    places(host, addr).0
}

/// The sound mode's read, and its report when it changes on the earbuds
const NOISE_READ: [u8; 2] = [0x06, 0x01];
const NOISE_WRITE: [u8; 2] = [0x06, 0x81];

/// The ambient mode, the sound mode's first byte
const AMBIENT_NC: u8 = 0x00;
const AMBIENT_TRANSPARENCY: u8 = 0x01;
const AMBIENT_NORMAL: u8 = 0x02;
/// Noise cancelling chosen by hand or adapting itself
const NC_MANUAL: u8 = 0x00;
const NC_ADAPTIVE: u8 = 0x01;

/// Where the state of a model holds its sound mode, as [`STATE_LAYOUTS`]:
/// models whose sound mode layout is not known, so only its first byte
/// (the ambient mode) is read
const SOUND_MODE_IN_STATE: &[(u32, usize, usize)] = &[
    // Liberty 5 (A3957), Sport X20 (A3968)
    (0xB3957, 16, 119),
    (0xB3968, 16, 117),
];

/// The ambient mode, the first byte of every model's sound mode
fn ambient(bytes: &[u8]) -> Option<NoiseMode> {
    match *bytes.first()? {
        AMBIENT_NC => Some(NoiseMode::NoiseCancellation),
        AMBIENT_TRANSPARENCY => Some(NoiseMode::Transparency),
        AMBIENT_NORMAL => Some(NoiseMode::Off),
        _ => None,
    }
}

/// The ambient mode in the state of a model listed in
/// [`SOUND_MODE_IN_STATE`]
fn ambient_in_state(model: Option<u32>, state: &[u8]) -> Option<NoiseMode> {
    ambient(&[in_state(SOUND_MODE_IN_STATE, model, state)?])
}

/// The writes: sent once, never again ([`WRITE_WAIT`])
fn is_write(command: [u8; 2]) -> bool {
    [NOISE_WRITE, MULTIPOINT_WRITE, EQ_WRITE, EQ_WRITE_DRC].contains(&command)
}

/// The sound mode of a model
struct Layout {
    /// The model's digits in the service UUID
    model: u32,
    /// Its length in bytes
    len: usize,
    /// Where it holds manual or adaptive noise cancelling, if it has both
    nc_mode: Option<usize>,
}

const LAYOUTS: &[Layout] = &[
    // Liberty 4 NC (A3947)
    Layout { model: 0xB3947, len: 7, nc_mode: Some(3) },
    // Liberty 3 Pro (A3952)
    Layout { model: 0xB3952, len: 6, nc_mode: Some(3) },
    // Space One (A3035)
    Layout { model: 0xB3035, len: 6, nc_mode: Some(3) },
    // Space Q45 (A3040)
    Layout { model: 0xB3040, len: 6, nc_mode: Some(3) },
    // Space 2 (D1402)
    Layout { model: 0xD1402, len: 6, nc_mode: None },
];

impl Layout {
    fn of(model: Option<u32>) -> Option<&'static Layout> {
        LAYOUTS.iter().find(|l| Some(l.model) == model)
    }

    fn modes(&self) -> Vec<NoiseMode> {
        let mut modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        if self.nc_mode.is_some() {
            modes.push(NoiseMode::Adaptive);
        }
        modes
    }

    /// The mode a sound mode of this layout holds. Only of its own length:
    /// written back, a sound mode of another length would send bytes no
    /// source has seen.
    fn mode(&self, bytes: &[u8]) -> Option<NoiseMode> {
        if bytes.len() != self.len {
            return None;
        }
        match ambient(bytes)? {
            NoiseMode::NoiseCancellation if self.nc_mode.is_some_and(|i| bytes[i] == NC_ADAPTIVE) => {
                Some(NoiseMode::Adaptive)
            }
            mode => Some(mode),
        }
    }

    /// `current` with `mode` in force, every other byte as it is
    fn with(&self, current: &[u8], mode: NoiseMode) -> Vec<u8> {
        let mut out = current.to_vec();
        out[0] = match mode {
            NoiseMode::Off => AMBIENT_NORMAL,
            NoiseMode::Transparency => AMBIENT_TRANSPARENCY,
            NoiseMode::NoiseCancellation | NoiseMode::Adaptive => AMBIENT_NC,
        };
        if let Some(i) = self.nc_mode {
            match mode {
                NoiseMode::Adaptive => out[i] = NC_ADAPTIVE,
                // Another sub-mode (by hand, or for travel) stays
                NoiseMode::NoiseCancellation if out[i] == NC_ADAPTIVE => out[i] = NC_MANUAL,
                _ => {}
            }
        }
        out
    }

    /// The next sound mode to write on the way from `current` to `mode`;
    /// None: there. A sub-mode changes only while noise cancelling is on:
    /// noise cancelling comes first, the rest as it is.
    fn next_write(&self, current: &[u8], mode: NoiseMode) -> Option<Vec<u8>> {
        let target = self.with(current, mode);
        if target == current {
            return None;
        }
        if current[0] != AMBIENT_NC && target[0] == AMBIENT_NC && target[1..] != current[1..] {
            let mut first = current.to_vec();
            first[0] = AMBIENT_NC;
            return Some(first);
        }
        Some(target)
    }
}

/// A packet sent and waited for
struct Sent {
    bytes: Vec<u8>,
    /// Times sent
    tries: usize,
    until: Instant,
}

/// The noise control and multipoint protocol on one channel ([`Protocol`])
struct Noise {
    packets: Packets,
    model: Option<u32>,
    layout: Option<&'static Layout>,
    /// The sound mode as last reported or acknowledged
    current: Option<Vec<u8>>,
    /// The mode asked for, until written in full or given up
    asked: Option<NoiseMode>,
    waiting: Option<Sent>,
    /// A report stood for the acknowledgement of the write waited for,
    /// until then: an acknowledgement of it that comes after is not the
    /// next write's
    late_ack: Option<Instant>,
    /// Not acknowledged once: read again, still offered
    missed: Vec<NoiseMode>,
    /// Not acknowledged twice: not offered again until reported
    refused: Vec<NoiseMode>,
    /// Requests sent once the one waited for is done
    queue: VecDeque<Vec<u8>>,
    /// Multipoint asked for, and whether the earbuds acknowledged it
    multipoint: Option<(bool, bool)>,
    eq_layout: Option<&'static EqLayout>,
    /// The equalizer as the state last reported it
    eq: Option<Eq>,
    /// The equalizer asked for (preset id, gains), and whether the earbuds
    /// acknowledged it
    eq_asked: Option<(EqAsked, bool)>,
    /// Some packet of Soundcore's came on the channel
    answered: bool,
    /// The state answered once
    state_seen: bool,
    /// The first reads are sent again then ([`SETTLE_AGAIN`])
    wake: Option<Instant>,
    /// Pauses taken so far
    rounds: usize,
    /// The first reads went unanswered after every pause
    settled_out: bool,
    /// The ambient mode of a model whose sound mode is not known, as last
    /// logged
    logged: Option<NoiseMode>,
}

impl Noise {
    fn new(model: Option<u32>) -> Noise {
        Noise {
            packets: Packets::default(),
            model,
            layout: Layout::of(model),
            current: None,
            asked: None,
            waiting: None,
            late_ack: None,
            missed: Vec::new(),
            refused: Vec::new(),
            queue: VecDeque::new(),
            multipoint: None,
            eq_layout: EqLayout::of(model),
            eq: None,
            eq_asked: None,
            answered: false,
            state_seen: false,
            wake: None,
            rounds: 0,
            settled_out: false,
            logged: None,
        }
    }

    /// Nothing is known to read or write on this model: no sound mode
    /// layout, no state layout
    fn nothing_known(&self) -> bool {
        self.layout.is_none() && !self.reads_state()
    }

    /// The reads that start noise control, while still unanswered
    fn first_reads(&self) -> Vec<[u8; 2]> {
        let mut reads = Vec::new();
        if self.layout.is_some() && self.current.is_none() {
            reads.push(NOISE_READ);
        }
        if self.reads_state() && !self.state_seen {
            reads.push(STATE);
        }
        reads
    }

    /// A read given up on: while the first reads are unanswered, they are
    /// sent again after a pause, a longer one each round
    fn unanswered(&mut self, now: Instant) {
        if self.first_reads().is_empty() || self.wake.is_some() || self.settled_out {
            return;
        }
        match SETTLE_AGAIN.get(self.rounds) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("Soundcore: no answer yet, reading again in {} s", pause.as_secs());
                self.wake = Some(now + pause);
            }
            None => {
                self.settled_out = true;
                if !self.answered {
                    tracing::info!("Soundcore: nothing answers on this channel");
                }
            }
        }
    }

    /// The ambient mode of a model whose sound mode is not known: logged
    /// only. Without the rest of the sound mode it is not written, and a
    /// mode shown without a choice would not be shown at all.
    fn log_ambient(&mut self, mode: Option<NoiseMode>) {
        let Some(m) = mode.filter(|_| mode != self.logged) else { return };
        tracing::info!("Soundcore: the earbuds report {m:?}; not offered, as the model's sound mode is not known");
        self.logged = mode;
    }

    /// The state answered: the equalizer, for the models whose layout is
    /// known
    fn on_eq_state(&mut self, body: &[u8], out: &mut Out) {
        let Some(eq) = self.eq_layout.and_then(|l| l.read(body).map(|eq| (l, eq))) else { return };
        let (layout, eq) = eq;
        if self.eq.is_none() {
            tracing::info!("Soundcore: equalizer reported");
        }
        if let Some((asked, true)) = self.eq_asked {
            if (eq.preset, eq.gains) == asked {
                tracing::info!("Soundcore: equalizer in force");
            } else {
                tracing::info!("Soundcore: equalizer not taken");
            }
            self.eq_asked = None;
        }
        out.status.eq = Some(layout.status(&eq));
        self.eq = Some(eq);
    }

    fn on_eq_ack(&mut self) {
        let Some(layout) = self.eq_layout else { return };
        if !self.waiting_for(layout.write()) {
            return;
        }
        self.waiting = None;
        if let Some((_, acked)) = self.eq_asked.as_mut() {
            *acked = true;
            self.queue.push_front(packet(STATE, &[]));
        }
    }

    /// Writes the equalizer: `preset` and its curve
    fn write_eq(&mut self, preset: [u8; 2], gains: [i16; 8], out: &mut Out) {
        let Some(layout) = self.eq_layout else { return };
        // The bands not shown as the state reported them: none read, none
        // written
        let Some(eq) = &self.eq else { return };
        let body = layout.body(preset, &gains, &eq.hidden);
        let write = layout.write();
        self.queue.retain(|b| b[5..7] != write);
        self.queue.push_back(packet(write, &body));
        self.eq_asked = Some(((preset, gains), false));
        self.next(out);
    }

    fn send(&mut self, bytes: Vec<u8>, out: &mut Out) {
        out.send(bytes.clone());
        let wait = if is_write([bytes[5], bytes[6]]) { WRITE_WAIT } else { STATE_WAITS[0] };
        self.waiting = Some(Sent { bytes, tries: 1, until: Instant::now() + wait });
    }

    /// Once nothing is waited for: the next step of a sound mode asked
    /// for, else the next request queued
    fn next(&mut self, out: &mut Out) {
        if self.waiting.is_none() && self.asked.is_some() {
            self.write_next(out);
        }
        if self.waiting.is_none()
            && let Some(bytes) = self.queue.pop_front()
        {
            self.send(bytes, out);
        }
    }

    fn has_multipoint(&self) -> bool {
        MULTIPOINT_LAYOUTS.iter().any(|l| Some(l.0) == self.model)
    }

    /// The state is read: for multipoint or the equalizer
    fn reads_state(&self) -> bool {
        self.has_multipoint() || self.eq_layout.is_some()
    }

    /// The state answered: multipoint, for the models whose layout is known
    fn on_state(&mut self, body: &[u8], out: &mut Out) {
        if self.waiting_for(STATE) {
            self.waiting = None;
        }
        self.state_seen = true;
        if self.layout.is_none() {
            self.log_ambient(ambient_in_state(self.model, body));
        }
        self.on_eq_state(body, out);
        let Some(on) = multipoint_in_state(self.model, body) else { return };
        if out.status.multipoint.is_none() {
            tracing::info!("Soundcore: multipoint reported ({})", on_off(on));
        }
        // Read back after the acknowledgement: the ask ends either way
        if let Some((asked, true)) = self.multipoint {
            if asked == on {
                tracing::info!("Soundcore: multipoint {} in force", on_off(on));
            } else {
                tracing::info!("Soundcore: multipoint stays {}", on_off(on));
            }
            self.multipoint = None;
        }
        out.status.multipoint = Some(on);
    }

    fn on_multipoint_ack(&mut self) {
        if !self.waiting_for(MULTIPOINT_WRITE) {
            return;
        }
        self.waiting = None;
        if let Some((_, acked)) = self.multipoint.as_mut() {
            *acked = true;
            self.queue.push_front(packet(STATE, &[]));
        }
    }

    fn waiting_for(&self, command: [u8; 2]) -> bool {
        self.waiting.as_ref().is_some_and(|w| w.bytes[5..7] == command)
    }

    fn update_modes(&self, out: &mut Out) {
        out.status.noise_modes = match (self.layout, &self.current) {
            (Some(l), Some(_)) => l.modes().into_iter().filter(|m| !self.refused.contains(m)).collect(),
            _ => Vec::new(),
        };
    }

    /// Writes the next step towards the mode asked for, or ends the ask
    fn write_next(&mut self, out: &mut Out) {
        let (Some(layout), Some(current), Some(mode)) = (self.layout, &self.current, self.asked) else { return };
        match layout.next_write(current, mode) {
            Some(bytes) => self.send(packet(NOISE_WRITE, &bytes), out),
            None => {
                tracing::info!("Soundcore: {mode:?} in force");
                self.asked = None;
                out.status.noise = layout.mode(current);
            }
        }
    }

    fn on_mode(&mut self, body: &[u8], out: &mut Out) {
        let Some(layout) = self.layout else {
            self.log_ambient(ambient(body));
            return;
        };
        if self.waiting_for(NOISE_READ) {
            self.waiting = None;
        }
        let Some(mode) = layout.mode(body) else {
            tracing::info!(
                "Soundcore: a sound mode of {} bytes not understood ({} expected, ambient mode {:?})",
                body.len(),
                layout.len,
                ambient(body)
            );
            return;
        };
        // While a write waits, a report of what it wrote, or of the mode
        // asked for, is its acknowledgement: some earbuds may report the
        // new mode instead
        if let Some(sent) = self.waiting.as_ref().filter(|w| w.bytes[5..7] == NOISE_WRITE)
            && (sent.bytes[HEADER..sent.bytes.len() - 1] == *body || self.asked == Some(mode))
        {
            tracing::info!("Soundcore: the sound mode write confirmed by a report");
            self.late_ack = Some(sent.until);
            self.waiting = None;
        }
        if self.current.is_none() {
            tracing::info!("Soundcore: sound mode reported ({mode:?})");
        }
        self.current = Some(body.to_vec());
        self.missed.retain(|m| *m != mode);
        self.refused.retain(|m| *m != mode);
        // While a write runs, the mode shown waits for its end
        if self.asked.is_none() {
            out.status.noise = Some(mode);
        }
        self.update_modes(out);
    }

    fn on_ack(&mut self) {
        // The acknowledgement of a write a report confirmed before
        if self.late_ack.take().is_some_and(|until| Instant::now() < until) {
            return;
        }
        if !self.waiting_for(NOISE_WRITE) {
            return;
        }
        let Some(sent) = self.waiting.take() else { return };
        // The body written, between the header and the checksum
        self.current = Some(sent.bytes[HEADER..sent.bytes.len() - 1].to_vec());
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "Soundcore"
    }

    /// Reads the sound mode and the state, of a model whose layout of
    /// each is known
    fn start(&mut self, out: &mut Out) {
        if self.nothing_known() {
            tracing::info!("Soundcore: nothing known to control on this model, the channel is closed");
            return;
        }
        if self.layout.is_some() {
            self.queue.push_back(packet(NOISE_READ, &[]));
        } else {
            tracing::info!("Soundcore: sound mode layout not known for this model, no noise control");
        }
        if self.reads_state() {
            self.queue.push_back(packet(STATE, &[]));
        }
        self.next(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for p in self.packets.feed(data) {
            self.answered = true;
            match p.command {
                NOISE_READ => self.on_mode(&p.body, out),
                NOISE_WRITE => self.on_ack(),
                STATE => self.on_state(&p.body, out),
                MULTIPOINT_WRITE => self.on_multipoint_ack(),
                EQ_WRITE | EQ_WRITE_DRC => self.on_eq_ack(),
                _ => {}
            }
        }
        self.next(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        self.asked = Some(mode);
        // A request running goes on; its end brings the next step
        self.next(out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let (Some(gains), Ok(id)) = (preset_gains(preset), u8::try_from(preset)) else { return };
        self.write_eq([id, 0x00], gains, out);
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Ok(gains) = <[i16; 8]>::try_from(gains) else { return };
        self.write_eq(EQ_CUSTOM, gains, out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if !self.has_multipoint() {
            return;
        }
        // A write not sent yet is replaced
        self.queue.retain(|b| b[5..7] != MULTIPOINT_WRITE);
        self.queue.push_back(packet(MULTIPOINT_WRITE, &[u8::from(on)]));
        self.multipoint = Some((on, false));
        self.next(out);
    }

    /// Nothing of Soundcore's answered the first reads through every pause,
    /// or nothing is known to control on this model: the channel is no use
    fn wrong_place(&self) -> bool {
        self.nothing_known() || (self.settled_out && !self.answered && self.waiting.is_none() && self.queue.is_empty())
    }

    fn deadline(&self) -> Option<Instant> {
        [self.waiting.as_ref().map(|w| w.until), self.wake].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        // The pause after unanswered first reads: they go again
        if self.wake.is_some_and(|t| t <= now) {
            self.wake = None;
            for command in self.first_reads() {
                let bytes = packet(command, &[]);
                if !self.queue.contains(&bytes) && self.waiting.as_ref().is_none_or(|w| w.bytes != bytes) {
                    self.queue.push_back(bytes);
                }
            }
        }
        let Some(w) = self.waiting.as_mut().filter(|w| w.until <= now) else {
            self.next(out);
            return;
        };
        let command = [w.bytes[5], w.bytes[6]];
        // A read is sent again; a write never
        if !is_write(command)
            && let Some(&wait) = STATE_WAITS.get(w.tries)
        {
            w.tries += 1;
            w.until = now + wait;
            out.send(w.bytes.clone());
            return;
        }
        self.waiting = None;
        match command {
            NOISE_WRITE => {
                if let Some(mode) = self.asked.take() {
                    let now_in = self.current.as_deref().and_then(|c| self.layout.and_then(|l| l.mode(c)));
                    if now_in == Some(mode) {
                        tracing::info!("Soundcore: {mode:?} in force");
                        out.status.noise = Some(mode);
                    } else if self.missed.contains(&mode) {
                        tracing::info!("Soundcore: {mode:?} not acknowledged again, no longer offered");
                        self.refused.push(mode);
                        self.update_modes(out);
                    } else {
                        // Not written again: read back, it stays offered
                        tracing::info!("Soundcore: {mode:?} not acknowledged, the sound mode read again");
                        self.missed.push(mode);
                        self.queue.push_front(packet(NOISE_READ, &[]));
                    }
                }
            }
            MULTIPOINT_WRITE => {
                tracing::info!("Soundcore: multipoint write not acknowledged");
                self.multipoint = None;
            }
            EQ_WRITE | EQ_WRITE_DRC => {
                tracing::info!("Soundcore: equalizer write not acknowledged");
                self.eq_asked = None;
            }
            STATE => {
                tracing::info!("Soundcore: no answer to the state request");
                if self.multipoint.is_some_and(|(_, acked)| acked) {
                    self.multipoint = None;
                }
                if self.eq_asked.is_some_and(|(_, acked)| acked) {
                    self.eq_asked = None;
                }
                self.unanswered(now);
            }
            _ => {
                tracing::info!("Soundcore: no answer to the sound mode read");
                self.unanswered(now);
            }
        }
        self.next(out);
    }

    /// The earbuds' packets only: the app's requests tell nothing the
    /// earbuds do not report themselves
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for p in self.packets.feed(data) {
            match p.command {
                // Shown only, so the ambient mode will do where the rest of
                // the sound mode is not known
                NOISE_READ => {
                    if let Some(mode) = self.layout.and_then(|l| l.mode(&p.body)).or_else(|| ambient(&p.body)) {
                        out.status.noise = Some(mode);
                    }
                }
                // A write taken: the new mode is shown once reported
                NOISE_WRITE => out.status.noise = None,
                STATE => {
                    if let Some(mode) = ambient_in_state(self.model, &p.body) {
                        out.status.noise = Some(mode);
                    }
                    if let Some(on) = multipoint_in_state(self.model, &p.body) {
                        out.status.multipoint = Some(on);
                    }
                    if let Some(l) = self.eq_layout
                        && let Some(eq) = l.read(&p.body)
                    {
                        out.status.eq = Some(l.status(&eq));
                    }
                }
                MULTIPOINT_WRITE => out.status.multipoint = None,
                // Taken in: shown again once the state reports it
                EQ_WRITE | EQ_WRITE_DRC if self.eq_layout.is_some() => out.status.eq = None,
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

    fn one(bytes: &[u8]) -> Packet {
        let got = Packets::default().feed(bytes);
        assert_eq!(got.len(), 1, "{bytes:02X?}");
        got.into_iter().next().unwrap()
    }

    #[test]
    fn requests() {
        assert_eq!(packet(STATE, &[]), hex("08 ee 00 00 00 01 01 0a 00 02"));
        assert_eq!(packet([0x01, 0x03], &[]), hex("08 ee 00 00 00 01 03 0a 00 04"));
        assert_eq!(packet([0x01, 0x05], &[]), hex("08 ee 00 00 00 01 05 0a 00 06"));
        assert_eq!(packet(LDAC_READ, &[]), hex("08 ee 00 00 00 01 7f 0a 00 80"));
        assert_eq!(packet(LDAC_WRITE, &[1]), hex("08 ee 00 00 00 01 ff 0b 00 01 02"));
        assert_eq!(packet(LDAC_WRITE, &[0]), hex("08 ee 00 00 00 01 ff 0b 00 00 01"));
        assert_eq!(packet([0x06, 0x81], &hex("02 00 01 00")), hex("08 ee 00 00 00 06 81 0e 00 02 00 01 00 8e"));
    }

    #[test]
    fn answers() {
        let ack = one(&hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(ack, Packet { command: LDAC_WRITE, body: vec![] });
        assert_eq!(ldac_answer(&ack), None);
        let on = one(&hex("09 ff 00 00 01 01 7f 0b 00 01 95"));
        assert_eq!(ldac_answer(&on), Some(true));
        assert_eq!(ldac_answer(&Packet { command: LDAC_READ, body: vec![0] }), Some(false));
        // Another command's byte, or more than one
        assert_eq!(ldac_answer(&Packet { command: [0x01, 0x11], body: vec![1] }), None);
        assert_eq!(ldac_answer(&Packet { command: LDAC_READ, body: vec![1, 0] }), None);
        let battery = one(&hex("09 ff 00 00 01 01 03 0c 00 03 04 20"));
        assert_eq!(battery, Packet { command: [0x01, 0x03], body: vec![3, 4] });
        let mode = one(&hex("09 ff 00 00 01 06 01 0e 00 02 02 01 00 23"));
        assert_eq!(mode.body, hex("02 02 01 00"));
        // Two firmware versions and a serial number
        let mut versions = hex("09 ff 00 00 01 01 05 24 00");
        versions.extend(b"12.3423.450123456789ABCDEF");
        versions.push(0xC9);
        assert_eq!(one(&versions).body, b"12.3423.450123456789ABCDEF");
    }

    #[test]
    fn packets_in_pieces_together_and_after_noise() {
        let mut stream = hex("00 09 13 09");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        stream.extend(hex("09 ff 00 00 01 01 7f 0b 00 01 95"));
        for size in 1..stream.len() {
            let mut packets = Packets::default();
            let got: Vec<_> = stream.chunks(size).flat_map(|c| packets.feed(c)).collect();
            assert_eq!(got.len(), 2, "pieces of {size}");
            assert_eq!(got[1].command, LDAC_READ);
        }
    }

    #[test]
    fn broken_packets_are_skipped() {
        // A wrong checksum, a length too short, the host's direction
        assert!(Packets::default().feed(&hex("09 ff 00 00 01 01 ff 0a 00 14")).is_empty());
        assert!(Packets::default().feed(&hex("09 ff 00 00 01 01 ff 05 00 13")).is_empty());
        assert!(Packets::default().feed(&hex("08 ee 00 00 00 01 7f 0a 00 80")).is_empty());
        // The next one counts
        let mut stream = hex("09 ff 00 00 01 01 ff 0a 00 14");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(Packets::default().feed(&stream), [Packet { command: LDAC_WRITE, body: vec![] }]);
        // A length beyond what is accepted does not hold back what follows
        let mut stream = hex("09 ff 00 00 01 01 01 ff ff");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(Packets::default().feed(&stream).len(), 1);
    }

    #[test]
    fn the_service_and_the_model() {
        let record = |class: &str| bt_host::SdpRecord { classes: vec![class.into()], ..Default::default() };
        let records = [record(SERIAL_PORT), record("0cf12d31-fac3-4553-bd80-d6832e7b3035")];
        let own = own_service(&records).unwrap();
        assert_eq!(own, "0cf12d31-fac3-4553-bd80-d6832e7b3035");
        assert_eq!(model_digits(own), Some(0xB3035));
        assert_eq!(own_service(&records[..1]), None);
        assert!(bt_host::parse_uuid(own).is_some());
    }

    #[test]
    fn ldac_in_a_known_state_layout() {
        let mut state = vec![0u8; 82];
        state[0] = 4;
        state[1] = 0xFF;
        state[2..7].copy_from_slice(b"01.23");
        state[7..23].copy_from_slice(b"3035ABCDEF012345");
        state[80] = 1;
        assert_eq!(ldac_in_state(Some(0xB3035), &state), Some(true));
        state[80] = 0;
        assert_eq!(ldac_in_state(Some(0xB3035), &state), Some(false));
        // Another model, none known, a serial of another model, cut short
        assert_eq!(ldac_in_state(Some(0xB3947), &state), None);
        assert_eq!(ldac_in_state(None, &state), None);
        let mut other = state.clone();
        other[7..11].copy_from_slice(b"3947");
        assert_eq!(ldac_in_state(Some(0xB3035), &other), None);
        assert_eq!(ldac_in_state(Some(0xB3035), &state[..80]), None);
    }

    #[test]
    fn sound_mode_packets() {
        let normal = hex("02 50 01 00 01 01 03");
        assert_eq!(packet(NOISE_WRITE, &normal), hex("08 ee 00 00 00 06 81 11 00 02 50 01 00 01 01 03 e6"));
        assert_eq!(
            packet(NOISE_WRITE, &hex("00 30 01 00 01 01 03")),
            hex("08 ee 00 00 00 06 81 11 00 00 30 01 00 01 01 03 c4")
        );
        assert_eq!(packet(NOISE_READ, &[]), hex("08 ee 00 00 00 06 01 0a 00 07"));
        assert_eq!(one(&hex("09 ff 00 00 01 06 81 0a 00 9a")), Packet { command: NOISE_WRITE, body: vec![] });
    }

    #[test]
    fn layouts() {
        let l4 = Layout::of(Some(0xB3947)).unwrap();
        assert_eq!(l4.modes().len(), 4);
        assert_eq!(l4.mode(&hex("02 50 01 00 01 01 03")), Some(NoiseMode::Off));
        assert_eq!(l4.mode(&hex("00 30 01 00 01 01 03")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(l4.mode(&hex("00 30 01 01 01 01 03")), Some(NoiseMode::Adaptive));
        assert_eq!(l4.mode(&hex("00 30 01 02 01 01 03")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(l4.mode(&hex("01 30 01 00 01 01 03")), Some(NoiseMode::Transparency));
        // Another length, an ambient mode not known
        assert_eq!(l4.mode(&hex("02 50 01 00 01 01")), None);
        assert_eq!(l4.mode(&hex("05 50 01 00 01 01 03")), None);
        // Normal to adaptive: noise cancelling first, then the sub-mode
        let normal = hex("02 50 01 00 01 01 03");
        let first = l4.next_write(&normal, NoiseMode::Adaptive).unwrap();
        assert_eq!(first, hex("00 50 01 00 01 01 03"));
        assert_eq!(l4.next_write(&first, NoiseMode::Adaptive), Some(hex("00 50 01 01 01 01 03")));
        assert_eq!(l4.next_write(&normal, NoiseMode::NoiseCancellation), Some(first.clone()));
        assert_eq!(l4.next_write(&first, NoiseMode::NoiseCancellation), None);
        // Adaptive to noise cancelling by hand, and to transparency
        let adaptive = hex("00 50 01 01 01 01 03");
        assert_eq!(l4.next_write(&adaptive, NoiseMode::NoiseCancellation), Some(hex("00 50 01 00 01 01 03")));
        assert_eq!(l4.next_write(&adaptive, NoiseMode::Transparency), Some(hex("01 50 01 01 01 01 03")));
        // Space 2: the ambient mode only
        let space2 = Layout::of(Some(0xD1402)).unwrap();
        assert_eq!(space2.modes().len(), 3);
        assert_eq!(space2.mode(&hex("01 5f ff 00 00 01")), Some(NoiseMode::Transparency));
        assert_eq!(space2.mode(&hex("00 3f ff 00 00 01")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(space2.next_write(&hex("01 5f ff 00 00 01"), NoiseMode::Off), Some(hex("02 5f ff 00 00 01")));
        assert!(Layout::of(Some(0xB3936)).is_none());
        assert!(Layout::of(None).is_none());
    }

    fn report(body: &str) -> Vec<u8> {
        let mut p = packet(NOISE_READ, &hex(body));
        p[..5].copy_from_slice(&FROM_EARBUDS);
        let last = p.len() - 1;
        p[last] = checksum(&p[..last]);
        p
    }

    const ACK: &str = "09 ff 00 00 01 06 81 0a 00 9a";

    #[test]
    fn a_mode_is_written_step_by_step() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        // The answer in pieces, after a battery report
        let mut stream = hex("09 ff 00 00 01 01 03 0c 00 03 04 20");
        stream.extend(report("02 50 01 00 01 01 03"));
        for piece in stream.chunks(4) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.noise_modes.len(), 4);
        assert_eq!(p.deadline(), None);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 50 01 00 01 01 03"))]);
        p.received(&hex(ACK), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 50 01 01 01 01 03"))]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.received(&hex(ACK), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        // Changed on the earbuds
        p.received(&report("01 50 01 01 01 01 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn a_write_never_acknowledged_goes_on_the_second_time() {
        let mut p = Noise::new(Some(0xD1402));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&report("00 3f ff 00 00 01"), &mut out);
        out.take_sent();
        let write = packet(NOISE_WRITE, &hex("01 3f ff 00 00 01"));
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        // Sent once, then the sound mode read back: still offered
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        p.received(&report("00 3f ff 00 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 3);
        // Again not acknowledged: no longer offered
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [write]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        // Reported, offered again
        p.received(&report("01 3f ff 00 00 01"), &mut out);
        assert_eq!(out.status.noise_modes.len(), 3);
        assert!(!p.wrong_place());
    }

    #[test]
    fn a_report_of_the_mode_written_is_its_acknowledgement() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&report("02 50 01 00 01 01 03"), &mut out);
        out.take_sent();
        // Normal to adaptive: each step confirmed by a report alone
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 50 01 00 01 01 03"))]);
        p.received(&report("00 50 01 00 01 01 03"), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 50 01 01 01 01 03"))]);
        // The first step's acknowledgement, late: not the second's
        p.received(&hex(ACK), &mut out);
        assert!(p.waiting_for(NOISE_WRITE));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.received(&report("00 50 01 01 01 01 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
        // Another mode reported while a write waits: not its answer
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("01 50 01 01 01 01 03"))]);
        p.received(&report("02 50 01 01 01 01 03"), &mut out);
        assert!(p.waiting_for(NOISE_WRITE));
        p.received(&report("01 50 01 01 01 01 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes.len(), 4);
    }

    #[test]
    fn nothing_offered_without_a_known_layout_or_a_report() {
        // A model not known, or none: nothing asked, a report ignored, the
        // channel is no use
        for model in [Some(0xB3936), None] {
            let mut p = Noise::new(model);
            let mut out = Out::default();
            p.start(&mut out);
            assert!(p.wrong_place());
            p.received(&report("00 30 01 00 01 01 03"), &mut out);
            assert!(out.take_sent().is_empty());
            assert_eq!(out.status, ipc::BudsStatus::default());
        }
        // No answer to the reads: nothing offered, until a report comes
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.start(&mut out);
        assert!(!p.wrong_place());
        while let Some(at) = p.deadline() {
            assert!(!p.wrong_place());
            p.timer(at, &mut out);
        }
        // The sound mode read, then the state (multipoint): three tries
        // each, first and after every pause
        let sent = out.take_sent();
        assert_eq!(sent.len(), 6 * (SETTLE_AGAIN.len() + 1));
        assert_eq!(sent[3], packet(STATE, &[]));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.multipoint, None);
        assert!(p.wrong_place());
        // A report of another length is not understood
        p.received(&report("00 30 01 00 01 01 03"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        p.received(&report("00 30 00 01 00 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert_eq!(out.status.noise_modes.len(), 4);
    }

    #[test]
    fn the_first_reads_go_again_after_pauses() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        let mut sent = out.take_sent();
        // Three tries, then a pause of 3 s, then the read again
        for _ in 0..3 {
            p.timer(p.deadline().unwrap(), &mut out);
        }
        let paused = p.deadline().unwrap();
        assert_eq!(p.wake, Some(paused));
        p.timer(paused, &mut out);
        sent.extend(out.take_sent());
        assert_eq!(sent, vec![packet(NOISE_READ, &[]); 4]);
        // Answered in the second round: offered, nothing read again
        p.received(&report("02 50 01 00 01 01 03"), &mut out);
        assert_eq!(out.status.noise_modes.len(), 4);
        assert_eq!(p.deadline(), None);
        assert!(!p.wrong_place());
        // Anything of Soundcore's that answered keeps the channel, though
        // the reads never are
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 ff 00 00 01 01 03 0c 00 03 04 20"), &mut out);
        let mut pauses = Vec::new();
        while let Some(at) = p.deadline() {
            let before = p.wake;
            p.timer(at, &mut out);
            if let Some(wake) = p.wake.filter(|_| before.is_none()) {
                pauses.push(wake - at);
            }
        }
        assert_eq!(out.take_sent().len(), 3 * (SETTLE_AGAIN.len() + 1));
        assert!(!p.wrong_place());
        // Bounded: a longer pause each round, then no more
        assert_eq!(pauses, SETTLE_AGAIN);
        assert!(p.settled_out);
    }

    #[test]
    fn an_unknown_sound_mode_is_logged_only() {
        // Sport X20: multipoint from the state, the ambient mode there too,
        // nothing offered
        let mut state = newer_state(b"3968", 126, 1);
        state[117] = AMBIENT_TRANSPARENCY;
        assert_eq!(ambient_in_state(Some(0xB3968), &state), Some(NoiseMode::Transparency));
        assert_eq!(ambient_in_state(Some(0xB3957), &state), None);
        let mut p = Noise::new(Some(0xB3968));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state), &mut out);
        assert_eq!(p.logged, Some(NoiseMode::Transparency));
        p.received(&report("00 30 01 00 01 01 03"), &mut out);
        assert_eq!(p.logged, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.status.noise, None);
        assert!(out.status.noise_modes.is_empty());
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(!p.wrong_place());
        // Liberty 5: the sound mode at its own place
        let mut state = newer_state(b"3957", 130, 0);
        state[119] = AMBIENT_NC;
        assert_eq!(ambient_in_state(Some(0xB3957), &state), Some(NoiseMode::NoiseCancellation));
        // A known model's sound mode of another length: not taken, not
        // written
        let mut p = Noise::new(Some(0xB3952));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&report("01 50 01 00 01 01 03"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
    }

    #[test]
    fn another_apps_traffic_is_watched() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        // The app's requests, in pieces, between pieces of the earbuds'
        // answers: neither direction disturbs the other
        let app = [packet([0x01, 0x03], &[]), packet(NOISE_READ, &[])].concat();
        let earbuds = [hex("09 ff 00 00 01 01 03 0c 00 03 04 20"), report("01 50 01 00 01 01 03")].concat();
        let mut pieces = earbuds.chunks(3);
        for a in app.chunks(4) {
            p.observe(a, false, &mut out);
            if let Some(e) = pieces.next() {
                p.observe(e, true, &mut out);
            }
        }
        for e in pieces {
            p.observe(e, true, &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // The app's write alone changes nothing; its acknowledgement leaves
        // the mode unknown, the report brings it
        p.observe(&packet(NOISE_WRITE, &hex("00 50 01 01 01 01 03")), false, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.observe(&hex(ACK), true, &mut out);
        assert_eq!(out.status.noise, None);
        p.observe(&report("00 50 01 01 01 01 03"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        // Changed on the earbuds
        p.observe(&report("02 50 01 01 01 01 03"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        // The older layout's report of the sheet, to Space 2
        let mut p = Noise::new(Some(0xD1402));
        p.observe(&report("00 3f ff 00 00 01"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn watching_ignores_what_it_cannot_place() {
        // A model whose layout is not known, or none: the ambient mode only
        for model in [Some(0xB3936), None] {
            let mut p = Noise::new(model);
            let mut out = Out::default();
            p.observe(&hex("09 ff 00 00 01 06 01 0e 00 02 02 01 00 23"), true, &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::Off));
            p.observe(&report("00 30 01 01 01 01 03"), true, &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
            p.observe(&report("07 30 01 00 01 01 03"), true, &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
            assert!(out.status.noise_modes.is_empty() && out.status.multipoint.is_none());
        }
        // A Sport X20's state: its ambient mode
        let mut p = Noise::new(Some(0xB3968));
        let mut out = Out::default();
        let mut state = newer_state(b"3968", 126, 0);
        state[117] = AMBIENT_NORMAL;
        p.observe(&from_earbuds(STATE, &state), true, &mut out);
        assert_eq!((out.status.noise, out.status.multipoint), (Some(NoiseMode::Off), Some(false)));
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.observe(&report("00 30 01 00 01 01 03"), true, &mut out);
        let before = out.status.clone();
        // A report as the app's, an ambient mode not known, a wrong
        // checksum, another command, garbage
        p.observe(&packet(NOISE_READ, &hex("01 30 01 00 01 01 03")), false, &mut out);
        p.observe(&report("07 30 01 00 01 01 03"), true, &mut out);
        let mut bad = report("01 30 01 00 01 01 03");
        *bad.last_mut().unwrap() ^= 1;
        p.observe(&bad, true, &mut out);
        p.observe(&hex("09 ff 00 00 01 01 7f 0b 00 01 95"), true, &mut out);
        p.observe(&(0..=255u8).collect::<Vec<_>>(), true, &mut out);
        assert_eq!(out.status, before);
    }

    /// A packet as the earbuds send it
    fn from_earbuds(command: [u8; 2], body: &[u8]) -> Vec<u8> {
        let mut p = packet(command, body);
        p[..5].copy_from_slice(&FROM_EARBUDS);
        let last = p.len() - 1;
        p[last] = checksum(&p[..last]);
        p
    }

    /// A Space One state with multipoint as given
    fn space_one_state(multipoint: u8) -> Vec<u8> {
        let mut state = vec![0u8; 90];
        state[0] = 4;
        state[1] = 0xFF;
        state[2..7].copy_from_slice(b"01.23");
        state[7..23].copy_from_slice(b"3035ABCDEF012345");
        state[80] = 1;
        state[81] = multipoint;
        state
    }

    #[test]
    fn multipoint_packets_and_state() {
        assert_eq!(packet(MULTIPOINT_WRITE, &[1]), hex("08 ee 00 00 00 0b 84 0b 00 01 91"));
        assert_eq!(packet(MULTIPOINT_WRITE, &[0]), hex("08 ee 00 00 00 0b 84 0b 00 00 90"));
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(1)), Some(true));
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(0)), Some(false));
        // A value not known, another model, a serial of another model, cut
        // short
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(2)), None);
        assert_eq!(multipoint_in_state(Some(0xB3947), &space_one_state(1)), None);
        let mut other = space_one_state(1);
        other[7..11].copy_from_slice(b"3947");
        assert_eq!(multipoint_in_state(Some(0xB3035), &other), None);
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(1)[..81]), None);
        // The LDAC setting next to it is read as before
        assert_eq!(ldac_in_state(Some(0xB3035), &space_one_state(0)), Some(true));
    }

    /// Space One started: sound mode normal, multipoint off
    fn space_one() -> (Noise, Out) {
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        p.received(&report("02 50 02 00 01 03"), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        // The state in pieces
        for piece in from_earbuds(STATE, &space_one_state(0)).chunks(7) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        (p, out)
    }

    #[test]
    fn multipoint_is_written_and_read_back() {
        let (mut p, mut out) = space_one();
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[1])]);
        // A state before the acknowledgement does not end the ask
        p.received(&from_earbuds(STATE, &space_one_state(0)), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        assert_eq!(out.status.multipoint, Some(false));
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(p.deadline(), None);
        // Not taken: the read-back shows it as it is
        p.set_multipoint(false, &mut out);
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(p.multipoint.is_none());
        // A sound mode asked for while the write runs follows it
        out.take_sent();
        p.set_multipoint(false, &mut out);
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[0])]);
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("01 50 02 00 01 03"))]);
        p.received(&from_earbuds(NOISE_WRITE, &[]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &space_one_state(0)), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn multipoint_never_acknowledged() {
        let (mut p, mut out) = space_one();
        p.set_multipoint(true, &mut out);
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
        }
        // Sent once, never again
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[1])]);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(p.multipoint.is_none());
    }

    #[test]
    fn multipoint_only_for_a_known_state_layout() {
        // Liberty 4 NC: the state is not read, a state answer is ignored,
        // nothing written
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        p.received(&report("02 50 01 00 01 01 03"), &mut out);
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert_eq!(out.status.multipoint, None);
        p.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_multipoint_is_watched() {
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.observe(&packet(STATE, &[]), false, &mut out);
        p.observe(&from_earbuds(STATE, &space_one_state(1)), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // The app's write alone changes nothing; the acknowledgement leaves
        // it unknown, the state brings it
        p.observe(&packet(MULTIPOINT_WRITE, &[0]), false, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        p.observe(&from_earbuds(MULTIPOINT_WRITE, &[]), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        p.observe(&from_earbuds(STATE, &space_one_state(0)), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // A value not known: left as it is; another model: not read
        p.observe(&from_earbuds(STATE, &space_one_state(5)), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.observe(&from_earbuds(STATE, &space_one_state(1)), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        assert!(out.take_sent().is_empty());
    }

    /// A layout for the sheet's examples, which name no model
    const fn test_layout(channels: usize, bands: usize, drc: bool) -> EqLayout {
        EqLayout { model: 0, serial: None, at: 0, channels, bands, drc }
    }

    #[test]
    fn equalizer_packets() {
        let one = test_layout(1, 8, false);
        let custom = [-60, 60, 23, 40, 22, 60, -4, 16];
        assert_eq!(
            packet(one.write(), &one.body(EQ_CUSTOM, &custom, &[])),
            hex("08 ee 00 00 00 02 81 14 00 fe fe 3c b4 8f a0 8e b4 74 88 e6")
        );
        assert_eq!(
            packet(one.write(), &one.body([0, 0], &preset_gains(0).unwrap(), &[])),
            hex("08 ee 00 00 00 02 81 14 00 00 00 78 78 78 78 78 78 78 78 4d")
        );
        assert_eq!(
            packet(one.write(), &one.body([0x15, 0], &preset_gains(0x15).unwrap(), &[])),
            hex("08 ee 00 00 00 02 81 14 00 15 00 78 78 78 64 5a 50 50 3c a4")
        );
        let two = test_layout(2, 8, false);
        assert_eq!(
            packet(two.write(), &two.body([0x15, 0], &preset_gains(0x15).unwrap(), &[])),
            hex("08 ee 00 00 00 02 81 1c 00 15 00 78 78 78 64 5a 50 50 3c 78 78 78 64 5a 50 50 3c ae")
        );
        // With the derived curve
        let drc_one = test_layout(1, 8, true);
        assert_eq!(
            packet(drc_one.write(), &drc_one.body(EQ_CUSTOM, &[-60, 60, 23, 120, 22, -120, -4, 16], &[])),
            hex("08 ee 00 00 00 02 83 1c 00 fe fe 3c b4 8f f0 8e 00 74 88 6d 86 70 88 7b 66 7e 79 4f")
        );
        assert_eq!(drc(&[120; 8]), [130, 126, 127, 127, 127, 127, 127, 133]);
        assert_eq!(drc(&[0; 8]), [120; 8]);
        // The presets' curves: Bass Booster as earbuds reported it
        assert_eq!(preset_gains(2).unwrap().map(|g| (g + EQ_ZERO) as u8), hex("a0 96 82 78 78 78 78 78")[..]);
        assert_eq!(preset_gains(22), None);
        assert_eq!(EQ_PRESETS[0x0A], "Hip Hop");
    }

    /// A Q20i (A3004) state: the serial number, then the equalizer
    fn q20i_state(preset: [u8; 2], gains: &[u8; 8], hidden: [u8; 2]) -> Vec<u8> {
        let mut state = vec![0u8; 40];
        state[0] = 4;
        state[1] = 0xFF;
        state[2..7].copy_from_slice(b"01.23");
        state[7..23].copy_from_slice(b"3004ABCDEF012345");
        state[23..25].copy_from_slice(&preset);
        state[25..33].copy_from_slice(gains);
        state[33..35].copy_from_slice(&hidden);
        state
    }

    #[test]
    fn equalizer_in_the_state() {
        let q20i = EqLayout::of(Some(0xB3004)).unwrap();
        let bass = hex("a0 96 82 78 78 78 78 78").try_into().unwrap();
        let eq = q20i.read(&q20i_state([0x02, 0x00], &bass, [0x78, 0x00])).unwrap();
        assert_eq!(eq, Eq { preset: [2, 0], gains: [40, 30, 10, 0, 0, 0, 0, 0], hidden: vec![[0x78, 0x00]] });
        let status = q20i.status(&eq);
        assert_eq!((status.preset, status.presets[2].as_str()), (Some(2), "Bass Booster"));
        assert_eq!(status.bands.len(), 8);
        assert_eq!(status.bands[7], ipc::EqBand { hz: 12800, min: -60, max: 60, step: 10 });
        assert_eq!(status.gains, [40, 30, 10, 0, 0, 0, 0, 0]);
        // The custom curve: no preset
        let custom = q20i.read(&q20i_state(EQ_CUSTOM, &[0x78; 8], [0x78, 0x78])).unwrap();
        assert_eq!(q20i.status(&custom).preset, None);
        // A serial of another model, a preset id not known, no first
        // channel, cut short: not read
        let mut other = q20i_state([0, 0], &[0x78; 8], [0x78, 0x00]);
        other[7..11].copy_from_slice(b"3035");
        assert_eq!(q20i.read(&other), None);
        assert_eq!(q20i.read(&q20i_state([0x16, 0], &[0x78; 8], [0x78, 0])), None);
        assert_eq!(q20i.read(&q20i_state([0x01, 0x01], &[0x78; 8], [0x78, 0])), None);
        assert_eq!(q20i.read(&q20i_state([0, 0], &[0xFF; 8], [0xFF, 0xFF])), None);
        assert_eq!(q20i.read(&q20i_state([0, 0], &[0x78; 8], [0x78, 0])[..34]), None);
        // The write: the hidden bands as reported, the derived curve after
        let body = q20i.body(EQ_CUSTOM, &[10; 8], &custom.hidden);
        let mut want = hex("fe fe 82 82 82 82 82 82 82 82 78 78");
        want.extend(drc(&[10; 8]));
        want.extend(EQ_HIDDEN);
        assert_eq!(body, want);
        // Two channels, a Vortex (A3031): both the same, no derived curve
        let vortex = EqLayout::of(Some(0xB3031)).unwrap();
        let mut state = vec![0u8; 22];
        state[6..8].copy_from_slice(&[0x15, 0x00]);
        state[8..24 - 2].copy_from_slice(&hex("78 78 78 64 5a 50 50 3c 78 78 78 64 5a 50"));
        assert_eq!(vortex.read(&state), None);
        state.extend(hex("50 3c"));
        assert_eq!(vortex.read(&state).unwrap().gains, preset_gains(0x15).unwrap());
        assert_eq!(vortex.write(), EQ_WRITE);
        assert!(EqLayout::of(Some(0xB3947)).is_none());
    }

    /// Q20i started: no sound mode known, the state answered
    fn q20i() -> (Noise, Out) {
        let mut p = Noise::new(Some(0xB3004));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        for piece in from_earbuds(STATE, &q20i_state([0, 0], &[0x78; 8], [0x78, 0x00])).chunks(5) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.multipoint, None);
        assert_eq!(p.deadline(), None);
        (p, out)
    }

    #[test]
    fn equalizer_written_and_read_back() {
        let (mut p, mut out) = q20i();
        let q20i = EqLayout::of(Some(0xB3004)).unwrap();
        // Bass Booster: its id and its curve
        p.set_eq_preset(2, &mut out);
        let gains = preset_gains(2).unwrap();
        assert_eq!(out.take_sent(), [packet(EQ_WRITE_DRC, &q20i.body([2, 0], &gains, &[[0x78, 0x00]]))]);
        p.received(&from_earbuds(EQ_WRITE_DRC, &[]), &mut out);
        // Shown once the state is read again
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        let bass = gains.map(|g| (g + EQ_ZERO) as u8);
        p.received(&from_earbuds(STATE, &q20i_state([2, 0], &bass, [0x78, 0x00])), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert_eq!(out.status.eq.as_ref().unwrap().gains, gains);
        assert!(p.eq_asked.is_none());
        // Custom bands, ignored by the earbuds: the state shows them as
        // they are
        p.set_eq_gains(&[60, 0, 0, 0, 0, 0, 0, -60], &mut out);
        let sent = out.take_sent();
        assert_eq!(sent[0][5..9], [0x02, 0x83, 0x20, 0x00]);
        assert_eq!(sent[0][9..11], EQ_CUSTOM);
        p.received(&from_earbuds(EQ_WRITE_DRC, &[]), &mut out);
        p.received(&from_earbuds(STATE, &q20i_state([2, 0], &bass, [0x78, 0x00])), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert!(p.eq_asked.is_none());
        assert_eq!(p.deadline(), None);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        // Not one gain per band, a preset not offered: nothing sent
        p.set_eq_gains(&[0; 7], &mut out);
        p.set_eq_preset(22, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn equalizer_never_acknowledged() {
        let (mut p, mut out) = q20i();
        p.set_eq_preset(1, &mut out);
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
        }
        // Sent once, never again
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1);
        assert!(sent.iter().all(|s| s[5..7] == EQ_WRITE_DRC));
        assert!(p.eq_asked.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn equalizer_only_for_a_known_layout() {
        // Liberty 4 NC: its write carries HearID data, not offered
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&from_earbuds(STATE, &q20i_state([0, 0], &[0x78; 8], [0x78, 0])), &mut out);
        assert_eq!(out.status.eq, None);
        p.set_eq_preset(1, &mut out);
        p.set_eq_gains(&[0; 8], &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        // A Q20i whose state is not read yet: nothing written
        let mut p = Noise::new(Some(0xB3004));
        let mut out = Out::default();
        p.set_eq_preset(1, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_equalizer_is_watched() {
        let mut p = Noise::new(Some(0xB3004));
        let mut out = Out::default();
        p.observe(&from_earbuds(STATE, &q20i_state([0x15, 0], &[0x78; 8], [0x78, 0])), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0x15));
        // The app's write alone changes nothing; the acknowledgement leaves
        // it unknown, the state brings it
        p.observe(&packet(EQ_WRITE_DRC, &hex("fe fe 78 78 78 78 78 78 78 78 78 00")), false, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0x15));
        p.observe(&from_earbuds(EQ_WRITE_DRC, &[]), true, &mut out);
        assert_eq!(out.status.eq, None);
        p.observe(&from_earbuds(STATE, &q20i_state(EQ_CUSTOM, &[0x82; 8], [0x78, 0])), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [10; 8]);
        assert!(out.take_sent().is_empty());
    }

    /// A Liberty 5 or Sport X20 state: the serial number where Liberty 4
    /// earbuds have it, multipoint at `at`
    fn newer_state(number: &[u8; 4], at: usize, multipoint: u8) -> Vec<u8> {
        let mut state = vec![0u8; 143];
        state[16..20].copy_from_slice(number);
        state[at] = multipoint;
        state
    }

    #[test]
    fn multipoint_of_newer_models() {
        assert_eq!(multipoint_in_state(Some(0xB3957), &newer_state(b"3957", 130, 1)), Some(true));
        assert_eq!(multipoint_in_state(Some(0xB3968), &newer_state(b"3968", 126, 0)), Some(false));
        assert_eq!(multipoint_in_state(Some(0xB3968), &newer_state(b"3957", 126, 1)), None);
        // Read at the start, without noise control
        let mut p = Noise::new(Some(0xB3968));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &newer_state(b"3968", 126, 1)), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
    }
}

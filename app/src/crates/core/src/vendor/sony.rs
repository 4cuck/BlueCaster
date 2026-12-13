//! Sony headphones list LDAC only while their connection mode gives priority
//! to sound quality; the other modes (stable connection, low latency) leave
//! them with AAC and SBC. Sony's app sets that mode over the headphones' own
//! control service. A profile that asks for LDAC of such headphones sets it
//! the same way ([`super::CodecSwitch`]); headphones that had another mode get
//! it back when no LDAC came of it.
//!
//! The protocol as SonyHeadphonesClient (mos9527's, MIT, THIRD_PARTY_LICENSES.md)
//! documents it. A frame is `3E | type | sequence | length (4 bytes, big
//! endian) | payload | checksum | 3C`. Between the markers, 3C, 3D and 3E go
//! out as 3D followed by the byte AND EF; the checksum is the 8-bit sum of
//! the bytes from the type to the end of the payload, before escaping. Each
//! command frame is answered by an ACK frame (type 01, no payload, the other
//! sequence bit), and a side sends its next command only once the last one
//! was acknowledged. A payload starts with a command id and a sub-type.
//!
//! Two generations, the first (WH-1000XM4 and older) and the second (XM5 and
//! newer), are told apart by the length of the answer to the protocol
//! request, never by the model. Which connection mode setting the headphones
//! have comes from the functions they list. A change of the mode may make
//! them ask, with an alert, before they drop the link for it: only that
//! question is answered. Their multipoint switch is never written: which of
//! their general settings it is cannot be told reliably (the hint tells the
//! user instead).
//!
//! While a stream runs, the same channel carries noise control ([`CONTROL`]):
//! noise cancelling, ambient sound or both off, and each bud's and the
//! case's battery. Which noise control setting the headphones have, and so
//! the modes offered, comes from the functions they list and the setting's
//! bytes they report; a mode is shown once they notify it or a read-back
//! reports it. Their noise adaptation and ambient level are written back as
//! read.
//!
//! While another app controls the headphones ([`control::Protocol::observe`]),
//! only what they send it is read: their answers to its protocol request and
//! function list give the generation and the noise control setting, and the
//! setting's answers and notifications the mode. The app's own frames are
//! not needed, as each answer names its setting.
//!
//! Not tried with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudBattery, BudsStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{self, Control, Out};
use super::{Asked, CodecSwitch};

/// The control service of the second generation, tried first
pub const SERVICE_V2: &str = "956c7b26-d49a-4ba8-b03f-b17d393cb6e2";
/// The control service of the first generation
pub const SERVICE_V1: &str = "96cc203e-5068-46ad-b32d-e316f5e069ba";
const PLACES: [Place; 2] = [Place::Service(SERVICE_V2), Place::Service(SERVICE_V1)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const START: u8 = 0x3E;
const END: u8 = 0x3C;
const ESCAPE: u8 = 0x3D;
const TYPE_ACK: u8 = 0x01;
/// Commands of the first table, the only ones sent
const TYPE_COMMAND: u8 = 0x0C;
/// Commands of the second table: acknowledged, not read
const TYPE_COMMAND_2: u8 = 0x0E;

const PROTOCOL_INFO: [u8; 2] = [0x00, 0x00];
const PROTOCOL_INFO_ANSWER: u8 = 0x01;
const FUNCTIONS: [u8; 2] = [0x06, 0x00];
const FUNCTIONS_ANSWER: u8 = 0x07;
const ALERTS_ON: u8 = 0x94;
const ALERT_ANSWER: u8 = 0x98;
const ALERT: u8 = 0x99;
const MODE_STATUS: u8 = 0xE2;
const MODE_STATUS_ANSWER: u8 = 0xE3;
const MODE_READ: u8 = 0xE6;
const MODE_ANSWER: u8 = 0xE7;
const MODE_WRITE: u8 = 0xE8;
const MODE_NOTIFY: u8 = 0xE9;

/// Functions listed for the connection mode setting
const FN_MODE: u8 = 0xE1;
/// ... the second generation's with the LDAC status
const FN_MODE_LDAC: u8 = 0xE3;
/// ... the second generation's with classic and LE Audio
const FN_MODE_LE: u8 = 0xE7;
/// The second generation's alerts
const FN_ALERTS: u8 = 0x90;

/// The connection mode with LDAC
const SOUND_QUALITY: u8 = 0x00;

/// How long an ACK is waited for, and how often a frame is sent again
const ACK_TIMEOUT: Duration = Duration::from_millis(1000);
const RESENDS: usize = 2;
/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1500);
/// The protocol request, sent again when not answered: headphones may
/// ignore the first
const INIT_TRIES: usize = 3;
/// Headphones may refuse frames sent right after the channel opens
const AFTER_OPEN: Duration = Duration::from_millis(500);
/// From a mode write to its notification or alert
const WRITE_WAIT: Duration = Duration::from_secs(3);
/// Longest frame accepted, escaped (more: not a frame)
const MAX_FRAME: usize = 4200;
/// Notifications kept unread at most
const MAX_INBOX: usize = 32;

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, &b| sum.wrapping_add(b))
}

/// A frame on the wire
fn frame(kind: u8, seq: u8, payload: &[u8]) -> Vec<u8> {
    let mut body = vec![kind, seq];
    body.extend((payload.len() as u32).to_be_bytes());
    body.extend(payload);
    body.push(checksum(&body));
    let mut out = vec![START];
    for b in body {
        if matches!(b, END | ESCAPE | START) {
            out.extend([ESCAPE, b & 0xEF]);
        } else {
            out.push(b);
        }
    }
    out.push(END);
    out
}

/// A frame received
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    kind: u8,
    seq: u8,
    payload: Vec<u8>,
}

/// What was between a start and an end marker, when it is a whole frame
/// with a valid length and checksum
fn unframe(escaped: &[u8]) -> Option<Frame> {
    let mut body = Vec::with_capacity(escaped.len());
    let mut bytes = escaped.iter();
    while let Some(&b) = bytes.next() {
        if b == ESCAPE {
            let next = *bytes.next()?;
            if !matches!(next, 0x2C..=0x2E) {
                return None;
            }
            body.push(next | 0x10);
        } else {
            body.push(b);
        }
    }
    let (&sum, body) = body.split_last()?;
    let [kind, seq, l0, l1, l2, l3, payload @ ..] = body else { return None };
    let length = u32::from_be_bytes([*l0, *l1, *l2, *l3]) as usize;
    (payload.len() == length && checksum(body) == sum).then(|| Frame {
        kind: *kind,
        seq: *seq,
        payload: payload.to_vec(),
    })
}

/// Cuts the bytes received into frames: one may come in pieces, one piece
/// may hold several
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
    inside: bool,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        let mut out = Vec::new();
        for &b in data {
            match b {
                // A start in a frame: the one before was cut off
                START => {
                    self.buf.clear();
                    self.inside = true;
                }
                END if self.inside => {
                    self.inside = false;
                    match unframe(&self.buf) {
                        Some(f) => out.push(f),
                        None => tracing::debug!("Sony: a frame of {} bytes is not valid", self.buf.len()),
                    }
                    self.buf.clear();
                }
                _ if self.inside => {
                    self.buf.push(b);
                    if self.buf.len() > MAX_FRAME {
                        self.inside = false;
                        self.buf.clear();
                    }
                }
                _ => {}
            }
        }
        out
    }
}

/// The host's side of the sequence bits
#[derive(Debug, Default)]
struct Sequence {
    /// The bit of the next command sent (and of the one in flight)
    next: u8,
    /// The last command frame received, to tell a repeat (its ACK was lost)
    last_in: Option<Frame>,
}

impl Sequence {
    fn command(&self, payload: &[u8]) -> Vec<u8> {
        frame(TYPE_COMMAND, self.next, payload)
    }

    /// An ACK received: whether it is the one for the command in flight.
    /// The next command takes its bit; one with the bit in flight is stale.
    fn acked(&mut self, seq: u8) -> bool {
        if seq > 1 || seq == self.next {
            return false;
        }
        self.next = seq;
        true
    }

    /// A command frame received: the ACK it takes, and whether it is new
    /// (not the last one again)
    fn received(&mut self, f: &Frame) -> (Vec<u8>, bool) {
        let ack = frame(TYPE_ACK, 1 - (f.seq & 1), &[]);
        let new = self.last_in.as_ref() != Some(f);
        self.last_in = Some(f.clone());
        (ack, new)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Generation {
    V1,
    V2,
}

/// The answer to the protocol request
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Protocol {
    generation: Generation,
    version: u32,
}

/// `01 00 VV VV` (first generation) or `01 00 VV VV VV VV T1 T2` (second)
fn protocol(payload: &[u8]) -> Option<Protocol> {
    match *payload {
        [PROTOCOL_INFO_ANSWER, 0x00, a, b] => {
            Some(Protocol { generation: Generation::V1, version: u32::from(u16::from_be_bytes([a, b])) })
        }
        [PROTOCOL_INFO_ANSWER, 0x00, a, b, c, d, _, _] => {
            Some(Protocol { generation: Generation::V2, version: u32::from_be_bytes([a, b, c, d]) })
        }
        _ => None,
    }
}

/// The functions listed: `07 00 count list`, a list element of one byte
/// (first generation) or two (id, priority)
fn functions(generation: Generation, payload: &[u8]) -> Option<Vec<u8>> {
    let [FUNCTIONS_ANSWER, 0x00, count, list @ ..] = payload else { return None };
    let size = if generation == Generation::V1 { 1 } else { 2 };
    let list = list.get(..usize::from(*count) * size)?;
    Some(list.chunks(size).map(|c| c[0]).collect())
}

/// The connection mode setting the headphones have
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ModeSetting {
    V1,
    /// Its sub-type
    V2(u8),
}

/// A connection mode read
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Mode {
    value: u8,
    /// The byte after it in the LE Audio variant, written back as it was
    extra: Option<u8>,
}

/// From the functions listed, the newest variant first
fn mode_setting(generation: Generation, functions: &[u8]) -> Option<ModeSetting> {
    let has = |f| functions.contains(&f);
    match generation {
        Generation::V1 => has(FN_MODE).then_some(ModeSetting::V1),
        Generation::V2 if has(FN_MODE_LE) => Some(ModeSetting::V2(0x05)),
        Generation::V2 if has(FN_MODE_LDAC) => Some(ModeSetting::V2(0x02)),
        Generation::V2 => has(FN_MODE).then_some(ModeSetting::V2(0x00)),
    }
}

impl ModeSetting {
    fn sub_type(self) -> u8 {
        match self {
            ModeSetting::V1 => 0x01,
            ModeSetting::V2(t) => t,
        }
    }

    fn read(self) -> [u8; 2] {
        [MODE_READ, self.sub_type()]
    }

    /// Its value in an answer (`command` E7) or a notification (E9)
    fn parse(self, command: u8, payload: &[u8]) -> Option<Mode> {
        match (self, payload) {
            (ModeSetting::V1, &[c, 0x01, 0x00, value]) if c == command => Some(Mode { value, extra: None }),
            (ModeSetting::V2(0x05), &[c, 0x05, value, ref rest @ ..]) if c == command => {
                Some(Mode { value, extra: rest.first().copied() })
            }
            (ModeSetting::V2(t), &[c, s, value, ..]) if c == command && s == t => Some(Mode { value, extra: None }),
            _ => None,
        }
    }

    /// The write; none for the LE Audio variant when its second byte was
    /// not read (its meaning is not known: it is only written back)
    fn write(self, mode: Mode) -> Option<Vec<u8>> {
        match self {
            ModeSetting::V1 => Some(vec![MODE_WRITE, 0x01, 0x00, mode.value]),
            ModeSetting::V2(0x05) => mode.extra.map(|x| vec![MODE_WRITE, 0x05, mode.value, x]),
            ModeSetting::V2(t) => Some(vec![MODE_WRITE, t, mode.value]),
        }
    }

    /// The second generation's question whether the setting can be changed now
    fn status(self) -> Option<[u8; 2]> {
        match self {
            ModeSetting::V1 => None,
            ModeSetting::V2(t) => Some([MODE_STATUS, t]),
        }
    }
}

/// `E3 TT SS ..`: whether the setting can be changed now (SS 00), not
/// while LE Audio is connected, say
fn changeable(payload: &[u8]) -> Option<bool> {
    match *payload {
        [MODE_STATUS_ANSWER, _, state, ..] => Some(state == 0x00),
        _ => None,
    }
}

fn mode_name(value: u8) -> &'static str {
    match value {
        0x00 => "sound quality",
        0x01 => "stable connection",
        0x02 => "low latency",
        _ => "not known",
    }
}

/// The sub-type of the alert messages
fn alert_type(generation: Generation) -> u8 {
    if generation == Generation::V1 { 0x01 } else { 0x00 }
}

/// Alerts turned on, so the headphones can ask before they drop the link
fn alerts_on(generation: Generation) -> [u8; 3] {
    [ALERTS_ON, alert_type(generation), 0x00]
}

/// An alert the headphones raised: `99 TT MM AA`
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Alert {
    message: u8,
    /// 0: information only, 1: yes or no, 2: to be confirmed
    action: u8,
}

fn alert(generation: Generation, payload: &[u8]) -> Option<Alert> {
    match *payload {
        [ALERT, t, message, action] if t == alert_type(generation) => Some(Alert { message, action }),
        _ => None,
    }
}

/// The answer to an alert just raised, when it asks to confirm a change of
/// the connection mode: yes. The headphones then drop the link. None for
/// every other alert, which stays unanswered (a yes to another one may
/// restart them for something else).
fn answer(generation: Generation, a: Alert) -> Option<[u8; 4]> {
    let mode_change = match generation {
        Generation::V1 => a.message == 0x01,
        Generation::V2 => matches!(a.message, 0x00 | 0x74..=0x77),
    };
    (mode_change && matches!(a.action, 0x01 | 0x02)).then(|| [ALERT_ANSWER, alert_type(generation), a.message, 0x01])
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
    frames: Frames,
    seq: Sequence,
    /// Payloads of commands received and not taken yet
    inbox: VecDeque<Vec<u8>>,
    /// ACKs received, by their bit
    acks: VecDeque<u8>,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "Sony", &PLACES)?;
        std::thread::sleep(AFTER_OPEN);
        Some(Link {
            channel,
            frames: Frames::default(),
            seq: Sequence::default(),
            inbox: VecDeque::new(),
            acks: VecDeque::new(),
        })
    }

    /// Reads what comes until `deadline` once: commands acknowledged and
    /// kept, ACKs noted
    fn pump(&mut self, deadline: Instant) -> Result<(), Wait> {
        let data = match self.channel.receive(deadline) {
            Received::Data(d) => d,
            Received::Timeout => return Err(Wait::Timeout),
            Received::Closed => return Err(Wait::Closed),
        };
        for f in self.frames.feed(&data) {
            match f.kind {
                TYPE_ACK => self.acks.push_back(f.seq),
                TYPE_COMMAND | TYPE_COMMAND_2 => {
                    let (ack, new) = self.seq.received(&f);
                    if !self.channel.send(ack) {
                        return Err(Wait::Closed);
                    }
                    if new && f.kind == TYPE_COMMAND && !f.payload.is_empty() {
                        tracing::debug!("Sony: received {:02X?}", &f.payload[..f.payload.len().min(4)]);
                        if self.inbox.len() == MAX_INBOX {
                            self.inbox.pop_front();
                        }
                        self.inbox.push_back(f.payload);
                    }
                }
                kind => tracing::debug!("Sony: frame of type {kind:02X} ignored"),
            }
        }
        Ok(())
    }

    /// Sends a command and waits for its ACK; the same frame again when
    /// none comes
    fn send(&mut self, payload: &[u8]) -> Result<(), Wait> {
        let bytes = self.seq.command(payload);
        for _ in 0..=RESENDS {
            if !self.channel.send(bytes.clone()) {
                return Err(Wait::Closed);
            }
            let deadline = Instant::now() + ACK_TIMEOUT;
            loop {
                while let Some(seq) = self.acks.pop_front() {
                    if self.seq.acked(seq) {
                        return Ok(());
                    }
                }
                match self.pump(deadline) {
                    Ok(()) => {}
                    Err(Wait::Timeout) => break,
                    Err(Wait::Closed) => return Err(Wait::Closed),
                }
            }
        }
        tracing::info!("Sony: no ACK for command {:02X}", payload[0]);
        Err(Wait::Timeout)
    }

    /// The first command received until `deadline` that `wanted` accepts
    fn wait_for(&mut self, wanted: impl Fn(&[u8]) -> bool, deadline: Instant) -> Result<Vec<u8>, Wait> {
        loop {
            if let Some(i) = self.inbox.iter().position(|p| wanted(p)) {
                return Ok(self.inbox.remove(i).unwrap_or_default());
            }
            self.pump(deadline)?;
        }
    }

    /// Sends a command and waits for the answer `answer` of its sub-type
    fn request(&mut self, payload: &[u8], answer: u8) -> Result<Vec<u8>, Wait> {
        self.send(payload)?;
        let sub_type = payload[1];
        self.wait_for(|p| p.len() >= 2 && p[0] == answer && p[1] == sub_type, Instant::now() + ANSWER_TIMEOUT)
    }

    fn read_mode(&mut self, setting: ModeSetting) -> Result<Mode, Wait> {
        let answer = self.request(&setting.read(), MODE_ANSWER)?;
        setting.parse(MODE_ANSWER, &answer).ok_or(Wait::Timeout)
    }
}

/// What the headphones are, from the handshake
struct Headphones {
    generation: Generation,
    setting: Option<ModeSetting>,
    alerts: bool,
}

/// The protocol request (sent again when not answered) and the functions
/// listed. None: not answered, or the channel closed.
fn handshake(link: &mut Link) -> Option<Headphones> {
    let mut info = None;
    for _ in 0..INIT_TRIES {
        match link.request(&PROTOCOL_INFO, PROTOCOL_INFO_ANSWER) {
            Ok(p) => {
                info = Some(p);
                break;
            }
            Err(Wait::Timeout) => {}
            Err(Wait::Closed) => return None,
        }
    }
    let Some(info) = info else {
        tracing::info!("Sony: no answer to the protocol request");
        return None;
    };
    let Some(p) = protocol(&info) else {
        tracing::info!("Sony: a protocol answer of {} bytes, not one known", info.len());
        return None;
    };
    let list = match link.request(&FUNCTIONS, FUNCTIONS_ANSWER) {
        Ok(list) => list,
        Err(_) => {
            tracing::info!("Sony: no list of functions");
            return None;
        }
    };
    let Some(functions) = functions(p.generation, &list) else {
        tracing::info!("Sony: the list of functions is cut short");
        return None;
    };
    let setting = mode_setting(p.generation, &functions);
    tracing::info!(
        "Sony: protocol {:?} {:#X}, {} functions, connection mode setting {setting:?}",
        p.generation,
        p.version,
        functions.len()
    );
    Some(Headphones {
        generation: p.generation,
        setting,
        alerts: p.generation == Generation::V1 || functions.contains(&FN_ALERTS),
    })
}

/// Writes the connection mode. True when the headphones took it, also when
/// they end the link for it.
fn write_mode(link: &mut Link, h: &Headphones, setting: ModeSetting, mode: Mode) -> bool {
    let Some(write) = setting.write(mode) else {
        tracing::info!("Sony: this connection mode setting is not written (its layout is not known well enough)");
        return false;
    };
    // So that they can ask before they drop the link
    if h.alerts && link.send(&alerts_on(h.generation)) == Err(Wait::Closed) {
        return false;
    }
    match link.send(&write) {
        Ok(()) | Err(Wait::Timeout) => {}
        Err(Wait::Closed) => {
            tracing::info!("Sony: the control channel closed at the write");
            return true;
        }
    }
    let deadline = Instant::now() + WRITE_WAIT;
    let generation = h.generation;
    loop {
        let got =
            link.wait_for(|p| setting.parse(MODE_NOTIFY, p).is_some() || alert(generation, p).is_some(), deadline);
        match got {
            Ok(p) => {
                if let Some(a) = alert(generation, &p) {
                    let Some(yes) = answer(generation, a) else {
                        tracing::info!("Sony: alert {:02X} (action {}) left unanswered", a.message, a.action);
                        continue;
                    };
                    tracing::info!("Sony: the headphones ask to confirm the change (alert {:02X}): yes", a.message);
                    if link.send(&yes) == Ok(()) {
                        // They drop the link for it, or notify the new mode
                        let _ = link.wait_for(|p| setting.parse(MODE_NOTIFY, p).is_some(), Instant::now() + WRITE_WAIT);
                    }
                    return true;
                }
                if let Some(m) = setting.parse(MODE_NOTIFY, &p) {
                    if m.value == mode.value {
                        tracing::info!("Sony: connection mode set to {}", mode_name(mode.value));
                        return true;
                    }
                    tracing::info!("Sony: they notify connection mode {}", mode_name(m.value));
                }
            }
            Err(Wait::Closed) => {
                tracing::info!("Sony: the control channel closed after the write");
                return true;
            }
            Err(Wait::Timeout) => break,
        }
    }
    match link.read_mode(setting) {
        Ok(m) if m.value != mode.value => {
            tracing::warn!(
                "Sony: the headphones did not take {} (they report {})",
                mode_name(mode.value),
                mode_name(m.value)
            );
            false
        }
        Ok(_) => {
            tracing::info!("Sony: connection mode set to {}", mode_name(mode.value));
            true
        }
        // Not read back: a new connection tells
        Err(_) => true,
    }
}

/// Opens the channel and learns the setting, the mode read
fn connect<'a>(host: &'a BtHost, addr: [u8; 6]) -> Option<(Link<'a>, Headphones, ModeSetting, Mode)> {
    let mut link = Link::open(host, addr)?;
    let h = handshake(&mut link)?;
    let Some(setting) = h.setting else {
        tracing::info!("Sony: these headphones list no connection mode setting");
        return None;
    };
    let mode = match link.read_mode(setting) {
        Ok(m) => m,
        Err(_) => {
            tracing::info!("Sony: the connection mode is not reported");
            return None;
        }
    };
    tracing::info!("Sony: connection mode is {} ({})", mode_name(mode.value), mode.value);
    Some((link, h, setting, mode))
}

/// Asks for the connection mode with LDAC ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some((mut link, h, setting, mode)) = connect(host, addr) else { return Asked::Nothing };
    if mode.value == SOUND_QUALITY {
        return Asked::AlreadySet;
    }
    if let Some(status) = setting.status() {
        match link.request(&status, MODE_STATUS_ANSWER).map(|p| changeable(&p)) {
            Ok(Some(false)) => {
                tracing::info!("Sony: the connection mode cannot be changed now");
                return Asked::Nothing;
            }
            Err(Wait::Closed) => return Asked::Nothing,
            _ => {}
        }
    }
    if write_mode(&mut link, &h, setting, Mode { value: SOUND_QUALITY, extra: mode.extra }) {
        Asked::Written(u32::from(mode.value))
    } else {
        Asked::Nothing
    }
}

/// Sets the mode read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Ok(before) = u8::try_from(before) else { return false };
    let Some((mut link, h, setting, mode)) = connect(host, addr) else { return false };
    if mode.value == before {
        return false;
    }
    write_mode(&mut link, &h, setting, Mode { value: before, extra: mode.extra })
}

// Noise control, over a channel the session holds open ([`CONTROL`])

/// What the stream's control session uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol: noise };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn noise(_: &[Place]) -> Box<dyn control::Protocol> {
    Box::new(Noise::default())
}

const NC_READ: u8 = 0x66;
const NC_ANSWER: u8 = 0x67;
const NC_WRITE: u8 = 0x68;
const NC_NOTIFY: u8 = 0x69;
/// Functions listed for noise cancelling with ambient sound: the first
/// generation's, the second's, the second's with noise adaptation
const FN_NC_V1: u8 = 0x62;
const FN_NC_V2: u8 = 0x6B;
const FN_NC_ADAPTATION: u8 = 0x6D;
/// The second generation's ambient sound without noise cancelling
const FN_AMBIENT_V2: u8 = 0x67;

/// The first generation's battery requests, answers and notifications
const BATTERY_V1: [u8; 3] = [0x10, 0x11, 0x13];
/// ... the second's
const BATTERY_V2: [u8; 3] = [0x22, 0x23, 0x25];
/// Functions listed for each bud's battery and the case's: first
/// generation, second, second with a threshold
const FN_BUDS_V1: u8 = 0x15;
const FN_CASE_V1: u8 = 0x18;
const FN_BUDS_V2: u8 = 0x21;
const FN_CASE_V2: u8 = 0x22;
const FN_BUDS_THRESHOLD: u8 = 0x29;
const FN_CASE_THRESHOLD: u8 = 0x2A;

/// From a mode written to its notification; then it is read back
const NOISE_WAIT: Duration = Duration::from_secs(2);

/// The noise control setting the headphones have, by the functions they
/// list. Each is read and written whole: what is not changed is written
/// back as read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NcSetting {
    /// `EF NT NV AT AI AL`: effect, NC type, NC value, ambient type, voice, level
    V1,
    /// `VC TE MD AM AL [ON SN]`: changed, on, NC or ambient, voice, level
    /// (and noise adaptation): its sub-type, 17 or 19
    V2(u8),
    /// `VC TE AM AL`: ambient sound only
    V2Ambient,
}

/// Newest variant first; None: no noise control known to us
fn nc_setting(generation: Generation, functions: &[u8]) -> Option<NcSetting> {
    let has = |f| functions.contains(&f);
    match generation {
        Generation::V1 => has(FN_NC_V1).then_some(NcSetting::V1),
        Generation::V2 if has(FN_NC_ADAPTATION) => Some(NcSetting::V2(0x19)),
        Generation::V2 if has(FN_NC_V2) => Some(NcSetting::V2(0x17)),
        Generation::V2 => has(FN_AMBIENT_V2).then_some(NcSetting::V2Ambient),
    }
}

impl NcSetting {
    fn sub_type(self) -> u8 {
        match self {
            NcSetting::V1 => 0x02,
            NcSetting::V2(t) => t,
            NcSetting::V2Ambient => 0x22,
        }
    }

    /// The bytes after the sub-type
    fn size(self) -> usize {
        match self {
            NcSetting::V1 => 6,
            NcSetting::V2(0x19) => 7,
            NcSetting::V2(_) => 5,
            NcSetting::V2Ambient => 4,
        }
    }

    fn read(self) -> [u8; 2] {
        [NC_READ, self.sub_type()]
    }

    /// Its bytes in an answer (`command` 67) or a notification (69), when
    /// they have the layout known (another length: not ours to write)
    fn parse(self, command: u8, payload: &[u8]) -> Option<Vec<u8>> {
        match payload {
            [c, t, fields @ ..] if *c == command && *t == self.sub_type() && fields.len() == self.size() => {
                Some(fields.to_vec())
            }
            _ => None,
        }
    }

    /// The modes these bytes allow: none for a first-generation NC type
    /// other than on/off and dual/single/off
    fn modes(self, f: &[u8]) -> Vec<NoiseMode> {
        use NoiseMode::{NoiseCancellation, Off, Transparency};
        match self {
            NcSetting::V1 if matches!(f.get(1), Some(0x00 | 0x02)) => vec![Off, NoiseCancellation, Transparency],
            NcSetting::V1 => Vec::new(),
            NcSetting::V2(_) => vec![Off, NoiseCancellation, Transparency],
            NcSetting::V2Ambient => vec![Off, Transparency],
        }
    }

    /// The mode in force; None for one not offered (the first generation's
    /// wind noise reduction, say)
    fn mode(self, f: &[u8]) -> Option<NoiseMode> {
        match (self, f) {
            (NcSetting::V1, [0x00, ..]) => Some(NoiseMode::Off),
            (NcSetting::V1, [_, 0x02, 0x02, ..] | [_, 0x00, 0x01, ..]) => Some(NoiseMode::NoiseCancellation),
            (NcSetting::V1, [_, 0x00 | 0x02, 0x00, ..]) => Some(NoiseMode::Transparency),
            (NcSetting::V2(_), [_, 0x00, ..]) | (NcSetting::V2Ambient, [_, 0x00, ..]) => Some(NoiseMode::Off),
            (NcSetting::V2(_), [_, 0x01, 0x00, ..]) => Some(NoiseMode::NoiseCancellation),
            (NcSetting::V2(_), [_, 0x01, 0x01, ..]) | (NcSetting::V2Ambient, [_, 0x01, ..]) => {
                Some(NoiseMode::Transparency)
            }
            _ => None,
        }
    }

    /// The write of `mode` over the bytes read last
    fn write(self, f: &[u8], mode: NoiseMode) -> Option<Vec<u8>> {
        if f.len() != self.size() || !self.modes(f).contains(&mode) {
            return None;
        }
        let mut f = f.to_vec();
        match self {
            NcSetting::V1 => {
                // On is sent as "adjusted", as the app does
                f[0] = if mode == NoiseMode::Off { 0x00 } else { 0x11 };
                match mode {
                    NoiseMode::NoiseCancellation => f[2] = if f[1] == 0x02 { 0x02 } else { 0x01 },
                    NoiseMode::Transparency => f[2] = 0x00,
                    _ => {}
                }
            }
            NcSetting::V2(_) | NcSetting::V2Ambient => {
                f[0] = 0x01;
                f[1] = u8::from(mode != NoiseMode::Off);
                if let NcSetting::V2(_) = self {
                    match mode {
                        NoiseMode::NoiseCancellation => f[2] = 0x00,
                        NoiseMode::Transparency => f[2] = 0x01,
                        _ => {}
                    }
                }
            }
        }
        let mut payload = vec![NC_WRITE, self.sub_type()];
        payload.extend(f);
        Some(payload)
    }
}

/// The battery requests the functions listed allow: the buds' and the
/// case's sub-types
fn battery_reads(generation: Generation, functions: &[u8]) -> Vec<[u8; 2]> {
    let has = |f| functions.contains(&f);
    let (buds, case) = match generation {
        Generation::V1 => (has(FN_BUDS_V1).then_some(0x01), has(FN_CASE_V1).then_some(0x02)),
        Generation::V2 => (
            if has(FN_BUDS_THRESHOLD) { Some(0x09) } else { has(FN_BUDS_V2).then_some(0x01) },
            if has(FN_CASE_THRESHOLD) { Some(0x0A) } else { has(FN_CASE_V2).then_some(0x02) },
        ),
    };
    let request = if generation == Generation::V1 { BATTERY_V1[0] } else { BATTERY_V2[0] };
    [buds, case].into_iter().flatten().map(|t| [request, t]).collect()
}

/// A level and its charging byte; a level of 0 is a bud not there
fn bud(level: u8, charging: u8) -> Option<BudBattery> {
    (1..=100).contains(&level).then_some(BudBattery { percent: level, charging: charging == 0x01 })
}

/// A battery answer or notification into `status`; false: not one
fn battery(generation: Generation, payload: &[u8], status: &mut BudsStatus) -> bool {
    let [_, answer, notify] = if generation == Generation::V1 { BATTERY_V1 } else { BATTERY_V2 };
    match *payload {
        [c, 0x01 | 0x09, ll, lc, rl, rc, ..] if c == answer || c == notify => {
            status.left = bud(ll, lc);
            status.right = bud(rl, rc);
            true
        }
        [c, 0x02 | 0x0A, level, charging, ..] if c == answer || c == notify => {
            status.case = bud(level, charging);
            true
        }
        _ => false,
    }
}

/// What a command's answer is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Protocol,
    Functions,
    Noise,
    /// No answer waited for (a write, a battery read)
    Nothing,
}

/// The step of the handshake
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    Protocol,
    Functions,
    Noise,
    /// The modes are offered
    Ready,
    /// No noise control on this channel
    Done,
}

/// A command sent and not acknowledged yet
struct InFlight {
    bytes: Vec<u8>,
    want: Want,
    sends: usize,
    until: Instant,
}

/// A mode asked for and not confirmed yet
#[derive(Debug, Clone, Copy)]
struct Asking {
    mode: NoiseMode,
    until: Instant,
    /// The read-back is out
    read_back: bool,
}

/// The noise control protocol: one command in flight, each acknowledged
#[derive(Default)]
struct Noise {
    frames: Frames,
    seq: Sequence,
    queue: VecDeque<(Vec<u8>, Want)>,
    flight: Option<InFlight>,
    /// Nothing sent before: headphones may refuse frames right after the open
    hold: Option<Instant>,
    /// The answer waited for, until when
    waiting: Option<(Want, Instant)>,
    phase: Phase,
    init_tries: usize,
    generation: Option<Generation>,
    setting: Option<NcSetting>,
    /// The noise control bytes read last
    fields: Vec<u8>,
    asking: Option<Asking>,
}

impl Noise {
    fn push(&mut self, payload: &[u8], want: Want) {
        self.queue.push_back((payload.to_vec(), want));
    }

    /// Sends the next command when none is in flight
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.hold.is_some_and(|h| now < h) || self.flight.is_some() {
            return;
        }
        self.hold = None;
        if let Some((payload, want)) = self.queue.pop_front() {
            let bytes = self.seq.command(&payload);
            out.send(bytes.clone());
            self.flight = Some(InFlight { bytes, want, sends: 1, until: now + ACK_TIMEOUT });
        }
    }

    /// The answer `want` did not come (or its command no ACK)
    fn not_answered(&mut self, want: Want) {
        match want {
            Want::Protocol if self.phase == Phase::Protocol && self.init_tries < INIT_TRIES => {
                self.init_tries += 1;
                self.push(&PROTOCOL_INFO, Want::Protocol);
            }
            Want::Protocol | Want::Functions | Want::Noise if self.phase != Phase::Ready => {
                tracing::info!("Sony: no answer in the handshake ({:?}), no noise control", self.phase);
                self.phase = Phase::Done;
            }
            _ => {}
        }
    }

    fn handle(&mut self, payload: &[u8], out: &mut Out) {
        if self.phase == Phase::Protocol
            && let Some(p) = protocol(payload)
        {
            self.generation = Some(p.generation);
            self.phase = Phase::Functions;
            self.waiting = None;
            self.push(&FUNCTIONS, Want::Functions);
            return;
        }
        let Some(generation) = self.generation else { return };
        if self.phase == Phase::Functions
            && let Some(list) = functions(generation, payload)
        {
            self.waiting = None;
            self.setting = nc_setting(generation, &list);
            tracing::info!("Sony: protocol {generation:?}, {} functions, noise control {:?}", list.len(), self.setting);
            match self.setting {
                Some(s) => {
                    self.phase = Phase::Noise;
                    self.push(&s.read(), Want::Noise);
                }
                None => self.phase = Phase::Done,
            }
            for read in battery_reads(generation, &list) {
                self.push(&read, Want::Nothing);
            }
            return;
        }
        if battery(generation, payload, &mut out.status) {
            return;
        }
        if let Some(a) = alert(generation, payload) {
            tracing::info!("Sony: alert {:02X} (action {}) left unanswered", a.message, a.action);
            return;
        }
        let Some(s) = self.setting else { return };
        let Some(f) = s.parse(NC_ANSWER, payload).or_else(|| s.parse(NC_NOTIFY, payload)) else { return };
        if self.phase == Phase::Noise {
            self.waiting = None;
            out.status.noise_modes = s.modes(&f);
            if out.status.noise_modes.is_empty() {
                tracing::info!("Sony: a noise control type not known ({:02X?})", f.get(1));
                self.phase = Phase::Done;
                return;
            }
            self.phase = Phase::Ready;
        }
        if self.phase != Phase::Ready {
            return;
        }
        let mode = s.mode(&f);
        self.fields = f;
        out.status.noise = mode;
        if let Some(a) = self.asking {
            if mode == Some(a.mode) {
                tracing::info!("Sony: noise control set to {:?}", a.mode);
                self.asking = None;
            } else if a.read_back {
                tracing::info!("Sony: the headphones did not take {:?} (they report {mode:?})", a.mode);
                self.asking = None;
            }
        }
    }

    /// A command another app received from the headphones
    fn watch(&mut self, payload: &[u8], out: &mut Out) {
        if let Some(p) = protocol(payload) {
            if self.generation != Some(p.generation) {
                self.setting = None;
                out.status.noise = None;
            }
            self.generation = Some(p.generation);
            return;
        }
        let Some(generation) = self.generation else { return };
        if let Some(list) = functions(generation, payload) {
            let setting = nc_setting(generation, &list);
            if setting != self.setting {
                out.status.noise = None;
            }
            self.setting = setting;
            tracing::info!("Sony: another app's channel, protocol {generation:?}, noise control {setting:?}");
            return;
        }
        if battery(generation, payload, &mut out.status) {
            return;
        }
        let Some(s) = self.setting else { return };
        let Some(f) = s.parse(NC_ANSWER, payload).or_else(|| s.parse(NC_NOTIFY, payload)) else { return };
        // A type without modes of ours shows none, as it offers none
        out.status.noise = if s.modes(&f).is_empty() { None } else { s.mode(&f) };
    }
}

impl control::Protocol for Noise {
    fn name(&self) -> &'static str {
        "Sony"
    }

    fn start(&mut self, _out: &mut Out) {
        self.hold = Some(Instant::now() + AFTER_OPEN);
        self.init_tries = 1;
        self.push(&PROTOCOL_INFO, Want::Protocol);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for f in self.frames.feed(data) {
            match f.kind {
                TYPE_ACK => {
                    if self.flight.is_some() && self.seq.acked(f.seq) {
                        let want = self.flight.take().map_or(Want::Nothing, |fl| fl.want);
                        let pending = match want {
                            Want::Protocol => self.phase == Phase::Protocol,
                            Want::Functions => self.phase == Phase::Functions,
                            Want::Noise => self.phase == Phase::Noise,
                            Want::Nothing => false,
                        };
                        if pending {
                            self.waiting = Some((want, now + ANSWER_TIMEOUT));
                        }
                    }
                }
                TYPE_COMMAND | TYPE_COMMAND_2 => {
                    // Acknowledged before it is acted on
                    let (ack, new) = self.seq.received(&f);
                    out.send(ack);
                    if new && f.kind == TYPE_COMMAND && !f.payload.is_empty() {
                        self.handle(&f.payload, out);
                    }
                }
                kind => tracing::debug!("Sony: frame of type {kind:02X} ignored"),
            }
        }
        self.pump(now, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let Some(s) = self.setting.filter(|_| self.phase == Phase::Ready) else { return };
        let Some(write) = s.write(&self.fields, mode) else { return };
        let now = Instant::now();
        self.push(&write, Want::Nothing);
        self.asking = Some(Asking { mode, until: now + NOISE_WAIT, read_back: false });
        self.pump(now, out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        // The table-2 commands (and the ACKs) carry nothing shown
        for f in self.frames.feed(data) {
            if f.kind == TYPE_COMMAND && !f.payload.is_empty() {
                self.watch(&f.payload, out);
            }
        }
    }

    fn deadline(&self) -> Option<Instant> {
        [self.hold, self.flight.as_ref().map(|f| f.until), self.waiting.map(|w| w.1), self.asking.map(|a| a.until)]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some(f) = self.flight.as_mut()
            && now >= f.until
        {
            if f.sends <= RESENDS {
                f.sends += 1;
                f.until = now + ACK_TIMEOUT;
                out.send(f.bytes.clone());
            } else {
                let want = f.want;
                self.flight = None;
                tracing::info!("Sony: no ACK for a command");
                self.not_answered(want);
            }
        }
        if let Some((want, until)) = self.waiting
            && now >= until
        {
            self.waiting = None;
            self.not_answered(want);
        }
        if let Some(a) = self.asking.as_mut()
            && now >= a.until
        {
            if a.read_back {
                tracing::info!("Sony: {:?} not confirmed", a.mode);
                self.asking = None;
            } else if let Some(s) = self.setting {
                // No notification: read back what is in force
                a.read_back = true;
                a.until = now + NOISE_WAIT + ANSWER_TIMEOUT;
                self.push(&s.read(), Want::Nothing);
            }
        }
        self.pump(now, out);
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
    fn handshake_frames() {
        assert_eq!(frame(TYPE_COMMAND, 0, &PROTOCOL_INFO), hex("3E 0C 00 00 00 00 02 00 00 0E 3C"));
        assert_eq!(frame(TYPE_COMMAND, 1, &FUNCTIONS), hex("3E 0C 01 00 00 00 02 06 00 15 3C"));
        assert_eq!(frame(TYPE_COMMAND_2, 0, &FUNCTIONS), hex("3E 0E 00 00 00 00 02 06 00 16 3C"));
        assert_eq!(frame(TYPE_COMMAND, 1, &alerts_on(Generation::V2)), hex("3E 0C 01 00 00 00 03 94 00 00 A4 3C"));
        assert_eq!(frame(TYPE_COMMAND, 1, &alerts_on(Generation::V1)), hex("3E 0C 01 00 00 00 03 94 01 00 A5 3C"));
        assert_eq!(frame(TYPE_ACK, 1, &[]), hex("3E 01 01 00 00 00 00 02 3C"));
        assert_eq!(frame(TYPE_ACK, 0, &[]), hex("3E 01 00 00 00 00 00 01 3C"));
    }

    #[test]
    fn protocol_answers() {
        let v2 = one(&hex("3E 0C 00 00 00 00 08 01 00 03 00 00 00 00 00 18 3C"));
        assert_eq!(protocol(&v2.payload), Some(Protocol { generation: Generation::V2, version: 0x0300_0000 }));
        let v1 = one(&hex("3E 0C 00 00 00 00 04 01 00 40 10 61 3C"));
        assert_eq!(protocol(&v1.payload), Some(Protocol { generation: Generation::V1, version: 0x4010 }));
        assert_eq!(protocol(&[0x01, 0x00, 0x40]), None);
    }

    #[test]
    fn connection_mode_frames() {
        let v2 = ModeSetting::V2(0x02);
        assert_eq!(frame(TYPE_COMMAND, 0, &v2.read()), hex("3E 0C 00 00 00 00 02 E6 02 F6 3C"));
        let answer = one(&hex("3E 0C 00 00 00 00 03 E7 02 00 F8 3C"));
        assert_eq!(v2.parse(MODE_ANSWER, &answer.payload), Some(Mode { value: 0, extra: None }));
        let write = |value| v2.write(Mode { value, extra: None }).unwrap();
        assert_eq!(frame(TYPE_COMMAND, 1, &write(1)), hex("3E 0C 01 00 00 00 03 E8 02 01 FB 3C"));
        assert_eq!(frame(TYPE_COMMAND, 1, &write(0)), hex("3E 0C 01 00 00 00 03 E8 02 00 FA 3C"));
        let notify = one(&hex("3E 0C 01 00 00 00 03 E9 02 00 FB 3C"));
        assert_eq!(v2.parse(MODE_NOTIFY, &notify.payload), Some(Mode { value: 0, extra: None }));
        // An answer is not a notification, nor another sub-type's
        assert_eq!(v2.parse(MODE_NOTIFY, &answer.payload), None);
        assert_eq!(ModeSetting::V2(0x00).parse(MODE_ANSWER, &answer.payload), None);

        let v1 = ModeSetting::V1;
        assert_eq!(frame(TYPE_COMMAND, 0, &v1.read()), hex("3E 0C 00 00 00 00 02 E6 01 F5 3C"));
        let w = v1.write(Mode { value: 0, extra: None }).unwrap();
        assert_eq!(frame(TYPE_COMMAND, 1, &w), hex("3E 0C 01 00 00 00 04 E8 01 00 00 FA 3C"));
        assert_eq!(v1.parse(MODE_ANSWER, &[0xE7, 0x01, 0x00, 0x01]), Some(Mode { value: 1, extra: None }));
        assert!(v1.status().is_none());
    }

    #[test]
    fn le_audio_variant_writes_back_its_second_byte_only() {
        let le = ModeSetting::V2(0x05);
        let read = le.parse(MODE_ANSWER, &[0xE7, 0x05, 0x01, 0x00]).unwrap();
        assert_eq!(read, Mode { value: 1, extra: Some(0) });
        assert_eq!(le.write(Mode { value: 0, ..read }), Some(vec![0xE8, 0x05, 0x00, 0x00]));
        // Not read: not written, rather than a guess
        let short = le.parse(MODE_ANSWER, &[0xE7, 0x05, 0x01]).unwrap();
        assert_eq!(le.write(Mode { value: 0, ..short }), None);
    }

    #[test]
    fn escaped_bytes() {
        // L 80 %, R 60 %: 60 is the end marker, escaped; the checksum is
        // over the byte itself
        let f = one(&hex("3E 0C 00 00 00 00 06 23 01 50 00 3D 2C 00 C2 3C"));
        assert_eq!(f, Frame { kind: TYPE_COMMAND, seq: 0, payload: hex("23 01 50 00 3C 00") });
        assert_eq!(frame(TYPE_COMMAND, 0, &f.payload), hex("3E 0C 00 00 00 00 06 23 01 50 00 3D 2C 00 C2 3C"));
        let level_60 = hex("3E 0C 00 00 00 00 07 68 17 01 01 01 00 3D 2C D1 3C");
        assert_eq!(frame(TYPE_COMMAND, 0, &hex("68 17 01 01 01 00 3C")), level_60);
        assert_eq!(one(&level_60).payload, hex("68 17 01 01 01 00 3C"));
        // Every escaped value, both ways
        let all = [START, ESCAPE, END, 0x2C];
        let f = frame(TYPE_COMMAND, 1, &all);
        assert_eq!(&f[7..13], &[ESCAPE, 0x2E, ESCAPE, 0x2D, ESCAPE, 0x2C]);
        assert_eq!(one(&f).payload, all);
    }

    #[test]
    fn broken_frames_are_dropped() {
        // An escape of a byte that is never escaped
        assert!(Frames::default().feed(&hex("3E 0C 00 00 00 00 01 3D 11 1E 3C")).is_empty());
        // A wrong checksum, a wrong length
        assert!(Frames::default().feed(&hex("3E 0C 00 00 00 00 02 00 00 0F 3C")).is_empty());
        assert!(Frames::default().feed(&hex("3E 0C 00 00 00 00 03 00 00 0F 3C")).is_empty());
        // A frame cut off by the next one's start: the next one counts
        let mut stream = hex("3E 0C 00 00");
        stream.extend(hex("3E 01 00 00 00 00 00 01 3C"));
        assert_eq!(Frames::default().feed(&stream), [Frame { kind: TYPE_ACK, seq: 0, payload: vec![] }]);
    }

    #[test]
    fn frames_in_pieces_and_together() {
        let mut stream = hex("3E 01 01 00 00 00 00 02 3C");
        stream.extend(hex("3E 0C 00 00 00 00 08 01 00 03 00 00 00 00 00 18 3C"));
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in stream.chunks(5) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].kind, TYPE_ACK);
        assert_eq!(got[1].payload[0], PROTOCOL_INFO_ANSWER);
        assert_eq!(Frames::default().feed(&stream).len(), 2);
    }

    #[test]
    fn sequence_bits() {
        let mut s = Sequence::default();
        assert_eq!(s.command(&PROTOCOL_INFO)[2], 0);
        // A stale ACK (the bit in flight) and a stray value do not count
        assert!(!s.acked(0));
        assert!(!s.acked(7));
        assert!(s.acked(1));
        assert_eq!(s.command(&FUNCTIONS), hex("3E 0C 01 00 00 00 02 06 00 15 3C"));
        assert!(!s.acked(1));
        assert!(s.acked(0));
        // A command received takes the other bit; the same frame again is
        // acknowledged again but not new
        let f = Frame { kind: TYPE_COMMAND, seq: 0, payload: hex("01 00 40 10") };
        assert_eq!(s.received(&f), (hex("3E 01 01 00 00 00 00 02 3C"), true));
        assert_eq!(s.received(&f), (hex("3E 01 01 00 00 00 00 02 3C"), false));
        let g = Frame { seq: 1, ..f };
        assert_eq!(s.received(&g), (hex("3E 01 00 00 00 00 00 01 3C"), true));
        // Receiving does not move the host's own bit
        assert_eq!(s.next, 0);
    }

    #[test]
    fn functions_and_the_setting_they_give() {
        assert_eq!(functions(Generation::V1, &hex("07 00 03 11 E1 E2")), Some(hex("11 E1 E2")));
        assert_eq!(functions(Generation::V2, &hex("07 00 02 E3 00 90 01")), Some(hex("E3 90")));
        assert_eq!(functions(Generation::V2, &hex("07 00 03 E3 00 90 01")), None);
        assert_eq!(mode_setting(Generation::V1, &hex("11 E1")), Some(ModeSetting::V1));
        assert_eq!(mode_setting(Generation::V1, &hex("11 E3")), None);
        assert_eq!(mode_setting(Generation::V2, &hex("E1 E3 E7")), Some(ModeSetting::V2(0x05)));
        assert_eq!(mode_setting(Generation::V2, &hex("E1 E3")), Some(ModeSetting::V2(0x02)));
        assert_eq!(mode_setting(Generation::V2, &hex("20 E1")), Some(ModeSetting::V2(0x00)));
        assert_eq!(mode_setting(Generation::V2, &hex("20 61")), None);
        assert_eq!(changeable(&hex("E3 02 00 00")), Some(true));
        assert_eq!(changeable(&hex("E3 02 01 00")), Some(false));
    }

    #[test]
    fn only_a_mode_change_alert_is_answered() {
        // The multipoint question (a frame of the device's): left unanswered
        let multipoint = one(&hex("3E 0C 00 00 00 00 04 99 00 07 01 B1 3C"));
        let a = alert(Generation::V2, &multipoint.payload).unwrap();
        assert_eq!(a, Alert { message: 0x07, action: 0x01 });
        assert_eq!(answer(Generation::V2, a), None);
        // The answer's frame layout (as the official app sends it)
        assert_eq!(frame(TYPE_COMMAND, 1, &hex("98 00 07 01")), hex("3E 0C 01 00 00 00 04 98 00 07 01 B1 3C"));
        // A connection mode change asking yes or no: yes, echoing its id
        assert_eq!(answer(Generation::V2, Alert { message: 0x00, action: 0x01 }), Some([0x98, 0x00, 0x00, 0x01]));
        assert_eq!(answer(Generation::V2, Alert { message: 0x76, action: 0x02 }), Some([0x98, 0x00, 0x76, 0x01]));
        assert_eq!(answer(Generation::V1, Alert { message: 0x01, action: 0x01 }), Some([0x98, 0x01, 0x01, 0x01]));
        // Information only, another message, or the other generation's type
        assert_eq!(answer(Generation::V2, Alert { message: 0x00, action: 0x00 }), None);
        assert_eq!(answer(Generation::V1, Alert { message: 0x02, action: 0x01 }), None);
        assert_eq!(answer(Generation::V2, Alert { message: 0x2A, action: 0x01 }), None);
        assert_eq!(alert(Generation::V1, &hex("99 00 01 01")), None);
    }

    use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
    use control::Protocol as _;

    #[test]
    fn noise_frames_v2() {
        let s = NcSetting::V2(0x17);
        assert_eq!(frame(TYPE_COMMAND, 1, &s.read()), hex("3E 0C 01 00 00 00 02 66 17 8C 3C"));
        // Ambient, voice, level 10, read: each mode written over it
        let f = hex("01 01 01 01 0A");
        assert_eq!(s.mode(&f), Some(Transparency));
        assert_eq!(s.write(&f, Anc), Some(hex("68 17 01 01 00 01 0A")));
        assert_eq!(s.write(&f, Off), Some(hex("68 17 01 00 01 01 0A")));
        let zero = hex("01 00 00 00 00");
        assert_eq!(s.mode(&zero), Some(Off));
        let w = |m| frame(TYPE_COMMAND, 0, &s.write(&zero, m).unwrap());
        assert_eq!(w(Anc), hex("3E 0C 00 00 00 00 07 68 17 01 01 00 00 00 94 3C"));
        let amb = s.write(&hex("01 01 00 01 0A"), Transparency).unwrap();
        assert_eq!(frame(TYPE_COMMAND, 1, &amb), hex("3E 0C 01 00 00 00 07 68 17 01 01 01 01 0A A1 3C"));
        let off = s.write(&hex("01 01 00 00 00"), Off).unwrap();
        assert_eq!(frame(TYPE_COMMAND, 0, &off), hex("3E 0C 00 00 00 00 07 68 17 01 00 00 00 00 93 3C"));
        // Answer and notification; another length is not this layout
        assert_eq!(s.parse(NC_NOTIFY, &hex("69 17 01 01 00 00 00")), Some(hex("01 01 00 00 00")));
        assert_eq!(s.parse(NC_ANSWER, &hex("67 17 01 01 00 00 00 02")), None);
        assert_eq!(s.parse(NC_ANSWER, &hex("67 19 01 01 00 00 00")), None);
        // Noise adaptation's bytes are kept
        let a = NcSetting::V2(0x19);
        let f = a.parse(NC_ANSWER, &hex("67 19 01 00 00 00 05 00 02")).unwrap();
        assert_eq!(a.write(&f, Anc), Some(hex("68 19 01 01 00 00 05 00 02")));
        // Ambient sound only
        let amb = NcSetting::V2Ambient;
        assert_eq!(amb.modes(&hex("01 00 00 05")), [Off, Transparency]);
        assert_eq!(amb.write(&hex("01 00 00 05"), Transparency), Some(hex("68 22 01 01 00 05")));
        assert_eq!(amb.write(&hex("01 00 00 05"), Anc), None);
    }

    #[test]
    fn noise_frames_v1() {
        let s = NcSetting::V1;
        // Dual/single/off type, read off
        let f = hex("00 02 02 01 00 00");
        assert_eq!(s.modes(&f), [Off, Anc, Transparency]);
        assert_eq!(s.mode(&f), Some(Off));
        assert_eq!(
            frame(TYPE_COMMAND, 0, &s.write(&f, Anc).unwrap()),
            hex("3E 0C 00 00 00 00 08 68 02 11 02 02 01 00 00 94 3C")
        );
        let level = hex("11 02 02 01 00 0A");
        assert_eq!(s.mode(&level), Some(Anc));
        assert_eq!(
            frame(TYPE_COMMAND, 1, &s.write(&level, Transparency).unwrap()),
            hex("3E 0C 01 00 00 00 08 68 02 11 02 00 01 00 0A 9D 3C")
        );
        // Wind noise reduction (single): no mode of ours
        assert_eq!(s.mode(&hex("11 02 01 01 00 00")), None);
        // On/off type: NC is value 1
        assert_eq!(s.write(&hex("00 00 00 01 00 00"), Anc), Some(hex("68 02 11 00 01 01 00 00")));
        assert_eq!(s.mode(&hex("01 00 01 01 00 00")), Some(Anc));
        // Level type: not offered, not written
        assert!(s.modes(&hex("00 01 05 01 00 00")).is_empty());
        assert_eq!(s.write(&hex("00 01 05 01 00 00"), Off), None);
        assert_eq!(nc_setting(Generation::V1, &hex("11 62")), Some(NcSetting::V1));
        assert_eq!(nc_setting(Generation::V2, &hex("67 6B 6D")), Some(NcSetting::V2(0x19)));
        assert_eq!(nc_setting(Generation::V2, &hex("67 6B")), Some(NcSetting::V2(0x17)));
        assert_eq!(nc_setting(Generation::V2, &hex("67")), Some(NcSetting::V2Ambient));
        assert_eq!(nc_setting(Generation::V2, &hex("62 69")), None);
    }

    #[test]
    fn batteries() {
        assert_eq!(battery_reads(Generation::V2, &hex("21 22 29 2A")), [[0x22, 0x09], [0x22, 0x0A]]);
        assert_eq!(battery_reads(Generation::V2, &hex("20 21")), [[0x22, 0x01]]);
        assert_eq!(battery_reads(Generation::V1, &hex("11 15 18")), [[0x10, 0x01], [0x10, 0x02]]);
        assert_eq!(frame(TYPE_COMMAND, 1, &[0x22, 0x01]), hex("3E 0C 01 00 00 00 02 22 01 32 3C"));
        assert_eq!(frame(TYPE_COMMAND, 0, &[0x22, 0x02]), hex("3E 0C 00 00 00 00 02 22 02 32 3C"));
        let lr = one(&hex("3E 0C 00 00 00 00 06 23 01 50 00 3D 2C 00 C2 3C"));
        let mut s = BudsStatus::default();
        assert!(battery(Generation::V2, &lr.payload, &mut s));
        assert_eq!(s.left, Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 60, charging: false }));
        // A bud in the case (level 0), a notification of the case charging
        assert!(battery(Generation::V2, &hex("25 09 00 00 37 01 0A 0A"), &mut s));
        assert_eq!(s.left, None);
        assert_eq!(s.right, Some(BudBattery { percent: 55, charging: true }));
        assert!(battery(Generation::V1, &hex("13 02 40 01"), &mut s));
        assert_eq!(s.case, Some(BudBattery { percent: 64, charging: true }));
        // The single battery of headphones is not a bud's
        assert!(!battery(Generation::V2, &hex("23 00 46 00"), &mut s));
        assert!(!battery(Generation::V1, &hex("23 01 50 00 3C 00"), &mut s));
    }

    /// A command frame from the headphones
    fn device(seq: u8, payload: &str) -> Vec<u8> {
        frame(TYPE_COMMAND, seq, &hex(payload))
    }

    fn ack(seq: u8) -> Vec<u8> {
        frame(TYPE_ACK, seq, &[])
    }

    /// Runs the handshake of second-generation headphones with noise
    /// control and L/R batteries; ends with nothing in flight
    fn ready_v2() -> (Noise, Out) {
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        assert!(out.take_sent().is_empty());
        // Nothing before the hold ends
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("3E 0C 00 00 00 00 02 00 00 0E 3C")]);
        // The ACK and the answer in one piece
        let mut data = ack(1);
        data.extend(device(0, "01 00 03 00 00 00 00 00"));
        p.received(&data, &mut out);
        assert_eq!(out.take_sent(), [ack(1), hex("3E 0C 01 00 00 00 02 06 00 15 3C")]);
        p.received(&ack(0), &mut out);
        assert!(out.take_sent().is_empty());
        // The list in pieces: 6B (NC), 21 (L/R battery)
        let list = device(1, "07 00 02 6B 00 21 00");
        for piece in list.chunks(4) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.take_sent(), [ack(0), frame(TYPE_COMMAND, 0, &hex("66 17"))]);
        p.received(&ack(1), &mut out);
        assert_eq!(out.take_sent(), [frame(TYPE_COMMAND, 1, &hex("22 01"))]);
        assert!(out.status.noise_modes.is_empty());
        p.received(&device(0, "67 17 01 01 00 00 00"), &mut out);
        assert_eq!(out.take_sent(), [ack(1)]);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
        p.received(&ack(0), &mut out);
        p.received(&device(1, "23 01 50 00 3C 00"), &mut out);
        assert_eq!(out.take_sent(), [ack(0)]);
        assert_eq!(out.status.right, Some(BudBattery { percent: 60, charging: false }));
        assert!(p.flight.is_none() && p.queue.is_empty());
        (p, out)
    }

    #[test]
    fn a_run_by_hand() {
        let (mut p, mut out) = ready_v2();
        // A write, acknowledged, then notified
        p.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [frame(TYPE_COMMAND, 0, &hex("68 17 01 01 01 00 00"))]);
        assert_eq!(out.status.noise, Some(Anc));
        p.received(&ack(1), &mut out);
        p.received(&device(0, "69 17 01 01 01 00 00"), &mut out);
        assert_eq!(out.take_sent(), [ack(1)]);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(p.asking.is_none());
        // A button on the headphones: notified
        p.received(&device(1, "69 17 01 00 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // The same frame again (our ACK lost): acknowledged again
        p.received(&device(1, "69 17 01 00 01 00 00"), &mut out);
        assert_eq!(out.take_sent(), [ack(0), ack(0)]);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn a_write_without_notification_is_read_back_and_refused() {
        let (mut p, mut out) = ready_v2();
        p.set_noise(Off, &mut out);
        let write = frame(TYPE_COMMAND, 0, &hex("68 17 01 00 00 00 00"));
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        // No ACK in time: the same frame again
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        p.received(&ack(1), &mut out);
        // No notification: read back
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [frame(TYPE_COMMAND, 1, &hex("66 17"))]);
        p.received(&ack(0), &mut out);
        // They still report NC: not taken
        p.received(&device(0, "67 17 01 01 00 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(p.asking.is_none());
        assert_eq!(out.status.noise_modes.len(), 3);
    }

    #[test]
    fn no_answer_offers_nothing() {
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        // Each protocol request acknowledged, never answered: three tries
        let mut seq = 0;
        for _ in 0..INIT_TRIES {
            let t = p.deadline().unwrap();
            p.timer(t, &mut out);
            assert_eq!(out.take_sent(), [frame(TYPE_COMMAND, seq, &PROTOCOL_INFO)]);
            seq = 1 - seq;
            p.received(&ack(seq), &mut out);
            assert!(p.waiting.is_some());
        }
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.phase, Phase::Done);
        assert!(p.deadline().is_none());
        assert!(out.status.noise_modes.is_empty());
        p.set_noise(Anc, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn an_alert_is_acknowledged_not_answered() {
        let (mut p, mut out) = ready_v2();
        p.received(&device(0, "99 00 07 01"), &mut out);
        assert_eq!(out.take_sent(), [ack(1)]);
    }

    /// Another app's channel: its handshake with second-generation
    /// headphones with noise control and L/R batteries, in both directions
    fn watched_v2() -> (Noise, Out) {
        let mut p = Noise::default();
        let mut out = Out::default();
        let app = |p: &mut Noise, out: &mut Out, bytes: &[u8]| p.observe(bytes, false, out);
        app(&mut p, &mut out, &hex("3E 0C 00 00 00 00 02 00 00 0E 3C"));
        let mut d = ack(1);
        d.extend(device(0, "01 00 03 00 00 00 00 00"));
        p.observe(&d, true, &mut out);
        app(&mut p, &mut out, &ack(1));
        // The app's request and the list, cut and interleaved
        let request = hex("3E 0C 01 00 00 00 02 06 00 15 3C");
        let list = device(1, "07 00 03 6B 00 21 00 E3 00");
        app(&mut p, &mut out, &request[..5]);
        p.observe(&list[..6], true, &mut out);
        app(&mut p, &mut out, &request[5..]);
        p.observe(&list[6..], true, &mut out);
        // The table-2 list says nothing of noise control
        p.observe(&frame(TYPE_COMMAND_2, 0, &hex("07 00 01 62 00")), true, &mut out);
        assert_eq!(p.setting, Some(NcSetting::V2(0x17)));
        assert_eq!(out.status.noise, None);
        assert!(out.take_sent().is_empty());
        (p, out)
    }

    #[test]
    fn another_apps_channel_shows_the_mode() {
        let (mut p, mut out) = watched_v2();
        // The app reads; the answer in pieces, the app's ACK in between
        p.observe(&frame(TYPE_COMMAND, 0, &hex("66 17")), false, &mut out);
        let answer = device(0, "67 17 01 01 00 00 00");
        p.observe(&answer[..4], true, &mut out);
        p.observe(&ack(1), false, &mut out);
        p.observe(&answer[4..], true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // The app's write alone shows nothing; the notification does
        p.observe(&frame(TYPE_COMMAND, 1, &hex("68 17 01 01 01 00 00")), false, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        let mut d = ack(0);
        d.extend(device(1, "69 17 01 01 01 00 00"));
        p.observe(&d, true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        // A button: notified
        p.observe(&device(0, "69 17 01 00 01 00 00"), true, &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // Batteries as in the active mode
        p.observe(&device(1, "23 01 50 00 3C 00"), true, &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 80, charging: false }));
        assert!(out.status.noise_modes.is_empty());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_channel_without_context_shows_nothing() {
        // No protocol answer seen: no generation, no setting
        let mut p = Noise::default();
        let mut out = Out::default();
        p.observe(&device(0, "07 00 02 6B 00 21 00"), true, &mut out);
        p.observe(&device(1, "69 17 01 01 00 00 00"), true, &mut out);
        p.observe(&device(0, "23 01 50 00 3C 00"), true, &mut out);
        assert_eq!(out.status, BudsStatus::default());
        // A generation but no list
        p.observe(&device(1, "01 00 03 00 00 00 00 00"), true, &mut out);
        p.observe(&device(0, "69 17 01 01 00 00 00"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // A list without noise control
        p.observe(&device(1, "07 00 01 21 00"), true, &mut out);
        p.observe(&device(0, "69 17 01 01 00 00 00"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // The app's frames teach nothing
        let mut p = Noise::default();
        p.observe(&device(0, "01 00 03 00 00 00 00 00"), false, &mut out);
        p.observe(&device(1, "07 00 02 6B 00 21 00"), false, &mut out);
        p.observe(&device(0, "69 17 01 01 00 00 00"), false, &mut out);
        assert_eq!(out.status.noise, None);
        assert!(p.generation.is_none());
    }

    #[test]
    fn another_apps_channel_ignores_what_it_cannot_place() {
        let (mut p, mut out) = watched_v2();
        p.observe(&device(0, "69 17 01 01 00 00 00"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // Another setting's sub-type, a wrong length, a broken checksum,
        // the connection mode, table 2, garbage
        p.observe(&device(1, "69 19 01 00 00 00 00 00 00"), true, &mut out);
        p.observe(&device(0, "69 17 01 00 00 00"), true, &mut out);
        p.observe(&hex("3E 0C 00 00 00 00 07 69 17 01 00 00 00 00 FF 3C"), true, &mut out);
        p.observe(&device(1, "E9 02 00"), true, &mut out);
        p.observe(&frame(TYPE_COMMAND_2, 0, &hex("69 17 01 00 00 00 00")), true, &mut out);
        p.observe(b"AT+BRSF=0\r\nOK\r\n", true, &mut out);
        p.observe(&[0x3E; 40], true, &mut out);
        p.observe(&(0..=255).collect::<Vec<u8>>(), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // First generation: its own layout, wind noise reduction is no mode
        let mut p = Noise::default();
        let mut out = Out::default();
        p.observe(&hex("3E 0C 00 00 00 00 04 01 00 40 10 61 3C"), true, &mut out);
        p.observe(&device(1, "07 00 02 62 15"), true, &mut out);
        assert_eq!(p.setting, Some(NcSetting::V1));
        p.observe(&device(0, "67 02 11 02 02 01 00 00"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        p.observe(&device(1, "69 02 11 02 01 01 00 00"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // Level type: none of our modes
        p.observe(&device(0, "69 02 00 01 05 01 00 00"), true, &mut out);
        assert_eq!(out.status.noise, None);
    }
}

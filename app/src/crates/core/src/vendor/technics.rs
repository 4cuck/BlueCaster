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
//! earbuds answered it with a Technics model id: 0x0070 to 0x0073 (EAH-AZ80)
//! or 0x00A0 to 0x00A3 (EAH-AZ100), one per region. Other models get
//! nothing. The connection mode is read with 0x0010 and written
//! with 0x0011, one byte: 0x00 connection priority, 0x01 sound quality
//! priority, 0x10 and 0x11 the same with LDAC. LDAC is asked for as 0x11, the
//! value read from earbuds playing LDAC; 0x10 is left as it is, as LDAC is in
//! it. A change is expected to drop the link.
//!
//! Connected to three devices, the earbuds are thought to leave LDAC out
//! whatever the mode. Multipoint (0x0032) is therefore read, but never
//! written: with three devices, the mode is left as it is and the log says
//! why.
//!
//! While a stream runs, the same channel carries noise control, the
//! batteries and, on the EAH-AZ100, the equalizer's presets ([`CONTROL`]).
//! Noise control (0x000A read, 0x000B write) is `mode, noise cancelling
//! level, ambient level`, mode 0 off, 1 noise cancelling, 2 ambient; a write
//! sends back the levels read, as the earbuds refuse others, and is read
//! back before it is shown. The earbuds send the same read's value in a
//! notice when a touch changes the mode. Each bud's battery is read by role
//! (0x0CD6: the bud that holds the link, or the other one), placed left or
//! right by 0x0CD4, and the case's with 0x0040; no charging state is known.
//! The batteries are read again every few minutes. The EAH-AZ100's preset is
//! the chip maker's equalizer module 0 (0x0901 read, 0x0900 write); which
//! presets a model has is not known, so one refused or not read back is no
//! longer offered. Writes keep half a second apart.
//!
//! Only the commands named here are sent. Factory reset, power off, pairing,
//! the LE Audio switch (it removes every pairing), role switch, firmware
//! update and the other commands that change what the earbuds store are
//! never sent.
//!
//! Panasonic's company id in a Device ID record is assumed, not seen: the
//! models known give the chip maker's id instead. For noise control, such
//! earbuds are probed ([`super::probe`]) when they list the control service
//! and no other maker claims them: the model read alone, once, and only an
//! answer with an EAH-AZ80 or EAH-AZ100 id makes them Technics earbuds. The
//! codec switch still needs a claim.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudBattery, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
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

/// The Technics models known, by the id they answer the model read with
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Model {
    /// EAH-AZ80
    Az80,
    /// EAH-AZ100
    Az100,
}

/// A model id's model: each model has four ids, one per region
fn model_of(id: u16) -> Option<Model> {
    match id {
        0x0070..=0x0073 => Some(Model::Az80),
        0x00A0..=0x00A3 => Some(Model::Az100),
        _ => None,
    }
}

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
        [lo, hi, ..] => Some(u16::from_le_bytes([lo, hi])).filter(|&m| model_of(m).is_some()),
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
        if !sendable(command) {
            tracing::warn!("Technics: {command:#06X} is never sent");
            return Err(Wait::Timeout);
        }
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

/// Noise control, the batteries and the EAH-AZ100's equalizer presets
/// ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Buds::new()) };

/// Noise control: `mode, noise cancelling level, ambient level`
const NOISE_READ: u16 = 0x000A;
const NOISE_WRITE: u16 = 0x000B;
/// The case's battery: `percent`
const CASE_BATTERY: u16 = 0x0040;
/// Which side the bud holding the link is: 0 left, 1 right
const AGENT_SIDE: u16 = 0x0CD4;
/// A bud's battery, by role (0 the bud holding the link, 1 the other):
/// `role, percent`, in a notice after a status-only answer
const BATTERY: u16 = 0x0CD6;
/// The equalizer's preset (EAH-AZ100): module 0 (two bytes), then the index
const EQ_READ: u16 = 0x0901;
const EQ_WRITE: u16 = 0x0900;
const EQ_MODULE: [u8; 2] = [0x00, 0x00];

/// The commands this module sends; any other is never sent
const SENT: [u16; 11] = [
    MODEL_READ,
    MODE_READ,
    MODE_WRITE,
    MULTIPOINT_READ,
    NOISE_READ,
    NOISE_WRITE,
    CASE_BATTERY,
    AGENT_SIDE,
    BATTERY,
    EQ_READ,
    EQ_WRITE,
];

/// Commands never sent whatever happens: factory reset, power off, demo
/// mode, pairing, the LE Audio switch (it removes every pairing), role
/// switch, writes of the model, colour, keys, voice prompts, logs and
/// settings stores, and every firmware update command
fn denied(command: u16) -> bool {
    matches!(
        command,
        0x0001
            | 0x0003
            | 0x0018
            | 0x001A
            | 0x001B
            | 0x0029
            | 0x002B
            | 0x002D
            | 0x002F
            | 0x0030
            | 0x0039
            | 0x0041
            | 0x0042
            | 0x0044..=0x0048
            | 0x004B
            | 0x004F..=0x0052
            | 0x0054
            | 0x005A
            | 0x005D
            | 0x0062
            | 0x0065
            | 0x006B
            | 0x0CD7
    ) || matches!(command >> 8, 0x04 | 0x07 | 0x0A | 0x1C)
}

/// Whether the module may send `command`
fn sendable(command: u16) -> bool {
    SENT.contains(&command) && !denied(command)
}

const NOISE_OFF: u8 = 0x00;
const NOISE_CANCELLING: u8 = 0x01;
const NOISE_AMBIENT: u8 = 0x02;
const NOISE_MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

const ROLE_AGENT: u8 = 0x00;
const ROLE_PARTNER: u8 = 0x01;

/// The equalizer's presets (index, name), as Technics' app names them.
/// Which ones a model has is not known: one the earbuds refuse, or do not
/// read back, is no longer offered.
const EQ_PRESETS: [(u8, &str); 9] = [
    (0, "Off"),
    (1, "Bass Enhancer"),
    (2, "Clear Voice"),
    (4, "Bass Enhancer 2"),
    (5, "Clear Voice 2"),
    (9, "Super Bass Enhancer"),
    (3, "Custom"),
    (10, "Custom 2"),
    (11, "Custom 3"),
];

/// Between two writes at least, as Technics' app does
const WRITE_GAP: Duration = Duration::from_millis(500);
/// From a write to its first read-back, then between read-backs
const READ_BACKS: [Duration; 3] = [Duration::from_secs(1), Duration::from_secs(1), Duration::from_secs(2)];
/// The batteries are read again so often (the earbuds report no change)
const BATTERIES_AGAIN: Duration = Duration::from_secs(300);

/// Whether the earbuds are Technics' ones
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Gate {
    /// The model read is out: nothing else is sent until it is answered
    Asking,
    Known(Model),
    /// Another model, or no answer: nothing more is sent
    Wrong,
}

/// A value asked for, until the earbuds read it back or not
struct Pending<T> {
    value: T,
    /// When it is read back next; None while that read runs
    read_at: Option<Instant>,
    reads: u8,
}

impl<T> Pending<T> {
    fn new(value: T, now: Instant) -> Pending<T> {
        Pending { value, read_at: Some(now + READ_BACKS[0]), reads: 0 }
    }

    /// A read-back ended without the value: true when that was the last
    fn missed(&mut self, now: Instant) -> bool {
        if self.read_at.is_some() {
            return false;
        }
        match READ_BACKS.get(usize::from(self.reads)) {
            Some(&gap) => {
                self.read_at = Some(now + gap);
                false
            }
            None => true,
        }
    }
}

/// The control protocol on one channel ([`Protocol`])
struct Buds {
    frames: Frames,
    gate: Gate,
    /// Requests not sent yet: one is sent at a time
    queue: VecDeque<(u16, Vec<u8>)>,
    /// The request sent, and when its answer is given up
    waiting: Option<(u16, Vec<u8>, Instant)>,
    last_write: Option<Instant>,
    /// The levels read with the mode, written back with any mode
    levels: Option<[u8; 2]>,
    noise_asked: Option<Pending<NoiseMode>>,
    /// The bud holding the link is the left one
    agent_left: Option<bool>,
    batteries_at: Option<Instant>,
    eq_index: Option<u8>,
    /// Presets refused or not read back
    eq_dropped: Vec<u8>,
    eq_asked: Option<Pending<u8>>,
}

impl Buds {
    fn new() -> Buds {
        Buds {
            frames: Frames::default(),
            gate: Gate::Asking,
            queue: VecDeque::new(),
            waiting: None,
            last_write: None,
            levels: None,
            noise_asked: None,
            agent_left: None,
            batteries_at: None,
            eq_index: None,
            eq_dropped: Vec::new(),
            eq_asked: None,
        }
    }

    fn model(&self) -> Option<Model> {
        match self.gate {
            Gate::Known(m) => Some(m),
            _ => None,
        }
    }

    fn push(&mut self, command: u16, payload: &[u8]) {
        // Nothing but the model read before the model is known
        if !sendable(command) || (command != MODEL_READ && self.model().is_none()) {
            tracing::warn!("Technics: {command:#06X} is never sent here");
            return;
        }
        self.queue.push_back((command, payload.to_vec()));
    }

    fn is_write(command: u16) -> bool {
        matches!(command, NOISE_WRITE | EQ_WRITE | MODE_WRITE)
    }

    /// When the next request may go (`now`: at once); None: nothing to
    /// send, or an answer waited for. A write keeps its gap to the last one.
    fn send_at(&self, now: Instant) -> Option<Instant> {
        if self.waiting.is_some() {
            return None;
        }
        let &(command, _) = self.queue.front()?;
        Some(match self.last_write {
            Some(t) if Self::is_write(command) => (t + WRITE_GAP).max(now),
            _ => now,
        })
    }

    /// Sends the next request once the one before is answered or given up
    fn send_next(&mut self, now: Instant, out: &mut Out) {
        if self.send_at(now).is_none_or(|t| t > now) {
            return;
        }
        let Some((command, payload)) = self.queue.pop_front() else { return };
        if Self::is_write(command) {
            self.last_write = Some(now);
        }
        out.send(frame(command, &payload));
        self.waiting = Some((command, payload, now + ANSWER_TIMEOUT));
    }

    /// Whether `command` waits to be sent or for its answer
    fn asking(&self, command: u16) -> bool {
        self.waiting.as_ref().is_some_and(|(c, ..)| *c == command) || self.queue.iter().any(|(c, _)| *c == command)
    }

    /// The model known: the reads that follow
    fn known(&mut self, model: Model) {
        self.gate = Gate::Known(model);
        self.push(NOISE_READ, &[]);
        self.read_batteries();
        if model == Model::Az100 {
            self.push(EQ_READ, &EQ_MODULE);
        }
    }

    fn read_batteries(&mut self) {
        self.push(AGENT_SIDE, &[]);
        self.push(BATTERY, &[ROLE_AGENT]);
        self.push(BATTERY, &[ROLE_PARTNER]);
        self.push(CASE_BATTERY, &[]);
        self.batteries_at = Some(Instant::now() + BATTERIES_AGAIN);
    }

    fn on_frame(&mut self, f: &Frame, now: Instant, out: &mut Out) {
        let Some(r) = reply(f, f.command) else { return };
        // A read's value may follow its status in a notice; the model read
        // ends with its answer only
        let ends =
            !(r == Reply::Status && !Self::is_write(f.command)) && (self.gate != Gate::Asking || f.kind == ANSWER);
        let asked = match &self.waiting {
            Some((c, p, _)) if *c == f.command && ends => {
                let p = p.clone();
                self.waiting = None;
                Some(p)
            }
            _ => None,
        };
        match self.gate {
            // Only an answer (5B) to the model read tells the model
            Gate::Asking if f.command == MODEL_READ && f.kind == ANSWER => match r {
                Reply::Status => {}
                Reply::Value(v) => match technics_model(&v).and_then(model_of) {
                    Some(m) => {
                        tracing::info!("Technics: model {:#06X}", u16::from_le_bytes([v[0], v[1]]));
                        self.known(m);
                    }
                    None => {
                        tracing::info!("Technics: the model read gave no Technics model id, nothing more is sent");
                        self.gate = Gate::Wrong;
                    }
                },
                _ => {
                    tracing::info!("Technics: the model read answered {r:?}, nothing more is sent");
                    self.gate = Gate::Wrong;
                }
            },
            Gate::Known(model) => self.on_known(model, f, r, asked, now, out),
            _ => {}
        }
    }

    /// A frame of Technics earbuds; `asked`: the payload of the request it
    /// answers
    fn on_known(&mut self, model: Model, f: &Frame, r: Reply, asked: Option<Vec<u8>>, now: Instant, out: &mut Out) {
        match (f.command, r) {
            (NOISE_READ, Reply::Value(v)) => self.on_noise(&v, f.kind == ANSWER, now, out),
            (NOISE_WRITE, Reply::Refused(status)) => {
                if let Some(a) = self.noise_asked.take() {
                    tracing::info!("Technics: {:?} refused (status {status:#04X})", a.value);
                }
            }
            (AGENT_SIDE, Reply::Value(v)) => match v.first() {
                Some(&side @ 0..=1) => self.agent_left = Some(side == 0),
                _ => tracing::info!("Technics: side of {} bytes not understood", v.len()),
            },
            (BATTERY, Reply::Value(v)) => match *v.as_slice() {
                [role, percent, ..] => self.on_battery(role, Some(percent), out),
                _ => tracing::info!("Technics: battery of {} bytes not understood", v.len()),
            },
            // Not available (the other bud away): that side unknown
            (BATTERY, Reply::Refused(_)) => {
                if let Some(&role) = asked.as_ref().and_then(|p| p.first()) {
                    self.on_battery(role, None, out);
                }
            }
            (CASE_BATTERY, Reply::Value(v)) => {
                out.status.case =
                    v.first().filter(|&&p| p <= 100).map(|&percent| BudBattery { percent, charging: false });
            }
            (EQ_READ, Reply::Value(v)) if model == Model::Az100 => match *v.as_slice() {
                [0x00, 0x00, index, ..] => self.on_eq(index, f.kind == ANSWER, now, out),
                _ => tracing::info!("Technics: equalizer of {} bytes not understood", v.len()),
            },
            (EQ_WRITE, Reply::Refused(status)) => {
                if let Some(a) = self.eq_asked.take() {
                    tracing::info!("Technics: equalizer preset {} refused (status {status:#04X})", a.value);
                    self.drop_preset(a.value, out);
                }
            }
            _ => {}
        }
    }

    /// The mode and levels read, or sent on their own (a touch on the
    /// earbuds); `read`: as the answer to a read
    fn on_noise(&mut self, v: &[u8], read: bool, now: Instant, out: &mut Out) {
        let [value, nc, ambient, ..] = *v else {
            tracing::info!("Technics: noise control of {} bytes not understood", v.len());
            return;
        };
        let mode = match value {
            NOISE_OFF => Some(NoiseMode::Off),
            NOISE_CANCELLING => Some(NoiseMode::NoiseCancellation),
            NOISE_AMBIENT => Some(NoiseMode::Transparency),
            _ => None,
        };
        if self.levels.is_none() {
            tracing::info!("Technics: noise control reported ({mode:?})");
        }
        self.levels = Some([nc, ambient]);
        if let Some(a) = self.noise_asked.as_mut() {
            if Some(a.value) == mode {
                tracing::info!("Technics: {:?} in force", a.value);
                self.noise_asked = None;
            } else if read && a.missed(now) {
                tracing::info!("Technics: {:?} not read back", a.value);
                self.noise_asked = None;
            }
        }
        out.status.noise = mode;
        out.status.noise_modes = NOISE_MODES.to_vec();
    }

    /// A bud's battery by role; None: not available
    fn on_battery(&mut self, role: u8, percent: Option<u8>, out: &mut Out) {
        let Some(agent_left) = self.agent_left else { return };
        let left = match role {
            ROLE_AGENT => agent_left,
            ROLE_PARTNER => !agent_left,
            _ => return,
        };
        // No charging state is known: shown as not charging
        let b = percent.filter(|&p| p <= 100).map(|percent| BudBattery { percent, charging: false });
        if left {
            out.status.left = b;
        } else {
            out.status.right = b;
        }
    }

    /// The presets offered
    fn offered(&self) -> Vec<(u8, &'static str)> {
        EQ_PRESETS.into_iter().filter(|(i, _)| !self.eq_dropped.contains(i)).collect()
    }

    fn update_eq(&self, out: &mut Out) {
        let offered = self.offered();
        out.status.eq = self.eq_index.map(|index| EqStatus {
            presets: offered.iter().map(|(_, name)| name.to_string()).collect(),
            preset: offered.iter().position(|(i, _)| *i == index).map(|p| p as u32),
            bands: Vec::new(),
            gains: Vec::new(),
        });
    }

    fn drop_preset(&mut self, index: u8, out: &mut Out) {
        if !self.eq_dropped.contains(&index) {
            self.eq_dropped.push(index);
        }
        self.update_eq(out);
    }

    /// The preset in force read
    fn on_eq(&mut self, index: u8, read: bool, now: Instant, out: &mut Out) {
        if self.eq_index.is_none() {
            tracing::info!("Technics: equalizer preset reported ({index})");
        }
        // In force: offered again
        self.eq_dropped.retain(|&i| i != index);
        if let Some(a) = self.eq_asked.as_mut() {
            if a.value == index {
                tracing::info!("Technics: equalizer preset {index} in force");
                self.eq_asked = None;
            } else if read && a.missed(now) {
                let a = self.eq_asked.take().expect("asked");
                tracing::info!("Technics: equalizer preset {} not read back, no longer offered", a.value);
                self.eq_index = Some(index);
                self.drop_preset(a.value, out);
                return;
            }
        }
        self.eq_index = Some(index);
        self.update_eq(out);
    }
}

impl Protocol for Buds {
    fn name(&self) -> &'static str {
        "Technics"
    }

    /// The model read alone: Technics' commands mean other things to other
    /// earbuds of the same chip maker
    fn start(&mut self, out: &mut Out) {
        self.push(MODEL_READ, &[]);
        self.send_next(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for f in self.frames.feed(data) {
            self.on_frame(&f, now, out);
        }
        self.send_next(now, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        // The levels read go back with the mode: other levels are refused
        let (Some(_), Some([nc, ambient])) = (self.model(), self.levels) else { return };
        let value = match mode {
            NoiseMode::Off => NOISE_OFF,
            NoiseMode::NoiseCancellation => NOISE_CANCELLING,
            NoiseMode::Transparency => NOISE_AMBIENT,
            NoiseMode::Adaptive => return,
        };
        let now = Instant::now();
        self.queue.retain(|(c, _)| *c != NOISE_WRITE);
        self.push(NOISE_WRITE, &[value, nc, ambient]);
        self.noise_asked = Some(Pending::new(mode, now));
        self.send_next(now, out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if self.model() != Some(Model::Az100) {
            return;
        }
        let Some(&(index, _)) = self.offered().get(preset) else { return };
        let now = Instant::now();
        self.queue.retain(|(c, _)| *c != EQ_WRITE);
        self.push(EQ_WRITE, &[EQ_MODULE[0], EQ_MODULE[1], index]);
        self.eq_asked = Some(Pending::new(index, now));
        self.send_next(now, out);
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.waiting.as_ref().map(|(.., t)| *t),
            self.send_at(Instant::now()),
            self.noise_asked.as_ref().and_then(|a| a.read_at),
            self.eq_asked.as_ref().and_then(|a| a.read_at),
            self.batteries_at,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((command, _, until)) = &self.waiting
            && now >= *until
        {
            let command = *command;
            self.waiting = None;
            if command == MODEL_READ {
                tracing::info!("Technics: no answer to the model read, nothing more is sent");
                self.gate = Gate::Wrong;
                self.queue.clear();
            } else {
                tracing::info!("Technics: no answer to {command:#06X}");
                if command == NOISE_READ
                    && let Some(a) = self.noise_asked.as_mut()
                    && a.missed(now)
                {
                    self.noise_asked = None;
                }
                if command == EQ_READ
                    && let Some(a) = self.eq_asked.as_mut()
                    && a.missed(now)
                {
                    self.eq_asked = None;
                }
            }
        }
        if let Some(a) = self.noise_asked.as_mut()
            && a.read_at.is_some_and(|t| now >= t)
        {
            a.read_at = None;
            a.reads += 1;
            self.push(NOISE_READ, &[]);
        }
        if let Some(a) = self.eq_asked.as_mut()
            && a.read_at.is_some_and(|t| now >= t)
        {
            a.read_at = None;
            a.reads += 1;
            self.push(EQ_READ, &EQ_MODULE);
        }
        if self.model().is_some() && self.batteries_at.is_some_and(|t| now >= t) && !self.asking(BATTERY) {
            self.read_batteries();
        }
        self.send_next(now, out);
    }

    /// The model read got no answer, or no Technics model id: not Technics
    /// earbuds
    fn wrong_place(&self) -> bool {
        self.gate == Gate::Wrong
    }

    /// Nothing to change: the model read is all that goes out before the
    /// answer, and it is sent once
    fn probe(&mut self) {}

    fn identified(&self) -> bool {
        self.model().is_some()
    }

    /// The earbuds' answers and notices only, once one of them gave a
    /// Technics model id
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        let now = Instant::now();
        for f in self.frames.feed(data) {
            let Some(r) = reply(&f, f.command) else { continue };
            match (self.gate, f.command, &r) {
                (Gate::Asking, MODEL_READ, Reply::Value(v)) if f.kind == ANSWER => {
                    self.gate = technics_model(v).and_then(model_of).map_or(Gate::Wrong, Gate::Known);
                }
                // Taken in: unknown until reported
                (Gate::Known(_), NOISE_WRITE, Reply::Status) => out.status.noise = None,
                (Gate::Known(_), EQ_WRITE, Reply::Status) => {
                    self.eq_index = None;
                    self.update_eq(out);
                }
                (Gate::Known(model), ..) => self.on_known(model, &f, r, None, now, out),
                _ => {}
            }
        }
        // Nothing is ever asked while watching
        self.queue.clear();
        self.noise_asked = None;
        self.eq_asked = None;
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

    /// A frame the earbuds send: an answer (5B) or a notice (5D)
    fn from_buds(kind: u8, command: u16, payload: &[u8]) -> Vec<u8> {
        let mut f = vec![HEAD, kind];
        f.extend((payload.len() as u16 + 2).to_le_bytes());
        f.extend(command.to_le_bytes());
        f.extend(payload);
        f
    }

    /// The command and payload of a frame sent
    fn sent_of(f: &[u8]) -> (u16, Vec<u8>) {
        let got = Frames::default().feed(f);
        assert_eq!(got.len(), 1, "{f:02X?}");
        assert_eq!(got[0].kind, COMMAND);
        (got[0].command, got[0].payload.clone())
    }

    /// The earbuds' answer to a request, as a Technics pair would give it
    /// (model `id`, agent left, buds 70 % and 60 %, case 100 %, noise
    /// cancelling 100/76, preset Bass Enhancer)
    fn answer_of(id: u16, command: u16, payload: &[u8]) -> Vec<u8> {
        match command {
            MODEL_READ => {
                let mut v = vec![0x00];
                v.extend(id.to_le_bytes());
                v.extend(hex("00 FA F9 01"));
                from_buds(ANSWER, MODEL_READ, &v)
            }
            NOISE_READ => from_buds(ANSWER, NOISE_READ, &hex("00 01 64 4C")),
            AGENT_SIDE => from_buds(ANSWER, AGENT_SIDE, &hex("00 00")),
            BATTERY => {
                let role = payload[0];
                let mut f = from_buds(ANSWER, BATTERY, &[0x00]);
                f.extend(from_buds(NOTICE, BATTERY, &[0x00, role, if role == 0 { 70 } else { 60 }]));
                f
            }
            CASE_BATTERY => from_buds(ANSWER, CASE_BATTERY, &hex("00 64")),
            EQ_READ => from_buds(ANSWER, EQ_READ, &hex("00 00 00 01")),
            NOISE_WRITE | EQ_WRITE => from_buds(ANSWER, command, &[0x00]),
            _ => panic!("{command:#06X} not expected"),
        }
    }

    /// Answers every request as it is sent, until nothing more goes out;
    /// the requests
    fn answer_all(p: &mut Buds, out: &mut Out, id: u16) -> Vec<(u16, Vec<u8>)> {
        let mut all = Vec::new();
        while let Some(f) = out.take_sent().pop() {
            let (command, payload) = sent_of(&f);
            all.push((command, payload.clone()));
            p.received(&answer_of(id, command, &payload), out);
        }
        all
    }

    /// The start with model `id`: every read answered
    fn started(id: u16) -> (Buds, Out, Vec<(u16, Vec<u8>)>) {
        let mut p = Buds::new();
        let mut out = Out::default();
        p.start(&mut out);
        let sent = answer_all(&mut p, &mut out, id);
        (p, out, sent)
    }

    #[test]
    fn control_frames() {
        assert_eq!(frame(NOISE_READ, &[]), hex("05 5A 02 00 0A 00"));
        assert_eq!(frame(NOISE_WRITE, &[NOISE_CANCELLING, 0x64, 0x4C]), hex("05 5A 05 00 0B 00 01 64 4C"));
        assert_eq!(frame(NOISE_WRITE, &[NOISE_AMBIENT, 0x64, 0x4C]), hex("05 5A 05 00 0B 00 02 64 4C"));
        assert_eq!(frame(NOISE_WRITE, &[NOISE_OFF, 0x64, 0x4C]), hex("05 5A 05 00 0B 00 00 64 4C"));
        assert_eq!(frame(CASE_BATTERY, &[]), hex("05 5A 02 00 40 00"));
        assert_eq!(frame(BATTERY, &[ROLE_AGENT]), hex("05 5A 03 00 D6 0C 00"));
        assert_eq!(frame(BATTERY, &[ROLE_PARTNER]), hex("05 5A 03 00 D6 0C 01"));
        assert_eq!(frame(AGENT_SIDE, &[]), hex("05 5A 02 00 D4 0C"));
        assert_eq!(frame(EQ_READ, &EQ_MODULE), hex("05 5A 04 00 01 09 00 00"));
        assert_eq!(frame(EQ_WRITE, &[0x00, 0x00, 0x02]), hex("05 5A 05 00 00 09 00 00 02"));
        // The answers
        let r = |bytes: &str, command| reply(&one(&hex(bytes)), command);
        assert_eq!(r("05 5B 06 00 0A 00 00 02 64 64", NOISE_READ), Some(Reply::Value(hex("02 64 64"))));
        assert_eq!(r("05 5B 03 00 0B 00 00", NOISE_WRITE), Some(Reply::Status));
        assert_eq!(r("05 5B 06 00 01 09 00 00 00 01", EQ_READ), Some(Reply::Value(hex("00 00 01"))));
        assert_eq!(r("05 5B 03 00 D6 0C 00", BATTERY), Some(Reply::Status));
        assert_eq!(r("05 5D 05 00 D6 0C 00 00 46", BATTERY), Some(Reply::Value(hex("00 46"))));
        assert_eq!(r("05 5B 04 00 40 00 00 64", CASE_BATTERY), Some(Reply::Value(hex("64"))));
        assert_eq!(r("05 5B 04 00 D4 0C 00 00", AGENT_SIDE), Some(Reply::Value(hex("00"))));
    }

    #[test]
    fn models_by_id() {
        for id in 0x0070..=0x0073 {
            assert_eq!(model_of(id), Some(Model::Az80), "{id:#06X}");
        }
        for id in 0x00A0..=0x00A3 {
            assert_eq!(model_of(id), Some(Model::Az100), "{id:#06X}");
        }
        // Technics models not verified, and other makers' ids: nothing
        for id in [0x0010, 0x0040, 0x0050, 0x0060, 0x0074, 0x0080, 0x0090, 0x009F, 0x00A4, 0x0094, 0x0004] {
            assert_eq!(model_of(id), None, "{id:#06X}");
        }
    }

    #[test]
    fn the_start_on_an_az100() {
        let (p, out, sent) = started(0x00A1);
        let commands: Vec<u16> = sent.iter().map(|(c, _)| *c).collect();
        assert_eq!(commands, [MODEL_READ, NOISE_READ, AGENT_SIDE, BATTERY, BATTERY, CASE_BATTERY, EQ_READ]);
        assert!(!p.wrong_place());
        let s = &out.status;
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(s.noise_modes, NOISE_MODES);
        assert_eq!(s.left, Some(BudBattery { percent: 70, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 60, charging: false }));
        assert_eq!(s.case, Some(BudBattery { percent: 100, charging: false }));
        let eq = s.eq.as_ref().unwrap();
        assert_eq!(eq.presets.len(), EQ_PRESETS.len());
        assert_eq!(eq.presets[eq.preset.unwrap() as usize], "Bass Enhancer");
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        // Nothing else waits but the batteries' next read
        assert_eq!(p.deadline(), p.batteries_at);
    }

    #[test]
    fn the_start_on_an_az80_has_no_equalizer() {
        let (mut p, mut out, sent) = started(0x0070);
        assert!(sent.iter().all(|(c, _)| *c != EQ_READ));
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        p.set_eq_preset(1, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn other_models_get_nothing_but_the_model_read() {
        // Another maker's earbuds on the same service, a Technics model not
        // verified, a refusal, an answer too short
        for answer in [
            from_buds(ANSWER, MODEL_READ, &hex("00 34 12 00")),
            from_buds(ANSWER, MODEL_READ, &hex("00 80 00")),
            from_buds(ANSWER, MODEL_READ, &hex("06")),
            from_buds(ANSWER, MODEL_READ, &hex("00 A1")),
        ] {
            let mut p = Buds::new();
            let mut out = Out::default();
            p.start(&mut out);
            assert_eq!(out.take_sent(), [hex("05 5A 02 00 00 00")]);
            p.received(&answer, &mut out);
            assert!(p.wrong_place(), "{answer:02X?}");
            // Nothing more, whatever is asked or comes
            p.set_noise(NoiseMode::Off, &mut out);
            p.set_eq_preset(0, &mut out);
            p.received(&from_buds(NOTICE, NOISE_READ, &hex("00 01 64 64")), &mut out);
            p.push(NOISE_READ, &[]);
            while let Some(at) = p.deadline() {
                p.timer(at, &mut out);
                if p.deadline() == Some(at) {
                    break;
                }
            }
            assert!(out.take_sent().is_empty());
            assert_eq!(out.status, ipc::BudsStatus::default());
        }
        // No answer: given up, nothing more
        let mut p = Buds::new();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        p.timer(p.deadline().unwrap(), &mut out);
        assert!(p.wrong_place());
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn a_mode_is_written_with_the_levels_read_and_read_back() {
        let (mut p, mut out, _) = started(0x00A1);
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("05 5A 05 00 0B 00 02 64 4C")]);
        p.received(&hex("05 5B 03 00 0B 00 00"), &mut out);
        // Shown only once read back
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        p.timer(p.noise_asked.as_ref().unwrap().read_at.unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("05 5A 02 00 0A 00")]);
        p.received(&hex("05 5B 06 00 0A 00 00 02 64 4C"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(p.noise_asked.is_none());
        // A touch on the earbuds: a notice with the new mode and levels,
        // which the next write sends back
        p.received(&hex("05 5D 06 00 0A 00 00 00 32 50"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.last_write = None;
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [frame(NOISE_WRITE, &[NOISE_CANCELLING, 0x32, 0x50])]);
        // Adaptive is never written
        p.received(&hex("05 5B 03 00 0B 00 00"), &mut out);
        p.noise_asked = None;
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_mode_refused_or_not_read_back() {
        let (mut p, mut out, _) = started(0x0070);
        p.set_noise(NoiseMode::Off, &mut out);
        out.take_sent();
        // Refused (levels out of range): not read back, still offered
        p.received(&hex("05 5B 03 00 0B 00 01"), &mut out);
        assert!(p.noise_asked.is_none());
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        // Taken, the old mode read back every time: given up after three
        p.last_write = None;
        p.set_noise(NoiseMode::Off, &mut out);
        out.take_sent();
        p.received(&hex("05 5B 03 00 0B 00 00"), &mut out);
        let mut reads = 0;
        while let Some(at) = p.noise_asked.as_ref().and_then(|a| a.read_at) {
            p.timer(at, &mut out);
            assert_eq!(out.take_sent(), [frame(NOISE_READ, &[])]);
            reads += 1;
            p.received(&hex("05 5B 06 00 0A 00 00 01 64 4C"), &mut out);
        }
        assert_eq!(reads, READ_BACKS.len());
        assert!(p.noise_asked.is_none());
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Before any levels are read: nothing written
        let mut p = Buds::new();
        let mut out = Out::default();
        p.gate = Gate::Known(Model::Az100);
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn writes_keep_half_a_second_apart() {
        let (mut p, mut out, _) = started(0x00A1);
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent().len(), 1);
        p.received(&hex("05 5B 03 00 0B 00 00"), &mut out);
        // The next write waits for the gap
        p.set_eq_preset(2, &mut out);
        assert!(out.take_sent().is_empty());
        let at = p.send_at(p.last_write.unwrap()).unwrap();
        assert_eq!(at, p.last_write.unwrap() + WRITE_GAP);
        assert!(p.deadline().unwrap() <= at);
        p.timer(at, &mut out);
        assert_eq!(out.take_sent(), [frame(EQ_WRITE, &[0x00, 0x00, 0x02])]);
    }

    #[test]
    fn batteries_by_side() {
        let (_, out, _) = started(0x0070);
        assert_eq!(out.status.left.map(|b| b.percent), Some(70));
        // The bud holding the link is the right one; the other one away
        let mut p = Buds::new();
        let mut out = Out::default();
        p.gate = Gate::Known(Model::Az80);
        p.received(&from_buds(ANSWER, AGENT_SIDE, &hex("00 01")), &mut out);
        p.waiting = Some((BATTERY, vec![ROLE_AGENT], Instant::now() + ANSWER_TIMEOUT));
        p.received(&hex("05 5B 03 00 D6 0C 00 05 5D 05 00 D6 0C 00 00 46"), &mut out);
        assert_eq!(out.status.right, Some(BudBattery { percent: 70, charging: false }));
        p.waiting = Some((BATTERY, vec![ROLE_PARTNER], Instant::now() + ANSWER_TIMEOUT));
        p.received(&hex("05 5B 03 00 D6 0C 06"), &mut out);
        assert_eq!(out.status.left, None);
        // A level beyond 100, a role not known, a case level not known
        p.received(&from_buds(NOTICE, BATTERY, &hex("00 00 C8")), &mut out);
        assert_eq!(out.status.right, None);
        p.received(&from_buds(NOTICE, BATTERY, &hex("00 02 32")), &mut out);
        p.received(&from_buds(ANSWER, CASE_BATTERY, &hex("00 FF")), &mut out);
        assert_eq!((out.status.left, out.status.case), (None, None));
        // The side not known yet: no bud shown
        let mut p = Buds::new();
        let mut out = Out::default();
        p.gate = Gate::Known(Model::Az80);
        p.received(&from_buds(NOTICE, BATTERY, &hex("00 00 46")), &mut out);
        assert_eq!((out.status.left, out.status.right), (None, None));
    }

    #[test]
    fn batteries_are_read_again() {
        let (mut p, mut out, _) = started(0x00A1);
        let at = p.batteries_at.unwrap();
        p.timer(at, &mut out);
        let sent = answer_all(&mut p, &mut out, 0x00A1);
        let commands: Vec<u16> = sent.iter().map(|(c, _)| *c).collect();
        assert_eq!(commands, [AGENT_SIDE, BATTERY, BATTERY, CASE_BATTERY]);
        assert!(p.batteries_at.unwrap() > at);
    }

    #[test]
    fn presets_written_read_back_and_dropped() {
        let (mut p, mut out, _) = started(0x00A1);
        let names = |out: &Out| out.status.eq.as_ref().unwrap().presets.clone();
        let clear_voice = names(&out).iter().position(|n| n == "Clear Voice").unwrap();
        p.set_eq_preset(clear_voice, &mut out);
        assert_eq!(out.take_sent(), [hex("05 5A 05 00 00 09 00 00 02")]);
        p.received(&hex("05 5B 03 00 00 09 00"), &mut out);
        p.timer(p.eq_asked.as_ref().unwrap().read_at.unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("05 5A 04 00 01 09 00 00")]);
        p.received(&hex("05 5B 06 00 01 09 00 00 00 02"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(clear_voice as u32));
        // Refused: no longer offered
        let custom_3 = names(&out).iter().position(|n| n == "Custom 3").unwrap();
        p.last_write = None;
        p.set_eq_preset(custom_3, &mut out);
        out.take_sent();
        p.received(&hex("05 5B 03 00 00 09 01"), &mut out);
        assert!(!names(&out).contains(&"Custom 3".to_string()));
        // Never read back: no longer offered either
        let super_bass = names(&out).iter().position(|n| n == "Super Bass Enhancer").unwrap();
        p.last_write = None;
        p.set_eq_preset(super_bass, &mut out);
        out.take_sent();
        p.received(&hex("05 5B 03 00 00 09 00"), &mut out);
        while let Some(at) = p.eq_asked.as_ref().and_then(|a| a.read_at) {
            p.timer(at, &mut out);
            out.take_sent();
            p.received(&hex("05 5B 06 00 01 09 00 00 00 02"), &mut out);
        }
        assert!(!names(&out).contains(&"Super Bass Enhancer".to_string()));
        assert_eq!(names(&out).len(), EQ_PRESETS.len() - 2);
        let eq = out.status.eq.as_ref().unwrap();
        assert_eq!(eq.presets[eq.preset.unwrap() as usize], "Clear Voice");
        // Reported by the earbuds: offered again
        p.received(&hex("05 5B 06 00 01 09 00 00 00 0B"), &mut out);
        assert!(names(&out).contains(&"Custom 3".to_string()));
        // An index not known: none shown in force
        p.received(&hex("05 5B 06 00 01 09 00 00 00 07"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
    }

    #[test]
    fn malformed_and_truncated_answers() {
        let (mut p, mut out, _) = started(0x00A1);
        let before = out.status.clone();
        for bytes in [
            // Noise control too short, a battery without its level, a
            // preset of another module, a side not known, no status
            "05 5B 04 00 0A 00 00 01",
            "05 5D 04 00 D6 0C 00 00",
            "05 5B 06 00 01 09 00 01 00 02",
            "05 5B 04 00 D4 0C 00 07",
            "05 5B 02 00 0A 00",
            // A command frame (never from the earbuds), an update frame
            "05 5A 06 00 0A 00 00 00 64 64",
            "15 5B 06 00 0A 00 00 00 64 64",
        ] {
            p.received(&hex(bytes), &mut out);
        }
        assert_eq!(out.status, before);
        // A frame in pieces: whole once the rest comes
        let push = hex("05 5D 06 00 0A 00 00 02 64 4C");
        p.received(&push[..5], &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        p.received(&push[5..], &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn denied_commands_are_never_sent() {
        // Reset, power off, demo mode, clear charge error, pairing, model
        // and colour writes, safe volume, Dolby device, logs, fixes, the
        // wearing test, the LE Audio switch (removes every pairing), keys,
        // voice prompts, role switch, NV keys, flash, firmware update
        for c in [
            0x0041, 0x0042, 0x004B, 0x0054, 0x006B, 0x0001, 0x0003, 0x005D, 0x0065, 0x0029, 0x0030, 0x0047, 0x0048,
            0x004F, 0x0050, 0x0051, 0x0052, 0x005A, 0x0018, 0x001A, 0x001B, 0x002B, 0x002D, 0x002F, 0x0039, 0x0044,
            0x0045, 0x0046, 0x0062, 0x0CD7, 0x0A00, 0x0AFF, 0x0400, 0x0701, 0x1C00, 0x1C05, 0x1C07, 0x1CFF,
        ] {
            assert!(denied(c) && !sendable(c), "{c:#06X}");
        }
        // Nothing this module sends is among them
        for c in SENT {
            assert!(!denied(c), "{c:#06X}");
        }
        // Every path on both models: only the commands named
        for id in [0x0070, 0x00A1] {
            let (mut p, mut out, mut sent) = started(id);
            for mode in [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive] {
                p.set_noise(mode, &mut out);
                sent.extend(answer_all(&mut p, &mut out, id));
                p.last_write = None;
            }
            for i in 0..EQ_PRESETS.len() + 2 {
                p.set_eq_preset(i, &mut out);
                sent.extend(answer_all(&mut p, &mut out, id));
                p.last_write = None;
            }
            for _ in 0..50 {
                let Some(at) = p.deadline() else { break };
                p.timer(at, &mut out);
                sent.extend(answer_all(&mut p, &mut out, id));
            }
            assert!(sent.iter().all(|(c, _)| sendable(*c)), "{id:#06X}");
            // A stray request never gets past the guard
            for c in [0x0041, 0x0042, 0x005A, 0x006B, 0x1C05] {
                p.push(c, &[0x00]);
            }
            assert!(p.queue.iter().all(|(c, _)| sendable(*c)));
        }
    }

    #[test]
    fn another_apps_traffic_is_watched() {
        let mut p = Buds::new();
        let mut out = Out::default();
        // Before a model answer: nothing placed
        p.observe(&hex("05 5B 06 00 0A 00 00 02 64 64"), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        // The app's request is never a report
        p.observe(&hex("05 5A 02 00 00 00"), false, &mut out);
        p.observe(&from_buds(ANSWER, MODEL_READ, &hex("00 A1 00 00 FA F9 01")), true, &mut out);
        p.observe(&hex("05 5B 06 00 0A 00 00 02 64 64"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.observe(&hex("05 5B 04 00 D4 0C 00 00"), true, &mut out);
        p.observe(&hex("05 5B 03 00 D6 0C 00 05 5D 05 00 D6 0C 00 00 46"), true, &mut out);
        assert_eq!(out.status.left.map(|b| b.percent), Some(70));
        p.observe(&hex("05 5B 06 00 01 09 00 00 00 01"), true, &mut out);
        assert!(out.status.eq.is_some());
        // A write taken: unknown until reported
        p.observe(&hex("05 5B 03 00 0B 00 00"), true, &mut out);
        assert_eq!(out.status.noise, None);
        p.observe(&hex("05 5D 06 00 0A 00 00 01 64 64"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(out.take_sent().is_empty());
        // Other earbuds: nothing read
        let mut p = Buds::new();
        let mut out = Out::default();
        p.observe(&from_buds(ANSWER, MODEL_READ, &hex("00 34 12")), true, &mut out);
        p.observe(&hex("05 5B 06 00 0A 00 00 02 64 64"), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
    }

    /// A probe answered with `answer` (nothing when None): whether
    /// identified, whether given up, and every frame sent until then
    fn probed(answer: Option<Vec<u8>>) -> (bool, bool, Vec<Vec<u8>>) {
        let mut p = Buds::new();
        let mut out = Out::default();
        p.probe();
        p.start(&mut out);
        let mut sent = out.take_sent();
        match answer {
            Some(a) => p.received(&a, &mut out),
            None => p.timer(p.deadline().unwrap(), &mut out),
        }
        // Up to the point the session acts on the answer: what follows an
        // identification is the stream's control, not the probe
        if !p.identified() {
            sent.extend(out.take_sent());
            while let Some(at) = p.deadline() {
                p.timer(at, &mut out);
                sent.extend(out.take_sent());
                if p.deadline() == Some(at) {
                    break;
                }
            }
        }
        (p.identified(), p.wrong_place(), sent)
    }

    #[test]
    fn a_probe_sends_the_model_read_once_and_takes_only_technics_ids() {
        let read = hex("05 5A 02 00 00 00");
        for (answer, technics) in [
            (from_buds(ANSWER, MODEL_READ, &hex("00 70 00 03 FB 19 02")), true),
            (from_buds(ANSWER, MODEL_READ, &hex("00 A1 00 00 FA F9 01")), true),
            (from_buds(ANSWER, MODEL_READ, &hex("00 A3 00")), true),
            // Another maker's earbuds on the same chip, Technics models not
            // verified, a refusal, a status alone, too short, empty
            (from_buds(ANSWER, MODEL_READ, &hex("00 34 12 00")), false),
            (from_buds(ANSWER, MODEL_READ, &hex("00 80 00")), false),
            (from_buds(ANSWER, MODEL_READ, &hex("00 40 00")), false),
            (from_buds(ANSWER, MODEL_READ, &hex("01 70 00")), false),
            (from_buds(ANSWER, MODEL_READ, &hex("00 70")), false),
            (from_buds(ANSWER, MODEL_READ, &[]), false),
        ] {
            let (identified, given_up, sent) = probed(Some(answer.clone()));
            assert_eq!((identified, given_up), (technics, !technics), "{answer:02X?}");
            assert_eq!(sent, std::slice::from_ref(&read), "{answer:02X?}");
        }
        // No answer, or one that is no frame of this protocol, a notice or a
        // command with the id, another command's answer: the read once, then
        // given up
        for answer in [
            None,
            Some(hex("FF 04 00 00 00 0A 03 09")),
            Some(from_buds(NOTICE, MODEL_READ, &hex("00 A1 00"))),
            Some(hex("05 5A 05 00 00 00 00 A1 00")),
            Some(from_buds(ANSWER, NOISE_READ, &hex("00 01 64 64"))),
        ] {
            let (identified, given_up, sent) = probed(answer.clone());
            assert!(!identified && given_up, "{answer:02X?}");
            assert_eq!(sent, std::slice::from_ref(&read), "{answer:02X?}");
        }
    }
}

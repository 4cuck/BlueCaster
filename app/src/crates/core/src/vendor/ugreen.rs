//! UGREEN headphones offer LDAC only while their Hi-Res setting is on: UGREEN's
//! app turns it on and off. A profile that asks for LDAC turns it on the same
//! way ([`super::CodecSwitch`]), and turns it off again when LDAC still did not
//! come of it.
//!
//! The app speaks to the headphones over their serial port service, which has
//! no service class of UGREEN's own. Three kinds of frame travel on it:
//!
//! - a request: `AA BB CC | command | length | data | checksum`;
//! - its answer: `DD EE FF | command | status | length | data | checksum`, with
//!   the request's command byte; a status of 0 is a refusal;
//! - an event the headphones send by themselves: `85 86 87 | length | event
//!   | data`, without a checksum; the length counts the event byte and its
//!   data.
//!
//! The checksum covers everything between the three start bytes and the
//! checksum, low byte first: CRC-16/MODBUS on a request, CRC-16/CCITT-FALSE
//! on an answer.
//!
//! Command 0x04 (data 00) reads the whole state: data byte 5 is dual device
//! connection, 6 game mode, 7 Hi-Res, each 01 when on. Command 0x0B writes
//! Hi-Res (00 off, 01 on).
//!
//! With Hi-Res on, the headphones turn dual device connection off and refuse
//! to turn it on; game mode is excluded too. So [`Asked::Written`] keeps which
//! of the two were on before; when the Hi-Res setting is set back, the state
//! is read again and only a setting that was on before and is off now is
//! turned on again. The codec switch writes dual device connection and game
//! mode for that restore only, and nothing else but the state read and
//! Hi-Res.
//!
//! As the serial port service is common, nothing is written to a device whose
//! answer to the state read is not in UGREEN's format with a valid checksum,
//! or whose Hi-Res byte is neither 00 nor 01.
//!
//! Noise control ([`CONTROL`]): byte 3 of the state read is the mode, its
//! high half the depth (A deep, B medium, C light, D adaptive) and its low
//! half the mode (0 off, 1 noise cancelling, 2 transparency). Some models
//! use bare values without a depth (00, 01, 02). Command 0x09 writes such a
//! value, and event 0x02 tells a change made on the headphones. Each mode
//! keeps the depth read last, as UGREEN's app does (a bare value stays
//! bare); noise cancelling never takes the adaptive depth, and adaptive is
//! D1. Adaptive is offered only once the headphones read or report a value
//! with the adaptive depth: some firmware acknowledges D1 and does nothing.
//! A value not known in a state answer still offers the modes, with none in
//! force. A write is read back twice (after half a second and after two),
//! unless an event or a state answer sent unasked shows it first; the new
//! mode shows only then. A write is never sent twice, and a mode is no
//! longer offered once refused twice: a refusal may only mean the headphones
//! were busy (such a refusal may come without a length). The battery is one
//! value for both sides: not read.
//!
//! The state read is sent again when no answer comes, then after pauses of
//! 3, 6 and 12 seconds, as the headphones may take a while to settle once
//! connected. If nothing in UGREEN's format answers by then, the control
//! channel is closed.
//!
//! The same channel sets the equalizer preset (command 0x05, state byte 4,
//! event 0x05; eight presets, no custom bands) and dual device connection
//! (command 0x06, state byte 5, event 0x0C), each read back after a write.
//! Dual device connection is not turned on while Hi-Res reads on: the
//! headphones refuse it.
//!
//! Turning dual device connection off names the device to drop: `00`, its
//! index and its address as command 0x0D lists them. A bare `00` would drop
//! every link, BlueCaster's too, so it is never sent. The list is read first
//! (one answer per device, the one asking always index 1), and the write
//! goes out only when it holds exactly two devices and the other one is
//! neither index 1 nor an address ever listed as index 1. Otherwise (one
//! device only, a list not complete) nothing is written and the switch stays
//! on. Where another device also holds a control channel (UGREEN's app on a
//! phone), the headphones drop both links and reconnect: BlueCaster's
//! stream and control channel then reconnect too.
//!
//! While another app controls the headphones, the settings show from their
//! state answers and events ([`Protocol::observe`]).
//!
//! UGREEN's company id in a Device ID record is assumed, not seen; the
//! headphones seen give their chip maker's (Jieli's). Headphones that name no
//! maker and look like Jieli's get a probe ([`super::probe`]): the state read
//! alone, once, taken only as an answer with a status of 01, at least 19
//! bytes and the answers' checksum. Not tried with real headphones yet: used
//! only in developer mode ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudsStatus, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 1] = [Place::Service(SERIAL_PORT)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const REQUEST: [u8; 3] = [0xAA, 0xBB, 0xCC];
const ANSWER: [u8; 3] = [0xDD, 0xEE, 0xFF];
const EVENT: [u8; 3] = [0x85, 0x86, 0x87];

const STATE_READ: u8 = 0x04;
const DUAL_CONNECTION: u8 = 0x06;
const GAME_MODE: u8 = 0x08;
const HI_RES: u8 = 0x0B;

/// Bytes of the state read's answer
const STATE_DUAL_CONNECTION: usize = 5;
const STATE_GAME_MODE: usize = 6;
const STATE_HI_RES: usize = 7;

const OFF: u8 = 0x00;
const ON: u8 = 0x01;

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2000);
/// How long the headphones are given to answer a write
const WRITE_WAIT: Duration = Duration::from_secs(4);
/// How long the headphones are given after a Hi-Res write before the state is
/// read again
const SETTLE: Duration = Duration::from_millis(1500);
/// Bytes kept while no frame fits (more: not UGREEN's protocol)
const MAX_BUFFER: usize = 1024;

/// In [`Asked::Written`]: Hi-Res was off (the value written back)
const BEFORE_HI_RES_OFF: u32 = 1 << 8;
/// In [`Asked::Written`]: dual device connection was on
const BEFORE_DUAL_CONNECTION: u32 = 1 << 0;
/// In [`Asked::Written`]: game mode was on
const BEFORE_GAME_MODE: u32 = 1 << 1;

/// The only requests ever sent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    StateRead,
    HiRes(bool),
    /// Only to restore it after Hi-Res was set back
    DualConnectionOn,
    /// Only to restore it after Hi-Res was set back
    GameModeOn,
}

impl Request {
    fn command(self) -> u8 {
        match self {
            Request::StateRead => STATE_READ,
            Request::HiRes(_) => HI_RES,
            Request::DualConnectionOn => DUAL_CONNECTION,
            Request::GameModeOn => GAME_MODE,
        }
    }

    fn value(self) -> u8 {
        match self {
            Request::StateRead | Request::HiRes(false) => OFF,
            Request::HiRes(true) | Request::DualConnectionOn | Request::GameModeOn => ON,
        }
    }

    fn frame(self) -> Vec<u8> {
        let mut f = REQUEST.to_vec();
        f.extend([self.command(), 1, self.value()]);
        let crc = crc16(&f[3..]);
        f.extend(crc.to_le_bytes());
        f
    }
}

/// CRC-16/MODBUS: a request's checksum
fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    crc
}

/// CRC-16/CCITT-FALSE: an answer's checksum
fn answer_crc(data: &[u8]) -> u16 {
    let mut crc = 0xFFFFu16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

/// A frame read
#[derive(Debug, Clone, PartialEq, Eq)]
enum Frame {
    Answer {
        command: u8,
        status: u8,
        data: Vec<u8>,
    },
    Event {
        event: u8,
        data: Vec<u8>,
    },
    /// An answer whose checksum did not match: not taken
    BadChecksum {
        command: u8,
    },
}

/// A refusal sent while the headphones are busy: `DD EE FF | command | 00`
/// and two check bytes, without a length. Taken when the check bytes are the
/// answer's checksum over command and status, or when another frame starts
/// right after them; never when the bytes make a valid answer with a length.
fn busy_refusal(b: &[u8]) -> bool {
    if b.len() < 7 || b[4] != 0 {
        return false;
    }
    let end = 6 + usize::from(b[5]);
    if b.len() >= end + 2 && answer_crc(&b[3..end]).to_le_bytes() == b[end..end + 2] {
        return false;
    }
    answer_crc(&b[3..5]).to_le_bytes() == b[5..7] || b.get(7).is_some_and(|&n| n == ANSWER[0] || n == EVENT[0])
}

/// Cuts the bytes received into frames: one may come in pieces, one piece may
/// hold several
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == ANSWER[0] || b == EVENT[0]) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            if b.len() < 3 {
                break;
            }
            if b[..3] == ANSWER {
                if b.len() < 6 {
                    break;
                }
                if busy_refusal(b) {
                    out.push(Frame::Answer { command: b[3], status: 0, data: Vec::new() });
                    self.buf.drain(..7);
                    continue;
                }
                let end = 6 + usize::from(b[5]);
                if b.len() < end + 2 {
                    break;
                }
                let (command, status) = (b[3], b[4]);
                if answer_crc(&b[3..end]).to_le_bytes() == b[end..end + 2] {
                    out.push(Frame::Answer { command, status, data: b[6..end].to_vec() });
                    self.buf.drain(..end + 2);
                } else {
                    out.push(Frame::BadChecksum { command });
                    // Maybe no frame starts here: look again from the next byte
                    self.buf.remove(0);
                }
            } else if b[..3] == EVENT {
                if b.len() < 4 {
                    break;
                }
                // The length counts the event byte: 0 is no event
                if b[3] == 0 {
                    self.buf.remove(0);
                    continue;
                }
                let end = 4 + usize::from(b[3]);
                if b.len() < end {
                    break;
                }
                out.push(Frame::Event { event: b[4], data: b[5..end].to_vec() });
                self.buf.drain(..end);
            } else {
                self.buf.remove(0);
            }
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// The settings the state read gives, raw
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    dual_connection: u8,
    game_mode: u8,
    hi_res: u8,
}

impl State {
    /// From the state read's answer; None unless it holds the bytes needed
    fn parse(data: &[u8]) -> Option<State> {
        Some(State {
            dual_connection: *data.get(STATE_DUAL_CONNECTION)?,
            game_mode: *data.get(STATE_GAME_MODE)?,
            hi_res: *data.get(STATE_HI_RES)?,
        })
    }

    /// What set back must restore: the settings on now
    fn before(self) -> u32 {
        let mut b = BEFORE_HI_RES_OFF;
        if self.dual_connection == ON {
            b |= BEFORE_DUAL_CONNECTION;
        }
        if self.game_mode == ON {
            b |= BEFORE_GAME_MODE;
        }
        b
    }
}

/// What the state read tells [`ask`] to do
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    /// Hi-Res is on already
    AlreadySet,
    /// Hi-Res is off: turn it on
    Write,
    /// Hi-Res has a value not known: leave the headphones as they are
    Leave,
}

/// The read-first rule: Hi-Res is written only when read as off
fn step(state: &State) -> Step {
    match state.hi_res {
        ON => Step::AlreadySet,
        OFF => Step::Write,
        _ => Step::Leave,
    }
}

/// Whether `before` is a value [`ask`] gives
fn valid_before(before: u32) -> bool {
    before & BEFORE_HI_RES_OFF != 0 && before & !(BEFORE_HI_RES_OFF | BEFORE_DUAL_CONNECTION | BEFORE_GAME_MODE) == 0
}

/// What [`set_back`] turns on again once Hi-Res reads off: each setting that
/// was on before and reads off now
fn restores(before: u32, now: &State) -> Vec<Request> {
    if now.hi_res != OFF {
        return Vec::new();
    }
    let mut r = Vec::new();
    if before & BEFORE_DUAL_CONNECTION != 0 && now.dual_connection == OFF {
        r.push(Request::DualConnectionOn);
    }
    if before & BEFORE_GAME_MODE != 0 && now.game_mode == OFF {
        r.push(Request::GameModeOn);
    }
    r
}

/// For the log
fn on_off(v: u8) -> &'static str {
    match v {
        OFF => "off",
        ON => "on",
        _ => "not known",
    }
}

/// What came of a write
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    Accepted,
    Refused,
    /// No answer in time: taken as written
    NoAnswer,
    /// The channel closed: the headphones went away, or restart
    Closed,
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    Closed,
}

/// The control channel to the headphones; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    frames: Frames,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "UGREEN", &PLACES)?;
        Some(Link { channel, frames: Frames::default() })
    }

    fn send(&mut self, request: Request) -> Result<(), Wait> {
        if self.channel.send(request.frame()) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` until `deadline` as (status, data);
    /// events and other answers are passed over
    fn answer(&mut self, command: u8, deadline: Instant) -> Result<(u8, Vec<u8>), Wait> {
        loop {
            let data = match self.channel.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for f in self.frames.feed(&data) {
                match f {
                    Frame::Answer { command: c, status, data } if c == command => return Ok((status, data)),
                    Frame::BadChecksum { command: c } => {
                        tracing::info!("UGREEN: an answer to {c:#04X} with a wrong checksum, not taken");
                    }
                    _ => others += 1,
                }
            }
            if others > 0 {
                tracing::debug!("UGREEN: {others} other frames passed over");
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
                    self.frames.feed(&d);
                }
                Received::Timeout => return true,
                Received::Closed => return false,
            }
        }
    }

    /// The state; None unless read as UGREEN's headphones answer
    fn read_state(&mut self) -> Option<State> {
        if self.send(Request::StateRead).is_err() {
            return None;
        }
        match self.answer(STATE_READ, Instant::now() + ANSWER_TIMEOUT) {
            Ok((status, data)) if status != 0 => {
                let state = State::parse(&data);
                if state.is_none() {
                    tracing::info!("UGREEN: state answer too short ({} bytes)", data.len());
                }
                state
            }
            Ok(_) => {
                tracing::info!("UGREEN: the state read was refused");
                None
            }
            Err(Wait::Timeout) => {
                tracing::info!("UGREEN: no answer to the state read");
                None
            }
            Err(Wait::Closed) => None,
        }
    }

    fn write(&mut self, request: Request) -> Written {
        if self.send(request).is_err() {
            return Written::Closed;
        }
        match self.answer(request.command(), Instant::now() + WRITE_WAIT) {
            Ok((0, _)) => Written::Refused,
            Ok(_) => Written::Accepted,
            Err(Wait::Timeout) => Written::NoAnswer,
            Err(Wait::Closed) => Written::Closed,
        }
    }

    /// Writes Hi-Res; false when refused
    fn write_hi_res(&mut self, on: bool) -> bool {
        let name = if on { "on" } else { "off" };
        match self.write(Request::HiRes(on)) {
            Written::Refused => {
                tracing::warn!("UGREEN: the headphones refused Hi-Res {name}");
                false
            }
            w => {
                tracing::info!("UGREEN: Hi-Res {name} written ({w:?})");
                true
            }
        }
    }

    /// The state again after a Hi-Res write; None when the channel closed or
    /// it was not read
    fn state_after_write(&mut self) -> Option<State> {
        if self.channel.closed() || !self.pause(SETTLE) {
            tracing::info!("UGREEN: the control channel closed after the write, the headphones may restart");
            return None;
        }
        self.read_state()
    }
}

/// Turns Hi-Res on for LDAC ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = Link::open(host, addr) else { return Asked::Nothing };
    let Some(state) = link.read_state() else { return Asked::Nothing };
    tracing::info!(
        "UGREEN: Hi-Res {}, dual device connection {}, game mode {}",
        on_off(state.hi_res),
        on_off(state.dual_connection),
        on_off(state.game_mode)
    );
    match step(&state) {
        Step::AlreadySet => return Asked::AlreadySet,
        Step::Write => {}
        Step::Leave => {
            tracing::info!("UGREEN: Hi-Res value {:#04X} is not one known, left as it is", state.hi_res);
            return Asked::Nothing;
        }
    }
    if !link.write_hi_res(true) {
        return Asked::Nothing;
    }
    if let Some(after) = link.state_after_write() {
        tracing::info!(
            "UGREEN: now Hi-Res {}, dual device connection {}, game mode {}",
            on_off(after.hi_res),
            on_off(after.dual_connection),
            on_off(after.game_mode)
        );
    }
    Asked::Written(state.before())
}

/// Turns Hi-Res off again, and dual device connection and game mode on again
/// where they were on before and are off now ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    if !valid_before(before) {
        return false;
    }
    let Some(mut link) = Link::open(host, addr) else { return false };
    let Some(mut state) = link.read_state() else { return false };
    let mut written = false;
    match step(&state) {
        // Hi-Res on: turned off
        Step::AlreadySet => {
            if !link.write_hi_res(false) {
                return false;
            }
            written = true;
            match link.state_after_write() {
                Some(s) => state = s,
                None => {
                    if before & (BEFORE_DUAL_CONNECTION | BEFORE_GAME_MODE) != 0 {
                        tracing::info!("UGREEN: dual device connection and game mode not restored");
                    }
                    return true;
                }
            }
        }
        // Off already: only the restore below
        Step::Write => {}
        Step::Leave => {
            tracing::info!("UGREEN: Hi-Res value {:#04X} is not one known, left as it is", state.hi_res);
            return false;
        }
    }
    if state.hi_res != OFF {
        tracing::info!("UGREEN: Hi-Res still {}, nothing restored", on_off(state.hi_res));
        return written;
    }
    for request in restores(before, &state) {
        let name = if request == Request::DualConnectionOn { "dual device connection" } else { "game mode" };
        match link.write(request) {
            Written::Refused => tracing::warn!("UGREEN: the headphones refused {name} on"),
            Written::Closed => {
                tracing::info!("UGREEN: the control channel closed, {name} not restored");
                return true;
            }
            w => {
                tracing::info!("UGREEN: {name} on again ({w:?})");
                written = true;
            }
        }
    }
    written
}

/// Noise control, equalizer and dual device connection over the serial port
/// service ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Noise::default()) };

const NOISE: u8 = 0x09;
const EQ_PRESET: u8 = 0x05;
/// The devices connected: one answer per device, `total | index | name |
/// address (6 bytes, reversed)`
const DEVICES: u8 = 0x0D;
/// Bytes of the state read's answer
const STATE_NOISE: usize = 3;
const STATE_EQ: usize = 4;
/// Events: a setting changed
const EVENT_NOISE: u8 = 0x02;
const EVENT_EQ: u8 = 0x05;
const EVENT_DUAL_CONNECTION: u8 = 0x0C;

/// The equalizer presets, by their value
const EQ_PRESETS: [&str; 8] =
    ["Classic", "Jazz", "Electronic", "Pop", "Classical", "Rock", "Bass Boost", "Treble Boost"];
/// The device that asks for the list of devices
const OWN_INDEX: u8 = 1;

const DEPTH_DEEP: u8 = 0xA;
const DEPTH_MEDIUM: u8 = 0xB;
const DEPTH_LIGHT: u8 = 0xC;
const DEPTH_ADAPTIVE: u8 = 0xD;
const MODE_OFF: u8 = 0x0;
const MODE_CANCELLING: u8 = 0x1;
const MODE_TRANSPARENCY: u8 = 0x2;
/// No depth: some models read and write bare values (00, 01, 02)
const DEPTH_NONE: u8 = 0x0;

/// The modes offered once a state answer comes, in this order. Adaptive
/// only once the headphones read or report the adaptive depth: some
/// firmware takes its value and does nothing with it.
const NOISE_MODES: [NoiseMode; 4] =
    [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive];
/// State reads sent in a row before the headphones count as not answering
const READ_TRIES: u32 = 2;
/// When the first state reads went unanswered (or refused): the pauses
/// before it is read again, as the headphones may take a while to settle
/// once connected. Then nothing more is read at this place.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From a write's answer (or its silence) to its read-backs: the headphones
/// may take a moment to apply it
const READ_BACK: [Duration; 2] = [Duration::from_millis(500), Duration::from_millis(2000)];

/// The mode of a noise control value
fn noise_mode(raw: u8) -> Option<NoiseMode> {
    match (raw >> 4, raw & 0x0F) {
        // Off and transparency with any depth
        (_, MODE_OFF) => Some(NoiseMode::Off),
        (_, MODE_TRANSPARENCY) => Some(NoiseMode::Transparency),
        (DEPTH_ADAPTIVE, MODE_CANCELLING) => Some(NoiseMode::Adaptive),
        (DEPTH_NONE | DEPTH_DEEP..=DEPTH_LIGHT, MODE_CANCELLING) => Some(NoiseMode::NoiseCancellation),
        _ => None,
    }
}

/// Whether `raw` has the adaptive depth
fn adaptive_depth(raw: u8) -> bool {
    raw >> 4 == DEPTH_ADAPTIVE
}

/// The value written for `mode`, `raw` the one read last: the depth in it
/// stays where UGREEN's app writes that value (a bare value stays bare).
/// With no such depth, deep: the models seen all take it.
fn noise_raw(mode: NoiseMode, raw: Option<u8>) -> u8 {
    let depth = raw.map(|r| r >> 4);
    let keep = |allowed: &[u8]| depth.filter(|d| allowed.contains(d)).unwrap_or(DEPTH_DEEP);
    let any = [DEPTH_NONE, DEPTH_DEEP, DEPTH_MEDIUM, DEPTH_LIGHT, DEPTH_ADAPTIVE];
    match mode {
        NoiseMode::Off => keep(&any) << 4 | MODE_OFF,
        NoiseMode::NoiseCancellation => {
            keep(&[DEPTH_NONE, DEPTH_DEEP, DEPTH_MEDIUM, DEPTH_LIGHT]) << 4 | MODE_CANCELLING
        }
        NoiseMode::Transparency => keep(&any) << 4 | MODE_TRANSPARENCY,
        NoiseMode::Adaptive => DEPTH_ADAPTIVE << 4 | MODE_CANCELLING,
    }
}

/// A request writing `value` with `command`
fn write_frame(command: u8, value: u8) -> Vec<u8> {
    request_frame(command, &[value])
}

/// A request of `command` with `data`
fn request_frame(command: u8, data: &[u8]) -> Vec<u8> {
    let mut f = REQUEST.to_vec();
    f.push(command);
    f.push(data.len() as u8);
    f.extend(data);
    let crc = crc16(&f[3..]);
    f.extend(crc.to_le_bytes());
    f
}

/// Dual device connection off for one device only: `00`, its index, its
/// address as listed (reversed). Never the bare `00`, which drops every link.
fn multipoint_off_frame(other: &Device) -> Vec<u8> {
    let mut data = vec![OFF, other.index];
    data.extend(other.address);
    request_frame(DUAL_CONNECTION, &data)
}

/// A device in the answers to [`DEVICES`]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Device {
    total: u8,
    index: u8,
    /// As sent: reversed
    address: [u8; 6],
}

impl Device {
    /// From one answer's data; the name between index and address is not kept
    fn parse(data: &[u8]) -> Option<Device> {
        let (&total, &index) = (data.first()?, data.get(1)?);
        let address: [u8; 6] = data.get(2..)?.last_chunk::<6>().copied()?;
        (index >= 1 && index <= total).then_some(Device { total, index, address })
    }
}

/// The device dual device connection off may name, from a complete list:
/// exactly two devices, the other one neither index 1 (the one asking) nor
/// an address seen as index 1 (`own`); None: no write is safe
fn other_device(list: &[Device], own: &[[u8; 6]]) -> Option<Device> {
    if list.len() != 2 || list.iter().any(|d| d.total != 2) || list[0].index == list[1].index {
        return None;
    }
    let ours = list.iter().find(|d| d.index == OWN_INDEX)?;
    let other = *list.iter().find(|d| d.index != OWN_INDEX)?;
    let named_ok = other.address != ours.address && !own.contains(&other.address) && other.address != [0; 6];
    named_ok.then_some(other)
}

fn noise_frame(raw: u8) -> Vec<u8> {
    write_frame(NOISE, raw)
}

/// The preset of an equalizer value; None: not one known
fn eq_preset(raw: u8) -> Option<u32> {
    (usize::from(raw) < EQ_PRESETS.len()).then_some(u32::from(raw))
}

/// Dual device connection of its value; None: not one known
fn dual_connection(raw: u8) -> Option<bool> {
    match raw {
        OFF => Some(false),
        ON => Some(true),
        _ => None,
    }
}

/// Shows `preset` (a known one) in `status`, the presets offered with it
fn show_eq(status: &mut BudsStatus, preset: u32) {
    let eq = status.eq.get_or_insert_with(|| EqStatus {
        presets: EQ_PRESETS.iter().map(|n| n.to_string()).collect(),
        ..EqStatus::default()
    });
    eq.preset = Some(preset);
}

/// A setting written
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Setting {
    Noise(NoiseMode),
    /// A preset's value
    Eq(u8),
    Multipoint(bool),
}

impl Setting {
    fn command(self) -> u8 {
        match self {
            Setting::Noise(_) => NOISE,
            Setting::Eq(_) => EQ_PRESET,
            Setting::Multipoint(_) => DUAL_CONNECTION,
        }
    }

    /// Whether `status` shows it
    fn shown(self, status: &BudsStatus) -> bool {
        match self {
            Setting::Noise(m) => status.noise == Some(m),
            Setting::Eq(p) => status.eq.as_ref().and_then(|e| e.preset) == Some(u32::from(p)),
            Setting::Multipoint(on) => status.multipoint == Some(on),
        }
    }
}

/// The answer waited for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pending {
    State,
    Write(Setting),
    /// The devices connected, before dual device connection is turned off
    Devices,
}

/// The noise control, equalizer and dual device connection protocol
#[derive(Default)]
struct Noise {
    frames: Frames,
    pending: Option<Pending>,
    /// When the pending answer is given up on
    until: Option<Instant>,
    tries: u32,
    /// Asked for while another request was pending, one per kind, in order
    queued: Vec<Setting>,
    /// Written, not confirmed by a read-back or a report yet
    asked: Option<Setting>,
    /// The end of a pause before the state is read again, or a write's
    /// first read-back
    wake: Option<Instant>,
    /// A write's second read-back
    back_again: Option<Instant>,
    /// Pauses taken while the first state read went unanswered
    /// ([`SETTLE_AGAIN`])
    rounds: usize,
    /// A state answer came that noise control could be read from
    ready: bool,
    /// Nothing of UGREEN's answered through every pause
    wrong_place: bool,
    /// A value with the adaptive depth was read or reported
    adaptive_depth: bool,
    /// The noise control value read last
    raw: Option<u8>,
    /// The Hi-Res value read last
    hi_res: Option<u8>,
    /// Modes refused once: one refusal may be a moment the headphones were
    /// busy
    refused_once: Vec<NoiseMode>,
    /// Modes refused twice: no longer offered
    refused: Vec<NoiseMode>,
    /// An answer in UGREEN's format came, so the channel speaks this
    /// protocol; watched, its events (which have no checksum) are taken
    answered: bool,
    /// The devices listed so far, while [`Pending::Devices`]
    devices: Vec<Device>,
    /// Addresses ever listed as index 1: never named in a write
    own: Vec<[u8; 6]>,
    /// The device dual device connection off names, for the write pending
    drop: Option<Device>,
    /// Only the state read tells whether the headphones are UGREEN's
    /// ([`Protocol::probe`]): sent once, and nothing else is taken or sent
    /// unless its answer has UGREEN's shape ([`PROBE_STATE_MIN`])
    probing: bool,
    /// While probing: the state answer had it
    identified: bool,
}

/// The shortest state answer taken by a probe: the models seen send 19, 22
/// or 30 bytes
const PROBE_STATE_MIN: usize = 19;

impl Noise {
    fn request(&mut self, pending: Pending, out: &mut Out) {
        self.request_at(pending, Instant::now(), out);
    }

    /// [`Noise::request`] at `now`, as the timer has it
    fn request_at(&mut self, pending: Pending, now: Instant, out: &mut Out) {
        let f = match pending {
            Pending::State => Request::StateRead.frame(),
            Pending::Devices => {
                self.devices.clear();
                write_frame(DEVICES, 0x00)
            }
            // Off needs the other device: listed first
            Pending::Write(Setting::Multipoint(false)) if self.drop.is_none() => {
                return self.request_at(Pending::Devices, now, out);
            }
            Pending::Write(s) => {
                self.asked = Some(s);
                // An earlier write's read-backs: this one's read-backs follow
                self.wake = None;
                self.back_again = None;
                match s {
                    Setting::Noise(mode) => noise_frame(noise_raw(mode, self.raw)),
                    Setting::Eq(p) => write_frame(EQ_PRESET, p),
                    Setting::Multipoint(true) => write_frame(DUAL_CONNECTION, ON),
                    Setting::Multipoint(false) => match self.drop.take() {
                        Some(d) => multipoint_off_frame(&d),
                        None => return,
                    },
                }
            }
        };
        if self.pending != Some(pending) {
            self.tries = 0;
        }
        self.tries += 1;
        self.pending = Some(pending);
        self.until = Some(now + ANSWER_TIMEOUT);
        out.send(f);
    }

    /// Writes `s` now, or after the request pending or the first read-back
    /// due
    fn write(&mut self, s: Setting, out: &mut Out) {
        if self.pending.is_some() || self.wake.is_some() {
            self.queued.retain(|q| std::mem::discriminant(q) != std::mem::discriminant(&s));
            self.queued.push(s);
        } else {
            self.request(Pending::Write(s), out);
        }
    }

    fn settled(&mut self, out: &mut Out) {
        self.pending = None;
        self.until = None;
        self.tries = 0;
        if !self.queued.is_empty() {
            let s = self.queued.remove(0);
            self.request(Pending::Write(s), out);
        }
    }

    fn offer(&self, out: &mut Out) {
        out.status.noise_modes = NOISE_MODES
            .iter()
            .copied()
            .filter(|m| !self.refused.contains(m) && (*m != NoiseMode::Adaptive || self.adaptive_depth))
            .collect();
    }

    /// A write was answered, or not in time: read back twice, after a
    /// moment and after a longer one, unless a report confirms it first
    fn read_back(&mut self, now: Instant) {
        self.pending = None;
        self.until = None;
        self.tries = 0;
        self.wake = Some(now + READ_BACK[0]);
        self.back_again = Some(now + READ_BACK[1]);
    }

    /// The setting asked for shows: no more read-backs. A write queued
    /// meanwhile goes out.
    fn confirmed(&mut self, out: &mut Out) {
        if self.asked.is_none_or(|a| !a.shown(&out.status)) {
            return;
        }
        self.asked = None;
        self.back_again = None;
        if self.pending.is_none() {
            self.wake = None;
            self.settled(out);
        }
    }

    /// A noise control value read (`read`) or told. A value not known from
    /// a state answer still offers noise control, with no mode in force:
    /// the headphones answered, and each mode writes a value they use.
    fn value(&mut self, raw: u8, read: bool, out: &mut Out) {
        let mode = noise_mode(raw);
        if mode.is_none() {
            tracing::info!("UGREEN: noise control value {raw:#04X} not known");
            if !read {
                return;
            }
        }
        let first = out.status.noise_modes.is_empty() && self.refused.is_empty();
        if adaptive_depth(raw) && !self.adaptive_depth {
            self.adaptive_depth = true;
            if !first {
                tracing::info!("UGREEN: adaptive depth seen, adaptive offered");
                self.offer(out);
            }
        }
        if first {
            self.offer(out);
            tracing::info!("UGREEN: noise control, {mode:?}");
        }
        self.raw = Some(raw);
        out.status.noise = mode;
    }

    /// A state answer with a status other than 0: shows what it holds. None
    /// when it holds no noise control value.
    fn state(&mut self, data: &[u8], out: &mut Out) -> Option<()> {
        let &raw = data.get(STATE_NOISE)?;
        self.ready = true;
        // Read: no read again after a pause
        if self.asked.is_none() {
            self.wake = None;
        }
        self.value(raw, true, out);
        if let Some(&raw) = data.get(STATE_EQ) {
            self.eq(raw, out);
        }
        if let Some(&raw) = data.get(STATE_DUAL_CONNECTION) {
            self.multipoint(raw, out);
        }
        self.hi_res = data.get(STATE_HI_RES).copied();
        Some(())
    }

    /// The state answer waited for, or one the headphones sent unasked
    fn state_in(&mut self, status: u8, data: &[u8], out: &mut Out) {
        let waited = self.pending == Some(Pending::State);
        let read = if status != 0 { self.state(data, out) } else { None };
        if !waited {
            if read.is_some() {
                self.confirmed(out);
            }
            return;
        }
        if read.is_none() {
            tracing::info!("UGREEN: the state read was refused or too short");
            if !self.ready {
                self.not_read(Instant::now(), out);
                return;
            }
        }
        if let Some(a) = self.asked {
            if a.shown(&out.status) {
                self.asked = None;
                self.back_again = None;
            } else if self.back_again.is_none() {
                tracing::info!("UGREEN: asked for {a:?}, the headphones keep another value");
                self.asked = None;
            }
        }
        self.settled(out);
    }

    /// The first state read went unanswered (or was refused): read again
    /// after a pause, or give up on this place
    fn not_read(&mut self, now: Instant, out: &mut Out) {
        self.pending = None;
        self.until = None;
        self.tries = 0;
        match SETTLE_AGAIN.get(self.rounds).filter(|_| !self.probing) {
            // A read only, never a write
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("UGREEN: no state answer yet, reading it again in {} s", pause.as_secs());
                self.wake = Some(now + pause);
            }
            None => {
                self.wrong_place = !self.answered;
                tracing::info!("UGREEN: no state answer, no noise control here");
                self.settled(out);
            }
        }
    }

    /// An equalizer value read or told
    fn eq(&mut self, raw: u8, out: &mut Out) {
        match eq_preset(raw) {
            Some(p) => {
                if out.status.eq.is_none() {
                    tracing::info!("UGREEN: equalizer, preset {p}");
                }
                show_eq(&mut out.status, p);
            }
            None => {
                tracing::info!("UGREEN: equalizer value {raw:#04X} not known");
                if let Some(eq) = out.status.eq.as_mut() {
                    eq.preset = None;
                }
            }
        }
    }

    /// A dual device connection value read or told
    fn multipoint(&mut self, raw: u8, out: &mut Out) {
        match dual_connection(raw) {
            Some(on) => {
                if out.status.multipoint.is_none() {
                    tracing::info!("UGREEN: dual device connection {}", on_off(raw));
                }
                out.status.multipoint = Some(on);
            }
            None => tracing::info!("UGREEN: dual device connection value {raw:#04X} not known"),
        }
    }

    /// An answer to [`DEVICES`]: kept while listing, index 1 remembered
    fn device(&mut self, status: u8, data: &[u8], out: &mut Out) {
        let Some(d) = Device::parse(data).filter(|_| status != 0) else {
            tracing::info!("UGREEN: a device list answer not understood ({} bytes)", data.len());
            if self.pending == Some(Pending::Devices) {
                self.devices_done(out);
            }
            return;
        };
        if d.index == OWN_INDEX && !self.own.contains(&d.address) {
            self.own.push(d.address);
        }
        if self.pending != Some(Pending::Devices) {
            return;
        }
        self.devices.retain(|k| k.index != d.index);
        self.devices.push(d);
        if self.devices.len() >= usize::from(d.total) {
            self.devices_done(out);
        }
    }

    /// The list is complete or given up on: dual device connection off only
    /// when one other device can be named
    fn devices_done(&mut self, out: &mut Out) {
        let list = std::mem::take(&mut self.devices);
        self.pending = None;
        match other_device(&list, &self.own) {
            Some(d) => {
                self.drop = Some(d);
                self.request(Pending::Write(Setting::Multipoint(false)), out);
            }
            None => {
                tracing::info!(
                    "UGREEN: dual device connection left on, {} devices listed: off needs exactly one other",
                    list.len()
                );
                self.settled(out);
            }
        }
    }

    /// A frame while probing: only an answer to the state read in UGREEN's
    /// shape (a status of 01, at least [`PROBE_STATE_MIN`] bytes, the
    /// answers' checksum) makes the headphones UGREEN's; any other answer to
    /// it gives up on this place, and nothing else is taken
    fn probed(&mut self, f: Frame, out: &mut Out) {
        let Frame::Answer { command: STATE_READ, status, data } = f else { return };
        if status == 0x01 && data.len() >= PROBE_STATE_MIN {
            tracing::info!("UGREEN: state answer of {} bytes", data.len());
            self.identified = true;
            self.answered = true;
            self.frame_in(Frame::Answer { command: STATE_READ, status, data }, out);
        } else {
            tracing::info!("UGREEN: the state read answered with status {status} and {} bytes", data.len());
            self.pending = None;
            self.until = None;
            self.wrong_place = true;
        }
    }

    fn frame_in(&mut self, f: Frame, out: &mut Out) {
        match f {
            Frame::Answer { command: DEVICES, status, data } => self.device(status, &data, out),
            Frame::Answer { command: STATE_READ, status, data } => self.state_in(status, &data, out),
            Frame::Answer { command, status, .. } if matches!(command, NOISE | EQ_PRESET | DUAL_CONNECTION) => {
                let Some(Pending::Write(s)) = self.pending else { return };
                if s.command() != command {
                    return;
                }
                if status == 0 {
                    self.asked = None;
                    match s {
                        Setting::Noise(mode) if self.refused_once.contains(&mode) => {
                            tracing::info!("UGREEN: {mode:?} refused again, no longer offered");
                            self.refused.push(mode);
                            self.offer(out);
                        }
                        Setting::Noise(mode) => {
                            tracing::info!("UGREEN: {mode:?} refused");
                            self.refused_once.push(mode);
                        }
                        s => tracing::info!("UGREEN: {s:?} refused"),
                    }
                    self.settled(out);
                } else if self.asked.is_none() {
                    // Shown by a report already
                    self.settled(out);
                } else {
                    self.read_back(Instant::now());
                }
            }
            Frame::Event { event, data } => {
                let Some(&raw) = data.first() else { return };
                match event {
                    EVENT_NOISE => self.value(raw, false, out),
                    EVENT_EQ => self.eq(raw, out),
                    EVENT_DUAL_CONNECTION => self.multipoint(raw, out),
                    _ => return,
                }
                // Counts as the write's result
                self.confirmed(out);
            }
            Frame::BadChecksum { command } => {
                tracing::info!("UGREEN: an answer to {command:#04X} with a wrong checksum, not taken");
            }
            _ => {}
        }
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "UGREEN"
    }

    fn start(&mut self, out: &mut Out) {
        self.request(Pending::State, out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for f in self.frames.feed(data) {
            if self.probing && !self.identified {
                self.probed(f, out);
                continue;
            }
            if matches!(f, Frame::Answer { .. }) {
                self.answered = true;
            }
            self.frame_in(f, out);
        }
    }

    /// The state read alone, once (2 s)
    fn probe(&mut self) {
        self.probing = true;
    }

    fn identified(&self) -> bool {
        self.identified
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if out.status.noise_modes.contains(&mode) {
            self.write(Setting::Noise(mode), out);
        }
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let offered = out.status.eq.as_ref().is_some_and(|e| preset < e.presets.len());
        if let (true, Ok(p)) = (offered, u8::try_from(preset)) {
            self.write(Setting::Eq(p), out);
        }
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if out.status.multipoint.is_none() {
            return;
        }
        if on && self.hi_res == Some(ON) {
            tracing::info!("UGREEN: dual device connection not turned on while Hi-Res is on");
            return;
        }
        self.write(Setting::Multipoint(on), out);
    }

    fn deadline(&self) -> Option<Instant> {
        [self.until, self.wake, self.back_again].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.until.is_some_and(|t| t <= now) {
            let probe_only = self.probing && !self.identified;
            match self.pending {
                Some(Pending::State) if self.tries < READ_TRIES && !probe_only => {
                    self.request_at(Pending::State, now, out)
                }
                Some(Pending::State) if !self.ready => self.not_read(now, out),
                Some(Pending::State) => {
                    tracing::info!("UGREEN: no answer to the state read");
                    if self.back_again.is_none() {
                        self.asked = None;
                    }
                    self.settled(out);
                }
                // No answer to a write: it may still be taken, read back
                Some(Pending::Write(_)) => self.read_back(now),
                Some(Pending::Devices) => self.devices_done(out),
                None => self.settled(out),
            }
        }
        // A pause's end or a read-back: a read only, never a write again
        let mut due = false;
        for at in [&mut self.wake, &mut self.back_again] {
            if at.is_some_and(|t| t <= now) {
                *at = None;
                due = true;
            }
        }
        if due && self.pending.is_none() {
            self.request_at(Pending::State, now, out);
        }
    }

    /// Nothing of UGREEN's answered the state read through every pause
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    /// Only the headphones' frames are read: the app's requests tell nothing
    /// their answers do not. A setting shows from a state answer or an
    /// event, never from a write's answer. Events count only after an answer
    /// with a valid checksum.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for f in self.frames.feed(data) {
            let (noise, eq, dual) = match f {
                Frame::Answer { command, status, data } => {
                    self.answered = true;
                    if command != STATE_READ || status == 0 {
                        continue;
                    }
                    let at = |i: usize| data.get(i).copied();
                    (at(STATE_NOISE), at(STATE_EQ), at(STATE_DUAL_CONNECTION))
                }
                Frame::Event { event, data } if self.answered => {
                    let raw = data.first().copied();
                    match event {
                        EVENT_NOISE => (raw, None, None),
                        EVENT_EQ => (None, raw, None),
                        EVENT_DUAL_CONNECTION => (None, None, raw),
                        _ => continue,
                    }
                }
                _ => continue,
            };
            if let Some(mode) = noise.and_then(noise_mode) {
                out.status.noise = Some(mode);
            }
            if let Some(p) = eq.and_then(eq_preset) {
                show_eq(&mut out.status, p);
            }
            if let Some(on) = dual.and_then(dual_connection) {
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

    /// An answer frame with its checksum
    fn answer(command: u8, status: u8, data: &[u8]) -> Vec<u8> {
        let mut f = ANSWER.to_vec();
        f.extend([command, status, data.len() as u8]);
        f.extend(data);
        let crc = answer_crc(&f[3..]);
        f.extend(crc.to_le_bytes());
        f
    }

    /// A state answer's 21 data bytes
    fn state_data(dual: u8, game: u8, hi_res: u8) -> Vec<u8> {
        let mut d = vec![0x50, 0x00, 0x00, 0xD0, 0x00, dual, game, hi_res];
        d.extend([0; 8]);
        d.extend([0x00, 0, 0, 0x08, 0x00]);
        assert_eq!(d.len(), 21);
        d
    }

    #[test]
    fn checksum() {
        assert_eq!(crc16(b"123456789"), 0x4B37);
        assert_eq!(answer_crc(b"123456789"), 0x29B1);
        // A preset write and its answer, as the headphones exchanged them
        assert_eq!(write_frame(EQ_PRESET, 0x01), hex("AA BB CC 05 01 01 A1 91"));
        assert_eq!(
            Frames::default().feed(&hex("DD EE FF 05 01 01 01 A5 2C")),
            [Frame::Answer { command: EQ_PRESET, status: 1, data: vec![1] }]
        );
        // An answer checked with the request's checksum is not taken
        let mut f = hex("DD EE FF 05 01 01 01");
        f.extend(crc16(&f[3..]).to_le_bytes());
        assert_eq!(Frames::default().feed(&f), [Frame::BadChecksum { command: EQ_PRESET }]);
    }

    #[test]
    fn request_frames() {
        assert_eq!(Request::StateRead.frame(), hex("AA BB CC 04 01 00 31 91"));
        assert_eq!(Request::HiRes(true).frame(), hex("AA BB CC 0B 01 01 C0 52"));
        assert_eq!(Request::HiRes(false).frame(), hex("AA BB CC 0B 01 00 01 92"));
        assert_eq!(Request::DualConnectionOn.frame(), hex("AA BB CC 06 01 01 51 91"));
        assert_eq!(Request::GameModeOn.frame(), hex("AA BB CC 08 01 01 30 52"));
    }

    #[test]
    fn only_known_commands_are_sent() {
        // Never a factory reset, never a turn-off of dual device connection
        // or game mode, never any other command
        for r in [
            Request::StateRead,
            Request::HiRes(true),
            Request::HiRes(false),
            Request::DualConnectionOn,
            Request::GameModeOn,
        ] {
            let f = r.frame();
            assert!([STATE_READ, HI_RES, DUAL_CONNECTION, GAME_MODE].contains(&f[3]), "{r:?}");
            assert_ne!(f[3], 0x0E);
            assert_eq!(f[4], 1);
            if matches!(f[3], DUAL_CONNECTION | GAME_MODE) {
                assert_eq!(f[5], ON);
            }
        }
    }

    #[test]
    fn a_write_answer() {
        // Its checksum computed over 0B 01 01 01
        let f = hex("DD EE FF 0B 01 01 01 FF 8E");
        assert_eq!(answer(HI_RES, 0x01, &[0x01]), f);
        assert_eq!(Frames::default().feed(&f), [Frame::Answer { command: HI_RES, status: 1, data: vec![1] }]);
        // A refusal: status 0
        assert_eq!(
            Frames::default().feed(&hex("DD EE FF 0B 00 01 01 CF B9")),
            [Frame::Answer { command: HI_RES, status: 0, data: vec![1] }]
        );
    }

    #[test]
    fn state_answer() {
        let f = answer(STATE_READ, 0x01, &state_data(ON, OFF, OFF));
        let got = Frames::default().feed(&f);
        let [Frame::Answer { command: STATE_READ, status: 1, data }] = got.as_slice() else { panic!("{got:?}") };
        let s = State::parse(data).unwrap();
        assert_eq!(s, State { dual_connection: ON, game_mode: OFF, hi_res: OFF });
        assert_eq!(s.before(), BEFORE_HI_RES_OFF | BEFORE_DUAL_CONNECTION);
        let s = State { dual_connection: OFF, game_mode: ON, hi_res: OFF };
        assert_eq!(s.before(), BEFORE_HI_RES_OFF | BEFORE_GAME_MODE);
        // A value other than 01 is not taken as on
        let s = State { dual_connection: 0x02, game_mode: 0xFF, hi_res: OFF };
        assert_eq!(s.before(), BEFORE_HI_RES_OFF);
        // Too short to hold Hi-Res
        assert_eq!(State::parse(&[0x50, 0, 0, 0, 0, 1, 0]), None);
    }

    #[test]
    fn a_wrong_checksum_is_not_taken() {
        let mut f = answer(STATE_READ, 0x01, &state_data(OFF, OFF, OFF));
        let last = f.len() - 1;
        f[last] ^= 0xFF;
        let got = Frames::default().feed(&f);
        assert_eq!(got, [Frame::BadChecksum { command: STATE_READ }]);
        // A good one after it is still found
        let mut frames = Frames::default();
        let mut stream = f.clone();
        stream.extend(answer(STATE_READ, 0x01, &state_data(OFF, OFF, ON)));
        let got = frames.feed(&stream);
        assert!(matches!(got.last(), Some(Frame::Answer { command: STATE_READ, .. })), "{got:?}");
        // Captured state answers of three models (19, 22 and 30 data bytes)
        for f in [
            "DD EE FF 04 01 13 64 64 4B A2 00 00 00 00 01 05 07 08 01 04 06 08 01 00 00 73 7B",
            "DD EE FF 04 01 16 64 0A 1E A0 00 00 00 00 01 05 06 08 01 04 07 08 01 00 00 06 00 00 60 FE",
            "DD EE FF 04 01 1E 14 FF FF A0 00 01 00 00 08 0B 00 07 00 00 00 00 02 00 00 09 00 00 04 05 00 00 00 0C 0D 0E D0 E3",
        ] {
            let got = Frames::default().feed(&hex(f));
            assert!(matches!(got.as_slice(), [Frame::Answer { command: STATE_READ, status: 1, .. }]), "{got:?}");
        }
    }

    #[test]
    fn a_busy_refusal_without_a_length() {
        // With the answer's checksum over command and status
        let mut f = hex("DD EE FF 09 00");
        f.extend(answer_crc(&f[3..]).to_le_bytes());
        let mut stream = f.clone();
        stream.extend(answer(STATE_READ, 0x01, &state_noise(0xA1)));
        let got = Frames::default().feed(&stream);
        assert_eq!(got.len(), 2, "{got:?}");
        assert_eq!(got[0], Frame::Answer { command: NOISE, status: 0, data: vec![] });
        assert!(matches!(got[1], Frame::Answer { command: STATE_READ, status: 1, .. }));
        // Other check bytes, another frame right after: taken too
        let mut stream = hex("DD EE FF 09 00 12 34");
        stream.extend(hex("85 86 87 02 02 A1"));
        let got = Frames::default().feed(&stream);
        assert_eq!(got[0], Frame::Answer { command: NOISE, status: 0, data: vec![] });
        // A refusal with a length is read as before, in one piece or in pieces
        let f = hex("DD EE FF 0B 00 01 01 CF B9");
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in f.chunks(1) {
            got.extend(frames.feed(piece));
        }
        assert_eq!(got, [Frame::Answer { command: HI_RES, status: 0, data: vec![1] }]);
        // In noise control: a refusal like any other
        let (mut p, mut out) = noise_run(0xA1);
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xA0)]);
        p.received(&hex("DD EE FF 09 00 12 34 85 86 87 02 05 00"), &mut out);
        assert_eq!(p.refused_once, [NoiseMode::Off]);
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn events_are_passed_over() {
        let mut stream = Vec::new();
        for e in [
            "85 86 87 02 04 01",
            "85 86 87 02 0A 00",
            "85 86 87 02 0C 01",
            "85 86 87 04 01 58 00 00",
            "85 86 87 02 02 B2",
            "85 86 87 01 08",
            "85 86 87 03 09 01 02",
        ] {
            stream.extend(hex(e));
        }
        stream.extend(answer(STATE_READ, 0x01, &state_data(OFF, OFF, ON)));
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for piece in stream.chunks(4) {
            got.extend(frames.feed(piece));
        }
        let events: Vec<u8> =
            got.iter().filter_map(|f| if let Frame::Event { event, .. } = f { Some(*event) } else { None }).collect();
        assert_eq!(events, [0x04, 0x0A, 0x0C, 0x01, 0x02, 0x08, 0x09]);
        assert!(matches!(got.last(), Some(Frame::Answer { command: STATE_READ, status: 1, .. })));
        assert!(frames.buf.is_empty());
    }

    #[test]
    fn event_lengths() {
        // Events as headphones sent them: the length counts the event byte
        let got = Frames::default().feed(&hex("85 86 87 05 07 01 02 02 00 85 86 87 04 01 28 28 FF 85 86 87 02 0A 01"));
        assert_eq!(
            got,
            [
                Frame::Event { event: 0x07, data: vec![0x01, 0x02, 0x02, 0x00] },
                Frame::Event { event: 0x01, data: vec![0x28, 0x28, 0xFF] },
                Frame::Event { event: 0x0A, data: vec![0x01] },
            ]
        );
        // Length 0 is no event: the answer after it is still found
        let mut stream = hex("85 86 87 00");
        stream.extend(answer(HI_RES, 0x01, &[0x01]));
        assert_eq!(Frames::default().feed(&stream), [Frame::Answer { command: HI_RES, status: 1, data: vec![1] }]);
    }

    #[test]
    fn noise_is_dropped() {
        // Text of another protocol before the answer, a stray start byte
        let mut noisy = b"AT+BRSF\r\n".to_vec();
        noisy.extend(hex("DD 00 85 01"));
        noisy.extend(answer(HI_RES, 0x01, &[0x01]));
        let got = Frames::default().feed(&noisy);
        assert_eq!(got, [Frame::Answer { command: HI_RES, status: 1, data: vec![1] }]);
        // Bytes that never make a frame are not kept
        let mut f = Frames::default();
        assert!(f.feed(&[b'x'; 2000]).is_empty());
        assert!(f.buf.is_empty());
    }

    #[test]
    fn read_first() {
        let state = |hi_res| State { dual_connection: ON, game_mode: ON, hi_res };
        assert_eq!(step(&state(OFF)), Step::Write);
        assert_eq!(step(&state(ON)), Step::AlreadySet);
        // A value not known is left alone
        for v in [0x02, 0x10, 0xFF] {
            assert_eq!(step(&state(v)), Step::Leave);
        }
        assert_eq!(SWITCH.codecs, [CodecKind::Ldac]);
    }

    #[test]
    fn set_back_takes_only_its_own_values() {
        for v in [BEFORE_HI_RES_OFF, BEFORE_HI_RES_OFF | BEFORE_DUAL_CONNECTION | BEFORE_GAME_MODE] {
            assert!(valid_before(v), "{v:#X}");
        }
        // No marker, or bits of something else
        for v in [0, BEFORE_DUAL_CONNECTION, 1 << 2 | BEFORE_HI_RES_OFF, u32::MAX] {
            assert!(!valid_before(v), "{v:#X}");
        }
    }

    #[test]
    fn restores_only_what_was_turned_off() {
        let all = BEFORE_HI_RES_OFF | BEFORE_DUAL_CONNECTION | BEFORE_GAME_MODE;
        let now = |dual_connection, game_mode, hi_res| State { dual_connection, game_mode, hi_res };
        // Both were on, both read off now
        assert_eq!(restores(all, &now(OFF, OFF, OFF)), [Request::DualConnectionOn, Request::GameModeOn]);
        // Still on: nothing to write
        assert_eq!(restores(all, &now(ON, OFF, OFF)), [Request::GameModeOn]);
        assert!(restores(all, &now(ON, ON, OFF)).is_empty());
        // Off before: never turned on
        assert!(restores(BEFORE_HI_RES_OFF, &now(OFF, OFF, OFF)).is_empty());
        assert_eq!(restores(BEFORE_HI_RES_OFF | BEFORE_GAME_MODE, &now(OFF, OFF, OFF)), [Request::GameModeOn]);
        // A value not known is not written over
        assert!(restores(all, &now(0x02, 0x02, OFF)).is_empty());
        // Nothing while Hi-Res does not read off
        assert!(restores(all, &now(OFF, OFF, ON)).is_empty());
        assert!(restores(all, &now(OFF, OFF, 0x02)).is_empty());
    }

    /// The modes offered before the adaptive depth is seen
    const NO_ADAPTIVE: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

    /// State data with `noise` at byte 3
    fn state_noise(noise: u8) -> Vec<u8> {
        let mut d = state_data(OFF, OFF, OFF);
        d[STATE_NOISE] = noise;
        d
    }

    /// A noise control run up to the first state read, answered with `noise`
    fn noise_run(noise: u8) -> (Noise, Out) {
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 04 01 00 31 91")]);
        // In pieces
        for piece in answer(STATE_READ, 0x01, &state_noise(noise)).chunks(5) {
            p.received(piece, &mut out);
        }
        (p, out)
    }

    #[test]
    fn noise_values() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        for (raw, mode) in [
            (0xA1, Anc),
            (0xB1, Anc),
            (0xC1, Anc),
            (0x01, Anc),
            (0xD1, Adaptive),
            (0xD0, Off),
            (0xA0, Off),
            (0xB0, Off),
            (0xC0, Off),
            (0x00, Off),
            (0xD2, Transparency),
            (0xC2, Transparency),
            (0xB2, Transparency),
            (0xA2, Transparency),
            (0x02, Transparency),
        ] {
            assert_eq!(noise_mode(raw), Some(mode), "{raw:#04X}");
        }
        for raw in [0x03, 0xA3, 0xE1, 0x91, 0xFF] {
            assert_eq!(noise_mode(raw), None, "{raw:#04X}");
        }
        // The depth read last stays, as UGREEN's app writes it
        assert_eq!(noise_raw(Anc, Some(0xB0)), 0xB1);
        assert_eq!(noise_raw(Anc, Some(0xD1)), 0xA1);
        assert_eq!(noise_raw(Anc, None), 0xA1);
        assert_eq!(noise_raw(Off, Some(0xC1)), 0xC0);
        assert_eq!(noise_raw(Off, Some(0xD1)), 0xD0);
        assert_eq!(noise_raw(Off, None), 0xA0);
        assert_eq!(noise_raw(Transparency, Some(0xB1)), 0xB2);
        assert_eq!(noise_raw(Transparency, Some(0xC1)), 0xC2);
        assert_eq!(noise_raw(Transparency, None), 0xA2);
        assert_eq!(noise_raw(Adaptive, Some(0xA1)), 0xD1);
        // Bare stays bare
        assert_eq!(noise_raw(Anc, Some(0x00)), 0x01);
        assert_eq!(noise_raw(Off, Some(0x01)), 0x00);
        assert_eq!(noise_raw(Transparency, Some(0x00)), 0x02);
        // Every value written reads back as the mode asked for
        for raw in [None, Some(0xA1), Some(0xB0), Some(0xC1), Some(0xD2), Some(0x01), Some(0x77)] {
            for mode in NOISE_MODES {
                assert_eq!(noise_mode(noise_raw(mode, raw)), Some(mode), "{mode:?} {raw:?}");
            }
        }
    }

    #[test]
    fn noise_frames() {
        assert_eq!(noise_frame(0xA1), hex("AA BB CC 09 01 A1 61 EA"));
        assert_eq!(noise_frame(0xD0), hex("AA BB CC 09 01 D0 A1 CE"));
        assert_eq!(noise_frame(0xD1), hex("AA BB CC 09 01 D1 60 0E"));
        assert_eq!(noise_frame(0xB2), hex("AA BB CC 09 01 B2 20 27"));
        // The event of the sheet: transparency, medium depth
        let got = Frames::default().feed(&hex("85 86 87 02 02 B2"));
        assert_eq!(got, [Frame::Event { event: EVENT_NOISE, data: vec![0xB2] }]);
    }

    #[test]
    fn every_noise_value_and_its_answer() {
        // Each value's write, and the answer that takes it
        for (raw, request, ack) in [
            (0x00, "AA BB CC 09 01 00 A0 52", "DD EE FF 09 01 01 00 B6 73"),
            (0x01, "AA BB CC 09 01 01 61 92", "DD EE FF 09 01 01 01 97 63"),
            (0x02, "AA BB CC 09 01 02 21 93", "DD EE FF 09 01 01 02 F4 53"),
            (0xA0, "AA BB CC 09 01 A0 A0 2A", "DD EE FF 09 01 01 A0 5C C6"),
            (0xA1, "AA BB CC 09 01 A1 61 EA", "DD EE FF 09 01 01 A1 7D D6"),
            (0xA2, "AA BB CC 09 01 A2 21 EB", "DD EE FF 09 01 01 A2 1E E6"),
            (0xB0, "AA BB CC 09 01 B0 A1 E6", "DD EE FF 09 01 01 B0 6D D4"),
            (0xB1, "AA BB CC 09 01 B1 60 26", "DD EE FF 09 01 01 B1 4C C4"),
            (0xB2, "AA BB CC 09 01 B2 20 27", "DD EE FF 09 01 01 B2 2F F4"),
            (0xC0, "AA BB CC 09 01 C0 A0 02", "DD EE FF 09 01 01 C0 FA AA"),
            (0xC1, "AA BB CC 09 01 C1 61 C2", "DD EE FF 09 01 01 C1 DB BA"),
            (0xC2, "AA BB CC 09 01 C2 21 C3", "DD EE FF 09 01 01 C2 B8 8A"),
            (0xD0, "AA BB CC 09 01 D0 A1 CE", "DD EE FF 09 01 01 D0 CB B8"),
            (0xD1, "AA BB CC 09 01 D1 60 0E", "DD EE FF 09 01 01 D1 EA A8"),
            (0xD2, "AA BB CC 09 01 D2 20 0F", "DD EE FF 09 01 01 D2 89 98"),
        ] {
            assert_eq!(noise_frame(raw), hex(request), "{raw:#04X}");
            let got = Frames::default().feed(&hex(ack));
            assert_eq!(got, [Frame::Answer { command: NOISE, status: 0x01, data: vec![raw] }], "{raw:#04X}");
        }
        // A mode switch keeps the depth read last, as UGREEN's app writes
        // it: from adaptive, off and transparency keep D
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        for (read, mode, written) in [
            (0xD1, Off, 0xD0),
            (0xD1, Transparency, 0xD2),
            (0xA1, Off, 0xA0),
            (0xA1, Transparency, 0xA2),
            (0xC0, Anc, 0xC1),
            (0xB2, Anc, 0xB1),
            (0xC2, Adaptive, 0xD1),
            (0x00, Anc, 0x01),
        ] {
            assert_eq!(noise_raw(mode, Some(read)), written, "{read:#04X} {mode:?}");
        }
        // State answers of three models, their checksums valid, each its
        // noise value in data byte 3
        for (state, raw) in [
            ("DD EE FF 04 01 13 64 64 4B A2 00 00 00 00 01 05 07 08 01 04 06 08 01 00 00 73 7B", 0xA2),
            ("DD EE FF 04 01 16 64 0A 1E A0 00 00 00 00 01 05 06 08 01 04 07 08 01 00 00 06 00 00 60 FE", 0xA0),
            (
                "DD EE FF 04 01 1E 14 FF FF A0 00 01 00 00 08 0B 00 07 00 00 00 00 02 00 00 09 00 00 04 05 00 00 00 \
                 0C 0D 0E D0 E3",
                0xA0,
            ),
        ] {
            let got = Frames::default().feed(&hex(state));
            let [Frame::Answer { command: STATE_READ, status: 0x01, data }] = &got[..] else { panic!("{got:?}") };
            assert_eq!(data[STATE_NOISE], raw);
        }
    }

    #[test]
    fn noise_control_run() {
        let (mut p, mut out) = noise_run(0xB1);
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.left, None);
        // A write, answered, then read back
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 09 01 B2 20 27")]);
        // Asked for while the write waits: sent after it
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        p.received(&answer(NOISE, 0x01, &[0xB2]), &mut out);
        // Read back after a moment
        assert!(out.take_sent().is_empty());
        assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The read-back and an event in one piece
        let mut both = answer(STATE_READ, 0x01, &state_noise(0xB2));
        both.extend(hex("85 86 87 02 04 01"));
        p.received(&both, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.take_sent(), [noise_frame(0xB0)]);
        p.received(&answer(NOISE, 0x01, &[0xB0]), &mut out);
        out.take_sent();
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xB0)), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // A change made on the headphones
        p.received(&hex("85 86 87 02 02 D1"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert!(out.take_sent().is_empty());
    }

    /// Runs the next timer due; what it sent
    fn tick(p: &mut Noise, out: &mut Out) -> Vec<Vec<u8>> {
        let t = p.deadline().expect("a timer due");
        p.timer(t, out);
        out.take_sent()
    }

    #[test]
    fn noise_control_refused_and_unanswered() {
        let (mut p, mut out) = noise_run(0xD0);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xD1)]);
        // Status 0 once: still offered, the mode as it was
        p.received(&answer(NOISE, 0x00, &[0xD1]), &mut out);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // Asked for again by the user: refused again, no longer offered
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xD1)]);
        p.received(&answer(NOISE, 0x00, &[0xD1]), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
        // A wrong checksum is not a write's answer; no answer: read back,
        // the write never sent again
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xA1)]);
        let mut bad = answer(NOISE, 0x01, &[0xA1]);
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        p.received(&bad, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(tick(&mut p, &mut out).is_empty());
        assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xA1)), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn no_noise_control() {
        // No answer: one resend, then a pause before the next reads
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
        let last = p.deadline().unwrap();
        p.timer(last, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), Some(last + SETTLE_AGAIN[0]));
        assert!(!p.wrong_place());
        assert!(out.status.noise_modes.is_empty());
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        // A refused read: nothing offered, read again after a pause
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        p.received(&answer(STATE_READ, 0x00, &state_noise(0xA1)), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert!(out.take_sent().is_empty());
        assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
        // Answered then: offered
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xA1)), &mut out);
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn a_value_not_known_still_offers_noise_control() {
        // Each mode writes a value UGREEN's app writes
        for (raw, anc) in [(0x77, 0xA1), (0xE1, 0xA1), (0x03, 0x01), (0x91, 0xA1)] {
            let (mut p, mut out) = noise_run(raw);
            assert_eq!(out.status.noise_modes, NO_ADAPTIVE, "{raw:#04X}");
            assert_eq!(out.status.noise, None, "{raw:#04X}");
            p.set_noise(NoiseMode::NoiseCancellation, &mut out);
            assert_eq!(out.take_sent(), [noise_frame(anc)], "{raw:#04X}");
        }
        // A mode shown, then a state answer with a value not known: none in force
        let (mut p, mut out) = noise_run(0xA1);
        p.received(&answer(STATE_READ, 0x01, &state_noise(0x77)), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        // An event with a value not known leaves the mode as it is
        p.received(&hex("85 86 87 02 02 B1"), &mut out);
        p.received(&hex("85 86 87 02 02 E5"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Before any state answer, such an event offers nothing
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("85 86 87 02 02 E5"), &mut out);
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn a_state_answer_with_a_wrong_checksum_is_not_taken() {
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        let mut bad = answer(STATE_READ, 0x01, &state_noise(0xA1));
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        p.received(&bad, &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(p.pending, Some(Pending::State));
        // Read again, as with no answer
        assert_eq!(tick(&mut p, &mut out), [Request::StateRead.frame()]);
    }

    #[test]
    fn adaptive_only_once_its_depth_is_seen() {
        let (mut p, mut out) = noise_run(0xA0);
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
        // Reported from the headphones' button: offered from then on
        p.received(&hex("85 86 87 02 02 D0"), &mut out);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xD1)]);
        // Read at the start
        let (_, out) = noise_run(0xD2);
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Bare values: no adaptive, and the writes stay bare
        let (mut p, mut out) = noise_run(0x00);
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0x02)]);
    }

    #[test]
    fn the_state_read_gives_up_after_its_pauses() {
        let mut p = Noise::default();
        let mut out = Out::default();
        let begin = Instant::now();
        p.start(&mut out);
        let mut sent = out.take_sent();
        let mut end = begin;
        while let Some(t) = p.deadline() {
            p.timer(t, &mut out);
            sent.extend(out.take_sent());
            end = t;
        }
        // Every round's reads, all of them the state read
        assert_eq!(sent.len(), (SETTLE_AGAIN.len() + 1) * READ_TRIES as usize);
        assert!(sent.iter().all(|f| *f == Request::StateRead.frame()));
        let total = end - begin;
        assert!(total > Duration::from_secs(20) && total < Duration::from_secs(45), "{total:?}");
        assert!(p.wrong_place());
        assert!(out.status.noise_modes.is_empty());
        // Something of UGREEN's answered (a refusal): not the wrong place
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&answer(STATE_READ, 0x00, &[]), &mut out);
        while let Some(t) = p.deadline() {
            p.timer(t, &mut out);
        }
        assert!(!p.wrong_place());
        // An answer in a later round: noise control after all
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        for _ in 0..5 {
            tick(&mut p, &mut out);
        }
        // In the pause: the answer comes unasked
        assert_eq!((p.rounds, p.pending), (2, None));
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xD1)), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert_eq!(p.deadline(), None);
        assert!(!p.wrong_place());
    }

    #[test]
    fn a_write_is_read_back_twice() {
        let (mut p, mut out) = noise_run(0xA0);
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xA2)]);
        p.received(&answer(NOISE, 0x01, &[0xA2]), &mut out);
        // The first read-back finds the old mode: not shown yet, still asked
        assert_eq!(tick(&mut p, &mut out), [Request::StateRead.frame()]);
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xA0)), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.asked, Some(Setting::Noise(NoiseMode::Transparency)));
        // The second finds the new one
        assert_eq!(tick(&mut p, &mut out), [Request::StateRead.frame()]);
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xA2)), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(p.asked, None);
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        // Both read-backs find the old mode: still offered, the write not sent again
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [noise_frame(0xA1)]);
        p.received(&answer(NOISE, 0x01, &[0xA1]), &mut out);
        for _ in 0..2 {
            assert_eq!(tick(&mut p, &mut out), [Request::StateRead.frame()]);
            p.received(&answer(STATE_READ, 0x01, &state_noise(0xD2)), &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes, NOISE_MODES);
        assert_eq!(p.asked, None);
        assert_eq!(p.deadline(), None);
        // An event with the mode asked for: no read-back
        p.set_noise(NoiseMode::Off, &mut out);
        out.take_sent();
        p.received(&answer(NOISE, 0x01, &[0xD0]), &mut out);
        p.received(&hex("85 86 87 02 02 D0"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // Before the write's answer, a state answer sent unasked: the answer
        // then asks for no read-back
        p.set_noise(NoiseMode::Adaptive, &mut out);
        out.take_sent();
        p.received(&answer(STATE_READ, 0x01, &state_noise(0xD1)), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        p.received(&answer(NOISE, 0x01, &[0xD1]), &mut out);
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
    }

    /// Feeds `bytes` in pieces of `n`, `from_earbuds` as given
    fn watch(p: &mut Noise, out: &mut Out, bytes: &[u8], n: usize, from_earbuds: bool) {
        for piece in bytes.chunks(n) {
            p.observe(piece, from_earbuds, out);
        }
    }

    #[test]
    fn watched_in_both_directions() {
        let mut p = Noise::default();
        let mut out = Out::default();
        // An event before any answer: the channel may not be UGREEN's
        p.observe(&hex("85 86 87 02 02 B2"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // The app's state read and the answer, interleaved
        let request = hex("AA BB CC 04 01 00 31 91");
        let answer = answer(STATE_READ, 0x01, &state_noise(0xB1));
        for (i, piece) in answer.chunks(3).enumerate() {
            if let Some(r) = request.chunks(3).nth(i) {
                p.observe(r, false, &mut out);
            }
            p.observe(piece, true, &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A write and its answer: not enough on their own
        watch(&mut p, &mut out, &noise_frame(0xD2), 2, false);
        watch(&mut p, &mut out, &self::answer(NOISE, 0x01, &[0xD2]), 2, true);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The read-back, an event of another kind in the same piece
        let mut both = self::answer(STATE_READ, 0x01, &state_noise(0xD2));
        both.extend(hex("85 86 87 02 04 01"));
        p.observe(&both, true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // A change made on the headphones, the sheet's event in pieces
        watch(&mut p, &mut out, &hex("85 86 87 02 02 D1"), 1, true);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        watch(&mut p, &mut out, &hex("85 86 87 02 02 A0"), 4, true);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Events sent the other way are no report
        p.observe(&hex("85 86 87 02 02 A1"), false, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.left, None);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn watched_without_sense() {
        let mut p = Noise::default();
        let mut out = Out::default();
        p.observe(&answer(STATE_READ, 0x01, &state_noise(0xA1)), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A wrong checksum, a refused or short read, a value not known,
        // another event, text of another service: no change
        let mut bad = answer(STATE_READ, 0x01, &state_noise(0xD2));
        let last = bad.len() - 1;
        bad[last] ^= 0xFF;
        p.observe(&bad, true, &mut out);
        p.observe(&answer(STATE_READ, 0x00, &state_noise(0xD2)), true, &mut out);
        p.observe(&answer(STATE_READ, 0x01, &[0x50, 0, 0]), true, &mut out);
        p.observe(&answer(STATE_READ, 0x01, &state_noise(0x77)), true, &mut out);
        p.observe(&hex("85 86 87 02 02 E5"), true, &mut out);
        p.observe(&hex("85 86 87 02 0C 01"), true, &mut out);
        p.observe(b"\r\n+CIND: 0,0\r\nOK\r\n", true, &mut out);
        p.observe(&[0xDD; 300], true, &mut out);
        p.observe(&[0xDD, 0xEE, 0xFF, 0x04, 0x01, 0xFF], true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(out.status.noise_modes.is_empty());
    }

    /// State data with the equalizer, dual device connection and Hi-Res
    fn state_settings(eq: u8, dual: u8, hi_res: u8) -> Vec<u8> {
        let mut d = state_data(dual, OFF, hi_res);
        d[STATE_NOISE] = 0xA1;
        d[STATE_EQ] = eq;
        d
    }

    /// A run up to the first state read, answered with `data`
    fn settings_run(data: &[u8]) -> (Noise, Out) {
        let mut p = Noise::default();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        p.received(&answer(STATE_READ, 0x01, data), &mut out);
        (p, out)
    }

    #[test]
    fn eq_and_multipoint_frames() {
        assert_eq!(write_frame(DUAL_CONNECTION, ON), hex("AA BB CC 06 01 01 51 91"));
        assert_eq!(write_frame(DEVICES, 0x00), hex("AA BB CC 0D 01 00 E1 93"));
        // Off for the device at index 2, 11:22:33:44:55:66 (sent reversed)
        let other = Device { total: 2, index: 2, address: [0x66, 0x55, 0x44, 0x33, 0x22, 0x11] };
        assert_eq!(multipoint_off_frame(&other), hex("AA BB CC 06 08 00 02 66 55 44 33 22 11 ED 81"));
        assert_eq!(answer(DUAL_CONNECTION, 0x01, &[ON]), hex("DD EE FF 06 01 01 01 79 B7"));
        assert_eq!(write_frame(EQ_PRESET, 0x03)[..6], hex("AA BB CC 05 01 03"));
        let got = Frames::default().feed(&hex("85 86 87 02 0C 01 85 86 87 02 05 06"));
        assert_eq!(
            got,
            [
                Frame::Event { event: EVENT_DUAL_CONNECTION, data: vec![0x01] },
                Frame::Event { event: EVENT_EQ, data: vec![0x06] }
            ]
        );
        assert_eq!(EQ_PRESETS.len(), 8);
        for raw in 0..8 {
            assert_eq!(eq_preset(raw), Some(u32::from(raw)));
        }
        assert_eq!(eq_preset(0x08), None);
        assert_eq!(dual_connection(0x02), None);
    }

    #[test]
    fn eq_and_multipoint_run() {
        let (mut p, mut out) = settings_run(&state_settings(0x03, ON, OFF));
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, EQ_PRESETS);
        assert_eq!(eq.preset, Some(3));
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A preset: answered, read back, then shown
        p.set_eq_preset(5, &mut out);
        assert_eq!(out.take_sent(), [write_frame(EQ_PRESET, 5)]);
        // Multipoint asked for meanwhile: sent after the read-back
        p.set_multipoint(false, &mut out);
        assert!(out.take_sent().is_empty());
        p.received(&answer(EQ_PRESET, 0x01, &[5]), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(3));
        p.received(&answer(STATE_READ, 0x01, &state_settings(5, ON, OFF)), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(5));
        // Off: the devices are listed first, then the other one is named
        assert_eq!(out.take_sent(), [hex("AA BB CC 0D 01 00 E1 93")]);
        p.received(&answer(DEVICES, 0x01, &device_data(2, 1, b"PC", OURS)), &mut out);
        assert!(out.take_sent().is_empty());
        p.received(&answer(DEVICES, 0x01, &device_data(2, 2, b"Phone", PHONE)), &mut out);
        assert_eq!(out.take_sent(), [multipoint_off_frame(&Device { total: 2, index: 2, address: PHONE })]);
        assert_eq!(out.status.multipoint, Some(true));
        p.received(&answer(DUAL_CONNECTION, 0x01, &[OFF]), &mut out);
        out.take_sent();
        p.received(&answer(STATE_READ, 0x01, &state_settings(5, OFF, OFF)), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(p.deadline(), None);
        // Changes made on the headphones
        p.received(&hex("85 86 87 02 05 02 85 86 87 02 0C 01"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert_eq!(out.status.multipoint, Some(true));
        // A value not known: no preset in force, still offered
        p.received(&hex("85 86 87 02 05 09"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        assert_eq!(out.status.eq.as_ref().unwrap().presets.len(), 8);
        assert!(out.take_sent().is_empty());
        // Not a preset offered
        p.set_eq_preset(8, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn eq_and_multipoint_refused() {
        let (mut p, mut out) = settings_run(&state_settings(0x00, OFF, OFF));
        p.set_eq_preset(7, &mut out);
        assert_eq!(out.take_sent(), [write_frame(EQ_PRESET, 7)]);
        p.received(&answer(EQ_PRESET, 0x00, &[7]), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        // Still offered; noise control as it was
        assert_eq!(out.status.noise_modes, NO_ADAPTIVE);
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 06 01 01 51 91")]);
        p.received(&answer(DUAL_CONNECTION, 0x00, &[ON]), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(p.deadline(), None);
        // An answer to another command is not this write's
        p.set_eq_preset(1, &mut out);
        out.take_sent();
        p.received(&answer(DUAL_CONNECTION, 0x01, &[ON]), &mut out);
        assert!(out.take_sent().is_empty());
        // No answer: read back twice, the headphones kept the old preset
        assert!(tick(&mut p, &mut out).is_empty());
        for _ in 0..2 {
            assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
            p.received(&answer(STATE_READ, 0x01, &state_settings(0x00, OFF, OFF)), &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        assert_eq!(p.deadline(), None);
    }

    const OURS: [u8; 6] = [0x01, 0x02, 0x03, 0x04, 0x05, 0x06];
    const PHONE: [u8; 6] = [0x66, 0x55, 0x44, 0x33, 0x22, 0x11];

    /// One answer to the device list
    fn device_data(total: u8, index: u8, name: &[u8], address: [u8; 6]) -> Vec<u8> {
        let mut d = vec![total, index];
        d.extend(name);
        d.extend(address);
        d
    }

    /// Asks for multipoint off on headphones that read it on
    fn multipoint_off_run() -> (Noise, Out) {
        let (mut p, mut out) = settings_run(&state_settings(0x00, ON, OFF));
        p.set_multipoint(false, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 0D 01 00 E1 93")]);
        (p, out)
    }

    #[test]
    fn multipoint_off_names_one_other_device() {
        assert_eq!(Device::parse(&device_data(2, 2, "Téléphone".as_bytes(), PHONE)).unwrap().address, PHONE);
        assert_eq!(Device::parse(&device_data(1, 1, b"", OURS)).unwrap().index, 1);
        // Too short, index 0 or beyond the total
        assert_eq!(Device::parse(&[2, 1, 1, 2, 3, 4, 5]), None);
        assert_eq!(Device::parse(&device_data(2, 0, b"", PHONE)), None);
        assert_eq!(Device::parse(&device_data(2, 3, b"", PHONE)), None);
        // In either order, in one piece
        let (mut p, mut out) = multipoint_off_run();
        let mut both = answer(DEVICES, 0x01, &device_data(2, 2, b"Phone", PHONE));
        both.extend(answer(DEVICES, 0x01, &device_data(2, 1, b"PC", OURS)));
        p.received(&both, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent, [hex("AA BB CC 06 08 00 02 66 55 44 33 22 11 ED 81")]);
        p.received(&answer(DUAL_CONNECTION, 0x01, &[OFF]), &mut out);
        assert_eq!(tick(&mut p, &mut out), [hex("AA BB CC 04 01 00 31 91")]);
        p.received(&answer(STATE_READ, 0x01, &state_settings(0x00, OFF, OFF)), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // On again is a plain flag
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 06 01 01 51 91")]);
    }

    #[test]
    fn multipoint_off_only_when_safe() {
        let never_bare = |sent: &[Vec<u8>]| {
            assert!(!sent.contains(&hex("AA BB CC 06 01 00 90 51")));
            assert!(sent.iter().all(|f| f[3] != DUAL_CONNECTION), "{sent:?}");
        };
        // One device only: off would drop BlueCaster's link, nothing written
        let (mut p, mut out) = multipoint_off_run();
        p.received(&answer(DEVICES, 0x01, &device_data(1, 1, b"PC", OURS)), &mut out);
        never_bare(&out.take_sent());
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(p.deadline(), None);
        // A list not complete in time
        let (mut p, mut out) = multipoint_off_run();
        p.received(&answer(DEVICES, 0x01, &device_data(2, 1, b"PC", OURS)), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        never_bare(&out.take_sent());
        assert_eq!(p.deadline(), None);
        // Three devices: more than one other
        let (mut p, mut out) = multipoint_off_run();
        for (i, a) in [(1, OURS), (2, PHONE), (3, [9; 6])] {
            p.received(&answer(DEVICES, 0x01, &device_data(3, i, b"", a)), &mut out);
        }
        never_bare(&out.take_sent());
        // The other device listed with an address seen as index 1 before
        let (mut p, mut out) = multipoint_off_run();
        p.received(&answer(DEVICES, 0x01, &device_data(2, 1, b"PC", OURS)), &mut out);
        p.received(&answer(DEVICES, 0x01, &device_data(2, 2, b"PC", OURS)), &mut out);
        never_bare(&out.take_sent());
        // The headphones' own report after connecting, an address at index 1:
        // never named later
        let (mut p, mut out) = settings_run(&state_settings(0x00, ON, OFF));
        p.received(&answer(DEVICES, 0x01, &device_data(1, 1, b"PC", PHONE)), &mut out);
        assert!(out.take_sent().is_empty());
        p.set_multipoint(false, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 0D 01 00 E1 93")]);
        p.received(&answer(DEVICES, 0x01, &device_data(2, 1, b"PC", OURS)), &mut out);
        p.received(&answer(DEVICES, 0x01, &device_data(2, 2, b"Phone", PHONE)), &mut out);
        never_bare(&out.take_sent());
        // A refused list
        let (mut p, mut out) = multipoint_off_run();
        p.received(&answer(DEVICES, 0x00, &device_data(2, 1, b"PC", OURS)), &mut out);
        never_bare(&out.take_sent());
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.multipoint, Some(true));
    }

    #[test]
    fn multipoint_not_on_with_hi_res() {
        let (mut p, mut out) = settings_run(&state_settings(0x00, OFF, ON));
        assert_eq!(out.status.multipoint, Some(false));
        p.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
        // Hi-Res read off again: allowed
        p.set_noise(NoiseMode::Off, &mut out);
        out.take_sent();
        p.received(&answer(NOISE, 0x01, &[0xA0]), &mut out);
        out.take_sent();
        let mut d = state_settings(0x00, OFF, OFF);
        d[STATE_NOISE] = 0xA0;
        p.received(&answer(STATE_READ, 0x01, &d), &mut out);
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 06 01 01 51 91")]);
    }

    #[test]
    fn eq_and_multipoint_not_known() {
        // Values not known: neither offered, nothing written
        let (mut p, mut out) = settings_run(&state_settings(0x20, 0x02, OFF));
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.multipoint, None);
        p.set_eq_preset(0, &mut out);
        p.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
        // A state answer too short to hold them
        let (_, out) = settings_run(&[0x50, 0, 0, 0xA1]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn eq_and_multipoint_watched() {
        let mut p = Noise::default();
        let mut out = Out::default();
        // Events before any answer are not taken
        p.observe(&hex("85 86 87 02 05 02 85 86 87 02 0C 01"), true, &mut out);
        assert_eq!(out.status.eq, None);
        assert_eq!(out.status.multipoint, None);
        watch(&mut p, &mut out, &answer(STATE_READ, 0x01, &state_settings(0x04, OFF, OFF)), 3, true);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        assert_eq!(out.status.multipoint, Some(false));
        // The app's writes and their answers alone change nothing
        watch(&mut p, &mut out, &write_frame(EQ_PRESET, 6), 2, false);
        watch(&mut p, &mut out, &write_frame(DUAL_CONNECTION, ON), 2, false);
        p.observe(&answer(EQ_PRESET, 0x01, &[6]), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        assert_eq!(out.status.multipoint, Some(false));
        // Events from the headphones
        watch(&mut p, &mut out, &hex("85 86 87 02 05 06 85 86 87 02 0C 01"), 1, true);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(6));
        assert_eq!(out.status.multipoint, Some(true));
        // Values not known leave them as they are
        p.observe(&hex("85 86 87 02 05 0A 85 86 87 02 0C 07"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(6));
        assert_eq!(out.status.multipoint, Some(true));
        assert!(out.take_sent().is_empty());
    }

    /// An answer with the answers' checksum
    fn answer_frame(command: u8, status: u8, data: &[u8]) -> Vec<u8> {
        let mut f = vec![0xDD, 0xEE, 0xFF, command, status, data.len() as u8];
        f.extend(data);
        let crc = answer_crc(&f[3..]);
        f.extend(crc.to_le_bytes());
        f
    }

    fn probing() -> (Noise, Out) {
        let mut n = Noise::default();
        n.probe();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 04 01 00 31 91")]);
        (n, out)
    }

    #[test]
    fn a_probe_takes_only_a_whole_state_answer() {
        // The T6s' state answer (22 bytes, captured)
        let (mut n, mut out) = probing();
        n.received(
            &hex("DD EE FF 04 01 16 64 0A 1E A0 00 00 00 00 01 05 06 08 01 04 07 08 01 00 00 06 00 00 60 FE"),
            &mut out,
        );
        assert!(n.identified() && !n.wrong_place());
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(!out.status.noise_modes.is_empty());
        // Too short, refused, busy, another command: given up
        for answer in [
            answer_frame(STATE_READ, 0x01, &[0x64, 0x64, 0x64, 0xA1, 0x00, 0x00, 0x00, 0x00]),
            answer_frame(STATE_READ, 0x00, &[0; 22]),
            answer_frame(STATE_READ, 0x02, &[0; 22]),
        ] {
            let (mut n, mut out) = probing();
            n.received(&answer, &mut out);
            assert!(n.wrong_place() && !n.identified(), "{answer:02X?}");
            assert!(out.take_sent().is_empty());
            assert!(out.status.noise_modes.is_empty());
        }
        // An event, a wrong checksum, another maker's frame: nothing taken
        let (mut n, mut out) = probing();
        n.received(&hex("85 86 87 02 02 A1"), &mut out);
        let mut bad = answer_frame(STATE_READ, 0x01, &[0; 22]);
        *bad.last_mut().unwrap() ^= 0xFF;
        n.received(&bad, &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 09 00 53"), &mut out);
        assert!(!n.identified() && !n.wrong_place());
        assert_eq!(out.status, BudsStatus::default());
        // No answer: once only, then given up
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(n.wrong_place());
        assert_eq!(n.deadline(), None);
    }
}

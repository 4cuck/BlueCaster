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
//! - an event the headphones send by themselves: `85 86 87 | sequence | event
//!   | data`, without a checksum. Event 0x01 carries 3 bytes, 0x08 none, 0x09
//!   two, every other event one.
//!
//! The checksum is CRC-16/MODBUS over everything between the three start bytes
//! and the checksum, low byte first. Every request carries one data byte.
//!
//! Command 0x04 (data 00) reads the whole state: data byte 5 is dual device
//! connection, 6 game mode, 7 Hi-Res, each 01 when on. Command 0x0B writes
//! Hi-Res (00 off, 01 on).
//!
//! With Hi-Res on, the headphones are expected to turn dual device connection
//! and game mode off: UGREEN's app treats them as excluded by LDAC. Whether the
//! headphones do it themselves is not known. So [`Asked::Written`] keeps which
//! of the two were on before; when the Hi-Res setting is set back, the state
//! is read again and only a setting that was on before and is off now is
//! turned on again. Dual device connection and game mode are written for that
//! restore only, and nothing else but the state read and Hi-Res is ever sent.
//!
//! As the serial port service is common, nothing is written to a device whose
//! answer to the state read is not in UGREEN's format with a valid checksum,
//! or whose Hi-Res byte is neither 00 nor 01.
//!
//! UGREEN's company id in a Device ID record is assumed, not seen. Not tried
//! with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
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

/// CRC-16/MODBUS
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
    },
    /// An answer whose checksum did not match: not taken
    BadChecksum {
        command: u8,
    },
}

/// Data bytes of an event
fn event_length(event: u8) -> usize {
    match event {
        0x01 => 3,
        0x08 => 0,
        0x09 => 2,
        _ => 1,
    }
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
                let end = 6 + usize::from(b[5]);
                if b.len() < end + 2 {
                    break;
                }
                let (command, status) = (b[3], b[4]);
                if crc16(&b[3..end]).to_le_bytes() == b[end..end + 2] {
                    out.push(Frame::Answer { command, status, data: b[6..end].to_vec() });
                    self.buf.drain(..end + 2);
                } else {
                    // Maybe no frame starts here: look again from the next byte
                    out.push(Frame::BadChecksum { command });
                    self.buf.remove(0);
                }
            } else if b[..3] == EVENT {
                if b.len() < 5 {
                    break;
                }
                let end = 5 + event_length(b[4]);
                if b.len() < end {
                    break;
                }
                out.push(Frame::Event { event: b[4] });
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
        let crc = crc16(&f[3..]);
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
        let f = hex("DD EE FF 0B 01 01 01 93 90");
        assert_eq!(answer(HI_RES, 0x01, &[0x01]), f);
        assert_eq!(Frames::default().feed(&f), [Frame::Answer { command: HI_RES, status: 1, data: vec![1] }]);
        // A refusal: status 0
        assert_eq!(
            Frames::default().feed(&hex("DD EE FF 0B 00 01 01 C2 50")),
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
    }

    #[test]
    fn events_are_passed_over() {
        let mut stream = Vec::new();
        for e in [
            "85 86 87 00 04 01",
            "85 86 87 00 0A 00",
            "85 86 87 00 0C 01",
            "85 86 87 00 01 58 00 00",
            "85 86 87 00 02 B2",
            "85 86 87 00 08",
            "85 86 87 00 09 01 02",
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
            got.iter().filter_map(|f| if let Frame::Event { event } = f { Some(*event) } else { None }).collect();
        assert_eq!(events, [0x04, 0x0A, 0x0C, 0x01, 0x02, 0x08, 0x09]);
        assert!(matches!(got.last(), Some(Frame::Answer { command: STATE_READ, status: 1, .. })));
        assert!(frames.buf.is_empty());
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
}

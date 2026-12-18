//! Huawei / Honor earbuds list LDAC only in their "sound quality first" mode
//! (issue #30), which their app sets over the earbuds' own protocol on the
//! serial port service. A profile that asks for LDAC of such earbuds sets
//! it the same way: they then offer LDAC on the next connection. Earbuds that
//! had the mode off get it back when no LDAC came of it.
//!
//! Their low latency mode, which their app offers for games, is set the same
//! way (issue #842): on at each connection when the profile asks for it, and
//! on or off from Home while connected.
//!
//! The protocol as HFreebuds documents it, and its way of cutting the bytes
//! received into packets (N2K02, MIT, THIRD_PARTY_LICENSES.md). A packet is `5A | length (2 bytes, big endian)
//! | 00 | command (2 bytes) | params | CRC-16/XMODEM of all before it`; the
//! length counts from the `00` to the params, a param is `type | length |
//! value`. A read lists the types wanted with empty values and is answered
//! by the same command.
//!
//! While a stream runs, the same channel carries the earbuds' other settings
//! ([`CONTROL`]): the battery of each bud and of the case, noise control, the
//! equalizer's built-in presets, dual connection and low latency. Not tried
//! with real earbuds yet: used only in developer mode, unlike the LDAC and
//! low latency requests above ([`super::Vendor::control_in`]). The session
//! reads the model, low latency, the batteries, the listening mode, the
//! equalizer and dual connection, one request at a time, and writes nothing
//! until asked. A setting is offered only once the earbuds report it: no
//! answer, or the answer that the model does not have it, leaves it out.
//! Every write is read back before it is shown.
//!
//! - Noise control: off, noise cancelling and awareness (shown as
//!   transparency). Noise cancelling has levels; the dynamic one shows as
//!   adaptive, every other level as noise cancellation. Noise cancellation
//!   is written with the level last in force here, or the general level
//!   when that is not known on a model with the dynamic one. Awareness is
//!   written with the level the earbuds keep, and only its mode is compared.
//!   Transparency and adaptive are offered on the models known to have
//!   them, and on others once they report them.
//! - The equalizer offers the built-in presets the model lists, by the names
//!   known for their ids. Custom presets are never written.
//! - Dual connection is turned on or off; the list of devices is not read.
//!
//! One channel, never two at once: the LDAC request and the low latency set
//! at the connection each open the channel and close it before the stream
//! starts, and the session opens its own only after that. While the session
//! reports low latency, a change from Home goes over its channel
//! ([`super::control::Earbuds::set_low_latency`]), with the same packets;
//! otherwise over a channel of its own, as before.
//!
//! Nothing but those reads and writes is ever sent ([`SESSION_SENDS`]). What
//! the earbuds answer about themselves (their address, serial numbers, the
//! names of the devices they know) never goes to the log.

use std::collections::{BTreeMap, VecDeque};
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};

/// The serial port service, and where earbuds serve the protocol when their
/// SDP does not lead to it: the FreeBuds Pro 4 on 1, the FreeBuds 5i on 16
const PLACES: [Place; 3] = [Place::Service("1101"), Place::Channel(1), Place::Channel(16)];
const QUALITY_WRITE: u16 = 0x2BA2;
const QUALITY_READ: u16 = 0x2BA3;
const DUAL_CONNECT_READ: u16 = 0x2B2F;
const DUAL_CONNECT_LIST: u16 = 0x2B31;
const LOW_LATENCY: u16 = 0x2B6C;
/// The read as the official app sends it to the FreeBuds 5, for earbuds that
/// do not answer the usual one
const QUALITY_READ_CAPTURED: [u8; 10] = [0x5A, 0x00, 0x05, 0x00, 0x2B, 0xA3, 0x01, 0x01, 0xF7, 0x94];

const DEVICE_INFO: u16 = 0x0107;
const BATTERY_READ: u16 = 0x0108;
/// The batteries, sent on their own when they change
const BATTERY_PUSH: u16 = 0x0127;
/// Read, and sent on their own after a change on the earbuds
const NOISE_READ: u16 = 0x2B2A;
const NOISE_WRITE: u16 = 0x2B04;
const DUAL_CONNECT_WRITE: u16 = 0x2B2E;
/// Sent on their own when a device connects, goes or the setting changes
const DUAL_CONNECT_PUSH: u16 = 0x2B36;
const EQ_WRITE: u16 = 0x2B49;
/// Read, and sent on their own after a preset was chosen
const EQ_READ: u16 = 0x2B4A;

/// Everything the control session ever sends: these reads, and the writes
/// of noise control, a built-in preset, dual connection and low latency.
/// Anything else is refused ([`Settings::push`]).
const SESSION_SENDS: [u16; 9] = [
    DEVICE_INFO,
    BATTERY_READ,
    NOISE_READ,
    NOISE_WRITE,
    EQ_READ,
    EQ_WRITE,
    DUAL_CONNECT_READ,
    DUAL_CONNECT_WRITE,
    LOW_LATENCY,
];

/// The param of many answers that holds their status (4 bytes, big endian)
const STATUS: u8 = 0x7F;
/// The command is known, and this model does not have it
const NOT_ON_THIS_MODEL: u32 = 100_003;

/// Noise control's modes; a read gives `[level, mode]`, a write takes
/// `[mode, level]`
const MODE_OFF: u8 = 0x00;
const MODE_CANCELLING: u8 = 0x01;
const MODE_AWARENESS: u8 = 0x02;
const LEVEL_GENERAL: u8 = 0x00;
const LEVEL_DYNAMIC: u8 = 0x03;
/// Keeps the level in force (writes only)
const LEVEL_KEEP: u8 = 0xFF;

/// Preset ids from here on are custom presets, which are never written
const FIRST_CUSTOM_PRESET: u8 = 100;
/// Fills the list of presets
const PRESET_PADDING: u8 = 0xFF;

/// How long a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(1500);
/// From a write to its read back
const WRITE_SETTLE: Duration = Duration::from_millis(400);
/// From a low latency write to its read back, as the earbuds' app waits
const LOW_LATENCY_SETTLE: Duration = Duration::from_millis(600);
/// After the first read back of a write, the pauses before the second and
/// the third: slow earbuds may report the old value at first
const READ_BACKS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(2)];
/// Longest packet accepted (more: not a packet start)
const MAX_LENGTH: usize = 4096;

fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

fn packet(command: u16, params: &[(u8, &[u8])]) -> Vec<u8> {
    let length = 3 + params.iter().map(|(_, v)| 2 + v.len()).sum::<usize>();
    let mut p = vec![0x5A, (length >> 8) as u8, length as u8, 0];
    p.extend(command.to_be_bytes());
    for (kind, value) in params {
        p.extend([*kind, value.len() as u8]);
        p.extend(*value);
    }
    p.extend(crc16(&p).to_be_bytes());
    p
}

/// The low latency read, here and in the session: the answer's param 2
fn low_latency_read() -> Vec<u8> {
    packet(LOW_LATENCY, &[(2, &[])])
}

/// The low latency write, here and in the session
fn low_latency_write(on: bool) -> Vec<u8> {
    packet(LOW_LATENCY, &[(1, &[u8::from(on)])])
}

/// A packet read
#[derive(Debug, PartialEq, Eq)]
struct Answer {
    command: u16,
    params: Vec<(u8, Vec<u8>)>,
}

impl Answer {
    /// The value of a param of one byte
    fn byte(&self, kind: u8) -> Option<u8> {
        self.params.iter().find(|(k, v)| *k == kind && v.len() == 1).map(|(_, v)| v[0])
    }

    /// The first byte of a param
    fn first(&self, kind: u8) -> Option<u8> {
        self.params.iter().find(|(k, _)| *k == kind).and_then(|(_, v)| v.first().copied())
    }

    /// The value of a param
    fn param(&self, kind: u8) -> Option<&[u8]> {
        self.params.iter().find(|(k, _)| *k == kind).map(|(_, v)| v.as_slice())
    }

    /// The status the answer carries, if any
    fn status(&self) -> Option<u32> {
        match *self.param(STATUS)? {
            [a, b, c, d] => Some(u32::from_be_bytes([a, b, c, d])),
            _ => None,
        }
    }

    /// A whole packet whose checksum was checked; None: a part of a longer
    /// message (a flag other than 0), which is not put together
    fn parse(frame: &[u8]) -> Option<Answer> {
        if *frame.get(3)? != 0 {
            return None;
        }
        let command = u16::from_be_bytes([*frame.get(4)?, *frame.get(5)?]);
        let mut rest = frame.get(6..frame.len().checked_sub(2)?)?;
        let mut params = Vec::new();
        while let [kind, tail @ ..] = rest {
            let Some((length, tail)) = param_length(tail) else { break };
            let Some(value) = tail.get(..length) else { break };
            params.push((*kind, value.to_vec()));
            rest = &tail[length..];
        }
        Some(Answer { command, params })
    }
}

/// A param's length and what follows it: one byte below 128; longer ones
/// may take 7 bits a byte, the high bit set on every byte but the last
fn param_length(b: &[u8]) -> Option<(usize, &[u8])> {
    let mut length = 0usize;
    for (i, &byte) in b.iter().enumerate().take(3) {
        length = (length << 7) | usize::from(byte & 0x7F);
        if byte & 0x80 == 0 {
            return Some((length, &b[i + 1..]));
        }
    }
    None
}

/// Whether the values of an answer may go to the log: these carry no
/// address, serial number or name (the device info, the list of devices,
/// the equalizer's custom presets and unknown ones may)
fn loggable(command: u16) -> bool {
    matches!(
        command,
        BATTERY_READ
            | BATTERY_PUSH
            | NOISE_READ
            | NOISE_WRITE
            | DUAL_CONNECT_READ
            | DUAL_CONNECT_WRITE
            | EQ_WRITE
            | LOW_LATENCY
            | QUALITY_READ
            | QUALITY_WRITE
    )
}

fn log_received(answer: &Answer) {
    if loggable(answer.command) {
        tracing::debug!("Huawei: received {:04X} {:02X?}", answer.command, answer.params);
    } else {
        tracing::debug!("Huawei: received {:04X} ({} params)", answer.command, answer.params.len());
    }
}

/// Cuts the bytes received into packets with a valid checksum
#[derive(Default)]
struct Packets {
    buf: Vec<u8>,
    /// Parts of longer messages received, with a valid checksum
    parts: u32,
}

impl Packets {
    fn feed(&mut self, data: &[u8]) -> Vec<Answer> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == 0x5A) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            match frame_at(&self.buf) {
                Frame::Valid(total) => {
                    match Answer::parse(&self.buf[..total]) {
                        Some(a) => out.push(a),
                        None => self.parts += 1,
                    }
                    self.buf.drain(..total);
                }
                Frame::Invalid => {
                    self.buf.remove(0);
                }
                Frame::BadChecksum(total) => {
                    tracing::debug!("Huawei: checksum of a packet of {total} bytes wrong");
                    self.buf.remove(0);
                }
                Frame::Incomplete => {
                    // A stray 5A may promise more than ever comes: on to a
                    // whole packet behind it, if one is there already
                    let next = (1..self.buf.len()).find(|&i| matches!(frame_at(&self.buf[i..]), Frame::Valid(_)));
                    let Some(next) = next else { return out };
                    self.buf.drain(..next);
                }
            }
        }
    }
}

enum Frame {
    /// A packet of this many bytes
    Valid(usize),
    Invalid,
    /// As long as its length says, with another checksum: this many bytes
    BadChecksum(usize),
    Incomplete,
}

/// What starts at the first byte of `buf`
fn frame_at(buf: &[u8]) -> Frame {
    let [0x5A, high, low, ..] = *buf else {
        return if buf.first().is_some_and(|&b| b != 0x5A) { Frame::Invalid } else { Frame::Incomplete };
    };
    let length = usize::from(u16::from_be_bytes([high, low]));
    let total = length + 5;
    if !(3..=MAX_LENGTH).contains(&length) {
        return Frame::Invalid;
    }
    let Some(frame) = buf.get(..total) else { return Frame::Incomplete };
    let (body, crc) = frame.split_at(total - 2);
    if crc16(body).to_be_bytes() == crc { Frame::Valid(total) } else { Frame::BadChecksum(total) }
}

/// What a read came to
enum Read {
    Value(u8),
    NoAnswer,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// The serial port channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    packets: Packets,
    /// Packets received and not taken yet
    answers: VecDeque<Answer>,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "Huawei", &PLACES)?;
        Some(Link { channel, packets: Packets::default(), answers: VecDeque::new() })
    }

    /// The next packet, until `deadline`: else `NoAnswer` or `Closed`
    fn next(&mut self, deadline: Instant) -> Result<Answer, Read> {
        loop {
            if let Some(answer) = self.answers.pop_front() {
                // The dual connection list names other devices: not for a
                // log that users post
                log_received(&answer);
                return Ok(answer);
            }
            match self.channel.receive(deadline) {
                Received::Data(data) => self.answers.extend(self.packets.feed(&data)),
                Received::Timeout => return Err(Read::NoAnswer),
                Received::Closed => return Err(Read::Closed),
            }
        }
    }

    /// The next packet of `command`'s param `kind`, until `timeout`
    fn wait_for(&mut self, command: u16, kind: u8, timeout: Duration) -> Read {
        let deadline = Instant::now() + timeout;
        loop {
            match self.next(deadline) {
                Ok(answer) => {
                    if answer.command == command
                        && let Some(v) = answer.byte(kind)
                    {
                        return Read::Value(v);
                    }
                }
                Err(end) => return end,
            }
        }
    }

    fn read(&mut self, request: Vec<u8>, command: u16, kind: u8) -> Read {
        if !self.channel.send(request) {
            return Read::Closed;
        }
        self.wait_for(command, kind, ANSWER_TIMEOUT)
    }

    /// Sound quality first, when the earbuds answer: the answer's param 2
    fn read_quality(&mut self) -> Read {
        match self.read(packet(QUALITY_READ, &[(1, &[])]), QUALITY_READ, 2) {
            Read::NoAnswer => self.read(QUALITY_READ_CAPTURED.to_vec(), QUALITY_READ, 2),
            r => r,
        }
    }

    /// Sets sound quality first to `value`. True when the earbuds took it,
    /// also when they end the link for it.
    fn write_quality(&mut self, value: u8) -> bool {
        if !self.channel.send(packet(QUALITY_WRITE, &[(1, &[value])])) {
            tracing::info!("Huawei: the sound quality mode could not be sent");
            return false;
        }
        match self.wait_for(QUALITY_READ, 2, WRITE_SETTLE) {
            Read::Closed => return true,
            Read::Value(_) | Read::NoAnswer => {}
        }
        match self.read_quality() {
            Read::Value(v) if v != value => {
                tracing::warn!("Huawei: the earbuds did not take sound quality first {value} (they report {v})");
                false
            }
            _ => {
                tracing::info!("Huawei: sound quality first set to {value}");
                true
            }
        }
    }

    /// Low latency on (1) or off (0), when the earbuds answer: the answer's
    /// param 2
    fn read_low_latency(&mut self) -> Read {
        self.read(low_latency_read(), LOW_LATENCY, 2)
    }

    /// Sets low latency, then reads it back: the mode in force, or the one
    /// asked for when the read back has no answer. None: the channel closed.
    fn write_low_latency(&mut self, on: bool) -> Option<bool> {
        if !self.channel.send(low_latency_write(on)) {
            tracing::info!("Huawei: low latency could not be sent");
            return None;
        }
        // An answer to the write is not the state yet: the read after it is
        let _ = self.wait_for(LOW_LATENCY, 2, LOW_LATENCY_SETTLE);
        match self.read_low_latency() {
            Read::Value(v) => {
                let now = v == 1;
                if now == on {
                    tracing::info!("Huawei: low latency set {}", if on { "on" } else { "off" });
                } else {
                    tracing::warn!("Huawei: the earbuds did not take low latency {on} (they report {v})");
                }
                Some(now)
            }
            Read::NoAnswer => {
                tracing::info!("Huawei: low latency sent, not read back");
                Some(on)
            }
            Read::Closed => None,
        }
    }

    /// A read for the log: its value, or how it came out. None: the channel
    /// closed.
    fn read_for_log(&mut self, command: u16, ask: u8, kind: u8) -> Option<String> {
        match self.read(packet(command, &[(ask, &[])]), command, kind) {
            Read::Value(v) => Some(v.to_string()),
            Read::NoAnswer => Some("not reported".into()),
            Read::Closed => None,
        }
    }

    /// The state of each device the earbuds know, for the log: above 0
    /// connected, 9 playing. Not their addresses or names. None: the channel
    /// closed.
    fn dual_connect_states(&mut self) -> Option<String> {
        if !self.channel.send(packet(DUAL_CONNECT_LIST, &[(1, &[])])) {
            return None;
        }
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        let mut count = None;
        let mut states = BTreeMap::new();
        while count.is_none_or(|c| states.len() < usize::from(c)) {
            match self.next(deadline) {
                Ok(answer) if answer.command == DUAL_CONNECT_LIST => {
                    count = answer.byte(2).or(count);
                    if let (Some(index), Some(state)) = (answer.byte(3), answer.first(5)) {
                        states.insert(index, state);
                    }
                }
                Ok(_) => {}
                Err(Read::Closed) => return None,
                Err(_) => break,
            }
        }
        Some(format!("{:?}", states.values().collect::<Vec<_>>()))
    }

    /// What a report of no LDAC may come from. False: the channel closed.
    fn log_state(&mut self, quality: u8) -> bool {
        let Some(dual) = self.read_for_log(DUAL_CONNECT_READ, 1, 1) else { return false };
        let Some(latency) = self.read_for_log(LOW_LATENCY, 2, 2) else { return false };
        let Some(devices) = self.dual_connect_states() else { return false };
        tracing::info!(
            "Huawei: sound quality first is {quality}, dual connection {dual}, device states {devices}, \
             low latency {latency}"
        );
        true
    }
}

/// Sets the connected earbuds to sound quality first. The mode they were in
/// (0: off) when they have that mode and took the write: LDAC can then come
/// with a new connection. The mode is written also when they report it on
/// already, set from a phone: FreeBuds set so did not list LDAC to BlueCaster
/// (issue #30). Nothing is written to earbuds that do not answer the read.
pub fn ask_for_ldac(host: &BtHost, addr: [u8; 6]) -> Option<u8> {
    let mut link = Link::open(host, addr)?;
    let before = match link.read_quality() {
        Read::Value(v) => v,
        Read::NoAnswer => {
            tracing::info!("Huawei: these earbuds report no sound quality mode");
            return None;
        }
        Read::Closed => return None,
    };
    if !link.log_state(before) {
        return None;
    }
    link.write_quality(1).then_some(before)
}

/// The connected earbuds' low latency mode (less audio delay, for games),
/// first set to `want` when given and not in force already. None: they report
/// no such mode, or the channel closed. Earbuds that do not answer the read
/// get no write.
pub fn low_latency(host: &BtHost, addr: [u8; 6], want: Option<bool>) -> Option<bool> {
    let mut link = Link::open(host, addr)?;
    let now = match link.read_low_latency() {
        Read::Value(v) => v == 1,
        Read::NoAnswer => {
            tracing::info!("Huawei: these earbuds report no low latency mode");
            return None;
        }
        Read::Closed => return None,
    };
    match want {
        Some(on) if on != now => link.write_low_latency(on),
        _ => {
            tracing::info!("Huawei: low latency is {}", if now { "on" } else { "off" });
            Some(now)
        }
    }
}

/// Sets the connected earbuds back to connection first, the mode that costs
/// them neither battery nor stability. True when a new connection is due:
/// the write may end the audio connection.
pub fn set_connection_first(host: &BtHost, addr: [u8; 6]) -> bool {
    Link::open(host, addr).is_some_and(|mut link| link.write_quality(0))
}

/// The earbuds' settings while a stream runs ([`super::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Settings::default()) };

/// What noise control of the models known has beyond off and noise
/// cancelling, by the low two bytes of the model id the earbuds report:
/// (awareness, the dynamic level)
fn model_noise(model: u16) -> (bool, bool) {
    match model {
        // FreeBuds Pro 2, Pro 3, Pro 4, Pro 5
        0x0131 | 0x0149 | 0x0157 | 0x016B | 0x016D => (true, true),
        // FreeBuds 5, FreeBuds 6
        0x0141 | 0x0155 | 0x0161 => (false, true),
        _ => (false, false),
    }
}

/// A built-in preset's name, as the earbuds' app names it; None: not known,
/// not offered
fn preset_name(id: u8) -> Option<&'static str> {
    Some(match id {
        0x00 | 0x01 => "Default",
        0x02 => "Bass boost",
        0x03 => "Treble boost",
        0x05 | 0x0B => "Balanced",
        0x09 => "Voices",
        0x0A => "Lively",
        0x0C => "Classical",
        0x0D => "Movie",
        0x0E => "Gaming",
        0x0F => "Podcast",
        0x10 => "Punchy",
        0x11 => "Adaptive",
        0x12 => "Natural",
        0x13 => "Concert",
        0x19 => "Shooter",
        _ => return None,
    })
}

/// The mode of noise control as read
fn noise_mode(level: u8, mode: u8) -> Option<NoiseMode> {
    match mode {
        MODE_OFF => Some(NoiseMode::Off),
        MODE_CANCELLING if level == LEVEL_DYNAMIC => Some(NoiseMode::Adaptive),
        MODE_CANCELLING => Some(NoiseMode::NoiseCancellation),
        MODE_AWARENESS => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// Noise control in a read or a report: `[level, mode]`. The one-byte form
/// of older models is not used.
fn noise_reported(a: &Answer) -> Option<(u8, u8)> {
    match *a.param(1)? {
        [level, mode] => Some((level, mode)),
        _ => None,
    }
}

/// A battery level as reported; 0 (or more than 100): not reported
fn battery(level: u8, charging: bool) -> Option<BudBattery> {
    (1..=100).contains(&level).then_some(BudBattery { percent: level, charging })
}

/// The batteries in a read or a report: param 2 left, right and the case,
/// param 3 whether each charges (any value but 0). Without param 2, the one
/// battery of param 1 (shown for both sides). None: no battery in it.
fn batteries(a: &Answer) -> Option<(Option<BudBattery>, Option<BudBattery>, Option<BudBattery>)> {
    let flags = a.param(3).unwrap_or(&[]);
    let charging = |i: usize| flags.get(i).is_some_and(|&f| f != 0);
    match a.param(2) {
        Some(&[left, right, case, ..]) => {
            Some((battery(left, charging(0)), battery(right, charging(1)), battery(case, charging(2))))
        }
        _ => {
            let one = battery(a.byte(1)?, charging(0));
            Some((one, one, None))
        }
    }
}

/// The model in a device info answer: param 2, the low two bytes of the
/// model id, else the end of param 10 (`<code>-<model id>`)
fn model(a: &Answer) -> Option<u16> {
    if let Some(&[high, low]) = a.param(2) {
        return Some(u16::from_be_bytes([high, low]));
    }
    let text = std::str::from_utf8(a.param(10)?).ok()?;
    let (_, id) = text.rsplit_once('-')?;
    if id.len() != 6 {
        return None;
    }
    u32::from_str_radix(id, 16).ok().map(|v| (v & 0xFFFF) as u16)
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// A value asked for, until the earbuds report it or the read backs end
struct Pending<T> {
    value: T,
    /// When it is read back next; None while that read runs
    read_at: Option<Instant>,
    reads: usize,
}

impl<T> Pending<T> {
    fn new(value: T, settle: Duration) -> Pending<T> {
        Pending { value, read_at: Some(Instant::now() + settle), reads: 0 }
    }

    /// Whether its read back is due: then it counts as running
    fn due(&mut self, now: Instant) -> bool {
        if self.read_at.is_some_and(|t| now >= t) {
            self.read_at = None;
            self.reads += 1;
            true
        } else {
            false
        }
    }

    /// A read back ended without the value: true when that was the last
    fn missed(&mut self, now: Instant) -> bool {
        if self.read_at.is_some() {
            return false;
        }
        match self.reads.checked_sub(1).and_then(|i| READ_BACKS.get(i)) {
            Some(&gap) => {
                self.read_at = Some(now + gap);
                false
            }
            None => true,
        }
    }
}

/// The control session's protocol on one channel ([`Protocol`])
#[derive(Default)]
struct Settings {
    packets: Packets,
    /// Requests not sent yet, (command, packet): one is sent at a time, as
    /// answers tell only their command
    queue: VecDeque<(u16, Vec<u8>)>,
    /// The command whose answer is waited for, until then
    waiting: Option<(u16, Instant)>,
    /// A packet of the protocol came: it is served here
    heard: bool,
    /// The first reads ended and nothing answered
    silent: bool,
    model: Option<u16>,
    /// The earbuds reported noise control
    noise_heard: bool,
    /// The noise cancelling level last in force, but the dynamic one
    level: Option<u8>,
    /// Modes reported, offered even when the model is not known for them
    seen: Vec<NoiseMode>,
    /// Modes the model does not have, by the earbuds' answer
    refused: Vec<NoiseMode>,
    noise_asked: Option<Pending<NoiseMode>>,
    /// The built-in presets offered, by id, and the one in force
    presets: Vec<u8>,
    preset: Option<u8>,
    preset_asked: Option<Pending<u8>>,
    multi_asked: Option<Pending<bool>>,
    latency_asked: Option<Pending<bool>>,
}

impl Settings {
    /// Queues a request; one of a command not in [`SESSION_SENDS`] is
    /// refused
    fn push(&mut self, command: u16, params: &[(u8, &[u8])]) {
        if !SESSION_SENDS.contains(&command) {
            tracing::error!("Huawei: {command:04X} is never sent");
            return;
        }
        self.queue.push_back((command, packet(command, params)));
    }

    /// Queues a read of one param, unless one is waited for or queued
    fn read(&mut self, command: u16, kind: u8) {
        if !self.reading(command) {
            self.push(command, &[(kind, &[])]);
        }
    }

    fn reading(&self, command: u16) -> bool {
        self.waiting.is_some_and(|(c, _)| c == command) || self.queue.iter().any(|(c, _)| *c == command)
    }

    /// Drops the writes of `command` not sent yet: a newer one replaces them
    fn unqueue(&mut self, command: u16) {
        self.queue.retain(|(c, _)| *c != command);
    }

    /// Sends the next request once the one before is answered or given up
    fn send_next(&mut self, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        let Some((command, frame)) = self.queue.pop_front() else { return };
        out.send(frame);
        self.waiting = Some((command, Instant::now() + ANSWER_TIMEOUT));
    }

    fn adaptive(&self) -> bool {
        self.model.is_some_and(|m| model_noise(m).1) || self.seen.contains(&NoiseMode::Adaptive)
    }

    fn update_modes(&self, out: &mut Out) {
        let awareness = self.model.is_some_and(|m| model_noise(m).0) || self.seen.contains(&NoiseMode::Transparency);
        let adaptive = self.adaptive();
        out.status.noise_modes = if self.noise_heard {
            [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive]
                .into_iter()
                .filter(|m| match m {
                    NoiseMode::Transparency => awareness,
                    NoiseMode::Adaptive => adaptive,
                    _ => true,
                })
                .filter(|m| !self.refused.contains(m))
                .collect()
        } else {
            Vec::new()
        };
    }

    /// The write of a mode: `[mode, level]`
    fn noise_value(&self, mode: NoiseMode) -> [u8; 2] {
        match mode {
            NoiseMode::Off => [MODE_OFF, LEVEL_GENERAL],
            NoiseMode::NoiseCancellation => {
                // The dynamic level would show as adaptive: never kept
                let fallback = if self.adaptive() { LEVEL_GENERAL } else { LEVEL_KEEP };
                [MODE_CANCELLING, self.level.unwrap_or(fallback)]
            }
            NoiseMode::Transparency => [MODE_AWARENESS, LEVEL_KEEP],
            NoiseMode::Adaptive => [MODE_CANCELLING, LEVEL_DYNAMIC],
        }
    }

    fn update_eq(&self, out: &mut Out) {
        out.status.eq = (!self.presets.is_empty()).then(|| EqStatus {
            presets: self.presets.iter().filter_map(|&id| preset_name(id)).map(str::to_owned).collect(),
            preset: self.preset.and_then(|p| self.presets.iter().position(|&id| id == p)).map(|i| i as u32),
            bands: Vec::new(),
            gains: Vec::new(),
        });
    }

    fn on_answer(&mut self, a: &Answer, out: &mut Out) {
        if self.waiting.is_some_and(|(c, _)| c == a.command) {
            self.waiting = None;
        }
        match a.command {
            DEVICE_INFO => {
                if let Some(m) = model(a) {
                    if self.model.is_none() {
                        tracing::info!("Huawei: model {m:04X}");
                    }
                    self.model = Some(m);
                    self.update_modes(out);
                }
            }
            BATTERY_READ | BATTERY_PUSH => self.on_battery(a, out),
            NOISE_READ => self.on_noise(a, out),
            NOISE_WRITE => self.on_noise_written(a, out),
            EQ_READ => self.on_eq(a, out),
            EQ_WRITE if a.status() == Some(NOT_ON_THIS_MODEL) => {
                if let Some(p) = self.preset_asked.take() {
                    tracing::info!("Huawei: equalizer preset {} refused", p.value);
                }
            }
            DUAL_CONNECT_READ => self.on_multipoint(a, out),
            DUAL_CONNECT_WRITE if a.status() == Some(NOT_ON_THIS_MODEL) => {
                tracing::info!("Huawei: dual connection change refused, no longer offered");
                self.multi_asked = None;
                out.status.multipoint = None;
            }
            // What the report holds (an address, maybe) is not used: the
            // switch is read again
            DUAL_CONNECT_PUSH if out.status.multipoint.is_some() => self.read(DUAL_CONNECT_READ, 1),
            LOW_LATENCY => self.on_low_latency(a, out),
            _ => {}
        }
    }

    fn on_battery(&mut self, a: &Answer, out: &mut Out) {
        let Some((left, right, case)) = batteries(a) else { return };
        if out.status.left.is_none() && out.status.right.is_none() && (left.is_some() || right.is_some()) {
            tracing::info!("Huawei: batteries reported");
        }
        out.status.left = left;
        out.status.right = right;
        out.status.case = case;
    }

    fn on_noise(&mut self, a: &Answer, out: &mut Out) {
        if a.status() == Some(NOT_ON_THIS_MODEL) {
            tracing::info!("Huawei: no noise control on this model");
            return;
        }
        let Some((level, value)) = noise_reported(a) else { return };
        let mode = noise_mode(level, value);
        if !self.noise_heard {
            self.noise_heard = true;
            tracing::info!("Huawei: noise control reported ({mode:?}, level {level})");
        }
        if mode.is_none() {
            tracing::info!("Huawei: noise control mode {value:#04X} not known");
        }
        if value == MODE_CANCELLING && level != LEVEL_DYNAMIC && level != LEVEL_KEEP {
            self.level = Some(level);
        }
        if let Some(m) = mode {
            if !self.seen.contains(&m) {
                self.seen.push(m);
            }
            self.refused.retain(|r| *r != m);
        }
        if let Some(asked) = self.noise_asked.as_mut() {
            if Some(asked.value) == mode {
                tracing::info!("Huawei: {:?} in force", asked.value);
                self.noise_asked = None;
            } else if asked.missed(Instant::now()) {
                tracing::info!("Huawei: {:?} not taken, {mode:?} in force", asked.value);
                self.noise_asked = None;
            }
        }
        out.status.noise = mode;
        self.update_modes(out);
    }

    /// The answer to a noise control write: taken in (read back later), not
    /// taken now (the earbuds not worn, say), or not on this model
    fn on_noise_written(&mut self, a: &Answer, out: &mut Out) {
        if a.status() == Some(NOT_ON_THIS_MODEL) {
            if let Some(asked) = self.noise_asked.take() {
                tracing::info!("Huawei: {:?} refused, no longer offered", asked.value);
                self.refused.push(asked.value);
                self.update_modes(out);
            }
        } else if let Some(code) = a.byte(2).filter(|&c| c != 0)
            && let Some(asked) = self.noise_asked.take()
        {
            tracing::info!("Huawei: {:?} not taken now (status {code})", asked.value);
            self.read(NOISE_READ, 1);
        }
    }

    fn on_eq(&mut self, a: &Answer, out: &mut Out) {
        if a.status() == Some(NOT_ON_THIS_MODEL) {
            tracing::info!("Huawei: no equalizer on this model");
            return;
        }
        if let Some(list) = a.param(3) {
            let mut ids: Vec<u8> = Vec::new();
            for &id in list {
                if id != PRESET_PADDING && id < FIRST_CUSTOM_PRESET && preset_name(id).is_some() && !ids.contains(&id) {
                    ids.push(id);
                }
            }
            if self.presets.is_empty() && !ids.is_empty() {
                tracing::info!("Huawei: equalizer reported ({} presets)", ids.len());
            }
            self.presets = ids;
        }
        if let Some(id) = a.byte(2) {
            self.preset = Some(id);
            if let Some(asked) = self.preset_asked.as_mut() {
                if asked.value == id {
                    tracing::info!("Huawei: equalizer preset {id} in force");
                    self.preset_asked = None;
                } else if asked.missed(Instant::now()) {
                    tracing::info!("Huawei: equalizer preset {} not taken", asked.value);
                    self.preset_asked = None;
                }
            }
        }
        self.update_eq(out);
    }

    fn on_multipoint(&mut self, a: &Answer, out: &mut Out) {
        if a.status() == Some(NOT_ON_THIS_MODEL) {
            tracing::info!("Huawei: no dual connection switch on this model");
            return;
        }
        // Any value but 1 is off
        let Some(on) = a.byte(1).map(|v| v == 1) else { return };
        if out.status.multipoint.is_none() {
            tracing::info!("Huawei: dual connection reported ({})", on_off(on));
        }
        if let Some(asked) = self.multi_asked.as_mut() {
            if asked.value == on {
                tracing::info!("Huawei: dual connection {} in force", on_off(on));
                self.multi_asked = None;
            } else if asked.missed(Instant::now()) {
                tracing::info!("Huawei: dual connection stays {}", on_off(on));
                self.multi_asked = None;
            }
        }
        out.status.multipoint = Some(on);
    }

    /// A read's answer (param 2), or a write's (its status)
    fn on_low_latency(&mut self, a: &Answer, out: &mut Out) {
        if let Some(v) = a.byte(2) {
            let on = v == 1;
            if out.status.low_latency.is_none() {
                tracing::info!("Huawei: low latency reported ({})", on_off(on));
            }
            if let Some(asked) = self.latency_asked.as_mut() {
                if asked.value == on {
                    tracing::info!("Huawei: low latency {} in force", on_off(on));
                    self.latency_asked = None;
                } else if asked.missed(Instant::now()) {
                    tracing::warn!("Huawei: the earbuds did not take low latency {} (they report {v})", asked.value);
                    self.latency_asked = None;
                }
            }
            out.status.low_latency = Some(on);
        } else if a.status() == Some(NOT_ON_THIS_MODEL) {
            tracing::info!("Huawei: no low latency on this model");
            self.latency_asked = None;
            out.status.low_latency = None;
        }
    }

    /// A request got no answer in time
    fn no_answer(&mut self, command: u16, now: Instant) {
        tracing::info!("Huawei: no answer to {command:04X}");
        let gave_up = match command {
            NOISE_READ => self.noise_asked.as_mut().is_some_and(|a| a.missed(now)),
            EQ_READ => self.preset_asked.as_mut().is_some_and(|a| a.missed(now)),
            DUAL_CONNECT_READ => self.multi_asked.as_mut().is_some_and(|a| a.missed(now)),
            LOW_LATENCY => self.latency_asked.as_mut().is_some_and(|a| a.missed(now)),
            _ => false,
        };
        if gave_up {
            tracing::info!("Huawei: {command:04X} not read back");
            match command {
                NOISE_READ => self.noise_asked = None,
                EQ_READ => self.preset_asked = None,
                DUAL_CONNECT_READ => self.multi_asked = None,
                _ => self.latency_asked = None,
            }
        }
    }
}

impl Protocol for Settings {
    fn name(&self) -> &'static str {
        "Huawei"
    }

    /// Reads only: the model, low latency (first, as Home shows it already),
    /// the batteries, noise control, the equalizer and dual connection
    fn start(&mut self, out: &mut Out) {
        self.push(DEVICE_INFO, &[(2, &[]), (10, &[]), (15, &[])]);
        self.push(LOW_LATENCY, &[(2, &[])]);
        self.push(BATTERY_READ, &[(1, &[]), (2, &[]), (3, &[])]);
        self.push(NOISE_READ, &[(1, &[])]);
        // Some models answer only a read of the preset in force
        self.push(EQ_READ, &[(2, &[])]);
        self.push(DUAL_CONNECT_READ, &[(1, &[])]);
        self.send_next(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let answers = self.packets.feed(data);
        if !self.heard && (!answers.is_empty() || self.packets.parts > 0) {
            self.heard = true;
        }
        for a in &answers {
            log_received(a);
            self.on_answer(a, out);
        }
        self.send_next(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let value = self.noise_value(mode);
        self.unqueue(NOISE_WRITE);
        self.push(NOISE_WRITE, &[(1, &value)]);
        self.noise_asked = Some(Pending::new(mode, WRITE_SETTLE));
        self.send_next(out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        // Built-in presets only: a custom slot would overwrite the user's own
        let Some(&id) = self.presets.get(preset).filter(|&&id| id < FIRST_CUSTOM_PRESET) else { return };
        self.unqueue(EQ_WRITE);
        self.push(EQ_WRITE, &[(1, &[id])]);
        self.preset_asked = Some(Pending::new(id, WRITE_SETTLE));
        self.send_next(out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        self.unqueue(DUAL_CONNECT_WRITE);
        self.push(DUAL_CONNECT_WRITE, &[(1, &[u8::from(on)])]);
        self.multi_asked = Some(Pending::new(on, WRITE_SETTLE));
        self.send_next(out);
    }

    /// The same packets as [`low_latency`] at the connection
    fn set_low_latency(&mut self, on: bool, out: &mut Out) {
        // A write not sent yet is replaced; reads of it stay
        self.queue.retain(|(c, frame)| *c != LOW_LATENCY || *frame == low_latency_read());
        self.queue.push_back((LOW_LATENCY, low_latency_write(on)));
        self.latency_asked = Some(Pending::new(on, LOW_LATENCY_SETTLE));
        self.send_next(out);
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.waiting.map(|(_, t)| t),
            self.noise_asked.as_ref().and_then(|a| a.read_at),
            self.preset_asked.as_ref().and_then(|a| a.read_at),
            self.multi_asked.as_ref().and_then(|a| a.read_at),
            self.latency_asked.as_ref().and_then(|a| a.read_at),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((command, until)) = self.waiting
            && now >= until
        {
            self.waiting = None;
            self.no_answer(command, now);
        }
        if self.noise_asked.as_mut().is_some_and(|a| a.due(now)) {
            self.read(NOISE_READ, 1);
        }
        if self.preset_asked.as_mut().is_some_and(|a| a.due(now)) {
            self.read(EQ_READ, 2);
        }
        if self.multi_asked.as_mut().is_some_and(|a| a.due(now)) {
            self.read(DUAL_CONNECT_READ, 1);
        }
        if self.latency_asked.as_mut().is_some_and(|a| a.due(now)) && !self.reading(LOW_LATENCY) {
            self.queue.push_back((LOW_LATENCY, low_latency_read()));
        }
        if !self.heard && !self.silent && self.waiting.is_none() && self.queue.is_empty() {
            tracing::info!("Huawei: nothing of their protocol answers here");
            self.silent = true;
        }
        self.send_next(out);
    }

    /// The earbuds' answers and reports only, never the other app's
    /// requests; low latency is left out (Home cannot show it read only)
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for a in self.packets.feed(data) {
            match a.command {
                DEVICE_INFO => self.model = model(&a).or(self.model),
                BATTERY_READ | BATTERY_PUSH => self.on_battery(&a, out),
                NOISE_READ => {
                    if let Some((level, value)) = noise_reported(&a) {
                        out.status.noise = noise_mode(level, value);
                    }
                }
                // Taken in, not applied yet: unknown until reported
                NOISE_WRITE => out.status.noise = None,
                DUAL_CONNECT_READ => {
                    if let Some(v) = a.byte(1) {
                        out.status.multipoint = Some(v == 1);
                    }
                }
                DUAL_CONNECT_WRITE | DUAL_CONNECT_PUSH => out.status.multipoint = None,
                EQ_READ if a.status() != Some(NOT_ON_THIS_MODEL) => self.on_eq(&a, out),
                EQ_WRITE => {
                    self.preset = None;
                    self.update_eq(out);
                }
                _ => {}
            }
        }
    }

    fn wrong_place(&self) -> bool {
        self.silent
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    // The packets of HFreebuds' ProtocolTest
    #[test]
    fn packets_as_the_official_app_sends_them() {
        assert_eq!(packet(QUALITY_WRITE, &[(1, &[1])]), hex("5A0006002BA2010101B5EF"));
        assert_eq!(packet(0x2B10, &[(1, &[0])]), hex("5A0006002B10010100B977"));
        assert_eq!(packet(0x2B2A, &[(1, &[])]), hex("5A0005002B2A0100427E"));
        assert_eq!(packet(LOW_LATENCY, &[(1, &[1])]), hex("5A0006002B6C010101A411"));
        assert_eq!(packet(0x0108, &[(1, &[]), (2, &[]), (3, &[])]), hex("5A0009000108010002000300FBB9"));
    }

    #[test]
    fn the_captured_read_is_a_valid_packet() {
        let (body, crc) = QUALITY_READ_CAPTURED.split_at(8);
        assert_eq!(crc16(body).to_be_bytes(), crc);
    }

    #[test]
    fn packets_are_cut_from_the_stream() {
        let a = hex("5A0006002B10010101A956");
        let b = hex("5A0007002B0401020103D17F");
        let stream = [&[0x01, 0x5A, 0x00][..], &a, &b].concat();
        let mut p = Packets::default();
        let mut got = p.feed(&stream[..9]);
        got.extend(p.feed(&stream[9..]));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].command, 0x2B10);
        assert_eq!(got[0].byte(1), Some(1));
        assert_eq!(got[1], Answer { command: 0x2B04, params: vec![(1, vec![1, 3])] });
    }

    #[test]
    fn a_bad_checksum_is_no_packet() {
        let mut a = hex("5A0006002B10010101A956");
        a[9] ^= 1;
        assert!(Packets::default().feed(&a).is_empty());
    }

    #[test]
    fn a_stray_5a_does_not_hide_a_packet() {
        let a = hex("5A0006002B10010101A956");
        let mut stray = vec![0x5A, 0x00, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00];
        stray.extend(&a);
        let got = Packets::default().feed(&stray);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].byte(1), Some(1));
    }

    #[test]
    fn crc_is_xmodem() {
        // CRC-16/XMODEM's check value
        assert_eq!(crc16(b"123456789"), 0x31C3);
        // A whole packet's checksum over itself is 0
        for p in [packet(DEVICE_INFO, &[(2, &[]), (10, &[]), (15, &[])]), packet(EQ_WRITE, &[(1, &[7])])] {
            assert_eq!(crc16(&p), 0, "{p:02X?}");
        }
        assert_eq!(
            packet(DEVICE_INFO, &[(2, &[]), (10, &[]), (15, &[])]),
            hex("5A 00 09 00 01 07 02 00 0A 00 0F 00 7F 1E")
        );
    }

    #[test]
    fn other_framings_and_truncated_packets_are_skipped() {
        let a = packet(BATTERY_PUSH, &[(1, &[55])]);
        // Bytes of another framing before it, a packet cut short, a length
        // past the limit, a 5A at the very end
        let mut data = vec![0x7F, 0x01, 0x02, 0x89, 0x8A, 0x00];
        data.extend(&a[..a.len() - 3]);
        data.extend([0x5A, 0xFF, 0xFF, 0x00]);
        data.extend(&a);
        data.push(0x5A);
        let mut p = Packets::default();
        let got = p.feed(&data);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].byte(1), Some(55));
        // A param longer than what is left ends the params, not the packet
        let mut cut = vec![0x5A, 0x00, 0x09, 0x00, 0x01, 0x27, 0x01, 0x01, 0x40, 0x02, 0x09, 0x10];
        let crc = crc16(&cut);
        cut.extend(crc.to_be_bytes());
        let got = Packets::default().feed(&cut);
        assert_eq!(got, [Answer { command: BATTERY_PUSH, params: vec![(1, vec![0x40])] }]);
        // An empty packet: no params
        let empty = packet(NOISE_READ, &[]);
        assert_eq!(Packets::default().feed(&empty), [Answer { command: NOISE_READ, params: vec![] }]);
    }

    #[test]
    fn parts_of_a_longer_message_are_counted_not_read() {
        let mut part = vec![0x5A, 0x00, 0x06, 0x01, 0x00, 0x01, 0x07, 0x02, 0x00];
        let crc = crc16(&part);
        part.extend(crc.to_be_bytes());
        let mut p = Packets::default();
        assert!(p.feed(&part).is_empty());
        assert_eq!(p.parts, 1);
    }

    #[test]
    fn long_params_may_take_two_length_bytes() {
        assert_eq!(param_length(&[0x05, 9]), Some((5, &[9u8][..])));
        assert_eq!(param_length(&[0x81, 0x00, 1]), Some((128, &[1u8][..])));
        assert_eq!(param_length(&[0x80]), None);
        assert_eq!(param_length(&[]), None);
        let mut frame = vec![0x5A, 0x00, 0x00, 0x00, 0x01, 0x07, 0x18, 0x81, 0x00];
        frame.extend([0x33; 128]);
        frame.extend([0x02, 0x02, 0x01, 0x23]);
        let length = frame.len() - 3;
        frame[1..3].copy_from_slice(&(length as u16).to_be_bytes());
        let crc = crc16(&frame);
        frame.extend(crc.to_be_bytes());
        let got = Packets::default().feed(&frame);
        assert_eq!(got[0].param(24).map(<[u8]>::len), Some(128));
        assert_eq!(model(&got[0]), Some(0x0123));
    }

    #[test]
    fn status_records() {
        let a = |v: u32| Answer { command: LOW_LATENCY, params: vec![(STATUS, v.to_be_bytes().to_vec())] };
        assert_eq!(a(100_000).status(), Some(100_000));
        assert_eq!(a(NOT_ON_THIS_MODEL).status(), Some(NOT_ON_THIS_MODEL));
        assert_eq!(Answer { command: LOW_LATENCY, params: vec![(STATUS, vec![3])] }.status(), None);
    }

    #[test]
    fn what_goes_to_the_log() {
        // Device info (address, serial numbers), the device list and its
        // reports (addresses, names), custom presets (names) and anything
        // not known: their values never
        for c in [DEVICE_INFO, DUAL_CONNECT_LIST, DUAL_CONNECT_PUSH, EQ_READ, 0x0A0D, 0x2B33, 0x1234] {
            assert!(!loggable(c), "{c:04X}");
        }
        for c in [BATTERY_READ, NOISE_READ, LOW_LATENCY, QUALITY_READ, DUAL_CONNECT_READ] {
            assert!(loggable(c), "{c:04X}");
        }
    }

    // ---- the control session ----

    fn answer(command: u16, params: &[(u8, &[u8])]) -> Vec<u8> {
        packet(command, params)
    }

    fn status(command: u16, v: u32) -> Vec<u8> {
        packet(command, &[(STATUS, &v.to_be_bytes())])
    }

    /// The command of each packet
    fn commands(frames: &[Vec<u8>]) -> Vec<u16> {
        frames.iter().map(|f| u16::from_be_bytes([f[4], f[5]])).collect()
    }

    /// A session started, its first request answered with `answers` in
    /// turn (None: given up), until no request is left; the packets sent
    fn started(p: &mut Settings, out: &mut Out, answers: &[Option<Vec<u8>>]) -> Vec<Vec<u8>> {
        p.start(out);
        let mut sent = out.take_sent();
        for a in answers {
            match a {
                Some(a) => p.received(a, out),
                None => {
                    let t = p.waiting.unwrap().1;
                    p.timer(t, out);
                }
            }
            sent.extend(out.take_sent());
        }
        assert!(p.waiting.is_none() && p.queue.is_empty(), "requests left: {:02X?}", p.queue);
        sent
    }

    /// A FreeBuds Pro 3 as the session sees it: everything answered
    fn pro3(p: &mut Settings, out: &mut Out) -> Vec<Vec<u8>> {
        started(
            p,
            out,
            &[
                Some(answer(DEVICE_INFO, &[(2, &[0x01, 0x49]), (15, b"CODE0001")])),
                Some(answer(LOW_LATENCY, &[(2, &[0])])),
                Some(answer(BATTERY_READ, &[(1, &[70]), (2, &[80, 60, 40]), (3, &[0, 1, 0])])),
                Some(answer(NOISE_READ, &[(1, &[0x01, MODE_CANCELLING])])),
                Some(answer(EQ_READ, &[(1, &[1]), (2, &[0x05]), (3, &[0x02, 0x03, 0x05, 0x09, 0xFF, 0xFF])])),
                Some(answer(DUAL_CONNECT_READ, &[(1, &[1])])),
            ],
        )
    }

    #[test]
    fn the_session_reads_everything_and_writes_nothing_at_first() {
        let mut p = Settings::default();
        let mut out = Out::default();
        let sent = pro3(&mut p, &mut out);
        assert_eq!(commands(&sent), [DEVICE_INFO, LOW_LATENCY, BATTERY_READ, NOISE_READ, EQ_READ, DUAL_CONNECT_READ]);
        // Device info asks for the model only, never the address or serials
        assert_eq!(sent[0], packet(DEVICE_INFO, &[(2, &[]), (10, &[]), (15, &[])]));
        // Low latency is read as at the connection
        assert_eq!(sent[1], low_latency_read());
        let s = &out.status;
        assert_eq!(p.model, Some(0x0149));
        assert_eq!(s.left, Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 60, charging: true }));
        assert_eq!(s.case, Some(BudBattery { percent: 40, charging: false }));
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(
            s.noise_modes,
            [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive]
        );
        let eq = s.eq.as_ref().unwrap();
        assert_eq!(eq.presets, ["Bass boost", "Treble boost", "Balanced", "Voices"]);
        assert_eq!(eq.preset, Some(2));
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        assert_eq!(s.multipoint, Some(true));
        assert_eq!(s.low_latency, Some(false));
        assert!(!p.wrong_place());
    }

    #[test]
    fn only_what_the_model_answers_is_offered() {
        // An unknown model: no answer to device info, battery and the
        // equalizer, "not on this model" for noise control and dual
        // connection, low latency answered
        let mut p = Settings::default();
        let mut out = Out::default();
        started(
            &mut p,
            &mut out,
            &[
                None,
                Some(answer(LOW_LATENCY, &[(2, &[1])])),
                None,
                Some(status(NOISE_READ, NOT_ON_THIS_MODEL)),
                None,
                Some(status(DUAL_CONNECT_READ, NOT_ON_THIS_MODEL)),
            ],
        );
        let s = &out.status;
        assert_eq!((s.left, s.right, s.case), (None, None, None));
        assert!(s.noise_modes.is_empty() && s.noise.is_none());
        assert_eq!((s.eq.as_ref(), s.multipoint), (None, None));
        assert_eq!(s.low_latency, Some(true));
        assert!(!p.wrong_place());
    }

    #[test]
    fn modes_follow_the_model_and_what_is_reported() {
        // FreeBuds 5: off, noise cancelling and its dynamic level, no
        // awareness; read off with the dynamic level kept
        let mut p = Settings::default();
        let mut out = Out::default();
        p.received(&answer(DEVICE_INFO, &[(10, b"CODE0013-000141")]), &mut out);
        p.received(&answer(NOISE_READ, &[(1, &[LEVEL_DYNAMIC, MODE_OFF])]), &mut out);
        assert_eq!(p.model, Some(0x0141));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Adaptive]);
        // A model not known: off and noise cancelling, then awareness once
        // reported
        let mut p = Settings::default();
        let mut out = Out::default();
        p.received(&answer(NOISE_READ, &[(1, &[0x00, MODE_CANCELLING])]), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        p.received(&answer(NOISE_READ, &[(1, &[0x01, MODE_AWARENESS])]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        // An unknown mode: shown as none, the modes stay
        p.received(&answer(NOISE_READ, &[(1, &[0x00, 0x07])]), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes.len(), 3);
        // The one-byte form of older models: no noise control
        let mut p = Settings::default();
        let mut out = Out::default();
        p.received(&answer(NOISE_READ, &[(1, &[0x01])]), &mut out);
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn noise_writes_and_their_read_back() {
        let mut p = Settings::default();
        let mut out = Out::default();
        pro3(&mut p, &mut out);
        // The level last in force (cozy) is kept for noise cancelling
        for (mode, value) in [
            (NoiseMode::Off, [MODE_OFF, LEVEL_GENERAL]),
            (NoiseMode::Transparency, [MODE_AWARENESS, LEVEL_KEEP]),
            (NoiseMode::Adaptive, [MODE_CANCELLING, LEVEL_DYNAMIC]),
            (NoiseMode::NoiseCancellation, [MODE_CANCELLING, 0x01]),
        ] {
            p.set_noise(mode, &mut out);
            assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &[(1, &value)])], "{mode:?}");
            // Taken in; shown only once read back
            p.received(&answer(NOISE_WRITE, &[(2, &[0])]), &mut out);
            assert!(out.take_sent().is_empty());
            let t = p.deadline().unwrap();
            p.timer(t, &mut out);
            assert_eq!(out.take_sent(), [packet(NOISE_READ, &[(1, &[])])]);
            let [m, l] = value;
            let level = if l == LEVEL_KEEP { 0x01 } else { l };
            p.received(&answer(NOISE_READ, &[(1, &[level, m])]), &mut out);
            assert_eq!(out.status.noise, Some(mode));
            assert!(p.noise_asked.is_none() && p.deadline().is_none(), "{mode:?}");
        }
        // Noise cancelling after the dynamic level, its level not known:
        // the general level, never the dynamic one again
        let mut p = Settings::default();
        let mut out = Out::default();
        p.received(&answer(DEVICE_INFO, &[(2, &[0x01, 0x41])]), &mut out);
        p.received(&answer(NOISE_READ, &[(1, &[LEVEL_DYNAMIC, MODE_CANCELLING])]), &mut out);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &[(1, &[MODE_CANCELLING, LEVEL_GENERAL])])]);
        // A model without the dynamic level keeps its own
        let mut p = Settings::default();
        let mut out = Out::default();
        p.received(&answer(NOISE_READ, &[(1, &[0x00, MODE_OFF])]), &mut out);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &[(1, &[MODE_CANCELLING, LEVEL_KEEP])])]);
    }

    #[test]
    fn a_write_not_read_back_is_given_up_after_three_reads() {
        let mut p = Settings::default();
        let mut out = Out::default();
        pro3(&mut p, &mut out);
        p.set_noise(NoiseMode::Off, &mut out);
        out.take_sent();
        let mut reads = 0;
        while let Some(t) = p.deadline() {
            p.timer(t, &mut out);
            for f in out.take_sent() {
                assert_eq!(f, packet(NOISE_READ, &[(1, &[])]));
                reads += 1;
                // Still noise cancelling
                p.received(&answer(NOISE_READ, &[(1, &[0x01, MODE_CANCELLING])]), &mut out);
            }
            assert!(reads <= 3);
        }
        assert_eq!(reads, 3);
        assert!(p.noise_asked.is_none());
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The mode stays offered: only a refusal takes it away
        assert!(out.status.noise_modes.contains(&NoiseMode::Off));
    }

    #[test]
    fn refused_and_not_taken_writes() {
        let mut p = Settings::default();
        let mut out = Out::default();
        pro3(&mut p, &mut out);
        // Not on this model: no longer offered
        p.set_noise(NoiseMode::Adaptive, &mut out);
        out.take_sent();
        p.received(&status(NOISE_WRITE, NOT_ON_THIS_MODEL), &mut out);
        assert!(!out.status.noise_modes.contains(&NoiseMode::Adaptive));
        assert!(p.noise_asked.is_none());
        // Not taken now (the earbuds not worn): read again, still offered
        p.set_noise(NoiseMode::Transparency, &mut out);
        out.take_sent();
        p.received(&answer(NOISE_WRITE, &[(2, &[3])]), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[(1, &[])])]);
        assert!(out.status.noise_modes.contains(&NoiseMode::Transparency));
        // Dual connection and presets refused
        p.received(&answer(NOISE_READ, &[(1, &[0x01, MODE_CANCELLING])]), &mut out);
        p.set_multipoint(false, &mut out);
        assert_eq!(out.take_sent(), [packet(DUAL_CONNECT_WRITE, &[(1, &[0])])]);
        p.received(&status(DUAL_CONNECT_WRITE, NOT_ON_THIS_MODEL), &mut out);
        assert_eq!(out.status.multipoint, None);
        p.set_eq_preset(0, &mut out);
        assert_eq!(out.take_sent(), [packet(EQ_WRITE, &[(1, &[0x02])])]);
        p.received(&status(EQ_WRITE, NOT_ON_THIS_MODEL), &mut out);
        assert!(p.preset_asked.is_none());
    }

    #[test]
    fn presets_dual_connection_and_their_reports() {
        let mut p = Settings::default();
        let mut out = Out::default();
        pro3(&mut p, &mut out);
        // Voices (the fourth): the earbuds report the list again
        p.set_eq_preset(3, &mut out);
        assert_eq!(out.take_sent(), [packet(EQ_WRITE, &[(1, &[0x09])])]);
        p.received(&status(EQ_WRITE, 100_000), &mut out);
        p.received(&answer(EQ_READ, &[(2, &[0x09]), (3, &[0x02, 0x03, 0x05, 0x09])]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(3));
        assert!(p.preset_asked.is_none());
        // A preset not offered is not written
        p.set_eq_preset(9, &mut out);
        assert!(out.take_sent().is_empty());
        // Dual connection off, read back
        p.set_multipoint(false, &mut out);
        out.take_sent();
        p.received(&status(DUAL_CONNECT_WRITE, 100_000), &mut out);
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [packet(DUAL_CONNECT_READ, &[(1, &[])])]);
        p.received(&answer(DUAL_CONNECT_READ, &[(1, &[2])]), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(p.multi_asked.is_none());
        // Its report (with an address) only makes the switch read again
        p.received(&answer(DUAL_CONNECT_PUSH, &[(4, &[1, 2, 3, 4, 5, 6])]), &mut out);
        assert_eq!(out.take_sent(), [packet(DUAL_CONNECT_READ, &[(1, &[])])]);
        // Batteries pushed: a bud out of the case, the case not reported
        p.received(&answer(BATTERY_PUSH, &[(1, &[50]), (2, &[50, 0, 0]), (3, &[0, 0, 0])]), &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 50, charging: false }));
        assert_eq!((out.status.right, out.status.case), (None, None));
        // A change on the earbuds
        p.received(&answer(NOISE_READ, &[(1, &[0x02, MODE_AWARENESS])]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn preset_lists_keep_built_in_named_presets_only() {
        let mut p = Settings::default();
        let mut out = Out::default();
        // Padding, custom slots, an unknown id, a repeat
        p.received(&answer(EQ_READ, &[(2, &[0x64]), (3, &[0x00, 0x64, 0x65, 0x42, 0x0C, 0x0C, 0xFF])]), &mut out);
        let eq = out.status.eq.as_ref().unwrap();
        assert_eq!(eq.presets, ["Default", "Classical"]);
        // A custom preset in force: none of these
        assert_eq!(eq.preset, None);
        assert_eq!(p.presets, [0x00, 0x0C]);
        // No list: no equalizer
        let mut p = Settings::default();
        let mut out = Out::default();
        p.received(&answer(EQ_READ, &[(2, &[0x01])]), &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn batteries_of_one_battery_products() {
        let one = answer(BATTERY_READ, &[(1, &[90]), (3, &[1])]);
        let a = Packets::default().feed(&one).pop().unwrap();
        let b = Some(BudBattery { percent: 90, charging: true });
        assert_eq!(batteries(&a), Some((b, b, None)));
        let none = Packets::default().feed(&answer(BATTERY_READ, &[(4, &[1, 2])])).pop().unwrap();
        assert_eq!(batteries(&none), None);
        // Above 100: not a level
        let odd = Packets::default().feed(&answer(BATTERY_READ, &[(2, &[101, 100, 1])])).pop().unwrap();
        assert_eq!(
            batteries(&odd),
            Some((
                None,
                Some(BudBattery { percent: 100, charging: false }),
                Some(BudBattery { percent: 1, charging: false })
            ))
        );
    }

    #[test]
    fn low_latency_goes_over_the_session_with_todays_packets() {
        let mut p = Settings::default();
        let mut out = Out::default();
        pro3(&mut p, &mut out);
        p.set_low_latency(true, &mut out);
        // The packet of the connection's write (issue #842)
        assert_eq!(out.take_sent(), [hex("5A0006002B6C010101A411")]);
        p.received(&status(LOW_LATENCY, 100_000), &mut out);
        assert!(out.take_sent().is_empty());
        // Read back after the earbuds' app's wait
        let t = p.deadline().unwrap();
        assert!(t >= Instant::now() + LOW_LATENCY_SETTLE - Duration::from_millis(100));
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [low_latency_read()]);
        p.received(&answer(LOW_LATENCY, &[(2, &[1])]), &mut out);
        assert_eq!(out.status.low_latency, Some(true));
        assert!(p.latency_asked.is_none());
        // Off: the connection's packet too
        p.set_low_latency(false, &mut out);
        assert_eq!(out.take_sent(), [low_latency_write(false)]);
        assert_eq!(low_latency_write(false), packet(LOW_LATENCY, &[(1, &[0])]));
    }

    #[test]
    fn one_request_at_a_time_also_for_low_latency() {
        let mut p = Settings::default();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(commands(&out.take_sent()), [DEVICE_INFO]);
        // Asked while the device info read runs: waits its turn, behind
        // the reads queued before it
        p.set_low_latency(true, &mut out);
        assert!(out.take_sent().is_empty());
        // Asked again before it went out: only the last one is sent
        p.set_low_latency(false, &mut out);
        let mut sent = Vec::new();
        while let Some((command, _)) = p.waiting {
            let a = match command {
                LOW_LATENCY => answer(LOW_LATENCY, &[(2, &[0])]),
                c => status(c, NOT_ON_THIS_MODEL),
            };
            p.received(&a, &mut out);
            sent.extend(out.take_sent());
        }
        let writes: Vec<_> = sent.iter().filter(|f| f[6] == 1 && commands(&[f.to_vec()])[0] == LOW_LATENCY).collect();
        assert_eq!(writes, [&low_latency_write(false)]);
        // The read queued at the start stays, ahead of the write
        assert_eq!(sent[0], low_latency_read());
    }

    #[test]
    fn nothing_answering_is_the_wrong_place() {
        let mut p = Settings::default();
        let mut out = Out::default();
        let sent = started(&mut p, &mut out, &[None, None, None, None, None, None]);
        assert_eq!(sent.len(), 6);
        assert!(p.wrong_place());
        // A part of a longer message counts as an answer
        let mut p = Settings::default();
        let mut out = Out::default();
        p.start(&mut out);
        let mut part = vec![0x5A, 0x00, 0x06, 0x01, 0x00, 0x01, 0x07, 0x02, 0x00];
        let crc = crc16(&part);
        part.extend(crc.to_be_bytes());
        p.received(&part, &mut out);
        while let Some((_, t)) = p.waiting {
            p.timer(t, &mut out);
        }
        assert!(!p.wrong_place());
    }

    /// Commands no part of BlueCaster may ever send: playing the find tone,
    /// connecting, disconnecting and unpairing devices, the preferred
    /// device, gestures, another model's dial, auto-pause. No reset, power
    /// off or firmware update command is known; any command but the few
    /// the session uses is refused ([`Settings::push`]).
    const NEVER: [u16; 13] =
        [0x2B5D, 0x2B5E, 0x2B33, 0x2B32, 0x011F, 0x0125, 0x2B16, 0x2B18, 0x2B1E, 0x2B08, 0x2B10, 0x2B11, 0x2B25];

    #[test]
    fn the_session_never_sends_anything_but_its_reads_and_writes() {
        let mut p = Settings::default();
        let mut out = Out::default();
        let mut sent = pro3(&mut p, &mut out);
        // Every setting, every value, with the reports and answers that
        // may come between
        for mode in [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive] {
            p.set_noise(mode, &mut out);
        }
        for i in 0..8 {
            p.set_eq_preset(i, &mut out);
        }
        for on in [true, false] {
            p.set_multipoint(on, &mut out);
            p.set_low_latency(on, &mut out);
        }
        for data in [
            answer(DUAL_CONNECT_PUSH, &[(1, &[1, 0])]),
            answer(0x0A0D, &[(1, b"log")]),
            answer(0x2B03, &[(8, &[1]), (9, &[0])]),
            status(NOISE_WRITE, NOT_ON_THIS_MODEL),
        ] {
            p.received(&data, &mut out);
        }
        sent.extend(out.take_sent());
        let mut now = Instant::now();
        for _ in 0..100 {
            match p.deadline() {
                Some(t) => now = now.max(t),
                None => break,
            }
            p.timer(now, &mut out);
            sent.extend(out.take_sent());
        }
        // Refused outright too
        p.push(0x2B5D, &[(1, &[0, 0])]);
        p.push(QUALITY_WRITE, &[(1, &[1])]);
        p.timer(now, &mut out);
        sent.extend(out.take_sent());
        for f in &sent {
            let c = commands(std::slice::from_ref(f))[0];
            assert!(SESSION_SENDS.contains(&c) && !NEVER.contains(&c), "{f:02X?}");
            // Built-in presets only
            if c == EQ_WRITE {
                assert!(f[8] < FIRST_CUSTOM_PRESET, "{f:02X?}");
            }
        }
        assert!(commands(&sent).contains(&NOISE_WRITE) && commands(&sent).contains(&EQ_WRITE));
        assert!(SESSION_SENDS.iter().all(|c| !NEVER.contains(c)));
    }

    #[test]
    fn another_apps_traffic_shows_what_the_earbuds_report() {
        let mut p = Settings::default();
        let mut out = Out::default();
        // The app's own requests tell nothing
        p.observe(&packet(NOISE_WRITE, &[(1, &[MODE_CANCELLING, 0x02])]), false, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        let earbuds = [
            answer(BATTERY_READ, &[(2, &[30, 40, 50]), (3, &[0, 0, 1])]),
            answer(NOISE_READ, &[(1, &[0x02, MODE_CANCELLING])]),
            answer(DUAL_CONNECT_READ, &[(1, &[0])]),
            answer(EQ_READ, &[(2, &[0x03]), (3, &[0x02, 0x03])]),
            answer(LOW_LATENCY, &[(2, &[1])]),
        ]
        .concat();
        p.observe(&earbuds, true, &mut out);
        assert_eq!(out.status.case, Some(BudBattery { percent: 50, charging: true }));
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        assert_eq!(out.status.low_latency, None);
        assert!(out.take_sent().is_empty());
        // A write the earbuds took: unknown until reported
        p.observe(&answer(NOISE_WRITE, &[(2, &[0])]), true, &mut out);
        assert_eq!(out.status.noise, None);
        p.observe(&answer(DUAL_CONNECT_PUSH, &[(1, &[1, 1])]), true, &mut out);
        assert_eq!(out.status.multipoint, None);
    }
}

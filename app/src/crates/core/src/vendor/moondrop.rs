//! Moondrop earbuds offer LDAC only once it is turned on in Moondrop's app.
//! A profile that asks for LDAC turns it on the same way
//! ([`super::CodecSwitch`]); earbuds that had it off get it off again when no
//! LDAC came of it.
//!
//! The app speaks to the earbuds over the serial port service, or over the
//! control service of their chip maker (Qualcomm). A packet is
//! `FF | version (04; 03 also read) | flags | payload length | vendor (2 bytes)
//! | command (2 bytes) | payload`, big endian. Flag bit 0 adds a trailing XOR
//! of all bytes before it, flag bit 1 a second length byte; the packets sent
//! use neither. Every command is under vendor 0x001D. The command word holds
//! a feature (7 bits), a type (2 bits: command, notice, answer, error) and the
//! command within the feature (7 bits). An answer is matched by its feature,
//! command and type; a notice never counts as one.
//!
//! The codec settings are feature 16: LDAC is read with command 2 and written
//! with command 4, one byte, 00 off and 01 on. The answer to a read holds that
//! one byte; the answer to a write holds nothing, so the setting is read again
//! after it. The LHDC setting (read with command 5) is only read for the log:
//! which LHDC version it brings is not known. The LC3 setting is for LE Audio
//! and never touched. A change may restart the earbuds.
//!
//! Vendor 0x001D and both services are shared with earbuds of other makers.
//! The earbuds are therefore asked for their list of features first (basic
//! feature 0, commands 1 and 2 for further pages), and nothing else is sent
//! unless that list holds feature 16, which only Moondrop's earbuds are known
//! to have. The LDAC setting is then written only when its read answers with a
//! single 00 or 01. Nothing outside these reads, the LDAC write, noise
//! control and the equalizer below is ever sent: no firmware update, reset
//! or power command.
//!
//! Noise control ([`CONTROL`]) reads the feature list the same way and goes
//! on only when it holds feature 32, or 8 beside features 15, 16, 20 and 21
//! (feature 8 is the chip maker's too; those four, listed together, are
//! known only from Moondrop's earbuds). Feature 32, the noise control of
//! Moondrop's newer earbuds, is preferred when both are listed: read with
//! command 3, written with command 4, one byte, the same values both ways:
//! 00 off, 02 transparency, 03 wind (a noise cancelling mode), 01 and 04 two
//! kinds of noise cancelling (which is which is not settled). Noise
//! cancelling writes 04, as Moondrop's app does; 01, 03 and 04 read as noise cancelling
//! (05 is no real mode). Feature 8, the older noise control, reads the same
//! way (the first byte: 00 off, 01 noise cancelling, 02 transparency) but
//! is written as a bit mask, one shifted by the mode: 01 off, 02 noise
//! cancelling, 04 transparency. It answers no write and sends no notice; the
//! earbuds take no request for about 2 s after the write, so the mode is
//! read back only after that. Off, noise cancelling and transparency are
//! offered once the read answers. A write refused with an error drops its
//! mode. Some writes get no answer, so every write is read back, a second
//! time when the first read gives another mode (it may come before the
//! earbuds applied it). Requests go one at a time, each after the answer to
//! the one before or its wait, equalizer writes too: some earbuds drop
//! packets that come while they still work on one. Notices of feature 32 are
//! asked for (basic command 7), and one makes the mode read again; the mode
//! is also read every minute.
//! Some earbuds give no feature list. When none comes (no answer, an error,
//! or a page not in the expected form), feature 32's mode is read directly, and noise
//! control is offered only once that read answers with a known mode. When
//! nothing answers, the list is read again after pauses of 3, 6 and 12 s;
//! then the next place is tried. Noise control found this way sends only the
//! mode's reads and writes and its notice request.
//! When the list holds feature 13, the batteries are read with its command 1
//! (pairs of 1 left, 2 right, 3 case and a percentage; FF: not known).
//!
//! The equalizer is Qualcomm's music processing feature (5), used when the
//! list holds it (with or without feature 32). Only the user bands are
//! offered: the earbuds name none of their presets, so those are not. The
//! presets are read (command 1; the user bands are id 0x3F), then the one in
//! force (2), the user band count (4, up to 7) and the bands (5: first and
//! last band, an optional gain before them, then per band its frequency, Q,
//! filter type and gain in 1/60 dB). The bands keep the earbuds' own
//! frequencies, Qs and filters; only bands of filter type 0 or 13 are
//! offered. A change writes all bands with command 6, in the layout read,
//! after choosing the user bands as the preset in force (command 3) when
//! another preset is: the bands play only while chosen. No answer is sure
//! to come, so the bands are read back and written once more when they read
//! otherwise (a write may be lost). Their gains show while they are the
//! preset in force. Earbuds of other chips take another layout on command
//! 6: nothing is written unless the read gave this one. Notices of feature
//! 5 are asked for, and one makes the bands read again. Multipoint (feature
//! 20) is not used: no write of it was ever seen.
//!
//! While another app controls the earbuds, the mode and batteries are taken
//! from the earbuds' answers to that app's reads, once their answers to its
//! read of the feature list held feature 32 or 8 (for the mode) or 13 (for
//! the batteries). Without that list nothing is shown. A notice of feature 32
//! alone changes nothing: what it holds is not known, and the app's read
//! after it tells. The user bands show the same way from the earbuds'
//! answers to that app's equalizer reads, once its list held feature 5.
//!
//! No Device ID record or service tells Moondrop's earbuds apart yet:
//! developer mode's "Always" uses the protocol, and earbuds that name no
//! maker get a probe ([`super::probe`]): the basic feature's model name read
//! (command 4) alone, once, taken only when the name the earbuds report
//! starts with "MOONDROP" (the EDGE and EDGE 2 do; models whose name does not
//! need "Always"). Not tried with real earbuds yet: used only in developer
//! mode ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{BudBattery, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The serial port service, which Moondrop's app tries first
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
/// The chip maker's control service
const CHIP_SERVICE: &str = "00001107-d102-11e1-9b23-00025b00a5a5";
const PLACES: [Place; 2] = [Place::Service(SERIAL_PORT), Place::Service(CHIP_SERVICE)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const START: u8 = 0xFF;
const VERSION: u8 = 0x04;
const VENDOR: u16 = 0x001D;
const FLAG_CHECKSUM: u8 = 0x01;
const FLAG_LONG: u8 = 0x02;

/// The type in a command word
pub(super) const COMMAND: u8 = 0;
pub(super) const NOTICE: u8 = 1;
pub(super) const ANSWER: u8 = 2;
pub(super) const ERROR: u8 = 3;

pub(super) const BASIC: u8 = 0;
pub(super) const FEATURES_FIRST: u8 = 1;
pub(super) const FEATURES_NEXT: u8 = 2;
/// The basic feature's read of the model name (Qualcomm's "variant")
const MODEL: u8 = 4;
/// The model name of Moondrop's earbuds starts so (`MOONDROP EDGE`)
const MODEL_PREFIX: &[u8] = b"MOONDROP";

const CODECS: u8 = 16;
const LDAC_READ: u8 = 2;
const LDAC_WRITE: u8 = 4;
const LHDC_READ: u8 = 5;

/// How long an answer to a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(3000);
/// How long the earbuds are given to answer a write, or to restart for it
const WRITE_WAIT: Duration = Duration::from_secs(5);
/// Pages of the feature list read at most
const MAX_PAGES: usize = 8;
/// Bytes kept while no packet fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

pub(super) fn word(feature: u8, kind: u8, command: u8) -> u16 {
    (u16::from(feature & 0x7F) << 9) | (u16::from(kind & 0x03) << 7) | u16::from(command & 0x7F)
}

pub(super) fn packet(feature: u8, command: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(VENDOR.to_be_bytes());
    p.extend(word(feature, COMMAND, command).to_be_bytes());
    p.extend(payload);
    p
}

/// A packet read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    vendor: u16,
    word: u16,
    payload: Vec<u8>,
}

impl Packet {
    fn feature(&self) -> u8 {
        (self.word >> 9) as u8
    }

    fn kind(&self) -> u8 {
        ((self.word >> 7) & 0x03) as u8
    }

    fn command(&self) -> u8 {
        (self.word & 0x7F) as u8
    }
}

/// Cuts the bytes received into packets: one may come in pieces, one piece
/// may hold several
#[derive(Default)]
struct Packets {
    buf: Vec<u8>,
}

impl Packets {
    fn feed(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == START) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            if b.len() < 4 {
                break;
            }
            let flags = b[2];
            // A stray FF: no packet starts there
            if !matches!(b[1], 0x03 | 0x04) || flags & !(FLAG_CHECKSUM | FLAG_LONG) != 0 {
                self.buf.remove(0);
                continue;
            }
            let long = flags & FLAG_LONG != 0;
            let head = if long { 5 } else { 4 };
            if b.len() < head {
                break;
            }
            let len = if long { usize::from(u16::from_be_bytes([b[3], b[4]])) } else { usize::from(b[3]) };
            let checksum = usize::from(flags & FLAG_CHECKSUM != 0);
            let total = head + 4 + len + checksum;
            if total > MAX_BUFFER {
                self.buf.remove(0);
                continue;
            }
            if b.len() < total {
                break;
            }
            if checksum == 1 && b[..total - 1].iter().fold(0, |x, &y| x ^ y) != b[total - 1] {
                self.buf.remove(0);
                continue;
            }
            out.push(Packet {
                vendor: u16::from_be_bytes([b[head], b[head + 1]]),
                word: u16::from_be_bytes([b[head + 2], b[head + 3]]),
                payload: b[head + 4..total - checksum].to_vec(),
            });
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
    Answer(Vec<u8>),
    /// The error's status, when it gave one
    Error(Option<u8>),
}

/// The packet as an answer to `command` of `feature`; notices and other
/// commands' answers are not
fn reply(p: &Packet, feature: u8, command: u8) -> Option<Reply> {
    if p.vendor != VENDOR || p.feature() != feature || p.command() != command {
        return None;
    }
    match p.kind() {
        ANSWER => Some(Reply::Answer(p.payload.clone())),
        ERROR => Some(Reply::Error(p.payload.first().copied())),
        // A command, or a notice (type 1)
        _ => None,
    }
}

/// A page of the feature list: whether more follow, and the features in it.
/// None when it is not one: a byte for "more", then (feature, version) pairs.
pub(super) fn feature_page(payload: &[u8]) -> Option<(bool, Vec<u8>)> {
    let (&more, pairs) = payload.split_first()?;
    if more > 1 || pairs.len() % 2 != 0 {
        return None;
    }
    Some((more == 1, pairs.chunks(2).map(|p| p[0]).collect()))
}

/// A codec setting in an answer to its read: exactly 00 or 01
fn setting(payload: &[u8]) -> Option<bool> {
    match *payload {
        [0x00] => Some(false),
        [0x01] => Some(true),
        _ => None,
    }
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Qualcomm's music processing feature: the equalizer. Commands: 1 the
/// preset list (count, ids), 2 the preset in force, 3 chooses one, 4 the
/// count of user bands, 5 reads them (first and last band), 6 writes them.
pub(super) const MUSIC: u8 = 5;
pub(super) const EQ_PRESETS: u8 = 1;
pub(super) const EQ_SELECTED: u8 = 2;
pub(super) const EQ_SELECT: u8 = 3;
pub(super) const EQ_COUNT: u8 = 4;
pub(super) const EQ_CURVE_READ: u8 = 5;
pub(super) const EQ_CURVE_WRITE: u8 = 6;
/// The preset id of the user bands
pub(super) const USER_SET: u8 = 0x3F;
/// User bands taken at most (the Moondrop app writes 7 in one packet)
pub(super) const MAX_EQ_BANDS: u8 = 7;
/// Filter types whose gain is set: 0 and 13 (parametric) seen on real
/// earbuds
const EQ_FILTERS: [u8; 2] = [0, 13];

/// A user band as the earbuds report it: centre frequency (Hz), Q in
/// 1/4096, filter type, gain in 1/60 dB
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct CurveBand {
    pub hz: u16,
    pub q: u16,
    pub filter: u8,
    pub gain: i16,
}

/// The user bands read: the first and last band, a gain before them when
/// the earbuds have one, and the bands
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Curve {
    pub first: u8,
    pub last: u8,
    pub pregain: Option<i16>,
    pub bands: Vec<CurveBand>,
}

impl Curve {
    /// The answer to a read of all `count` bands: 7 bytes a band, with or
    /// without the 2-byte gain before them; None when it is not that, or a
    /// band's filter takes no gain
    pub(super) fn parse(payload: &[u8], count: u8) -> Option<Curve> {
        let (&[first, last], rest) = payload.split_first_chunk::<2>()?;
        let n = usize::from(count);
        if first != 0 || usize::from(last) + 1 != n {
            return None;
        }
        let (pregain, records) = if rest.len() == 7 * n {
            (None, rest)
        } else if rest.len() == 2 + 7 * n {
            (Some(i16::from_be_bytes([rest[0], rest[1]])), &rest[2..])
        } else {
            return None;
        };
        let bands: Vec<CurveBand> = records
            .chunks(7)
            .map(|r| CurveBand {
                hz: u16::from_be_bytes([r[0], r[1]]),
                q: u16::from_be_bytes([r[2], r[3]]),
                filter: r[4],
                gain: i16::from_be_bytes([r[5], r[6]]),
            })
            .collect();
        bands.iter().all(|b| EQ_FILTERS.contains(&b.filter)).then_some(Curve { first, last, pregain, bands })
    }

    /// As the read answered it: the write's payload
    pub(super) fn bytes(&self) -> Vec<u8> {
        let mut p = vec![self.first, self.last];
        if let Some(g) = self.pregain {
            p.extend(g.to_be_bytes());
        }
        for b in &self.bands {
            p.extend(b.hz.to_be_bytes());
            p.extend(b.q.to_be_bytes());
            p.push(b.filter);
            p.extend(b.gain.to_be_bytes());
        }
        p
    }

    /// The gains in tenths of a dB
    pub(super) fn tenths(&self) -> Vec<i16> {
        self.bands.iter().map(|b| to_tenths(b.gain)).collect()
    }

    /// The bands for the app: their own frequencies, `min` to `max` tenths
    /// of a dB (wider when a gain read is outside), in 0.1 dB steps
    pub(super) fn eq_bands(&self, min: i16, max: i16) -> Vec<ipc::EqBand> {
        self.tenths()
            .into_iter()
            .zip(&self.bands)
            .map(|(t, b)| ipc::EqBand { hz: u32::from(b.hz), min: min.min(t), max: max.max(t), step: 1 })
            .collect()
    }
}

/// 1/60 dB to tenths of a dB, rounded
pub(super) fn to_tenths(gain: i16) -> i16 {
    ((f32::from(gain)) / 6.0).round() as i16
}

/// Where the packets go and come from: the control channel, or a test's
/// earbuds
trait Port {
    /// False: not sent, the channel closed
    fn send(&mut self, data: Vec<u8>) -> bool;
    fn receive(&mut self, deadline: Instant) -> Received;
}

impl Port for Channel<'_> {
    fn send(&mut self, data: Vec<u8>) -> bool {
        Channel::send(self, data)
    }

    fn receive(&mut self, deadline: Instant) -> Received {
        Channel::receive(self, deadline)
    }
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// What came of a write
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Written {
    /// Taken, or the earbuds restart for it: a new connection tells
    Taken,
    /// Refused, or read back unchanged
    NotTaken,
}

/// The control channel to earbuds known to be Moondrop's
struct Link<P: Port> {
    port: P,
    packets: Packets,
}

impl<P: Port> Link<P> {
    /// The link, once the earbuds' feature list held Moondrop's codec
    /// settings; None, with nothing else sent, otherwise
    fn identify(port: P) -> Option<Link<P>> {
        let mut link = Link { port, packets: Packets::default() };
        let mut features = Vec::new();
        let mut command = FEATURES_FIRST;
        for _ in 0..MAX_PAGES {
            let Some(payload) = link.read(BASIC, command) else {
                tracing::info!("Moondrop: the feature list was not read, nothing more is sent");
                return None;
            };
            let Some((more, page)) = feature_page(&payload) else {
                tracing::info!("Moondrop: the feature list is not in the expected form, nothing more is sent");
                return None;
            };
            features.extend(page);
            if !more {
                break;
            }
            command = FEATURES_NEXT;
        }
        tracing::info!("Moondrop: features {features:?}");
        if !features.contains(&CODECS) {
            tracing::info!("Moondrop: no codec settings in the feature list, nothing more is sent");
            return None;
        }
        Some(link)
    }

    fn send(&mut self, feature: u8, command: u8, payload: &[u8]) -> Result<(), Wait> {
        if self.port.send(packet(feature, command, payload)) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` of `feature` until `deadline`; other
    /// packets are passed over
    fn answer(&mut self, feature: u8, command: u8, deadline: Instant) -> Result<Reply, Wait> {
        loop {
            let data = match self.port.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for p in self.packets.feed(&data) {
                if let Some(r) = reply(&p, feature, command) {
                    return Ok(r);
                }
                others += 1;
            }
            if others > 0 {
                tracing::debug!("Moondrop: {others} other packets passed over");
            }
        }
    }

    /// What a read answers with; None when it was refused or not answered
    fn read(&mut self, feature: u8, command: u8) -> Option<Vec<u8>> {
        self.send(feature, command, &[]).ok()?;
        match self.answer(feature, command, Instant::now() + ANSWER_TIMEOUT) {
            Ok(Reply::Answer(payload)) => Some(payload),
            Ok(Reply::Error(status)) => {
                tracing::info!("Moondrop: read {feature}/{command} refused (status {status:?})");
                None
            }
            Err(Wait::Timeout) => {
                tracing::info!("Moondrop: no answer to read {feature}/{command}");
                None
            }
            Err(Wait::Closed) => None,
        }
    }

    /// A codec setting; None when not read as Moondrop's earbuds answer
    fn read_setting(&mut self, command: u8, codec: &str) -> Option<bool> {
        let payload = self.read(CODECS, command)?;
        let on = setting(&payload);
        if on.is_none() {
            tracing::info!("Moondrop: the {codec} setting answered {payload:02X?}, not a known value");
        }
        on
    }

    /// Writes the LDAC setting and reads it back when the earbuds are still
    /// there
    fn write_ldac(&mut self, on: bool) -> Written {
        let value = on_off(on);
        if self.send(CODECS, LDAC_WRITE, &[u8::from(on)]).is_err() {
            tracing::info!("Moondrop: the control channel closed at the write");
            return Written::Taken;
        }
        match self.answer(CODECS, LDAC_WRITE, Instant::now() + WRITE_WAIT) {
            Ok(Reply::Error(status)) => {
                tracing::warn!("Moondrop: the earbuds refused LDAC {value} (status {status:?})");
                return Written::NotTaken;
            }
            Err(Wait::Closed) => {
                tracing::info!("Moondrop: LDAC {value} written, the earbuds restart");
                return Written::Taken;
            }
            // Answered, or no answer (some writes get none): read it back
            Ok(Reply::Answer(_)) | Err(Wait::Timeout) => {}
        }
        if self.send(CODECS, LDAC_READ, &[]).is_err() {
            tracing::info!("Moondrop: LDAC {value} written, the earbuds restart");
            return Written::Taken;
        }
        match self.answer(CODECS, LDAC_READ, Instant::now() + ANSWER_TIMEOUT) {
            Ok(Reply::Answer(payload)) if setting(&payload) == Some(!on) => {
                tracing::warn!("Moondrop: LDAC {value} written, but the earbuds kept the setting");
                Written::NotTaken
            }
            Ok(r) => {
                tracing::info!("Moondrop: LDAC {value} written (read back {r:?})");
                Written::Taken
            }
            Err(Wait::Closed) => {
                tracing::info!("Moondrop: LDAC {value} written, the earbuds restart");
                Written::Taken
            }
            Err(Wait::Timeout) => {
                tracing::info!("Moondrop: LDAC {value} written, not read back");
                Written::Taken
            }
        }
    }
}

/// Turns LDAC on unless it is on already ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(channel) = Channel::open(host, addr, "Moondrop", &PLACES) else { return Asked::Nothing };
    ask_over(channel)
}

fn ask_over<P: Port>(port: P) -> Asked {
    let Some(mut link) = Link::identify(port) else { return Asked::Nothing };
    let Some(ldac) = link.read_setting(LDAC_READ, "LDAC") else { return Asked::Nothing };
    tracing::info!("Moondrop: LDAC is {}", on_off(ldac));
    if ldac {
        return Asked::AlreadySet;
    }
    // For the log: whether LHDC is on beside it
    if let Some(lhdc) = link.read_setting(LHDC_READ, "LHDC") {
        tracing::info!("Moondrop: LHDC is {}", on_off(lhdc));
    }
    match link.write_ldac(true) {
        Written::Taken => Asked::Written(u32::from(ldac)),
        Written::NotTaken => Asked::Nothing,
    }
}

/// Sets the LDAC setting read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(before) = before_value(before) else { return false };
    let Some(channel) = Channel::open(host, addr, "Moondrop", &PLACES) else { return false };
    set_back_over(channel, before)
}

/// The setting [`Asked::Written`] gave: 0 off, 1 on
fn before_value(before: u32) -> Option<bool> {
    match before {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn set_back_over<P: Port>(port: P, before: bool) -> bool {
    let Some(mut link) = Link::identify(port) else { return false };
    let Some(ldac) = link.read_setting(LDAC_READ, "LDAC") else { return false };
    if ldac == before {
        return false;
    }
    link.write_ldac(before) == Written::Taken
}

/// Noise control and batteries while a stream runs ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(Noise::default())
}

/// Basic feature's command that asks for a feature's notices
const NOTICES: u8 = 7;
/// Older earbuds' noise control: read like feature 32, written as a bit mask
const OLD_NOISE: u8 = 8;
const NOISE: u8 = 32;
const NOISE_READ: u8 = 3;
const NOISE_WRITE: u8 = 4;
const BATTERY: u8 = 13;
const BATTERY_READ: u8 = 1;
/// Left, right, case
const BATTERY_IDS: [u8; 3] = [1, 2, 3];

const NOISE_OFF: u8 = 0;
/// Noise cancelling of one kind, read only
const NOISE_ANC_OTHER: u8 = 1;
const NOISE_TRANSPARENCY: u8 = 2;
/// Wind: a noise cancelling mode, read only
const NOISE_WIND: u8 = 3;
/// Noise cancelling as Moondrop's app writes it
const NOISE_ANC: u8 = 4;
/// The highest value known (05 is no real mode)
const NOISE_LAST: u8 = 5;
/// The highest value feature 8 reads (03 wind only in the app's tables)
const OLD_NOISE_LAST: u8 = 3;
/// After a write of feature 8, the earbuds take no request for about 2 s:
/// nothing is sent before this has passed
const OLD_NOISE_BUSY: Duration = Duration::from_millis(2500);

/// How long the answer to a read is waited for while a stream runs
const READ_WAIT: Duration = Duration::from_millis(2000);
/// How often such a read is sent when no answer comes
const CONTROL_READ_TRIES: u8 = 2;
/// From a write's answer to its read-back (the first read right after a
/// write may still give the mode before)
const READ_BACK: Duration = Duration::from_secs(1);
/// Read-backs of a mode write at most, while they give another mode
const READ_BACKS: u8 = 2;
/// Between reads of the mode
const REFRESH: Duration = Duration::from_secs(60);
/// Batteries are read every this many refreshes
const BATTERY_EVERY: u32 = 5;
/// While nothing answers, the feature list is read again after these pauses
/// (earbuds may still be busy just after connecting); then the next place
/// is tried
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];

/// The mode a read of feature 32 gives
fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        NOISE_OFF => Some(NoiseMode::Off),
        NOISE_ANC_OTHER | NOISE_WIND | NOISE_ANC => Some(NoiseMode::NoiseCancellation),
        NOISE_TRANSPARENCY => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// The value feature 32 is written for `mode`; None: not offered
fn noise_value(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(NOISE_OFF),
        NoiseMode::NoiseCancellation => Some(NOISE_ANC),
        NoiseMode::Transparency => Some(NOISE_TRANSPARENCY),
        NoiseMode::Adaptive => None,
    }
}

/// Features Moondrop's earbuds list beside feature 8 (gain, codec
/// switches, multipoint, address), which other makers' earbuds on the same
/// chips are not known to list together
const MOONDROP_FEATURES: [u8; 4] = [15, 16, 20, 21];

/// Whether the older noise control (feature 8) is used: listed without
/// feature 32, with Moondrop's own features beside it (feature 8 is also
/// the chip maker's, on other makers' earbuds)
fn older_noise(features: &[u8]) -> bool {
    !features.contains(&NOISE)
        && features.contains(&OLD_NOISE)
        && MOONDROP_FEATURES.iter().all(|f| features.contains(f))
}

/// The mode a read of feature 8 gives (its first byte)
fn old_noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0 => Some(NoiseMode::Off),
        1 => Some(NoiseMode::NoiseCancellation),
        2 => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// The bit mask feature 8 is written for `mode`: one shifted by the value
/// it reads as; None: not offered
fn old_noise_mask(mode: NoiseMode) -> Option<u8> {
    let value = match mode {
        NoiseMode::Off => 0,
        NoiseMode::NoiseCancellation => 1,
        NoiseMode::Transparency => 2,
        NoiseMode::Adaptive => return None,
    };
    Some(1 << value)
}

/// The mode a bit mask of feature 8 writes
fn old_mask_mode(mask: u8) -> Option<NoiseMode> {
    [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]
        .into_iter()
        .find(|&m| old_noise_mask(m) == Some(mask))
}

/// Batteries in an answer: (id, percentage) pairs; FF or above 100: not
/// known. None when the answer is not of that form.
fn batteries(payload: &[u8]) -> Option<[Option<BudBattery>; 3]> {
    if payload.is_empty() || !payload.len().is_multiple_of(2) {
        return None;
    }
    let mut out = [None; 3];
    for pair in payload.chunks(2) {
        if let Some(i) = BATTERY_IDS.iter().position(|&id| id == pair[0])
            && pair[1] <= 100
        {
            out[i] = Some(BudBattery { percent: pair[1], charging: false });
        }
    }
    Some(out)
}

/// The requests noise control sends, one at a time: some earbuds drop
/// packets sent while they still work on one
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    /// The model name: the probe
    Model,
    FeaturesFirst,
    FeaturesNext,
    /// Asks for a feature's notices; sent once
    Notices(u8),
    Noise,
    /// Writes the mode (this value); sent once
    SetNoise(u8),
    /// The older noise control's mode (feature 8)
    OldNoise,
    /// Writes it (this bit mask); sent once, never answered
    SetOldNoise(u8),
    Battery,
    EqPresets,
    EqSelected,
    EqCount,
    /// All user bands, this many
    EqCurve(u8),
    /// Chooses the user bands as the preset in force; sent once
    EqSelectUser,
    /// Writes the user bands ([`Noise::eq_bytes`]); sent once
    EqWrite,
}

impl Read {
    /// Sent again when not answered; requests that change something are not
    fn again(self) -> bool {
        !matches!(
            self,
            Read::Notices(_) | Read::SetNoise(_) | Read::SetOldNoise(_) | Read::EqSelectUser | Read::EqWrite
        )
    }

    fn parts(self) -> (u8, u8) {
        match self {
            Read::Model => (BASIC, MODEL),
            Read::FeaturesFirst => (BASIC, FEATURES_FIRST),
            Read::FeaturesNext => (BASIC, FEATURES_NEXT),
            Read::Notices(_) => (BASIC, NOTICES),
            Read::Noise => (NOISE, NOISE_READ),
            Read::SetNoise(_) => (NOISE, NOISE_WRITE),
            Read::OldNoise => (OLD_NOISE, NOISE_READ),
            Read::SetOldNoise(_) => (OLD_NOISE, NOISE_WRITE),
            Read::Battery => (BATTERY, BATTERY_READ),
            Read::EqPresets => (MUSIC, EQ_PRESETS),
            Read::EqSelected => (MUSIC, EQ_SELECTED),
            Read::EqCount => (MUSIC, EQ_COUNT),
            Read::EqCurve(_) => (MUSIC, EQ_CURVE_READ),
            Read::EqSelectUser => (MUSIC, EQ_SELECT),
            Read::EqWrite => (MUSIC, EQ_CURVE_WRITE),
        }
    }

    /// The packet; [`Read::EqWrite`] carries the bands given
    fn packet_with(self, bands: &[u8]) -> Vec<u8> {
        let (feature, command) = self.parts();
        match self {
            Read::Battery => packet(feature, command, &BATTERY_IDS),
            Read::Notices(f) => packet(feature, command, &[f]),
            Read::SetNoise(v) | Read::SetOldNoise(v) => packet(feature, command, &[v]),
            Read::EqCurve(n) => packet(feature, command, &[0, n.saturating_sub(1)]),
            Read::EqSelectUser => packet(feature, command, &[USER_SET]),
            Read::EqWrite => packet(feature, command, bands),
            _ => packet(feature, command, &[]),
        }
    }

    fn packet(self) -> Vec<u8> {
        self.packet_with(&[])
    }
}

/// The user bands' range offered, tenths of a dB (Moondrop's own app goes
/// from -12 to +3 dB)
const EQ_MIN: i16 = -120;
const EQ_MAX: i16 = 30;
/// How often one change of the user bands is written when the read-back
/// does not give it (a write may be lost)
const EQ_WRITES: u8 = 2;

/// Noise control's state on one channel
#[derive(Default)]
struct Noise {
    packets: Packets,
    /// The feature list as read so far, and its pages
    features: Vec<u8>,
    pages: usize,
    /// The list held feature 32 or 5: reads and writes go on
    ready: bool,
    /// Noise control: feature 32 in the list, or 8
    noise: bool,
    /// The noise control is feature 8 (32 not listed)
    old: bool,
    /// After a write of feature 8: nothing is sent until then
    busy_until: Option<Instant>,
    /// The user bands to write ([`Read::EqWrite`])
    eq_bytes: Vec<u8>,
    /// Feature 5 (the equalizer) in the list
    music: bool,
    /// Nothing more is sent
    stopped: bool,
    /// No feature list came: the mode is read directly, and noise control
    /// goes on only once that read answers with a known mode
    direct: bool,
    /// Pauses taken while nothing answered ([`SETTLE_AGAIN`]), and when the
    /// list is read again
    rounds: u8,
    wake: Option<Instant>,
    /// Another app's traffic is watched: this place answers
    watching: bool,
    /// Feature 13 in the list
    battery: bool,
    /// Another app's feature list is being read, page by page
    listing: bool,
    /// Reads still to send, one at a time
    reads: VecDeque<Read>,
    /// The read sent: when, and how often
    pending: Option<(Read, Instant, u8)>,
    /// The mode read once: noise control is offered
    offered: bool,
    value: Option<u8>,
    refused: Vec<NoiseMode>,
    /// The mode written last, until an answer to it
    asked: Option<NoiseMode>,
    read_back: Option<Instant>,
    /// Read-backs of that write done
    backs: u8,
    refresh: Option<Instant>,
    refreshes: u32,
    buds: [Option<BudBattery>; 3],
    /// The preset list holds the user bands' id
    user_set: bool,
    /// The preset in force, by id
    selected: Option<u8>,
    /// The user bands as last read
    curve: Option<Curve>,
    /// The gains written (1/60 dB), until the read-back gives them, and
    /// how often they were written
    eq_asked: Option<(Vec<i16>, u8)>,
    eq_back: Option<Instant>,
    /// The user band count another app's read found
    count: Option<u8>,
    /// Only the model name tells whether the earbuds are Moondrop's
    /// ([`Protocol::probe`]): read alone and once, and nothing else is sent
    /// unless it starts with [`MODEL_PREFIX`]
    model_probe: bool,
    /// While probing: it did
    identified: bool,
}

impl Noise {
    fn queue(&mut self, r: Read) {
        if !self.stopped && self.pending.is_none_or(|(p, ..)| p != r) && !self.reads.contains(&r) {
            self.reads.push_back(r);
        }
    }

    /// Sends the next read unless one is waiting for its answer, or the
    /// earbuds are busy after a write of feature 8
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.pending.is_some() || self.busy_until.is_some_and(|t| now < t) {
            return;
        }
        self.busy_until = None;
        let Some(r) = self.reads.pop_front() else { return };
        out.send(r.packet_with(&self.eq_bytes));
        match r {
            Read::SetOldNoise(mask) => {
                // Never answered, and nothing is taken for a moment: read
                // back once that has passed
                self.asked = old_mask_mode(mask);
                self.backs = 0;
                let until = now + OLD_NOISE_BUSY;
                self.busy_until = Some(until);
                self.read_back = Some(until);
            }
            _ => {
                self.pending = Some((r, now, 1));
                if let Read::SetNoise(v) = r {
                    // Reads answered before this are no read-back of it
                    self.asked = noise_mode(v);
                    self.backs = 0;
                    self.read_back = None;
                }
            }
        }
    }

    /// The read of the mode, of the noise control in use
    fn noise_read(&self) -> Read {
        if self.old { Read::OldNoise } else { Read::Noise }
    }

    /// The mode a read of the noise control in use gives
    fn mode_of(&self, value: u8) -> Option<NoiseMode> {
        if self.old { old_noise_mode(value) } else { noise_mode(value) }
    }

    /// The feature of the noise control in use
    fn noise_feature(&self) -> u8 {
        if self.old { OLD_NOISE } else { NOISE }
    }

    /// A mode write got its answer, or none in time: read back after a
    /// moment
    fn written(&mut self, now: Instant) {
        self.read_back = Some(now + READ_BACK);
    }

    fn stop(&mut self, why: &str) {
        tracing::info!("Moondrop: {why}, no noise control or equalizer");
        self.stopped = true;
        self.direct = false;
        self.reads.clear();
        self.pending = None;
        self.read_back = None;
        self.eq_back = None;
        self.refresh = None;
        self.wake = None;
        self.busy_until = None;
    }

    /// No feature list: the mode is read directly instead
    fn read_directly(&mut self, why: &str) {
        tracing::info!("Moondrop: {why}, reading the noise mode directly");
        self.features.clear();
        self.pages = 0;
        self.direct = true;
        self.queue(Read::Noise);
    }

    /// The direct read of the mode went unanswered: the list is read again
    /// after a pause, until the pauses run out
    fn settle(&mut self, now: Instant) {
        self.direct = false;
        match SETTLE_AGAIN.get(usize::from(self.rounds)) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!(
                    "Moondrop: nothing answers yet, reading the feature list again in {} s",
                    pause.as_secs()
                );
                self.wake = Some(now + pause);
            }
            None => self.stop("nothing answers"),
        }
    }

    /// The direct read of the mode answered with a known mode: noise control
    /// goes on without the list (no equalizer or batteries: not listed)
    fn read_directly_answered(&mut self, now: Instant) {
        tracing::info!("Moondrop: the noise mode answered without a feature list");
        self.direct = false;
        self.noise = true;
        self.ready = true;
        self.queue(Read::Notices(NOISE));
        self.refresh = Some(now + REFRESH);
    }

    /// The equalizer: the user bands with their own frequencies, once read
    /// and the preset list holds them. Their gains show while they are in
    /// force; no presets, as the earbuds name none.
    fn eq_status(&self) -> Option<EqStatus> {
        let curve = self.curve.as_ref().filter(|_| self.music && self.user_set)?;
        Some(EqStatus {
            presets: Vec::new(),
            preset: None,
            bands: curve.eq_bands(EQ_MIN, EQ_MAX),
            gains: if self.selected == Some(USER_SET) { curve.tenths() } else { Vec::new() },
        })
    }

    fn read_eq(&mut self) {
        self.queue(Read::EqSelected);
        if let Some(c) = &self.curve {
            let n = c.bands.len() as u8;
            self.queue(Read::EqCurve(n));
        }
    }

    /// The user bands read: confirms a write, or writes it once more
    fn curve_read(&mut self, payload: &[u8], count: u8) {
        let Some(curve) = Curve::parse(payload, count) else {
            tracing::info!("Moondrop: the user bands are not in the expected form ({} bytes)", payload.len());
            return;
        };
        if self.curve.is_none() {
            tracing::info!("Moondrop: equalizer found ({count} bands)");
        }
        let gains: Vec<i16> = curve.bands.iter().map(|b| b.gain).collect();
        if let Some((asked, writes)) = self.eq_asked.take() {
            if asked == gains {
                tracing::info!("Moondrop: user bands written");
            } else if writes < EQ_WRITES {
                // A write may be lost once: again, from the bands just read
                tracing::info!("Moondrop: the user bands read back otherwise, written again");
                self.eq_bytes = with_gains(&curve, &asked).bytes();
                self.queue(Read::EqWrite);
                self.eq_asked = Some((asked, writes + 1));
            } else {
                tracing::warn!("Moondrop: the user bands did not take the write");
            }
        }
        self.curve = Some(curve);
    }
}

/// `curve` with `gains` (1/60 dB), its frequencies, Qs and filters kept
fn with_gains(curve: &Curve, gains: &[i16]) -> Curve {
    let mut c = curve.clone();
    for (b, &g) in c.bands.iter_mut().zip(gains) {
        b.gain = g;
    }
    c
}

impl Noise {
    fn modes(&self) -> Vec<NoiseMode> {
        if !self.offered {
            return Vec::new();
        }
        let mut modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        modes.retain(|m| !self.refused.contains(m));
        modes
    }

    fn show(&self, out: &mut Out) {
        let modes = self.modes();
        out.status.noise = if modes.is_empty() { None } else { self.value.and_then(|v| self.mode_of(v)) };
        out.status.noise_modes = modes;
        [out.status.left, out.status.right, out.status.case] = self.buds;
        out.status.eq = self.eq_status();
    }

    /// The model name came: Moondrop's earbuds name themselves so (a
    /// product name the earbuds report, not the one the user chose); others
    /// are left alone
    fn model_read(&mut self, payload: &[u8]) {
        let name = payload.strip_suffix(&[0]).unwrap_or(payload);
        let ours = name.get(..MODEL_PREFIX.len()).is_some_and(|p| p.eq_ignore_ascii_case(MODEL_PREFIX))
            && name.len() <= 32
            && name.iter().all(|b| b.is_ascii_graphic() || *b == b' ');
        if !ours {
            self.stop(&format!("the model name ({} bytes) is not Moondrop's", payload.len()));
            return;
        }
        tracing::info!("Moondrop: model {}", String::from_utf8_lossy(name));
        self.identified = true;
        self.queue(Read::FeaturesFirst);
    }

    /// A page of the feature list came
    fn features_read(&mut self, payload: &[u8], now: Instant) {
        let Some((more, page)) = feature_page(payload) else {
            self.read_directly("the feature list is not in the expected form");
            return;
        };
        self.features.extend(page);
        self.pages += 1;
        if more && self.pages < MAX_PAGES {
            self.queue(Read::FeaturesNext);
            return;
        }
        tracing::info!("Moondrop: features {:?}", self.features);
        // The newer noise control when both are listed
        self.old = older_noise(&self.features);
        self.noise = self.features.contains(&NOISE) || self.old;
        self.music = self.features.contains(&MUSIC);
        if !self.noise && !self.music {
            self.stop("neither feature 32, 8 beside Moondrop's own, nor 5 in the list");
            return;
        }
        self.ready = true;
        if self.old {
            // Feature 8 sends no notices
            tracing::info!("Moondrop: the older noise control (feature 8)");
            self.queue(Read::OldNoise);
        } else if self.noise {
            self.queue(Read::Notices(NOISE));
            self.queue(Read::Noise);
        }
        if self.music {
            self.queue(Read::Notices(MUSIC));
            self.queue(Read::EqPresets);
            self.queue(Read::EqSelected);
            self.queue(Read::EqCount);
        }
        self.battery = self.features.contains(&BATTERY);
        if self.battery {
            self.queue(Read::Battery);
        }
        self.refresh = Some(now + REFRESH);
    }

    fn take(&mut self, p: &Packet, now: Instant) {
        if p.vendor != VENDOR {
            return;
        }
        if let Some((r, ..)) = self.pending {
            let (feature, command) = r.parts();
            if let Some(reply) = reply(p, feature, command) {
                self.pending = None;
                self.answered(r, reply, now);
                return;
            }
        }
        if !self.ready {
            return;
        }
        if p.feature() == NOISE && p.kind() == NOTICE && self.noise && !self.old {
            // Changed on the earbuds, or by our write
            self.queue(Read::Noise);
            return;
        }
        if p.feature() == MUSIC && self.music {
            self.eq_seen(p, now);
            return;
        }
        // A write's refusal after its wait ended (its read-back is due)
        if let Some(Reply::Error(status)) = reply(p, self.noise_feature(), NOISE_WRITE) {
            self.refused_write(status);
        }
    }

    /// The user bands' write refused: not written again; the read-back
    /// shows what is in force
    fn eq_refused(&mut self, now: Instant) {
        tracing::warn!("Moondrop: the earbuds refused the user bands");
        if let Some((asked, _)) = self.eq_asked.take() {
            self.eq_asked = Some((asked, EQ_WRITES));
        }
        self.eq_back = Some(now);
    }

    fn refused_write(&mut self, status: Option<u8>) {
        tracing::warn!("Moondrop: the earbuds refused {:?} (status {status:?})", self.asked);
        if let Some(m) = self.asked.take() {
            self.refused.push(m);
        }
        self.read_back = None;
    }

    fn answered(&mut self, r: Read, reply: Reply, now: Instant) {
        let payload = match reply {
            Reply::Answer(p) => p,
            Reply::Error(status) => {
                tracing::info!("Moondrop: {r:?} refused (status {status:?})");
                match r {
                    Read::Model => self.stop("the model name read was refused"),
                    Read::FeaturesFirst | Read::FeaturesNext => self.read_directly("the feature list was refused"),
                    Read::Noise if self.direct => self.stop("the noise mode read was refused"),
                    Read::SetNoise(_) => self.refused_write(status),
                    Read::EqWrite => self.eq_refused(now),
                    _ => {}
                }
                return;
            }
        };
        match r {
            Read::Model => self.model_read(&payload),
            Read::FeaturesFirst | Read::FeaturesNext => self.features_read(&payload, now),
            // Its answer tells nothing more
            Read::Notices(_) => {}
            Read::SetNoise(_) => self.written(now),
            // Never answered: [`Noise::pump`] reads back
            Read::SetOldNoise(_) => {}
            // Its answer, if any, carries the preset chosen
            Read::EqSelectUser => {
                if let [id] = payload[..] {
                    self.selected = Some(id);
                }
            }
            Read::EqWrite => self.eq_back = Some(now + READ_BACK),
            // Feature 8 answers more than the mode: its first byte only
            Read::Noise | Read::OldNoise => match payload.first() {
                Some(&v) if v <= if self.old { OLD_NOISE_LAST } else { NOISE_LAST } => {
                    if self.direct {
                        self.read_directly_answered(now);
                    }
                    if !self.offered {
                        tracing::info!("Moondrop: noise control found ({} bytes read)", payload.len());
                    }
                    if self.value != Some(v) {
                        tracing::info!("Moondrop: noise mode {v}");
                    }
                    self.offered = true;
                    self.value = Some(v);
                    if self.mode_of(v).is_some() && self.mode_of(v) == self.asked {
                        self.asked = None;
                    } else if let Some(m) = self.asked {
                        // Maybe read before the earbuds applied it: once more,
                        // never written again
                        self.backs += 1;
                        if self.backs < READ_BACKS {
                            self.written(now);
                        } else {
                            tracing::info!("Moondrop: {m:?} written, but the earbuds read back mode {v}");
                            self.asked = None;
                        }
                    }
                }
                _ => {
                    tracing::info!("Moondrop: the noise mode answered {payload:02X?}");
                    if self.direct {
                        self.stop("the noise mode answered with no known mode");
                    }
                }
            },
            Read::Battery => match batteries(&payload) {
                Some(buds) => self.buds = buds,
                None => tracing::info!("Moondrop: batteries answered {} bytes", payload.len()),
            },
            Read::EqPresets => match payload.split_first() {
                Some((&count, ids)) if usize::from(count) == ids.len() => {
                    tracing::info!("Moondrop: equalizer presets {ids:?}");
                    self.user_set = ids.contains(&USER_SET);
                }
                _ => tracing::info!("Moondrop: the presets answered {} bytes", payload.len()),
            },
            Read::EqSelected => match *payload {
                [id] => {
                    if self.selected != Some(id) {
                        tracing::info!("Moondrop: equalizer preset {id}");
                    }
                    self.selected = Some(id);
                }
                _ => tracing::info!("Moondrop: the preset in force answered {} bytes", payload.len()),
            },
            Read::EqCount => match *payload {
                [n] if (1..=MAX_EQ_BANDS).contains(&n) => self.queue(Read::EqCurve(n)),
                _ => tracing::info!("Moondrop: user bands {payload:02X?}, no equalizer"),
            },
            Read::EqCurve(n) => self.curve_read(&payload, n),
        }
    }

    /// A packet of the equalizer that answers no read: a notice, or the
    /// answer to a write
    fn eq_seen(&mut self, p: &Packet, now: Instant) {
        match (p.kind(), p.command()) {
            // Changed on the earbuds, or by our write: read again
            (NOTICE, _) => self.read_eq(),
            // Its answer carries the preset chosen (not every firmware answers)
            (ANSWER, EQ_SELECT) => {
                if let [id] = p.payload[..] {
                    self.selected = Some(id);
                }
            }
            (ERROR, EQ_SELECT) => tracing::warn!("Moondrop: the earbuds refused the user bands' preset"),
            (ERROR, EQ_CURVE_WRITE) => self.eq_refused(now),
            _ => {}
        }
    }
}

impl Noise {
    /// A packet of the earbuds to another app ([`Protocol::observe`])
    fn seen(&mut self, p: &Packet) {
        let page = |command| match reply(p, BASIC, command) {
            Some(Reply::Answer(payload)) => feature_page(&payload),
            _ => None,
        };
        if let Some((more, features)) = page(FEATURES_FIRST) {
            // A new list: the one before no longer counts
            self.features = features;
            self.pages = 1;
            self.listing = true;
            self.listed(more);
        } else if let Some((more, features)) = page(FEATURES_NEXT).filter(|_| self.listing) {
            self.features.extend(features);
            self.pages += 1;
            self.listed(more);
        } else if self.music && p.feature() == MUSIC {
            self.eq_watched(p);
        } else if self.noise
            && let Some(Reply::Answer(payload)) = reply(p, self.noise_feature(), NOISE_READ)
        {
            match payload.first() {
                Some(&v) if self.mode_of(v).is_some() => self.value = Some(v),
                _ => {}
            }
        } else if self.battery
            && let Some(Reply::Answer(payload)) = reply(p, BATTERY, BATTERY_READ)
            && let Some(buds) = batteries(&payload)
        {
            self.buds = buds;
        }
    }

    /// An equalizer answer to another app: its reads' answers, and the
    /// preset its choice was answered with. A band count comes before the
    /// bands, so their answer is read against it.
    fn eq_watched(&mut self, p: &Packet) {
        let Some(Reply::Answer(payload)) = reply(p, MUSIC, p.command()) else { return };
        match (p.command(), &payload[..]) {
            (EQ_PRESETS, [count, ids @ ..]) if usize::from(*count) == ids.len() => {
                self.user_set = ids.contains(&USER_SET);
            }
            (EQ_SELECTED | EQ_SELECT, &[id]) => self.selected = Some(id),
            (EQ_COUNT, &[n]) if (1..=MAX_EQ_BANDS).contains(&n) => self.count = Some(n),
            (EQ_CURVE_READ, _) => {
                if let Some(curve) = self.count.and_then(|n| Curve::parse(&payload, n)) {
                    self.curve = Some(curve);
                }
            }
            _ => {}
        }
    }

    /// A page of the feature list seen; `more` follow
    fn listed(&mut self, more: bool) {
        if more && self.pages < MAX_PAGES {
            return;
        }
        self.listing = false;
        self.old = older_noise(&self.features);
        self.noise = self.features.contains(&NOISE) || self.old;
        self.music = self.features.contains(&MUSIC);
        self.battery = self.features.contains(&BATTERY);
        tracing::info!("Moondrop: features {:?} seen", self.features);
        if !self.noise {
            self.value = None;
        }
        if !self.music {
            self.curve = None;
        }
        if !self.battery {
            self.buds = [None; 3];
        }
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "Moondrop"
    }

    fn start(&mut self, out: &mut Out) {
        self.queue(if self.model_probe { Read::Model } else { Read::FeaturesFirst });
        self.pump(Instant::now(), out);
        self.show(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for p in self.packets.feed(data) {
            self.take(&p, now);
        }
        self.pump(now, out);
        self.show(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !self.noise || !self.modes().contains(&mode) {
            return;
        }
        if self.value.and_then(|v| self.mode_of(v)) == Some(mode) {
            tracing::info!("Moondrop: {mode:?} in force already");
            return;
        }
        let write =
            if self.old { old_noise_mask(mode).map(Read::SetOldNoise) } else { noise_value(mode).map(Read::SetNoise) };
        let Some(write) = write else { return };
        // Sent once, after the request in progress; read back whether
        // answered or not. A choice not sent yet gives way to this one.
        self.reads.retain(|r| !matches!(r, Read::SetNoise(_) | Read::SetOldNoise(_)));
        self.queue(write);
        self.pump(Instant::now(), out);
    }

    /// Only the earbuds' answers tell anything: an answer names its feature
    /// and command, so the app's requests are not needed
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        self.watching = true;
        for p in self.packets.feed(data) {
            self.seen(&p);
        }
        out.status.noise = if self.noise { self.value.and_then(|v| self.mode_of(v)) } else { None };
        [out.status.left, out.status.right, out.status.case] = self.buds;
        out.status.eq = self.eq_status();
    }

    /// Writes the user bands with their own frequencies, Qs and filters,
    /// and reads them back (no answer is sure to come). They play only while
    /// chosen as the preset in force, so that choice is written first when
    /// another preset is. Each goes after the answer to the request before
    /// it, or its wait.
    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Some(curve) = self.curve.as_ref().filter(|c| self.ready && self.user_set && c.bands.len() == gains.len())
        else {
            return;
        };
        let wire: Vec<i16> = gains.iter().map(|&t| t.saturating_mul(6)).collect();
        self.eq_bytes = with_gains(curve, &wire).bytes();
        if self.selected != Some(USER_SET) {
            self.queue(Read::EqSelectUser);
        }
        // A write not sent yet gives way to this one
        self.reads.retain(|&r| r != Read::EqWrite);
        if !self.stopped {
            // Queued even while one is out: that one carries the gains before
            self.reads.push_back(Read::EqWrite);
        }
        self.eq_asked = Some((wire, 1));
        self.eq_back = None;
        self.pump(Instant::now(), out);
    }

    /// Stopped before noise control or the equalizer was found: the first
    /// place that opens may be another service, so the next one is tried
    fn wrong_place(&self) -> bool {
        self.stopped && !self.ready && !self.watching
    }

    /// The model name read alone, once (2 s)
    fn probe(&mut self) {
        self.model_probe = true;
    }

    fn identified(&self) -> bool {
        self.identified
    }

    fn deadline(&self) -> Option<Instant> {
        let busy = self.busy_until.filter(|_| !self.reads.is_empty());
        [self.pending.map(|(_, at, _)| at + READ_WAIT), self.read_back, self.eq_back, self.refresh, self.wake, busy]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((r, at, tries)) = self.pending
            && at + READ_WAIT <= now
        {
            if !r.again() {
                // Some earbuds answer neither; a mode write is read back
                self.pending = None;
                match r {
                    Read::SetNoise(_) => self.written(now),
                    Read::EqWrite => self.eq_back = Some(now + READ_BACK),
                    _ => {}
                }
            } else if r == Read::Model {
                self.stop("no answer to the model name read");
            } else if tries < CONTROL_READ_TRIES {
                out.send(r.packet());
                self.pending = Some((r, now, tries + 1));
            } else if !self.ready {
                self.pending = None;
                if self.direct {
                    self.settle(now);
                } else {
                    self.read_directly("no answer to the feature list");
                }
            } else {
                tracing::info!("Moondrop: no answer to {r:?}");
                self.pending = None;
            }
        }
        if self.wake.is_some_and(|t| t <= now) {
            self.wake = None;
            self.queue(Read::FeaturesFirst);
        }
        if self.read_back.is_some_and(|t| t <= now) {
            self.read_back = None;
            self.queue(self.noise_read());
        }
        if self.eq_back.is_some_and(|t| t <= now) {
            self.eq_back = None;
            self.read_eq();
        }
        if self.ready && self.refresh.is_some_and(|t| t <= now) {
            self.refresh = Some(now + REFRESH);
            self.refreshes += 1;
            if self.noise {
                self.queue(self.noise_read());
            }
            if self.curve.is_some() {
                self.queue(Read::EqSelected);
            }
            if self.battery && self.refreshes.is_multiple_of(BATTERY_EVERY) {
                self.queue(Read::Battery);
            }
        }
        self.pump(now, out);
        self.show(out);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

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
    fn packets_sent() {
        assert_eq!(packet(BASIC, FEATURES_FIRST, &[]), hex("FF 04 00 00 00 1D 00 01"));
        assert_eq!(packet(BASIC, FEATURES_NEXT, &[]), hex("FF 04 00 00 00 1D 00 02"));
        assert_eq!(packet(BASIC, 5, &[]), hex("FF 04 00 00 00 1D 00 05"));
        assert_eq!(packet(CODECS, LDAC_READ, &[]), hex("FF 04 00 00 00 1D 20 02"));
        assert_eq!(packet(CODECS, LDAC_WRITE, &[1]), hex("FF 04 00 01 00 1D 20 04 01"));
        assert_eq!(packet(CODECS, LDAC_WRITE, &[0]), hex("FF 04 00 01 00 1D 20 04 00"));
        assert_eq!(packet(CODECS, LHDC_READ, &[]), hex("FF 04 00 00 00 1D 20 05"));
        assert_eq!(word(CODECS, ANSWER, LDAC_READ), 0x2102);
        assert_eq!(word(CODECS, ERROR, LDAC_READ), 0x2182);
        assert_eq!(word(13, COMMAND, 0), 0x1A00);
    }

    #[test]
    fn answers_of_real_earbuds() {
        // The firmware version, "1.3.0"
        let p = one(&hex("FF 04 00 05 00 1D 01 05 31 2E 33 2E 30"));
        assert_eq!((p.feature(), p.kind(), p.command()), (BASIC, ANSWER, 5));
        assert_eq!(reply(&p, BASIC, 5), Some(Reply::Answer(b"1.3.0".to_vec())));
        // Noise control, battery: other features' answers
        let p = one(&hex("FF 04 00 04 00 1D 11 03 00 01 00 00"));
        assert_eq!((p.feature(), p.kind(), p.command()), (8, ANSWER, 3));
        assert_eq!(reply(&p, CODECS, LDAC_READ), None);
        let p = one(&hex("FF 04 00 06 00 1D 1B 01 01 64 02 64 03 5E"));
        assert_eq!((p.feature(), p.kind(), p.command()), (13, ANSWER, 1));
        assert_eq!(reply(&p, CODECS, 1), None);
    }

    #[test]
    fn codec_setting_answers() {
        let read = |s: &str| reply(&one(&hex(s)), CODECS, LDAC_READ);
        assert_eq!(read("FF 04 00 01 00 1D 21 02 01"), Some(Reply::Answer(vec![1])));
        assert_eq!(read("FF 03 00 01 00 1D 21 02 00"), Some(Reply::Answer(vec![0])));
        assert_eq!(read("FF 04 00 01 00 1D 21 82 05"), Some(Reply::Error(Some(5))));
        assert_eq!(read("FF 04 00 00 00 1D 21 82"), Some(Reply::Error(None)));
        // A notice is not an answer; nor is another vendor's packet
        assert_eq!(read("FF 04 00 01 00 1D 20 82 01"), None);
        assert_eq!(read("FF 04 00 01 00 0A 21 02 01"), None);
        assert_eq!(setting(&[0]), Some(false));
        assert_eq!(setting(&[1]), Some(true));
        assert_eq!(setting(&[2]), None);
        assert_eq!(setting(&[]), None);
        assert_eq!(setting(&[1, 0]), None);
    }

    #[test]
    fn checksum_and_long_length() {
        let p = one(&hex("FF 04 01 00 00 1D 20 02 C5"));
        assert_eq!((p.feature(), p.kind(), p.command(), p.payload.len()), (CODECS, COMMAND, LDAC_READ, 0));
        let p = one(&hex("FF 04 01 01 00 1D 20 04 01 C3"));
        assert_eq!(p.payload, [1]);
        assert_eq!(one(&hex("FF 04 01 00 00 1D 00 00 E7")).word, 0x0000);
        // A wrong checksum: no packet
        assert!(Packets::default().feed(&hex("FF 04 01 01 00 1D 20 04 01 C4")).is_empty());
        // Two length bytes
        let p = one(&hex("FF 04 02 00 01 00 1D 21 02 01"));
        assert_eq!(reply(&p, CODECS, LDAC_READ), Some(Reply::Answer(vec![1])));
    }

    #[test]
    fn packets_in_pieces_together_and_among_noise() {
        let mut stream = hex("FF 04 00 04 00 1D 11 03 00 01 00 00");
        stream.extend(hex("FF 04 00 01 00 1D 21 02 00"));
        let mut packets = Packets::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(packets.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], CODECS, LDAC_READ), Some(Reply::Answer(vec![0])));
        // Text, a stray FF, unknown flags
        let mut noisy = hex("41 54 0D 0A FF FF 05 00 FF 04 08 00 00 1D");
        noisy.extend(hex("FF 04 00 01 00 1D 21 02 01"));
        let got = Packets::default().feed(&noisy);
        assert_eq!(
            got.iter().filter_map(|p| reply(p, CODECS, LDAC_READ)).collect::<Vec<_>>(),
            [Reply::Answer(vec![1])]
        );
        let mut p = Packets::default();
        assert!(p.feed(&[b'x'; 2000]).is_empty());
        assert!(p.buf.is_empty());
    }

    #[test]
    fn feature_pages() {
        assert_eq!(feature_page(&hex("00 00 01 0D 01 10 01")), Some((false, vec![0, 13, 16])));
        assert_eq!(feature_page(&hex("01 05 02")), Some((true, vec![5])));
        assert_eq!(feature_page(&hex("00")), Some((false, vec![])));
        assert_eq!(feature_page(&[]), None);
        assert_eq!(feature_page(&hex("00 10")), None);
        assert_eq!(feature_page(&hex("02 10 01")), None);
    }

    /// Earbuds that answer each packet sent from a script, and keep what was
    /// sent
    struct Earbuds {
        answers: VecDeque<(Vec<u8>, Option<Received>)>,
        sent: Vec<Vec<u8>>,
        closed: bool,
    }

    impl Earbuds {
        /// (packet expected, answer) pairs; no answer: a timeout
        fn new(script: &[(&str, Option<&str>)]) -> Earbuds {
            let answers =
                script.iter().map(|(s, a)| (hex(s), a.map(|a| Received::Data(hex(a))))).collect::<VecDeque<_>>();
            Earbuds { answers, sent: Vec::new(), closed: false }
        }
    }

    impl Port for &mut Earbuds {
        fn send(&mut self, data: Vec<u8>) -> bool {
            if self.closed {
                return false;
            }
            self.sent.push(data.clone());
            let (expected, answer) = self.answers.pop_front().expect("nothing more expected");
            assert_eq!(data, expected);
            // The answer waits for the next receive
            self.answers.push_front((Vec::new(), answer));
            true
        }

        fn receive(&mut self, _: Instant) -> Received {
            match self.answers.front() {
                Some((e, _)) if e.is_empty() => {}
                _ => return Received::Timeout,
            }
            match self.answers.pop_front().and_then(|(_, a)| a) {
                Some(Received::Closed) => {
                    self.closed = true;
                    Received::Closed
                }
                Some(a) => a,
                None => Received::Timeout,
            }
        }
    }

    const FEATURES: &str = "FF 04 00 00 00 1D 00 01";
    const LDAC: &str = "FF 04 00 00 00 1D 20 02";
    const LHDC: &str = "FF 04 00 00 00 1D 20 05";
    const LDAC_ON: &str = "FF 04 00 01 00 1D 20 04 01";
    const LDAC_OFF: &str = "FF 04 00 01 00 1D 20 04 00";

    #[test]
    fn nothing_but_the_feature_list_to_other_earbuds() {
        // Another maker's earbuds on the same chip: no feature 16
        let mut e = Earbuds::new(&[(FEATURES, Some("FF 04 00 07 00 1D 01 01 00 00 01 05 01 0D 01"))]);
        assert_eq!(ask_over(&mut e), Asked::Nothing);
        assert_eq!(e.sent, [hex(FEATURES)]);
        // No answer, an error, or a list not in the expected form
        for answer in [None, Some("FF 04 00 01 00 1D 01 81 01"), Some("FF 04 00 02 00 1D 01 01 00 10")] {
            let mut e = Earbuds::new(&[(FEATURES, answer)]);
            assert_eq!(ask_over(&mut e), Asked::Nothing);
            assert_eq!(e.sent, [hex(FEATURES)]);
        }
        let mut e = Earbuds::new(&[(FEATURES, None)]);
        assert!(!set_back_over(&mut e, false));
        assert_eq!(e.sent, [hex(FEATURES)]);
    }

    #[test]
    fn feature_list_over_two_pages() {
        let mut e = Earbuds::new(&[
            (FEATURES, Some("FF 04 00 05 00 1D 01 01 01 00 01 0D 01")),
            ("FF 04 00 00 00 1D 00 02", Some("FF 04 00 03 00 1D 01 02 00 10 01")),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 01")),
        ]);
        assert_eq!(ask_over(&mut e), Asked::AlreadySet);
        assert_eq!(e.sent.len(), 3);
    }

    const MOONDROP: &str = "FF 04 00 07 00 1D 01 01 00 00 01 0D 01 10 01";

    #[test]
    fn read_first() {
        // On already: nothing written
        let mut e = Earbuds::new(&[(FEATURES, Some(MOONDROP)), (LDAC, Some("FF 04 00 01 00 1D 21 02 01"))]);
        assert_eq!(ask_over(&mut e), Asked::AlreadySet);
        assert_eq!(e.sent, [hex(FEATURES), hex(LDAC)]);
        // A read refused, not answered, or answered with no known value
        for answer in [Some("FF 04 00 01 00 1D 21 82 05"), None, Some("FF 04 00 01 00 1D 21 02 02")] {
            let mut e = Earbuds::new(&[(FEATURES, Some(MOONDROP)), (LDAC, answer)]);
            assert_eq!(ask_over(&mut e), Asked::Nothing);
            assert_eq!(e.sent, [hex(FEATURES), hex(LDAC)]);
        }
        // Another codec but LDAC
        assert_eq!(SWITCH.codecs, [CodecKind::Ldac]);
    }

    #[test]
    fn ldac_turned_on() {
        // Answered, then read back on
        let mut e = Earbuds::new(&[
            (FEATURES, Some(MOONDROP)),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 00")),
            (LHDC, Some("FF 04 00 01 00 1D 21 05 01")),
            (LDAC_ON, Some("FF 04 00 00 00 1D 21 04")),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 01")),
        ]);
        assert_eq!(ask_over(&mut e), Asked::Written(0));
        assert_eq!(e.sent.len(), 5);
        // The earbuds restart at the write
        let mut e = Earbuds::new(&[
            (FEATURES, Some(MOONDROP)),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 00")),
            (LHDC, None),
            (LDAC_ON, Some("")),
        ]);
        e.answers.back_mut().unwrap().1 = Some(Received::Closed);
        assert_eq!(ask_over(&mut e), Asked::Written(0));
        // Refused, or read back still off
        let mut e = Earbuds::new(&[
            (FEATURES, Some(MOONDROP)),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 00")),
            (LHDC, Some("FF 04 00 01 00 1D 21 85 01")),
            (LDAC_ON, Some("FF 04 00 01 00 1D 21 84 05")),
        ]);
        assert_eq!(ask_over(&mut e), Asked::Nothing);
        let mut e = Earbuds::new(&[
            (FEATURES, Some(MOONDROP)),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 00")),
            (LHDC, None),
            (LDAC_ON, None),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 00")),
        ]);
        assert_eq!(ask_over(&mut e), Asked::Nothing);
    }

    #[test]
    fn set_back_turns_ldac_off() {
        assert_eq!(before_value(0), Some(false));
        assert_eq!(before_value(1), Some(true));
        assert_eq!(before_value(2), None);
        let mut e = Earbuds::new(&[
            (FEATURES, Some(MOONDROP)),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 01")),
            (LDAC_OFF, Some("FF 04 00 00 00 1D 21 04")),
            (LDAC, Some("FF 04 00 01 00 1D 21 02 00")),
        ]);
        assert!(set_back_over(&mut e, false));
        // Off already: nothing written
        let mut e = Earbuds::new(&[(FEATURES, Some(MOONDROP)), (LDAC, Some("FF 04 00 01 00 1D 21 02 00"))]);
        assert!(!set_back_over(&mut e, false));
        assert_eq!(e.sent.len(), 2);
    }

    use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};

    #[test]
    fn noise_and_battery_packets() {
        assert_eq!(packet(BASIC, NOTICES, &[NOISE]), hex("FF 04 00 01 00 1D 00 07 20"));
        assert_eq!(Read::Noise.packet(), hex("FF 04 00 00 00 1D 40 03"));
        // Was: noise cancelling written as 01. Now 04, as Moondrop's app
        assert_eq!(Read::SetNoise(NOISE_ANC).packet(), hex("FF 04 00 01 00 1D 40 04 04"));
        assert_eq!(Read::SetNoise(NOISE_OFF).packet(), hex("FF 04 00 01 00 1D 40 04 00"));
        assert_eq!(Read::SetNoise(NOISE_TRANSPARENCY).packet(), hex("FF 04 00 01 00 1D 40 04 02"));
        assert_eq!(Read::Battery.packet(), hex("FF 04 00 03 00 1D 1A 01 01 02 03"));
        assert_eq!(Read::FeaturesFirst.packet(), hex("FF 04 00 00 00 1D 00 01"));
        // The batteries of real earbuds: 100, 100, 94
        let p = one(&hex("FF 04 00 06 00 1D 1B 01 01 64 02 64 03 5E"));
        let Some(Reply::Answer(payload)) = reply(&p, BATTERY, BATTERY_READ) else { panic!("{p:?}") };
        let percent = batteries(&payload).unwrap().map(|b| b.map(|b| b.percent));
        assert_eq!(percent, [Some(100), Some(100), Some(94)]);
        // FF: not known; an odd length: not batteries
        assert_eq!(batteries(&hex("01 FF 02 32")).unwrap().map(|b| b.map(|b| b.percent)), [None, Some(50), None]);
        assert_eq!(batteries(&hex("01 64 02")), None);
        for m in [Off, Anc, Transparency] {
            assert_eq!(noise_value(m).and_then(noise_mode), Some(m));
        }
        // Was: 04 adaptive, 03 no mode. Now 01, 03 and 04 all noise
        // cancelling, adaptive never offered; 05 no real mode
        assert_eq!([1, 3, 4].map(noise_mode), [Some(Anc); 3]);
        assert_eq!(noise_value(Adaptive), None);
        assert_eq!(noise_mode(5), None);
    }

    /// A protocol past its first reads: features `features`, mode `mode`
    fn started(features: &str, mode: &str) -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 00 01")]);
        n.received(&hex(features), &mut out);
        // One request at a time: the mode is read after the notice
        // registration's answer
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 20")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        // The mode in pieces
        for b in hex(mode) {
            n.received(&[b], &mut out);
        }
        (n, out)
    }

    const NOISE_FEATURES: &str = "FF 04 00 07 00 1D 01 01 00 00 01 0D 01 20 01";

    #[test]
    fn modes_read_written_and_noticed() {
        let (mut n, mut out) = started(NOISE_FEATURES, "FF 04 00 01 00 1D 41 03 01");
        assert_eq!(out.take_sent(), [hex("FF 04 00 03 00 1D 1A 01 01 02 03")]);
        n.received(&hex("FF 04 00 06 00 1D 1B 01 01 64 02 50 03 5E"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(out.status.right.map(|b| b.percent), Some(80));
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 02")]);
        assert_eq!(out.status.noise, Some(Anc));
        // No answer to the write: never sent again, read back a moment later
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(n.deadline(), Some(t + READ_BACK));
        n.timer(t + READ_BACK, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        // Changed on the earbuds: a notice, then a read. Was: 04 adaptive.
        // Now noise cancelling, and adaptive never offered
        n.received(&hex("FF 04 00 01 00 1D 40 81 04"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 04"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
        // An answered write (the echo some earbuds send) is read back a
        // moment later; a first read-back with the mode before is read
        // once more, the write never sent again
        n.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 00")]);
        n.received(&hex("FF 04 00 01 00 1D 41 04 00"), &mut out);
        assert!(out.take_sent().is_empty());
        let t = n.deadline().unwrap();
        assert!(n.read_back == Some(t));
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        let t = n.read_back.unwrap();
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!((n.asked, n.read_back), (None, None));
        // Two read-backs with another mode: the modes stay, nothing written
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 04")]);
        n.timer(n.deadline().unwrap(), &mut out);
        for _ in 0..READ_BACKS {
            n.timer(n.read_back.unwrap(), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
            n.received(&hex("FF 04 00 01 00 1D 41 03 00"), &mut out);
        }
        assert_eq!(n.asked, None);
        assert_eq!(n.read_back, None);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Off));
        // Never offered, never written
        n.set_noise(Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn one_request_at_a_time() {
        let (mut n, mut out) = started(NOISE_FEATURES, "FF 04 00 01 00 1D 41 03 01");
        // The battery read is out: a mode chosen now waits for its answer
        assert_eq!(out.take_sent(), [hex("FF 04 00 03 00 1D 1A 01 01 02 03")]);
        n.set_noise(Transparency, &mut out);
        n.set_noise(Off, &mut out);
        assert!(out.take_sent().is_empty());
        // Only the last choice is written, once
        n.received(&hex("FF 04 00 06 00 1D 1B 01 01 64 02 50 03 5E"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 00")]);
        // A notice while the write waits: its read comes after it
        n.received(&hex("FF 04 00 01 00 1D 40 81 00"), &mut out);
        assert!(out.take_sent().is_empty());
        n.received(&hex("FF 04 00 00 00 1D 41 04"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(n.asked, None);
        // Notices asked for without an answer: not sent again
        let mut n = Noise::default();
        n.start(&mut out);
        n.received(&hex(NOISE_FEATURES), &mut out);
        assert_eq!(out.take_sent().last(), Some(&hex("FF 04 00 01 00 1D 00 07 20")));
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
    }

    #[test]
    fn a_refused_mode_is_dropped() {
        let (mut n, mut out) = started(NOISE_FEATURES, "FF 04 00 01 00 1D 41 03 00");
        out.take_sent();
        n.received(&hex("FF 04 00 06 00 1D 1B 01 01 64 02 64 03 64"), &mut out);
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 04")]);
        n.received(&hex("FF 04 00 01 00 1D 41 84 05"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Transparency]);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(n.read_back, None);
        n.set_noise(Anc, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn nothing_written_without_feature_32_or_8() {
        // Was: only the older noise control (8) and batteries. Now 8 gives
        // noise control: batteries alone, nothing more sent, and the next
        // place is tried
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        n.received(&hex("FF 04 00 03 00 1D 01 01 00 0D 01"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(n.deadline(), None);
        n.set_noise(Off, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        assert!(n.wrong_place());
        // While another app's traffic is watched, this place answers
        let mut n = Noise::default();
        n.start(&mut out);
        n.observe(&hex("FF 04 00 01 00 1D 41 03 01"), true, &mut out);
        n.received(&hex("FF 04 00 03 00 1D 01 01 00 0D 01"), &mut out);
        assert!(!n.wrong_place());
    }

    /// The EDGE's feature list (8, not 32; 5 and 13 too), as read
    const EDGE_FEATURES: &str =
        "FF 04 00 19 00 1D 01 01 00 03 01 05 01 01 01 06 02 00 02 08 01 0F 01 10 01 11 01 14 01 15 01 0D 01";

    #[test]
    fn the_older_noise_control_only_beside_moondrops_own_features() {
        let edge = [3, 5, 1, 6, 0, 8, 15, 16, 17, 20, 21, 13];
        assert!(older_noise(&edge));
        // With feature 32: that one; without Moondrop's own: none
        assert!(!older_noise(&[8, 32, 15, 16, 20, 21]));
        assert!(!older_noise(&[0, 1, 5, 8, 13]));
        assert!(!older_noise(&[8, 15, 16, 20]));
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        n.received(&hex("FF 04 00 05 00 1D 01 01 00 08 01 0D 01"), &mut out);
        assert!(out.take_sent().is_empty());
        assert!(n.wrong_place());
    }

    #[test]
    fn older_noise_control_packets() {
        assert_eq!(Read::OldNoise.packet(), hex("FF 04 00 00 00 1D 10 03"));
        // Written as a bit mask: off, noise cancelling, transparency
        let masks = [Off, Anc, Transparency].map(|m| old_noise_mask(m).unwrap());
        assert_eq!(masks, [0x01, 0x02, 0x04]);
        assert_eq!(Read::SetOldNoise(0x01).packet(), hex("FF 04 00 01 00 1D 10 04 01"));
        assert_eq!(Read::SetOldNoise(0x02).packet(), hex("FF 04 00 01 00 1D 10 04 02"));
        assert_eq!(Read::SetOldNoise(0x04).packet(), hex("FF 04 00 01 00 1D 10 04 04"));
        assert_eq!(old_noise_mask(Adaptive), None);
        for m in [Off, Anc, Transparency] {
            assert_eq!(old_mask_mode(old_noise_mask(m).unwrap()), Some(m));
        }
        // Read as an index: 0, 1, 2; wind (3) no mode of ours
        assert_eq!([0, 1, 2, 3].map(old_noise_mode), [Some(Off), Some(Anc), Some(Transparency), None]);
        let p = one(&hex("FF 04 00 04 00 1D 11 03 00 01 00 00"));
        assert_eq!(reply(&p, OLD_NOISE, NOISE_READ), Some(Reply::Answer(hex("00 01 00 00"))));
    }

    #[test]
    fn older_noise_control_read_written_and_read_back_after_its_busy_time() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        n.received(&hex(EDGE_FEATURES), &mut out);
        // No notices asked for feature 8: its mode first
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 10 03")]);
        n.received(&hex("FF 04 00 04 00 1D 11 03 00 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Off));
        // The equalizer's reads go on; answered, the earbuds are idle
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 05")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        out.take_sent();
        n.received(&music_answer(1, "05 00 01 02 03 04"), &mut out);
        out.take_sent();
        n.received(&music_answer(2, "00"), &mut out);
        out.take_sent();
        n.received(&music_answer(4, "05"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 03 00 1D 1A 01 01 02 03")]);
        n.received(&hex("FF 04 00 06 00 1D 1B 01 01 64 02 64 03 5E"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 02 00 1D 0A 05 00 04")]);
        n.received(&music_answer(5, EDGE_CURVE), &mut out);
        assert!(out.take_sent().is_empty());
        // Transparency: the mask, no answer waited for
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 10 04 04")]);
        let busy = n.busy_until.unwrap();
        assert_eq!(n.deadline(), Some(busy));
        // A request meanwhile waits until the busy time passed
        n.set_noise(Anc, &mut out);
        n.timer(busy - Duration::from_millis(500), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise, Some(Off));
        n.timer(busy, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 10 04 02")]);
        // Read back once that one's busy time passed
        let busy = n.busy_until.unwrap();
        n.timer(busy, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 10 03")]);
        n.received(&hex("FF 04 00 04 00 1D 11 03 01 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(n.asked, None);
        // A refusal drops the mode
        n.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 10 04 01")]);
        n.received(&hex("FF 04 00 01 00 1D 11 84 05"), &mut out);
        assert_eq!(out.status.noise_modes, [Anc, Transparency]);
        // Feature 32 notices and answers do not count
        n.received(&hex("FF 04 00 01 00 1D 40 81 00 FF 04 00 01 00 1D 41 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // The minute's refresh reads feature 8
        n.timer(n.refresh.unwrap().max(n.busy_until.unwrap()), &mut out);
        assert!(out.take_sent().contains(&hex("FF 04 00 00 00 1D 10 03")));
    }

    #[test]
    fn the_newer_noise_control_preferred_when_both_are_listed() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        n.received(&hex("FF 04 00 05 00 1D 01 01 00 08 01 20 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 20")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        n.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 00")]);
    }

    /// A protocol whose feature list came as `list` (None: no answer)
    fn no_list(list: Option<&str>) -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.take_sent(), [hex(FEATURES)]);
        match list {
            Some(list) => n.received(&hex(list), &mut out),
            None => {
                n.timer(n.deadline().unwrap(), &mut out);
                assert_eq!(out.take_sent(), [hex(FEATURES)]);
                n.timer(n.deadline().unwrap(), &mut out);
            }
        }
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        assert!(out.status.noise_modes.is_empty());
        assert!(!n.wrong_place());
        (n, out)
    }

    /// No answer, a refusal, a page not in the expected form
    const NO_LISTS: [Option<&str>; 3] =
        [None, Some("FF 04 00 01 00 1D 01 81 05"), Some("FF 04 00 02 00 1D 01 01 00 10")];

    #[test]
    fn the_mode_read_directly_without_a_feature_list() {
        for list in NO_LISTS {
            let (mut n, mut out) = no_list(list);
            // A known mode: noise control, its notices asked for; no
            // equalizer or battery reads (not listed)
            n.received(&hex("FF 04 00 01 00 1D 41 03 02"), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 20")]);
            assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
            assert_eq!(out.status.noise, Some(Transparency));
            assert!(!n.wrong_place());
            // A choice waits for the registration's answer
            n.set_noise(Anc, &mut out);
            assert!(out.take_sent().is_empty());
            n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 40 04 04")]);
            // The write's echo, then a notice: the mode read again
            n.received(&hex("FF 04 00 01 00 1D 41 04 04"), &mut out);
            assert!(out.take_sent().is_empty());
            n.received(&hex("FF 04 00 01 00 1D 40 81 01"), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
            n.received(&hex("FF 04 00 01 00 1D 41 03 01"), &mut out);
            assert_eq!(out.status.noise, Some(Anc));
            // The minute's refresh reads only the mode
            n.timer(n.refresh.unwrap(), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        }
    }

    #[test]
    fn the_direct_read_refused_or_unknown_tries_the_next_place() {
        for answer in ["FF 04 00 01 00 1D 41 83 05", "FF 04 00 01 00 1D 41 03 09", "FF 04 00 00 00 1D 41 03"] {
            let (mut n, mut out) = no_list(Some("FF 04 00 01 00 1D 01 81 05"));
            n.received(&hex(answer), &mut out);
            assert!(out.take_sent().is_empty());
            assert!(out.status.noise_modes.is_empty());
            assert_eq!(n.deadline(), None);
            assert!(n.wrong_place(), "{answer}");
            n.set_noise(Off, &mut out);
            assert!(out.take_sent().is_empty());
        }
    }

    #[test]
    fn nothing_answers_pauses_then_the_next_place() {
        let (mut n, mut out) = no_list(None);
        let mut sent = Vec::new();
        let mut pauses = Vec::new();
        let mut last = Instant::now();
        while let Some(t) = n.deadline() {
            if n.wake == Some(t) {
                pauses.push(t - last);
            }
            n.timer(t, &mut out);
            last = t;
            sent.extend(out.take_sent());
        }
        assert_eq!(pauses, SETTLE_AGAIN);
        // The direct read once more, then per pause the list and the mode
        // read twice each; reads only
        assert_eq!(sent.len(), 1 + SETTLE_AGAIN.len() * 4);
        assert!(sent.iter().all(|p| *p == hex(FEATURES) || *p == hex("FF 04 00 00 00 1D 40 03")));
        assert!(out.status.noise_modes.is_empty());
        assert!(n.wrong_place());
    }

    #[test]
    fn a_list_after_a_pause_counts() {
        let (mut n, mut out) = no_list(None);
        n.timer(n.deadline().unwrap(), &mut out);
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        let wake = n.deadline().unwrap();
        assert_eq!(n.wake, Some(wake));
        n.timer(wake, &mut out);
        assert_eq!(out.take_sent(), [hex(FEATURES)]);
        n.received(&hex(NOISE_FEATURES), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 20")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 03 00 1D 1A 01 01 02 03")]);
        assert_eq!(out.status.noise, Some(Off));
        assert!(!n.wrong_place());
    }

    #[test]
    fn a_list_over_two_pages_and_no_battery() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        // Both pages in one piece is not possible: the second is asked for
        n.received(&hex("FF 04 00 03 00 1D 01 01 01 00 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 00 02")]);
        n.received(&hex("FF 04 00 03 00 1D 01 02 00 20 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 20")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        // Wind: was no mode shown, now noise cancelling (a kind of it)
        n.received(&hex("FF 04 00 02 00 1D 41 03 03 00"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
        n.received(&hex("FF 04 00 01 00 1D 40 81 05"), &mut out);
        n.received(&hex("FF 04 00 01 00 1D 41 03 05"), &mut out);
        assert_eq!(out.status.noise, None);
        out.take_sent();
        assert_eq!(out.status.left, None);
        // Every minute the mode; no battery read without feature 13
        for _ in 0..BATTERY_EVERY {
            n.timer(n.refresh.unwrap(), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
            n.received(&hex("FF 04 00 01 00 1D 41 03 01"), &mut out);
        }
        assert_eq!(out.status.noise, Some(Anc));
    }

    /// Feeds another app's traffic, `(from_earbuds, bytes)` in order; the
    /// mode and the left bud's battery then
    fn watch(n: &mut Noise, out: &mut Out, traffic: &[(bool, &str)]) -> (Option<NoiseMode>, Option<u8>) {
        for &(from_earbuds, bytes) in traffic {
            n.observe(&hex(bytes), from_earbuds, out);
        }
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        (out.status.noise, out.status.left.map(|b| b.percent))
    }

    #[test]
    fn another_apps_traffic_shows_mode_and_batteries() {
        let mut n = Noise::default();
        let mut out = Out::default();
        // Answers before the feature list: taken for nothing
        assert_eq!(
            watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 1D 41 03 01"), (true, "FF 04 00 02 00 1D 1B 01 01 64")]),
            (None, None)
        );
        // The list over two pages, the app's requests between the pieces
        let first = hex("FF 04 00 05 00 1D 01 01 01 00 01 0D 01");
        n.observe(&hex("FF 04 00 00 00 1D 00 01"), false, &mut out);
        n.observe(&first[..6], true, &mut out);
        n.observe(&hex("FF 04 00 00 00 1D"), false, &mut out);
        n.observe(&first[6..], true, &mut out);
        n.observe(&hex("00 02"), false, &mut out);
        let next = hex("FF 04 00 03 00 1D 01 02 00 20 01");
        n.observe(&next, true, &mut out);
        // The mode, the batteries of real earbuds, in one piece
        let got = watch(
            &mut n,
            &mut out,
            &[
                (false, "FF 04 00 00 00 1D 40 03 FF 04 00 03 00 1D 1A 01 01 02 03"),
                (true, "FF 04 00 01 00 1D 41 03 02 FF 04 00 06 00 1D 1B 01 01 64 02 64 03 5E"),
            ],
        );
        assert_eq!(got, (Some(Transparency), Some(100)));
        assert_eq!(out.status.case.map(|b| b.percent), Some(94));
        // The app's write alone, and its empty answer: no change
        let got = watch(&mut n, &mut out, &[(false, "FF 04 00 01 00 1D 40 04 01"), (true, "FF 04 00 00 00 1D 41 04")]);
        assert_eq!(got.0, Some(Transparency));
        // Changed on the earbuds: the notice alone changes nothing, the read after it does
        assert_eq!(watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 1D 40 81 04")]).0, Some(Transparency));
        let got = watch(&mut n, &mut out, &[(false, "FF 04 00 00 00 1D 40 03"), (true, "FF 04 00 01 00 1D 41 03 04")]);
        // Was: adaptive. Now noise cancelling, as are wind and 01
        assert_eq!(got.0, Some(Anc));
        assert_eq!(watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 1D 41 03 00")]).0, Some(Off));
        assert_eq!(watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 1D 41 03 03")]).0, Some(Anc));
        assert_eq!(watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 1D 41 03 01")]).0, Some(Anc));
        // Errors, values not known, other features, garbage: no change
        let got = watch(
            &mut n,
            &mut out,
            &[
                (true, "FF 04 00 01 00 1D 41 83 05"),
                (true, "FF 04 00 01 00 1D 41 03 09"),
                (true, "FF 04 00 00 00 1D 41 03"),
                (true, "FF 04 00 04 00 1D 11 03 00 02 00 00"),
                (true, "FF 04 00 01 00 0A 41 03 00"),
                (true, "FF 04 01 01 00 1D 41 03 00 00"),
                (true, "41 54 0D 0A FF FF 05 00"),
                (true, "FF 04 00 01 00 1D 1B 01 01"),
            ],
        );
        assert_eq!(got, (Some(Anc), Some(100)));
        for b in 0..=255u8 {
            n.observe(&[0xFF, b, 0x00, b], b % 2 == 0, &mut out);
        }
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_traffic_with_the_older_noise_control() {
        // Was: only the older noise control and batteries gave batteries, no
        // mode. Now the older noise control's read (its first byte) gives
        // the mode; feature 32's answers do not count
        let mut n = Noise::default();
        let mut out = Out::default();
        let got = watch(
            &mut n,
            &mut out,
            &[
                (true, "FF 04 00 0D 00 1D 01 01 00 08 01 0D 01 0F 01 10 01 14 01 15 01"),
                (true, "FF 04 00 04 00 1D 11 03 00 01 00 00"),
                (true, "FF 04 00 01 00 1D 41 03 01"),
                (true, "FF 04 00 04 00 1D 1B 01 01 50 02 51"),
            ],
        );
        assert_eq!(got, (Some(Off), Some(80)));
        let got = watch(&mut n, &mut out, &[(true, "FF 04 00 04 00 1D 11 03 02 01 00 00")]);
        assert_eq!(got.0, Some(Transparency));
        // A second page never seen: the list is not taken
        let mut n = Noise::default();
        let got = watch(
            &mut n,
            &mut out,
            &[(true, "FF 04 00 03 00 1D 01 01 01 20 01"), (true, "FF 04 00 01 00 1D 41 03 01")],
        );
        assert_eq!(got.0, None);
        // A page 2 without a page 1 is not a list either
        let mut n = Noise::default();
        let got = watch(
            &mut n,
            &mut out,
            &[(true, "FF 04 00 03 00 1D 01 02 00 20 01"), (true, "FF 04 00 01 00 1D 41 03 01")],
        );
        assert_eq!(got.0, None);
    }

    /// The EDGE's user bands: 23 Hz -1.5 dB, 240 Hz +2.7, 1400 Hz +3.0,
    /// 2300 Hz -2.9, 6900 Hz +3.0, a gain of 0 before them
    const EDGE_CURVE: &str = "00 04 00 00 00 17 06 66 00 FF A6 00 F0 51 9A 00 00 A2 05 78 64 CD 00 00 B4 08 FC 1C CD 00 FF 52 1A F4 13 33 00 00 B4";

    #[test]
    fn user_bands_read() {
        let c = Curve::parse(&hex(EDGE_CURVE), 5).unwrap();
        assert_eq!(c.pregain, Some(0));
        assert_eq!(c.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [23, 240, 1400, 2300, 6900]);
        assert_eq!(c.tenths(), [-15, 27, 30, -29, 30]);
        assert_eq!(c.bytes(), hex(EDGE_CURVE));
        let bands = c.eq_bands(EQ_MIN, EQ_MAX);
        assert_eq!(bands[0], ipc::EqBand { hz: 23, min: -120, max: 30, step: 1 });
        // Without the gain before them, filter 13
        let c = Curve::parse(
            &hex("00 04 00 78 0B 33 0D 00 B4 01 F4 0B 33 0D 00 00 05 DC 0B 33 0D 00 00 13 88 0B 33 0D 00 00 2E E0 0B 33 0D 00 00"),
            5,
        )
        .unwrap();
        assert_eq!(c.pregain, None);
        assert_eq!(c.bands[0], CurveBand { hz: 120, q: 0x0B33, filter: 13, gain: 180 });
        assert_eq!(c.tenths()[0], 30);
        // Not this layout: another count, a short answer, coefficients,
        // another filter
        assert_eq!(Curve::parse(&hex(EDGE_CURVE), 4), None);
        assert_eq!(Curve::parse(&hex(EDGE_CURVE)[..38], 5), None);
        assert_eq!(Curve::parse(&[0; 66], 5), None);
        assert_eq!(Curve::parse(&hex("00 00 00 17 06 66 02 FF A6"), 1), None);
        assert_eq!(Curve::parse(&hex("00 00 00 17 06 66 00 FF A6"), 1).map(|c| c.tenths()), Some(vec![-15]));
        assert_eq!(to_tenths(-174), -29);
        assert_eq!(to_tenths(162), 27);
    }

    #[test]
    fn equalizer_packets() {
        assert_eq!(Read::EqPresets.packet(), hex("FF 04 00 00 00 1D 0A 01"));
        assert_eq!(Read::EqSelected.packet(), hex("FF 04 00 00 00 1D 0A 02"));
        assert_eq!(Read::EqCount.packet(), hex("FF 04 00 00 00 1D 0A 04"));
        assert_eq!(Read::EqCurve(5).packet(), hex("FF 04 00 02 00 1D 0A 05 00 04"));
        assert_eq!(packet(MUSIC, EQ_SELECT, &[USER_SET]), hex("FF 04 00 01 00 1D 0A 03 3F"));
        assert_eq!(packet(MUSIC, EQ_CURVE_WRITE, &hex(EDGE_CURVE))[..8], hex("FF 04 00 27 00 1D 0A 06"));
        assert_eq!(packet(BASIC, NOTICES, &[MUSIC]), hex("FF 04 00 01 00 1D 00 07 05"));
    }

    /// The answer to an equalizer read
    fn music_answer(command: u8, payload: &str) -> Vec<u8> {
        let payload = hex(payload);
        let mut p = vec![0xFF, 0x04, 0x00, payload.len() as u8, 0x00, 0x1D, 0x0B, command];
        p.extend(payload);
        p
    }

    /// A run of earbuds with the equalizer and no feature 32, up to the
    /// user bands read; preset `selected` in force
    fn with_eq(selected: &str) -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        n.received(&hex("FF 04 00 03 00 1D 01 01 00 05 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 05")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 01")]);
        n.received(&music_answer(1, "06 00 01 02 03 04 3F"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 02")]);
        n.received(&music_answer(2, selected), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 04")]);
        n.received(&music_answer(4, "05"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 02 00 1D 0A 05 00 04")]);
        assert_eq!(out.status.eq, None);
        // The bands in pieces
        let answer = music_answer(5, EDGE_CURVE);
        n.received(&answer[..20], &mut out);
        n.received(&answer[20..], &mut out);
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        (n, out)
    }

    #[test]
    fn user_bands_written_after_choosing_them_and_read_back() {
        let (mut n, mut out) = with_eq("01");
        let eq = out.status.eq.clone().unwrap();
        assert!(eq.presets.is_empty());
        assert_eq!(eq.preset, None);
        assert_eq!(eq.bands.len(), 5);
        assert_eq!(eq.bands[4].hz, 6900);
        // Another preset in force: the gains do not play
        assert!(eq.gains.is_empty());
        n.set_eq_gains(&[-15, 27, 30, -29, 0], &mut out);
        let written = hex(&EDGE_CURVE.replace("13 33 00 00 B4", "13 33 00 00 00"));
        let mut write = hex("FF 04 00 27 00 1D 0A 06");
        write.extend(&written);
        // Was: the choice and the bands back to back. Now the bands after
        // the choice's answer, or its wait
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 0A 03 3F")]);
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [write.clone()]);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        // No answer to either: read back a moment after the bands' wait
        n.timer(n.deadline().unwrap(), &mut out);
        assert!(out.take_sent().is_empty());
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 02")]);
        n.received(&music_answer(2, "3F"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 02 00 1D 0A 05 00 04")]);
        // The write was lost: written once more
        n.received(&music_answer(5, EDGE_CURVE), &mut out);
        assert_eq!(out.take_sent(), [write]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-15, 27, 30, -29, 30]);
        n.timer(n.deadline().unwrap(), &mut out);
        n.timer(n.deadline().unwrap(), &mut out);
        n.received(&music_answer(2, "3F"), &mut out);
        assert_eq!(out.take_sent().len(), 2, "the reads");
        n.received(&music_answer(5, &hex_str(&written)), &mut out);
        assert!(out.take_sent().is_empty());
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.gains, [-15, 27, 30, -29, 0]);
        assert_eq!(eq.preset, None);
        assert_eq!(n.eq_asked, None);
        // In force already: no choice written; a gain past the range read
        // is written as asked
        n.set_eq_gains(&[-120, 27, 30, -29, 0], &mut out);
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(
            sent[0][8..],
            hex(&EDGE_CURVE.replace("00 FF A6", "00 FD 30").replace("13 33 00 00 B4", "13 33 00 00 00"))
        );
        // Not one gain per band
        n.set_eq_gains(&[0; 4], &mut out);
        assert!(out.take_sent().is_empty());
    }

    fn hex_str(b: &[u8]) -> String {
        b.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn user_bands_noticed_and_refused() {
        let (mut n, mut out) = with_eq("3F");
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-15, 27, 30, -29, 30]);
        // A notice of feature 5: the preset and the bands read again
        n.received(&hex("FF 04 00 01 00 1D 0A 82 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 02")]);
        n.received(&music_answer(2, "02"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 02 00 1D 0A 05 00 04")]);
        n.received(&music_answer(5, EDGE_CURVE), &mut out);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        // A refused write: read back, never written again. The choice of the
        // user bands first, the bands after its answer
        n.set_eq_gains(&[0; 5], &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 0A 03 3F")]);
        n.received(&hex("FF 04 00 01 00 1D 0B 03 3F"), &mut out);
        assert_eq!(out.take_sent().len(), 1);
        n.received(&hex("FF 04 00 01 00 1D 0B 86 05"), &mut out);
        n.timer(Instant::now(), &mut out);
        n.received(&music_answer(2, "3F"), &mut out);
        assert_eq!(out.take_sent().len(), 2, "the reads");
        n.received(&music_answer(5, EDGE_CURVE), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-15, 27, 30, -29, 30]);
        // The choice's answer carries the preset
        n.received(&hex("FF 04 00 01 00 1D 0B 03 01"), &mut out);
        assert!(out.status.eq.unwrap().gains.is_empty());
    }

    #[test]
    fn no_equalizer_without_the_user_bands_or_their_layout() {
        for (presets, count, curve) in [
            // No user bands in the list
            ("05 00 01 02 03 04", "05", EDGE_CURVE),
            // Another chip's layout
            ("06 00 01 02 03 04 3F", "05", "00 01 00 00 00 00 00 00 00"),
            // Too many bands
            ("06 00 01 02 03 04 3F", "0A", EDGE_CURVE),
        ] {
            let mut n = Noise::default();
            let mut out = Out::default();
            n.start(&mut out);
            n.received(&hex("FF 04 00 03 00 1D 01 01 00 05 01"), &mut out);
            n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
            n.received(&music_answer(1, presets), &mut out);
            n.received(&music_answer(2, "3F"), &mut out);
            n.received(&music_answer(4, count), &mut out);
            n.received(&music_answer(5, curve), &mut out);
            out.take_sent();
            assert_eq!(out.status.eq, None, "{presets} {count}");
            n.set_eq_gains(&[0; 5], &mut out);
            assert!(out.take_sent().is_empty());
        }
    }

    #[test]
    fn noise_control_and_the_equalizer_together() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        out.take_sent();
        n.received(&hex("FF 04 00 05 00 1D 01 01 00 05 01 20 01"), &mut out);
        // One at a time, each after the answer before
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 20")]);
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 40 03")]);
        n.received(&hex("FF 04 00 01 00 1D 41 03 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 1D 00 07 05")]);
        assert_eq!(out.status.noise, Some(Anc));
        n.received(&hex("FF 04 00 00 00 1D 01 07"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 0A 01")]);
    }

    #[test]
    fn another_apps_equalizer_reads_show_the_user_bands() {
        let mut n = Noise::default();
        let mut out = Out::default();
        let curve = music_answer(5, EDGE_CURVE);
        // Before the feature list: nothing
        n.observe(&curve, true, &mut out);
        assert_eq!(out.status.eq, None);
        let list = hex("FF 04 00 03 00 1D 01 01 00 05 01");
        n.observe(&list, true, &mut out);
        n.observe(&music_answer(1, "06 00 01 02 03 04 3F"), true, &mut out);
        // The bands before their count: not placed
        n.observe(&curve, true, &mut out);
        assert_eq!(out.status.eq, None);
        n.observe(&music_answer(4, "05"), true, &mut out);
        n.observe(&curve, true, &mut out);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        n.observe(&music_answer(2, "3F"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-15, 27, 30, -29, 30]);
        // The app's own write tells nothing
        let mut write = hex("FF 04 00 27 00 1D 0A 06");
        write.extend(vec![0; 39]);
        n.observe(&write, false, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-15, 27, 30, -29, 30]);
        assert!(out.take_sent().is_empty());
    }

    fn probing() -> (Noise, Out) {
        let mut n = Noise::default();
        n.probe();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 00 04")]);
        (n, out)
    }

    /// The answer to the model name read
    fn model(name: &[u8]) -> Vec<u8> {
        let mut p = vec![0xFF, 0x04, 0x00, name.len() as u8, 0x00, 0x1D, 0x01, 0x04];
        p.extend(name);
        p
    }

    #[test]
    fn a_probe_takes_only_moondrops_model_name() {
        for name in [&b"MOONDROP EDGE"[..], b"MOONDROP EDGE 2", b"Moondrop Space Travel 2\0"] {
            let (mut n, mut out) = probing();
            n.received(&model(name), &mut out);
            assert!(n.identified() && !n.wrong_place(), "{name:02X?}");
            // Then the feature list, as without a probe
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 1D 00 01")]);
        }
        // Other makers' earbuds on Qualcomm's chips answer with their own
        // name; a refusal; a name too long or not text
        let mut long = b"MOONDROP ".to_vec();
        long.extend([b'X'; 30]);
        for answer in [
            model(b"QCC3091"),
            model(b"SOUNDPEATS Air6 Pro"),
            model(&long),
            model(b"MOONDROP\x01"),
            hex("FF 04 00 01 00 1D 01 84 01"),
        ] {
            let (mut n, mut out) = probing();
            n.received(&answer, &mut out);
            assert!(n.wrong_place() && !n.identified(), "{answer:02X?}");
            assert!(out.take_sent().is_empty());
        }
        // No answer: once only
        let (mut n, mut out) = probing();
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(n.wrong_place());
        assert_eq!(n.deadline(), None);
    }
}

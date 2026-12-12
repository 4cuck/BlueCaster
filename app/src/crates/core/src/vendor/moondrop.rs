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
//! single 00 or 01. Nothing outside these reads and the LDAC write is ever
//! sent: no firmware update, reset or power command.
//!
//! No Device ID record or service tells Moondrop's earbuds apart yet, so only
//! developer mode's "Always" uses the protocol. Not tried with real earbuds
//! yet: used only in developer mode ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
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
const COMMAND: u8 = 0;
const ANSWER: u8 = 2;
const ERROR: u8 = 3;

const BASIC: u8 = 0;
const FEATURES_FIRST: u8 = 1;
const FEATURES_NEXT: u8 = 2;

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

fn word(feature: u8, kind: u8, command: u8) -> u16 {
    (u16::from(feature & 0x7F) << 9) | (u16::from(kind & 0x03) << 7) | u16::from(command & 0x7F)
}

fn packet(feature: u8, command: u8, payload: &[u8]) -> Vec<u8> {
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
fn feature_page(payload: &[u8]) -> Option<(bool, Vec<u8>)> {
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
}

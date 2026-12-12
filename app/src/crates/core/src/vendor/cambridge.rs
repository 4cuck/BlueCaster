//! Cambridge Audio's earbuds offer LDAC only once it is turned on in Cambridge
//! Audio's app. The earbuds keep a list of the codecs they may offer; the app
//! adds LDAC to it. A profile that asks for LDAC adds it the same way
//! ([`super::CodecSwitch`]); earbuds whose list did not bring LDAC get their
//! old list back. With LDAC on, the earbuds turn multipoint off by themselves:
//! there is no multipoint setting to read or write, so only the log says so.
//!
//! The earbuds speak Qualcomm's GAIA control protocol over RFCOMM, on the
//! serial port service or on GAIA's own service. A packet is `FF | version |
//! flags | payload length | vendor (2 bytes) | command (2 bytes) | payload`,
//! big endian. Flag bit 0 adds a trailing XOR of all bytes before it, flag bit
//! 1 a second length byte; the packets sent use neither. Version 04 is sent,
//! as earbuds were seen to take it; 03 and 04 are both read. Cambridge Audio's
//! commands are under its own vendor id, 0x0B9E. The command word holds a
//! feature (7 bits), a type (2 bits: command, notice, answer, error) and the
//! command within the feature (7 bits). An answer is matched by its vendor,
//! feature, command and type; a notice never counts as one.
//!
//! The codec settings are feature 2: command 0 writes the list of codecs the
//! earbuds may offer, command 1 reads it, command 2 reads the codecs the
//! earbuds have at all. A list is one byte per codec: 0 SBC, 1 AAC, 2 aptX,
//! 3 aptX Adaptive, 4 aptX Adaptive lossless, 5 aptX HD, 6 aptX Low Latency,
//! 9 LDAC, 10 LHDC, 11 LC3 (others: voice and mono variants). An answer may
//! start with a status byte 00: as a list always holds SBC and never a codec
//! twice, a leading 00 followed by another 00 is a status.
//!
//! The list is always read first, and the answer is the identification: only
//! a well-formed answer under vendor 0x0B9E, a list with SBC and no codec
//! twice, lets anything be written. When the codecs the earbuds have are
//! read and LDAC is not among them, nothing is written either; earbuds that
//! do not answer that read are decided by their list alone. Only LDAC is
//! added, no codec is ever removed, codecs not known included, and a list
//! without SBC is never written. The list is read again after the write.
//!
//! [`Asked::Written`] keeps the old list as a bit mask of codec ids below 32.
//! Setting it back removes LDAC, and only LDAC, from the list as it then
//! reads: as LDAC was the one codec added, that is the old list again, in its
//! order, ids above 31 included. When the rest no longer matches the mask
//! (the app changed the list meanwhile), the log says so and LDAC is still
//! the only codec removed.
//!
//! Packets are sent at least [`SPACING`] apart, as the maker's app does.
//! Nothing outside these two reads and the list write is ever sent: no
//! multipoint, paired-device, gesture, flight mode, reset or firmware update
//! command, and no notifications are asked for. Whether the earbuds restart
//! after a write is not known; the new list takes effect with the next
//! connection.
//!
//! Cambridge Audio's company id in a Device ID record is assumed, not seen:
//! earbuds may give their chip maker's id instead, and then only developer
//! mode's "Always" uses the protocol. Not tried with real earbuds yet: used
//! only in developer mode ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
use super::{Asked, CodecSwitch};

/// The serial port service, where the earbuds have GAIA
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
/// GAIA's own service over RFCOMM (shared with other makers' devices)
const GAIA_SERVICE: &str = "00001107-d102-11e1-9b23-00025b00a5a5";
const PLACES: [Place; 2] = [Place::Service(SERIAL_PORT), Place::Service(GAIA_SERVICE)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const START: u8 = 0xFF;
const VERSION: u8 = 0x04;
/// Versions read
const VERSIONS: [u8; 2] = [0x03, 0x04];
const VENDOR: u16 = 0x0B9E;
const FLAG_CHECKSUM: u8 = 0x01;
const FLAG_LONG: u8 = 0x02;

/// The type in a command word
const COMMAND: u8 = 0;
const ANSWER: u8 = 2;
const ERROR: u8 = 3;

const CODECS: u8 = 2;
const LIST_WRITE: u8 = 0;
const LIST_READ: u8 = 1;
const HAVE_READ: u8 = 2;

const SBC: u8 = 0;
const LDAC: u8 = 9;

/// How long an answer to a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the earbuds are given to answer a write, or to restart for it
const WRITE_WAIT: Duration = Duration::from_secs(5);
/// The least time between two packets sent
const SPACING: Duration = Duration::from_millis(150);
/// Codecs in a list at most (more: not a list)
const MAX_LIST: usize = 32;
/// Bytes kept while no packet fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

fn word(feature: u8, kind: u8, command: u8) -> u16 {
    (u16::from(feature & 0x7F) << 9) | (u16::from(kind & 0x03) << 7) | u16::from(command & 0x7F)
}

fn packet(command: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(VENDOR.to_be_bytes());
    p.extend(word(CODECS, COMMAND, command).to_be_bytes());
    p.extend(payload);
    p
}

/// XOR of all bytes
fn xor(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |x, b| x ^ b)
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
            if !VERSIONS.contains(&b[1]) || flags & !(FLAG_CHECKSUM | FLAG_LONG) != 0 {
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
            if checksum == 1 && xor(&b[..total]) != 0 {
                tracing::debug!("Cambridge Audio: a packet with a wrong checksum passed over");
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

/// The packet as an answer to `command` of the codec feature; notices,
/// other vendors' packets and other commands' answers are not
fn reply(p: &Packet, command: u8) -> Option<Reply> {
    if p.vendor != VENDOR || p.feature() != CODECS || p.command() != command {
        return None;
    }
    match p.kind() {
        ANSWER => Some(Reply::Answer(p.payload.clone())),
        ERROR => Some(Reply::Error(p.payload.first().copied())),
        // A command, or a notice (type 1)
        _ => None,
    }
}

/// The codec list in an answer, with a leading status taken off; None when
/// it is not a list: empty, too long, without SBC or with a codec twice
fn codec_list(payload: &[u8]) -> Option<Vec<u8>> {
    let list = match payload {
        [0x00, rest @ ..] if rest.contains(&SBC) => rest,
        _ => payload,
    };
    if list.is_empty() || list.len() > MAX_LIST || !list.contains(&SBC) {
        return None;
    }
    if list.iter().enumerate().any(|(i, id)| list[..i].contains(id)) {
        return None;
    }
    Some(list.to_vec())
}

/// The list with LDAC added before the first codec of a higher id (at the
/// end when there is none), the rest as it was; None when LDAC is in it
fn with_ldac(list: &[u8]) -> Option<Vec<u8>> {
    if list.contains(&LDAC) {
        return None;
    }
    let at = list.iter().position(|&id| id > LDAC).unwrap_or(list.len());
    let mut new = list.to_vec();
    new.insert(at, LDAC);
    Some(new)
}

/// The list with LDAC taken out, the rest as it was; None when LDAC is not
/// in it
fn without_ldac(list: &[u8]) -> Option<Vec<u8>> {
    list.contains(&LDAC).then(|| list.iter().copied().filter(|&id| id != LDAC).collect())
}

/// The list as a bit mask of its codec ids below 32 ([`Asked::Written`])
fn mask(list: &[u8]) -> u32 {
    list.iter().filter(|&&id| id < 32).fold(0, |m, &id| m | (1 << id))
}

fn codec_name(id: u8) -> String {
    match id {
        0 => "SBC".into(),
        1 => "AAC".into(),
        2 => "aptX".into(),
        3 => "aptX Adaptive".into(),
        4 => "aptX Adaptive lossless".into(),
        5 => "aptX HD".into(),
        6 => "aptX LL".into(),
        9 => "LDAC".into(),
        10 => "LHDC".into(),
        11 => "LC3".into(),
        _ => format!("codec {id}"),
    }
}

fn names(list: &[u8]) -> String {
    list.iter().map(|&id| codec_name(id)).collect::<Vec<_>>().join(", ")
}

/// Where the packets go and come from: the control channel, or a test's
/// earbuds
trait Port {
    /// False: not sent, the channel closed
    fn send(&mut self, data: Vec<u8>) -> bool;
    fn receive(&mut self, deadline: Instant) -> Received;
}

/// The control channel, sending packets at least [`SPACING`] apart
struct Paced<'a> {
    channel: Channel<'a>,
    last: Option<Instant>,
}

impl Port for Paced<'_> {
    fn send(&mut self, data: Vec<u8>) -> bool {
        if let Some(last) = self.last {
            let left = SPACING.saturating_sub(last.elapsed());
            if !left.is_zero() {
                std::thread::sleep(left);
            }
        }
        self.last = Some(Instant::now());
        self.channel.send(data)
    }

    fn receive(&mut self, deadline: Instant) -> Received {
        self.channel.receive(deadline)
    }
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// What came of reading a list
#[derive(Debug, Clone, PartialEq, Eq)]
enum Read {
    List(Vec<u8>),
    /// Refused, not answered, or not a list
    Missing,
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

/// The control channel to the earbuds
struct Link<P: Port> {
    port: P,
    packets: Packets,
}

impl<P: Port> Link<P> {
    fn new(port: P) -> Link<P> {
        Link { port, packets: Packets::default() }
    }

    fn send(&mut self, command: u8, payload: &[u8]) -> Result<(), Wait> {
        if self.port.send(packet(command, payload)) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` until `deadline`; other packets are
    /// passed over
    fn answer(&mut self, command: u8, deadline: Instant) -> Result<Reply, Wait> {
        loop {
            let data = match self.port.receive(deadline) {
                Received::Data(d) => d,
                Received::Timeout => return Err(Wait::Timeout),
                Received::Closed => return Err(Wait::Closed),
            };
            let mut others = 0;
            for p in self.packets.feed(&data) {
                if let Some(r) = reply(&p, command) {
                    return Ok(r);
                }
                others += 1;
            }
            if others > 0 {
                tracing::debug!("Cambridge Audio: {others} other packets passed over");
            }
        }
    }

    /// A codec list read with `command`; `what` names it in the log
    fn read_list(&mut self, command: u8, what: &str) -> Read {
        if self.send(command, &[]).is_err() {
            return Read::Closed;
        }
        match self.answer(command, Instant::now() + ANSWER_TIMEOUT) {
            Ok(Reply::Answer(payload)) => match codec_list(&payload) {
                Some(list) => Read::List(list),
                None => {
                    tracing::info!("Cambridge Audio: the {what} answered {payload:02X?}, not a codec list");
                    Read::Missing
                }
            },
            Ok(Reply::Error(status)) => {
                tracing::info!("Cambridge Audio: the {what} read was refused (status {status:?})");
                Read::Missing
            }
            Err(Wait::Timeout) => {
                tracing::info!("Cambridge Audio: no answer to the {what} read");
                Read::Missing
            }
            Err(Wait::Closed) => Read::Closed,
        }
    }

    /// Writes the codec list and reads it back when the earbuds are still
    /// there; `ldac` is whether LDAC is in it
    fn write_list(&mut self, list: &[u8], ldac: bool) -> Written {
        if !list.contains(&SBC) {
            tracing::warn!("Cambridge Audio: a codec list without SBC is never written");
            return Written::NotTaken;
        }
        let value = if ldac { "on" } else { "off" };
        if self.send(LIST_WRITE, list).is_err() {
            tracing::info!("Cambridge Audio: the control channel closed at the write");
            return Written::Taken;
        }
        match self.answer(LIST_WRITE, Instant::now() + WRITE_WAIT) {
            Ok(Reply::Error(status)) => {
                tracing::warn!(
                    "Cambridge Audio: the earbuds refused the codec list with LDAC {value} (status {status:?})"
                );
                return Written::NotTaken;
            }
            Err(Wait::Closed) => {
                tracing::info!("Cambridge Audio: LDAC {value} written, the earbuds closed the channel");
                return Written::Taken;
            }
            // Answered, or no answer: read it back
            Ok(Reply::Answer(_)) | Err(Wait::Timeout) => {}
        }
        match self.read_list(LIST_READ, "codec list") {
            Read::List(now) if now.contains(&LDAC) != ldac => {
                tracing::warn!("Cambridge Audio: LDAC {value} written, but the earbuds kept their list");
                Written::NotTaken
            }
            Read::List(now) => {
                tracing::info!("Cambridge Audio: LDAC {value} written, codec list now {}", names(&now));
                Written::Taken
            }
            Read::Missing => {
                tracing::info!("Cambridge Audio: LDAC {value} written, not read back");
                Written::Taken
            }
            Read::Closed => {
                tracing::info!("Cambridge Audio: LDAC {value} written, the earbuds closed the channel");
                Written::Taken
            }
        }
    }
}

fn open(host: &BtHost, addr: [u8; 6]) -> Option<Paced<'_>> {
    let channel = Channel::open(host, addr, "Cambridge Audio", &PLACES)?;
    Some(Paced { channel, last: None })
}

/// Adds LDAC to the earbuds' codec list ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(port) = open(host, addr) else { return Asked::Nothing };
    ask_over(port)
}

fn ask_over<P: Port>(port: P) -> Asked {
    let mut link = Link::new(port);
    let Read::List(list) = link.read_list(LIST_READ, "codec list") else {
        tracing::info!("Cambridge Audio: no codec list read, nothing is written");
        return Asked::Nothing;
    };
    tracing::info!("Cambridge Audio: codec list is {}", names(&list));
    let Some(new) = with_ldac(&list) else { return Asked::AlreadySet };
    match link.read_list(HAVE_READ, "available codecs") {
        Read::List(have) if !have.contains(&LDAC) => {
            tracing::info!("Cambridge Audio: these earbuds have no LDAC ({}), nothing is written", names(&have));
            return Asked::Nothing;
        }
        Read::List(have) => tracing::info!("Cambridge Audio: available codecs {}", names(&have)),
        Read::Missing => tracing::info!("Cambridge Audio: available codecs not read, the codec list decides"),
        Read::Closed => return Asked::Nothing,
    }
    tracing::info!("Cambridge Audio: adding LDAC; with LDAC on, the earbuds turn multipoint off");
    match link.write_list(&new, true) {
        Written::Taken => Asked::Written(mask(&list)),
        Written::NotTaken => Asked::Nothing,
    }
}

/// Removes the LDAC added before ([`CodecSwitch::set_back`]); `before` is
/// the old list as [`mask`] gave it
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(port) = open(host, addr) else { return false };
    set_back_over(port, before)
}

fn set_back_over<P: Port>(port: P, before: u32) -> bool {
    // Not a list this switch wrote over: LDAC was never in it
    if before & (1 << LDAC) != 0 {
        return false;
    }
    let mut link = Link::new(port);
    let Read::List(list) = link.read_list(LIST_READ, "codec list") else { return false };
    let Some(old) = without_ldac(&list) else {
        tracing::info!("Cambridge Audio: LDAC is out of the codec list already");
        return false;
    };
    if mask(&old) != before {
        tracing::info!(
            "Cambridge Audio: the codec list changed since LDAC was added ({}), only LDAC is removed",
            names(&list)
        );
    }
    link.write_list(&old, false) == Written::Taken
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

    /// The packet with its checksum and version `version`
    fn checked(version: u8, command: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = packet(command, payload);
        p[1] = version;
        p[2] = FLAG_CHECKSUM;
        p.push(xor(&p));
        p
    }

    #[test]
    fn packets_sent() {
        assert_eq!(packet(LIST_READ, &[]), hex("FF 04 00 00 0B 9E 04 01"));
        assert_eq!(packet(HAVE_READ, &[]), hex("FF 04 00 00 0B 9E 04 02"));
        assert_eq!(packet(LIST_WRITE, &[0, 1, 2, 3, 4, 9]), hex("FF 04 00 06 0B 9E 04 00 00 01 02 03 04 09"));
        assert_eq!(packet(LIST_WRITE, &[0, 1]), hex("FF 04 00 02 0B 9E 04 00 00 01"));
        assert_eq!(word(CODECS, ANSWER, LIST_READ), 0x0501);
        assert_eq!(word(CODECS, ERROR, LIST_READ), 0x0581);
        assert_eq!(word(CODECS, ANSWER, LIST_WRITE), 0x0500);
    }

    #[test]
    fn checksums() {
        // Each checksum recomputed: the XOR of every byte before it
        let cases: [(u8, u8, &[u8], &str); 4] = [
            (0x03, LIST_READ, &[], "FF 03 01 00 0B 9E 04 01 6D"),
            (0x04, LIST_READ, &[], "FF 04 01 00 0B 9E 04 01 6A"),
            (0x04, LIST_WRITE, &[0, 1, 2, 3, 4, 9], "FF 04 01 06 0B 9E 04 00 00 01 02 03 04 09 60"),
            (0x04, LIST_WRITE, &[0, 1], "FF 04 01 02 0B 9E 04 00 00 01 68"),
        ];
        for (version, command, payload, want) in cases {
            let p = checked(version, command, payload);
            assert_eq!(p, hex(want), "{command}");
            assert_eq!(xor(&p), 0);
            // Read back as the packet without a checksum
            assert_eq!(one(&p), one(&packet(command, payload)));
        }
        // A wrong checksum: passed over
        let mut p = checked(0x04, LIST_READ, &[]);
        let last = p.len() - 1;
        p[last] ^= 0x01;
        assert!(Packets::default().feed(&p).is_empty());
    }

    #[test]
    fn answers_in_both_versions() {
        for v in ["03", "04"] {
            let p = one(&hex(&format!("FF {v} 00 03 0B 9E 05 01 00 01 09")));
            assert_eq!(reply(&p, LIST_READ), Some(Reply::Answer(vec![0, 1, 9])));
        }
        // A second length byte
        let p = one(&hex("FF 04 02 00 02 0B 9E 05 02 00 01"));
        assert_eq!(reply(&p, HAVE_READ), Some(Reply::Answer(vec![0, 1])));
        // An error, with and without a status
        assert_eq!(reply(&one(&hex("FF 04 00 01 0B 9E 05 80 05")), LIST_WRITE), Some(Reply::Error(Some(5))));
        assert_eq!(reply(&one(&hex("FF 04 00 00 0B 9E 05 81")), LIST_READ), Some(Reply::Error(None)));
        // A notice, a command, another command, another feature, another vendor
        assert_eq!(reply(&one(&hex("FF 04 00 01 0B 9E 04 81 00")), LIST_READ), None);
        assert_eq!(reply(&one(&hex("FF 04 00 01 0B 9E 04 01 00")), LIST_READ), None);
        assert_eq!(reply(&one(&hex("FF 04 00 01 0B 9E 05 03 00")), LIST_READ), None);
        assert_eq!(reply(&one(&hex("FF 04 00 01 0B 9E 03 01 00")), LIST_READ), None);
        assert_eq!(reply(&one(&hex("FF 04 00 01 00 1D 05 01 00")), LIST_READ), None);
        // Another protocol version: not a packet
        assert!(Packets::default().feed(&hex("FF 01 00 01 0B 9E 05 01 00")).is_empty());
    }

    #[test]
    fn packets_in_pieces_together_and_among_noise() {
        let mut stream = hex("FF 04 00 01 0B 9E 05 03 01");
        stream.extend(hex("FF 04 00 02 0B 9E 05 01 00 01"));
        let mut packets = Packets::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(packets.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], LIST_READ), Some(Reply::Answer(vec![0, 1])));
        let mut noisy = b"AT+OK\r\n".to_vec();
        noisy.extend(hex("FF FF 07 00 FF 04 00 02 0B 9E 05 01 00 02"));
        let got = Packets::default().feed(&noisy);
        assert_eq!(got.iter().filter_map(|p| reply(p, LIST_READ)).collect::<Vec<_>>(), [Reply::Answer(vec![0, 2])]);
        let mut p = Packets::default();
        assert!(p.feed(&[b'x'; 2000]).is_empty());
        assert!(p.buf.is_empty());
    }

    #[test]
    fn lists_with_and_without_a_status() {
        assert_eq!(codec_list(&[0, 1, 2, 3, 4]), Some(vec![0, 1, 2, 3, 4]));
        assert_eq!(codec_list(&[0, 0, 1]), Some(vec![0, 1]));
        assert_eq!(codec_list(&[0, 1, 0]), Some(vec![1, 0]));
        assert_eq!(codec_list(&[0]), Some(vec![0]));
        assert_eq!(codec_list(&[0, 0]), Some(vec![0]));
        assert_eq!(codec_list(&[1, 0, 40]), Some(vec![1, 0, 40]));
        // No SBC, a codec twice, nothing, too long
        assert_eq!(codec_list(&[1, 2]), None);
        assert_eq!(codec_list(&[0, 1, 1]), None);
        assert_eq!(codec_list(&[]), None);
        let long: Vec<u8> = (0..=MAX_LIST as u8).collect();
        assert_eq!(codec_list(&long), None);
    }

    #[test]
    fn only_ldac_is_added_and_removed() {
        assert_eq!(with_ldac(&[0, 1]), Some(vec![0, 1, 9]));
        assert_eq!(with_ldac(&[0, 1, 2, 3, 4]), Some(vec![0, 1, 2, 3, 4, 9]));
        assert_eq!(with_ldac(&[0, 1, 11]), Some(vec![0, 1, 9, 11]));
        assert_eq!(with_ldac(&[3, 0, 40, 1]), Some(vec![3, 0, 9, 40, 1]));
        assert_eq!(with_ldac(&[0, 9]), None);
        assert_eq!(without_ldac(&[0, 1, 9, 11]), Some(vec![0, 1, 11]));
        assert_eq!(without_ldac(&[0, 1]), None);
        // Every list of codecs 0-11 with SBC: nothing removed, the exact list
        // back after removing LDAC again
        for bits in 0u32..(1 << 12) {
            let list: Vec<u8> = (0..12u8).filter(|&i| bits & (1 << i) != 0).collect();
            if !list.contains(&SBC) {
                continue;
            }
            match with_ldac(&list) {
                None => assert!(list.contains(&LDAC)),
                Some(new) => {
                    assert_eq!(new.len(), list.len() + 1);
                    assert!(list.iter().all(|id| new.contains(id)));
                    assert_eq!(mask(&new), mask(&list) | (1 << LDAC));
                    assert_eq!(without_ldac(&new), Some(list.clone()));
                }
            }
        }
        assert_eq!(mask(&[0, 1, 2, 3, 4]), 0x1F);
        assert_eq!(mask(&[0, 1, 40]), 0x03);
    }

    /// The bytes sent back to a packet
    type Answer = Box<dyn FnMut(&Packet) -> Vec<Vec<u8>>>;

    /// Earbuds played by a script: what they send back to each packet
    struct Script {
        answer: Answer,
        inbox: VecDeque<Vec<u8>>,
        sent: Vec<Packet>,
    }

    impl Script {
        fn new(answer: impl FnMut(&Packet) -> Vec<Vec<u8>> + 'static) -> Script {
            Script { answer: Box::new(answer), inbox: VecDeque::new(), sent: Vec::new() }
        }

        /// (command, payload) of each packet sent
        fn sent(&self) -> Vec<(u8, Vec<u8>)> {
            self.sent.iter().map(|p| (p.command(), p.payload.clone())).collect()
        }
    }

    impl Port for &mut Script {
        fn send(&mut self, data: Vec<u8>) -> bool {
            let p = one(&data);
            assert_eq!((p.vendor, p.feature(), p.kind()), (VENDOR, CODECS, COMMAND));
            self.inbox.extend((self.answer)(&p));
            self.sent.push(p);
            true
        }

        fn receive(&mut self, _: Instant) -> Received {
            self.inbox.pop_front().map_or(Received::Timeout, Received::Data)
        }
    }

    fn answer(version: u8, command: u8, payload: &[u8]) -> Vec<u8> {
        let mut p = vec![START, version, 0x00, payload.len() as u8];
        p.extend(VENDOR.to_be_bytes());
        p.extend(word(CODECS, ANSWER, command).to_be_bytes());
        p.extend(payload);
        p
    }

    fn error(command: u8) -> Vec<u8> {
        let mut p = vec![START, VERSION, 0x00, 0x01];
        p.extend(VENDOR.to_be_bytes());
        p.extend(word(CODECS, ERROR, command).to_be_bytes());
        p.push(0x05);
        p
    }

    /// Earbuds with codec list `list` that have the codecs `have` (None: no
    /// answer to that read), taking writes when `take`
    fn earbuds(list: &[u8], have: Option<&[u8]>, take: bool) -> Script {
        let mut list = list.to_vec();
        let have = have.map(<[u8]>::to_vec);
        Script::new(move |p| match (p.command(), p.payload.as_slice()) {
            (LIST_READ, []) => vec![answer(0x03, LIST_READ, &list)],
            (HAVE_READ, []) => have.iter().map(|h| answer(0x04, HAVE_READ, h)).collect(),
            (LIST_WRITE, new) if take => {
                list = new.to_vec();
                vec![answer(0x04, LIST_WRITE, &[])]
            }
            (LIST_WRITE, _) => vec![error(LIST_WRITE)],
            _ => vec![error(p.command())],
        })
    }

    #[test]
    fn read_first_then_only_ldac_added() {
        let mut e = earbuds(&[0, 1, 2, 3, 4], Some(&[0, 1, 2, 3, 4, 9]), true);
        assert_eq!(ask_over(&mut e), Asked::Written(0x1F));
        assert_eq!(
            e.sent(),
            [(LIST_READ, vec![]), (HAVE_READ, vec![]), (LIST_WRITE, vec![0, 1, 2, 3, 4, 9]), (LIST_READ, vec![]),]
        );
        // Codecs not known are kept; no answer to the available read
        let mut e = earbuds(&[0, 1, 40], None, true);
        assert_eq!(ask_over(&mut e), Asked::Written(0x03));
        assert_eq!(e.sent()[2], (LIST_WRITE, vec![0, 1, 9, 40]));
        // A list with a status byte
        let mut e = earbuds(&[0, 0, 1], None, true);
        assert_eq!(ask_over(&mut e), Asked::Written(0x03));
        assert_eq!(e.sent()[2], (LIST_WRITE, vec![0, 1, 9]));
        // LDAC in the list already: nothing written
        let mut e = earbuds(&[0, 1, 9], None, true);
        assert_eq!(ask_over(&mut e), Asked::AlreadySet);
        assert_eq!(e.sent(), [(LIST_READ, vec![])]);
    }

    #[test]
    fn nothing_written_without_a_list() {
        // Refused, silent, another protocol, another vendor, not a list
        let scripts: Vec<Script> = vec![
            Script::new(|_| vec![error(LIST_READ)]),
            Script::new(|_| Vec::new()),
            Script::new(|_| vec![b"AT+OK\r\n".to_vec()]),
            Script::new(|_| vec![hex("FF 04 00 02 00 1D 05 01 00 01")]),
            Script::new(|_| vec![answer(0x04, LIST_READ, &[1, 2])]),
            Script::new(|_| vec![answer(0x04, LIST_READ, &[0, 1, 1])]),
        ];
        for mut s in scripts {
            assert_eq!(ask_over(&mut s), Asked::Nothing);
            assert_eq!(s.sent(), [(LIST_READ, vec![])]);
        }
        // Earbuds without LDAC
        let mut e = earbuds(&[0, 1], Some(&[0, 1, 2]), true);
        assert_eq!(ask_over(&mut e), Asked::Nothing);
        assert_eq!(e.sent(), [(LIST_READ, vec![]), (HAVE_READ, vec![])]);
        // Only LDAC is ever asked for
        assert_eq!(SWITCH.codecs, [CodecKind::Ldac]);
    }

    #[test]
    fn a_refused_or_ignored_write_is_not_set_back() {
        let mut e = earbuds(&[0, 1], None, false);
        assert_eq!(ask_over(&mut e), Asked::Nothing);
        assert_eq!(e.sent().len(), 3);
        // Answered, but read back without LDAC
        let mut e = Script::new(|p| match p.command() {
            LIST_WRITE => vec![answer(0x04, LIST_WRITE, &[])],
            HAVE_READ => Vec::new(),
            _ => vec![answer(0x04, LIST_READ, &[0, 1])],
        });
        assert_eq!(ask_over(&mut e), Asked::Nothing);
        assert_eq!(e.sent().len(), 4);
    }

    #[test]
    fn set_back_removes_only_ldac() {
        let mut e = earbuds(&[0, 1, 2, 3, 4, 9], None, true);
        assert!(set_back_over(&mut e, 0x1F));
        assert_eq!(e.sent(), [(LIST_READ, vec![]), (LIST_WRITE, vec![0, 1, 2, 3, 4]), (LIST_READ, vec![])]);
        // Codecs above 31 and the order are kept
        let mut e = earbuds(&[3, 0, 9, 40, 1], None, true);
        assert!(set_back_over(&mut e, mask(&[3, 0, 40, 1])));
        assert_eq!(e.sent()[1], (LIST_WRITE, vec![3, 0, 40, 1]));
        // Changed in the app meanwhile: still only LDAC removed
        let mut e = earbuds(&[0, 1, 5, 9], None, true);
        assert!(set_back_over(&mut e, 0x03));
        assert_eq!(e.sent()[1], (LIST_WRITE, vec![0, 1, 5]));
        // Already without LDAC, no list: nothing written
        let mut e = earbuds(&[0, 1], None, true);
        assert!(!set_back_over(&mut e, 0x03));
        assert_eq!(e.sent(), [(LIST_READ, vec![])]);
        let mut s = Script::new(|_| Vec::new());
        assert!(!set_back_over(&mut s, 0x03));
        assert_eq!(s.sent(), [(LIST_READ, vec![])]);
        // A value with LDAC in it: nothing sent
        let mut e = earbuds(&[0, 1, 9], None, true);
        assert!(!set_back_over(&mut e, 0x203));
        assert!(e.sent().is_empty());
    }

    #[test]
    fn a_full_round_restores_the_exact_list() {
        let old = [0, 1, 2, 3, 4];
        let mut e = earbuds(&old, Some(&[0, 1, 2, 3, 4, 9]), true);
        let Asked::Written(before) = ask_over(&mut e) else { panic!("not written") };
        assert!(set_back_over(&mut e, before));
        let writes: Vec<_> = e.sent().into_iter().filter(|(c, _)| *c == LIST_WRITE).map(|(_, p)| p).collect();
        assert_eq!(writes, [vec![0, 1, 2, 3, 4, 9], old.to_vec()]);
        // Only the three commands are ever sent
        assert!(e.sent().iter().all(|(c, _)| [LIST_READ, HAVE_READ, LIST_WRITE].contains(c)));
    }
}

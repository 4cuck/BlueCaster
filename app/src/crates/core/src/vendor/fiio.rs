//! FiiO's Bluetooth receivers offer only the codecs ticked in FiiO's app: the
//! receiver keeps a list of the codecs it may use and turns off every other
//! one. A profile that asks for one of those codecs adds it to the list the
//! same way ([`super::CodecSwitch`]); a receiver whose list did not bring the
//! codec gets its old list back.
//!
//! Receivers built on Qualcomm's chips speak Qualcomm's GAIA control protocol
//! over RFCOMM, on GAIA's own service or on the serial port service. A packet
//! is `FF | 01 | flags | payload length | vendor (2 bytes) | command (2
//! bytes) | payload`, big endian; flag bit 0 means a checksum byte follows
//! the payload, the XOR of every byte before it. BlueCaster sends no checksum
//! and checks one it receives. FiiO's commands are under vendor 0x000A. The
//! receiver answers command C with C | 0x8000; the answer's payload starts
//! with a status, 00 for success, and the value follows.
//!
//! Commands from 0x0440 up mean different things on different models, and
//! the model is not known before it answers: nothing but the version read
//! (0x0418) is sent until it did. Its answer holds the firmware's major and
//! minor version and a device type. Only receivers whose device type is in
//! [`MODELS`] get anything more. Others are logged with their device type
//! and left as they are.
//!
//! The codec list is a bit mask, read with 0x0417 and written with 0x0407:
//! 0x01 aptX Adaptive, 0x02 AAC, 0x04 LDAC, 0x08 aptX, 0x10 aptX Low
//! Latency, 0x20 aptX HD. SBC has no bit, it is always on. LHDC's bit is not
//! known, so LHDC is never asked for. The list is always read first, and only
//! the wanted codec's bit is added: no bit is ever cleared, bits not known
//! included. Setting the list back writes the mask read before, exactly.
//! Whether the receiver restarts after a write is not known; the new list is
//! expected to take effect with the next connection.
//!
//! Some receivers stop accepting the control channel until they are reset
//! when it closes less than about 3 s after it opened, so it is held open
//! for at least [`MIN_OPEN`]. Nothing else is ever sent: no reset, power,
//! pairing list, name, volume, input or firmware update command, and no
//! notifications are asked for. FiiO's newer models use another protocol,
//! which has no known codec list command: nothing is written to them, as
//! they do not answer the version read.
//!
//! FiiO's company id in a Device ID record is assumed, not seen: receivers
//! may give their chip maker's id instead, and then only developer mode's
//! "Always" uses the protocol.
//!
//! Not tried with real receivers yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;

use super::channel::{Channel, Place, Received};
use super::{Asked, CodecSwitch};

/// GAIA's own service over RFCOMM (shared with other makers' devices)
const GAIA_SERVICE: &str = "00001107-d102-11e1-9b23-00025b00a5a5";
/// The serial port service, where some receivers have GAIA instead
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 2] = [Place::Service(GAIA_SERVICE), Place::Service(SERIAL_PORT)];

/// What the generic codec switch calls ([`super::Vendor::switch`]): the
/// codecs [`MODELS`] may be asked for
pub const SWITCH: CodecSwitch =
    CodecSwitch { codecs: &[CodecKind::Aac, CodecKind::Ldac, CodecKind::Aptx, CodecKind::AptxHd], ask, set_back };

const START: u8 = 0xFF;
const VERSION: u8 = 0x01;
const FLAG_CHECKSUM: u8 = 0x01;
const VENDOR: u16 = 0x000A;
const ANSWER: u16 = 0x8000;
const VERSION_READ: u16 = 0x0418;
const CODECS_READ: u16 = 0x0417;
const CODECS_WRITE: u16 = 0x0407;

const APTX_ADAPTIVE_BIT: u8 = 0x01;
const AAC_BIT: u8 = 0x02;
const LDAC_BIT: u8 = 0x04;
const APTX_BIT: u8 = 0x08;
const APTX_LL_BIT: u8 = 0x10;
const APTX_HD_BIT: u8 = 0x20;

/// A receiver whose codec list is written, by the device type it answers
/// the version read with
struct Model {
    kind: u8,
    /// The first byte of the codec list's read and write: the role whose
    /// list it is, for receivers that also transmit
    role: u8,
    /// The codecs whose bits it is known to take
    codecs: &'static [CodecKind],
}

/// Device type 0xD4 is a receiver and a transmitter in one, with a codec
/// list per role (01 receiving). aptX Low Latency is thought to be in its
/// transmitting list only.
const MODELS: [Model; 1] =
    [Model { kind: 0xD4, role: 0x01, codecs: &[CodecKind::Aac, CodecKind::Ldac, CodecKind::Aptx, CodecKind::AptxHd] }];

/// How long the answer to a read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(3);
/// How long the receiver is given to answer a write, or to restart for it
const WRITE_WAIT: Duration = Duration::from_secs(4);
/// The control channel is never closed sooner after it opened
const MIN_OPEN: Duration = Duration::from_millis(3500);
/// Bytes kept while no packet fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

fn packet(command: u16, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(VENDOR.to_be_bytes());
    p.extend(command.to_be_bytes());
    p.extend(payload);
    p
}

/// XOR of all bytes: a checksum, or 0 over a packet that ends with its
/// checksum
fn xor(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |x, b| x ^ b)
}

/// A packet read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    vendor: u16,
    command: u16,
    payload: Vec<u8>,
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
            if b.len() < 8 {
                break;
            }
            // A stray FF: no packet starts there
            if b[1] != VERSION || b[2] & !FLAG_CHECKSUM != 0 {
                self.buf.remove(0);
                continue;
            }
            let checked = b[2] & FLAG_CHECKSUM != 0;
            let len = usize::from(b[3]);
            let total = 8 + len + usize::from(checked);
            if b.len() < total {
                break;
            }
            if checked && xor(&b[..total]) != 0 {
                tracing::debug!("FiiO: a packet with a wrong checksum passed over");
                self.buf.remove(0);
                continue;
            }
            out.push(Packet {
                vendor: u16::from_be_bytes([b[4], b[5]]),
                command: u16::from_be_bytes([b[6], b[7]]),
                payload: b[8..8 + len].to_vec(),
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
    /// Success, and what follows the status
    Data(Vec<u8>),
    /// A status other than 0
    Refused(u8),
    /// No status in it
    Empty,
}

/// The packet as the answer to `command`
fn reply(p: &Packet, command: u16) -> Option<Reply> {
    if p.vendor != VENDOR || p.command != command | ANSWER {
        return None;
    }
    Some(match *p.payload.as_slice() {
        [] => Reply::Empty,
        [status, ..] if status != 0x00 => Reply::Refused(status),
        [_, ref data @ ..] => Reply::Data(data.to_vec()),
    })
}

/// (major, minor, device type) from the version read's answer, when it has
/// that shape
fn version(data: &[u8]) -> Option<(u8, u8, u8)> {
    match *data {
        [major, minor, kind] => Some((major, minor, kind)),
        _ => None,
    }
}

fn model(kind: u8) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.kind == kind)
}

/// The codec list's bit of `codec`
fn bit(codec: CodecKind) -> Option<u8> {
    match codec {
        CodecKind::AptxAdaptive => Some(APTX_ADAPTIVE_BIT),
        CodecKind::Aac => Some(AAC_BIT),
        CodecKind::Ldac => Some(LDAC_BIT),
        CodecKind::Aptx => Some(APTX_BIT),
        CodecKind::AptxLl => Some(APTX_LL_BIT),
        CodecKind::AptxHd => Some(APTX_HD_BIT),
        _ => None,
    }
}

/// The codec list with `bit` added; None when it is in it already
fn added(mask: u8, bit: u8) -> Option<u8> {
    (mask & bit == 0).then_some(mask | bit)
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the receiver went away, or restarts
    Closed,
}

/// Where packets go and come from: the control channel, or a test's script
trait Wire {
    /// False: not sent
    fn send(&mut self, data: Vec<u8>) -> bool;
    fn receive(&mut self, deadline: Instant) -> Received;
}

/// The control channel, held open for at least [`MIN_OPEN`]
struct Held<'a> {
    channel: Channel<'a>,
    opened: Instant,
}

impl Wire for Held<'_> {
    fn send(&mut self, data: Vec<u8>) -> bool {
        self.channel.send(data)
    }

    fn receive(&mut self, deadline: Instant) -> Received {
        self.channel.receive(deadline)
    }
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        if self.channel.closed() {
            return;
        }
        let left = MIN_OPEN.saturating_sub(self.opened.elapsed());
        if !left.is_zero() {
            tracing::debug!("FiiO: control channel held open {} ms more before it closes", left.as_millis());
            std::thread::sleep(left);
        }
    }
}

/// The control channel to the receiver
struct Link<W: Wire> {
    wire: W,
    packets: Packets,
}

impl<W: Wire> Link<W> {
    fn new(wire: W) -> Link<W> {
        Link { wire, packets: Packets::default() }
    }

    fn send(&mut self, command: u16, payload: &[u8]) -> Result<(), Wait> {
        if self.wire.send(packet(command, payload)) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` until `deadline`; other packets are
    /// passed over
    fn answer(&mut self, command: u16, deadline: Instant) -> Result<Reply, Wait> {
        loop {
            let data = match self.wire.receive(deadline) {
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
                tracing::debug!("FiiO: {others} other packets passed over");
            }
        }
    }

    fn read(&mut self, command: u16, payload: &[u8]) -> Result<Reply, Wait> {
        self.send(command, payload)?;
        self.answer(command, Instant::now() + ANSWER_TIMEOUT)
    }

    /// The model, when the receiver answered the version read with the
    /// device type of one in [`MODELS`]
    fn identify(&mut self) -> Option<&'static Model> {
        match self.read(VERSION_READ, &[]) {
            Ok(Reply::Data(data)) => match version(&data) {
                Some((major, minor, kind)) => {
                    let m = model(kind);
                    if m.is_some() {
                        tracing::info!("FiiO: device type {kind:#04X}, firmware {major}.{minor}");
                    } else {
                        tracing::info!(
                            "FiiO: device type {kind:#04X} (firmware {major}.{minor}) is not one known, nothing is written"
                        );
                    }
                    m
                }
                None => {
                    tracing::info!("FiiO: the version answer has {} bytes, not 3: nothing is written", data.len());
                    None
                }
            },
            Ok(r) => {
                tracing::info!("FiiO: version read answered {r:?}, nothing is written");
                None
            }
            Err(Wait::Timeout) => {
                tracing::info!("FiiO: no answer to the version read, nothing is written");
                None
            }
            Err(Wait::Closed) => None,
        }
    }

    /// The codec list; None when not read as the model answers
    fn read_codecs(&mut self, model: &Model) -> Option<u8> {
        match self.read(CODECS_READ, &[model.role]) {
            Ok(Reply::Data(data)) => match *data.as_slice() {
                [role, mask] if role == model.role => Some(mask),
                _ => {
                    tracing::info!("FiiO: codec list answer {data:02X?} not as expected, left as it is");
                    None
                }
            },
            Ok(r) => {
                tracing::info!("FiiO: codec list read answered {r:?}");
                None
            }
            Err(Wait::Timeout) => {
                tracing::info!("FiiO: no answer to the codec list read");
                None
            }
            Err(Wait::Closed) => None,
        }
    }

    /// Writes the codec list. True unless the receiver refused it: it may
    /// restart for it (the channel closes) or answer it, and a new connection
    /// tells what it offers.
    fn write_codecs(&mut self, model: &Model, mask: u8) -> bool {
        if self.send(CODECS_WRITE, &[model.role, mask]).is_err() {
            tracing::info!("FiiO: the control channel closed at the write");
            return true;
        }
        let deadline = Instant::now() + WRITE_WAIT;
        let mut answered = false;
        loop {
            match self.answer(CODECS_WRITE, deadline) {
                Ok(Reply::Refused(status)) => {
                    tracing::warn!("FiiO: the receiver refused codec list {mask:#04X} (status {status:#04X})");
                    return false;
                }
                // Answered: it may still restart
                Ok(_) => answered = true,
                Err(Wait::Closed) => {
                    tracing::info!("FiiO: codec list {mask:#04X} written, the receiver closed the channel");
                    return true;
                }
                Err(Wait::Timeout) => {
                    tracing::info!(
                        "FiiO: codec list {mask:#04X} written ({})",
                        if answered { "answered" } else { "no answer" }
                    );
                    return true;
                }
            }
        }
    }
}

fn open(host: &BtHost, addr: [u8; 6]) -> Option<Link<Held<'_>>> {
    let channel = Channel::open(host, addr, "FiiO", &PLACES)?;
    Some(Link::new(Held { channel, opened: Instant::now() }))
}

/// Adds `codec` to the receiver's codec list ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if bit(codec).is_none() {
        return Asked::Nothing;
    }
    let Some(link) = open(host, addr) else { return Asked::Nothing };
    ask_on(link, codec)
}

fn ask_on<W: Wire>(mut link: Link<W>, codec: CodecKind) -> Asked {
    let Some(bit) = bit(codec) else { return Asked::Nothing };
    let Some(model) = link.identify() else { return Asked::Nothing };
    if !model.codecs.contains(&codec) {
        tracing::info!("FiiO: {} is not known to be in this model's codec list, nothing is written", codec.name());
        return Asked::Nothing;
    }
    let Some(mask) = link.read_codecs(model) else { return Asked::Nothing };
    tracing::info!("FiiO: codec list is {mask:#04X}");
    match added(mask, bit) {
        None => Asked::AlreadySet,
        Some(new) => {
            if link.write_codecs(model, new) {
                Asked::Written(u32::from(mask))
            } else {
                Asked::Nothing
            }
        }
    }
}

/// Writes the codec list read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Ok(before) = u8::try_from(before) else { return false };
    let Some(link) = open(host, addr) else { return false };
    set_back_on(link, before)
}

fn set_back_on<W: Wire>(mut link: Link<W>, before: u8) -> bool {
    let Some(model) = link.identify() else { return false };
    let Some(mask) = link.read_codecs(model) else { return false };
    if mask == before {
        return false;
    }
    tracing::info!("FiiO: codec list {mask:#04X} set back to {before:#04X}");
    link.write_codecs(model, before)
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

    /// The packet with its checksum, as flag bit 0 asks for
    fn checked(command: u16, payload: &[u8]) -> Vec<u8> {
        let mut p = packet(command, payload);
        p[2] = FLAG_CHECKSUM;
        p.push(xor(&p));
        p
    }

    #[test]
    fn packets_sent() {
        assert_eq!(packet(VERSION_READ, &[]), hex("FF 01 00 00 00 0A 04 18"));
        assert_eq!(packet(CODECS_READ, &[]), hex("FF 01 00 00 00 0A 04 17"));
        assert_eq!(packet(CODECS_READ, &[0x01]), hex("FF 01 00 01 00 0A 04 17 01"));
        assert_eq!(packet(CODECS_WRITE, &[0x3F]), hex("FF 01 00 01 00 0A 04 07 3F"));
        assert_eq!(packet(CODECS_WRITE, &[0x01, 0x2E]), hex("FF 01 00 02 00 0A 04 07 01 2E"));
    }

    #[test]
    fn checksums() {
        // Each checksum recomputed: the XOR of every byte before it
        let cases: [(u16, &[u8], &str); 9] = [
            (VERSION_READ, &[], "FF 01 01 00 00 0A 04 18 E9"),
            (0x0414, &[], "FF 01 01 00 00 0A 04 14 E5"),
            (0x0416, &[], "FF 01 01 00 00 0A 04 16 E7"),
            (CODECS_READ, &[], "FF 01 01 00 00 0A 04 17 E6"),
            (CODECS_READ, &[0x01], "FF 01 01 01 00 0A 04 17 01 E6"),
            (CODECS_WRITE, &[0x3F], "FF 01 01 01 00 0A 04 07 3F C8"),
            (CODECS_WRITE, &[0x2F], "FF 01 01 01 00 0A 04 07 2F D8"),
            (CODECS_WRITE, &[0x01, 0x2E], "FF 01 01 02 00 0A 04 07 01 2E DB"),
            (0x0400, &[0x02], "FF 01 01 01 00 0A 04 00 02 F2"),
        ];
        for (command, payload, want) in cases {
            let p = checked(command, payload);
            assert_eq!(p, hex(want), "{command:#06X}");
            assert_eq!(xor(&p), 0);
            // Read back as the packet sent without a checksum
            assert_eq!(one(&p), one(&packet(command, payload)));
        }
    }

    #[test]
    fn answers() {
        // Version: major, minor, device type
        let p = one(&hex("FF 01 00 04 00 0A 84 18 00 01 02 D4"));
        assert_eq!(reply(&p, VERSION_READ), Some(Reply::Data(vec![0x01, 0x02, 0xD4])));
        // The codec list, all on; the receiving role's list
        let p = one(&hex("FF 01 00 02 00 0A 84 17 00 3F"));
        assert_eq!(reply(&p, CODECS_READ), Some(Reply::Data(vec![0x3F])));
        let p = one(&hex("FF 01 00 03 00 0A 84 17 00 01 2E"));
        assert_eq!(reply(&p, CODECS_READ), Some(Reply::Data(vec![0x01, 0x2E])));
        // With a checksum; a wrong checksum is passed over
        let mut c = hex("FF 01 01 02 00 0A 84 16 00 0A");
        c.push(xor(&c));
        assert_eq!(reply(&one(&c), 0x0416), Some(Reply::Data(vec![0x0A])));
        let last = c.len() - 1;
        c[last] ^= 0x01;
        assert!(Packets::default().feed(&c).is_empty());
        // A refusal, an answer without a status
        assert_eq!(reply(&one(&hex("FF 01 00 01 00 0A 84 07 01")), CODECS_WRITE), Some(Reply::Refused(1)));
        assert_eq!(reply(&one(&hex("FF 01 00 00 00 0A 84 18")), VERSION_READ), Some(Reply::Empty));
        // No answer bit, another command, another vendor
        assert_eq!(reply(&one(&hex("FF 01 00 02 00 0A 04 17 00 3F")), CODECS_READ), None);
        assert_eq!(reply(&one(&hex("FF 01 00 02 00 0A 84 14 00 50")), CODECS_READ), None);
        assert_eq!(reply(&one(&hex("FF 01 00 02 00 1D 84 17 00 3F")), CODECS_READ), None);
    }

    #[test]
    fn packets_in_pieces_together_and_among_noise() {
        let mut stream = hex("FF 01 00 02 00 0A 84 14 00 50");
        stream.extend(hex("FF 01 00 02 00 0A 84 17 00 06"));
        let mut packets = Packets::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(packets.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], CODECS_READ), Some(Reply::Data(vec![0x06])));
        // Text, a stray FF, another protocol version, flags not known
        let mut noisy = hex("41 54 0D 0A FF FF 04 00 00 00 1D 00 00 FF 01 02 00 00 0A");
        noisy.extend(hex("FF 01 00 02 00 0A 84 17 00 08"));
        let got = Packets::default().feed(&noisy);
        assert_eq!(got.iter().filter_map(|p| reply(p, CODECS_READ)).collect::<Vec<_>>(), [Reply::Data(vec![0x08])]);
        // Bytes that never make a packet are not kept
        let mut p = Packets::default();
        assert!(p.feed(&[b'x'; 2000]).is_empty());
        assert!(p.buf.is_empty());
    }

    #[test]
    fn identification() {
        assert_eq!(version(&[0x01, 0x02, 0xD4]), Some((0x01, 0x02, 0xD4)));
        assert_eq!(version(&[0x01, 0x02]), None);
        assert_eq!(version(&[0x01, 0x02, 0xD4, 0x00]), None);
        assert!(model(0xD4).is_some());
        assert!(model(0x00).is_none() && model(0x43).is_none());
    }

    #[test]
    fn bits_and_codecs() {
        assert_eq!(bit(CodecKind::Ldac), Some(LDAC_BIT));
        assert_eq!(bit(CodecKind::AptxAdaptive), Some(APTX_ADAPTIVE_BIT));
        assert_eq!(bit(CodecKind::AptxLl), Some(APTX_LL_BIT));
        assert_eq!(bit(CodecKind::Sbc), None);
        assert_eq!(bit(CodecKind::LhdcV5), None);
        // The switch's codecs are those of the models, each with its bit
        for &k in SWITCH.codecs {
            assert!(bit(k).is_some(), "{k:?}");
            assert!(MODELS.iter().any(|m| m.codecs.contains(&k)), "{k:?}");
        }
        for m in &MODELS {
            assert!(m.codecs.iter().all(|k| SWITCH.codecs.contains(k)));
        }
    }

    #[test]
    fn only_a_bit_is_added() {
        let bits = [APTX_ADAPTIVE_BIT, AAC_BIT, LDAC_BIT, APTX_BIT, APTX_LL_BIT, APTX_HD_BIT];
        for mask in 0..=u8::MAX {
            for b in bits {
                match added(mask, b) {
                    None => assert_ne!(mask & b, 0),
                    Some(new) => {
                        assert_eq!(mask & b, 0);
                        assert_eq!(new & mask, mask, "no bit cleared");
                        assert_eq!(new ^ mask, b, "only the one bit added");
                    }
                }
            }
        }
    }

    /// The bytes sent back to a packet
    type Answer = Box<dyn FnMut(&Packet) -> Vec<Vec<u8>>>;

    /// A receiver played by a script: what it sends back to each packet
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
        fn sent(&self) -> Vec<(u16, Vec<u8>)> {
            self.sent.iter().map(|p| (p.command, p.payload.clone())).collect()
        }
    }

    impl Wire for &mut Script {
        fn send(&mut self, data: Vec<u8>) -> bool {
            let p = one(&data);
            self.inbox.extend((self.answer)(&p));
            self.sent.push(p);
            true
        }

        fn receive(&mut self, _: Instant) -> Received {
            self.inbox.pop_front().map_or(Received::Timeout, Received::Data)
        }
    }

    fn ack(command: u16, status: u8, data: &[u8]) -> Vec<u8> {
        let mut payload = vec![status];
        payload.extend(data);
        packet(command | ANSWER, &payload)
    }

    /// A receiver of device type `kind` with codec list `mask` (receiving
    /// role), answering a write with `write_status`
    fn receiver(kind: u8, mask: u8, write_status: u8) -> Script {
        Script::new(move |p| match (p.command, p.payload.as_slice()) {
            (VERSION_READ, []) => vec![ack(VERSION_READ, 0, &[0x01, 0x05, kind])],
            (CODECS_READ, [0x01]) => vec![ack(CODECS_READ, 0, &[0x01, mask])],
            (CODECS_WRITE, [0x01, _]) => vec![ack(CODECS_WRITE, write_status, &[])],
            _ => vec![ack(p.command, 0x01, &[])],
        })
    }

    #[test]
    fn read_first_then_only_the_wanted_bit_added() {
        // AAC and aptX on (0x0A): LDAC's bit added, the others kept
        let mut r = receiver(0xD4, 0x0A, 0);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Written(0x0A));
        assert_eq!(r.sent(), [(VERSION_READ, vec![]), (CODECS_READ, vec![0x01]), (CODECS_WRITE, vec![0x01, 0x0E])]);
        // Bits not known are kept too
        let mut r = receiver(0xD4, 0xC2, 0);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::AptxHd), Asked::Written(0xC2));
        assert_eq!(r.sent()[2], (CODECS_WRITE, vec![0x01, 0xE2]));
        // In the list already: nothing written
        let mut r = receiver(0xD4, 0x2E, 0);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::AlreadySet);
        assert_eq!(r.sent(), [(VERSION_READ, vec![]), (CODECS_READ, vec![0x01])]);
    }

    #[test]
    fn nothing_but_the_version_read_to_a_receiver_not_known() {
        // Another device type, or none
        let mut r = receiver(0x55, 0x00, 0);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        let mut r = Script::new(|_| vec![ack(VERSION_READ, 0, &[0x01, 0x05])]);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        // Refused, silent, or another protocol's bytes on the serial port
        let mut r = Script::new(|_| vec![ack(VERSION_READ, 0x01, &[])]);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        let mut r = Script::new(|_| Vec::new());
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        let mut r = Script::new(|_| vec![b"AT+OK\r\n".to_vec()]);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        // A codec the model is not known to take: nothing past the version
        let mut r = receiver(0xD4, 0x00, 0);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::AptxLl), Asked::Nothing);
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        // No bit at all: nothing sent
        let mut r = receiver(0xD4, 0x00, 0);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::LhdcV5), Asked::Nothing);
        assert!(r.sent().is_empty());
    }

    #[test]
    fn nothing_written_without_the_list_in_the_format() {
        // The other role's list, the list alone, a refusal
        for answer in [ack(CODECS_READ, 0, &[0x02, 0x00]), ack(CODECS_READ, 0, &[0x00]), ack(CODECS_READ, 1, &[])] {
            let mut r = Script::new(move |p| match p.command {
                VERSION_READ => vec![ack(VERSION_READ, 0, &[0x01, 0x05, 0xD4])],
                _ => vec![answer.clone()],
            });
            assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
            assert_eq!(r.sent(), [(VERSION_READ, vec![]), (CODECS_READ, vec![0x01])]);
        }
    }

    #[test]
    fn a_refused_write_is_not_set_back() {
        let mut r = receiver(0xD4, 0x02, 1);
        assert_eq!(ask_on(Link::new(&mut r), CodecKind::Ldac), Asked::Nothing);
        assert_eq!(r.sent().len(), 3);
    }

    #[test]
    fn set_back_reads_first_and_writes_the_old_list_exactly() {
        let mut r = receiver(0xD4, 0x0E, 0);
        assert!(set_back_on(Link::new(&mut r), 0x0A));
        assert_eq!(r.sent(), [(VERSION_READ, vec![]), (CODECS_READ, vec![0x01]), (CODECS_WRITE, vec![0x01, 0x0A])]);
        // Already back, a receiver not known, no answer: nothing written
        let mut r = receiver(0xD4, 0x0A, 0);
        assert!(!set_back_on(Link::new(&mut r), 0x0A));
        assert_eq!(r.sent().len(), 2);
        let mut r = receiver(0x55, 0x0E, 0);
        assert!(!set_back_on(Link::new(&mut r), 0x0A));
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
        let mut r = Script::new(|_| Vec::new());
        assert!(!set_back_on(Link::new(&mut r), 0x0A));
        assert_eq!(r.sent(), [(VERSION_READ, vec![])]);
    }

    #[test]
    fn only_the_three_commands_are_ever_sent() {
        let mut r = receiver(0xD4, 0x00, 0);
        let _ = ask_on(Link::new(&mut r), CodecKind::Aptx);
        let _ = set_back_on(Link::new(&mut r), 0x08);
        assert_eq!(r.sent().len(), 6);
        assert!(r.sent().iter().all(|(c, _)| [VERSION_READ, CODECS_READ, CODECS_WRITE].contains(c)));
    }
}

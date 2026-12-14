//! EarFun earbuds offer either LDAC or the aptX family: EarFun's app has a
//! codec setting that chooses which, and the earbuds restart when it
//! changes. A profile that asks for one of those codecs sets it the same way
//! ([`super::CodecSwitch`]); earbuds that had another value get it back when
//! the codec did not come of it.
//!
//! The app speaks to the earbuds over their serial port service, which has
//! no service class of EarFun's own. A packet is `FF | version (04; 03 also
//! read) | flags (00: no checksum) | payload length | vendor (2 bytes) |
//! command (2 bytes) | payload`, big endian, the same header as in
//! [`super::vivo`]. EarFun's commands are under vendor 0x000A; a read has no
//! payload, a write carries the value. An answer is read from its command
//! with or without the top bit set; the value is the second payload byte.
//! The first one is a status, 0 in every answer seen: with the top bit set,
//! a first byte other than 0 is taken as a refusal. The earbuds answer with
//! version 03. Some frames come unasked (what plays, the playing state, a
//! list of the earbuds' hosts): the host lists hold part of each host's
//! address, so they are dropped as soon as they are cut out, before
//! anything logs or keeps them.
//!
//! The codec setting is read with 0x032F and written with 0x032E. Its values:
//! 0x00 stable connection (SBC and AAC), 0x01 aptX, 0x03 aptX Adaptive, 0x13
//! aptX Lossless, 0x08 LDAC. Which aptX variants each aptX value brings is our
//! assumption: 0x01 for aptX and aptX HD, 0x03 for aptX Adaptive. A value that
//! does not bring the codec is set back by the generic switch. BlueCaster has
//! no aptX Lossless: 0x13 is only read and set back.
//!
//! The earbuds have a restart command too. It is not sent for a codec change,
//! which is expected to restart them by itself; only right after a multipoint
//! write (below). The LE Audio switch is never written.
//!
//! EarFun's company id in a Device ID record is assumed, not seen: their
//! record may name the chip's maker instead. Then developer mode's "Always"
//! uses the protocol, and earbuds that name no maker get a probe
//! ([`super::probe`]): the firmware read (0x0309) alone, once, taken only
//! when its model code is one of EarFun's Qualcomm models (TW600, TW700,
//! TW800 and others); EarFun's own frame is never tried then. As the serial
//! port service is common, nothing is written to a device that does not
//! answer the read in EarFun's format.
//!
//! Noise control ([`CONTROL`]) reads the firmware string first: SoundPEATS'
//! earbuds answer that read in the same shape, and EarFun's other reads are
//! other settings of theirs, so a string with another maker's model code
//! (SoundPEATS' `S<n>`, or any code not of EarFun's form) ends it there. It
//! uses two settings on the same service. The
//! ambient sound setting (read 0x0315, written 0x0314): 00 off, 01 noise
//! cancelling, 02 transparency. The noise cancelling mode (read 0x033B,
//! written 0x033A): 02 strong, 03 balanced, 01 wind, and two adaptive ones,
//! 00 and 04, on the Air Pro 4, 4+ and 5. Other models use the same values
//! for other modes, so adaptive is offered only once the firmware string
//! names one of those models. Off, noise cancelling and transparency are
//! offered once the ambient setting is read with a value (one not known
//! shows no mode); adaptive (written as 04) once the noise cancelling mode
//! reads as one of its values too. Noise cancelling asked for from an
//! adaptive mode writes strong. A write is sent once and gets no answer;
//! the earbuds take up to about 3 seconds to change: the settings are read
//! back every second for up to 5 seconds, until they show the mode asked
//! for. A refusal has not been seen, so a mode is no longer offered only
//! once the earbuds refused it twice. The earbuds announce no change, not
//! even one made on them, so both settings are read again every 10
//! seconds, multipoint with every third of those reads. Battery levels are
//! not read: their scale is not known.
//!
//! Some models without Qualcomm's chip speak EarFun's own frame instead:
//! `EF | command (2 bytes) | length | payload | checksum | FE`, the checksum
//! the 8-bit sum of the length and the payload. It is tried only where the
//! earbuds' address is in the block EarFun was given ([`places`] then names
//! the serial port by its UUID), and only once nothing answers the first
//! reads: with its firmware read, never a write. Only the model whose noise
//! values are known (the Air Pro 4i) gets noise control that way: the mode
//! is read with 0x2080 and written with 0x2085 (01 off, 02 transparency, 03
//! noise cancelling), read back as above. Nothing else is read or written
//! in that frame.
//!
//! The channel is opened a while after the stream started, so the audio
//! link is up by then: opening it during the audio link's setup has made
//! the earbuds drop the connection.
//!
//! The earbuds may take a while to settle once connected: settings not read
//! yet are read again after growing pauses. The serial port is shared with
//! other makers' protocols, so once nothing answers in EarFun's format after
//! those pauses, the place is given up.
//!
//! Multipoint is read with 0x0326 (00 off, 01 on) after the noise settings,
//! and offered once it reads as one of those. It is written with 0x0327,
//! followed in the same send by the restart command (0x0308): the new value
//! takes effect only after a restart, so the earbuds drop their connections
//! and reconnect. The write is sent once; the new value shows once a read
//! after the restart (or a read-back, if the channel stays open) gives it.
//! Multipoint is read again with the noise settings every 30 seconds.
//!
//! The equalizer is offered only on the Air Pro 4, told by the model code
//! at the head of its firmware string (read with 0x0309 after multipoint):
//! the band layout of other models is not known. The earbuds keep no preset
//! and the equalizer cannot be read. EarFun's app presets are curves on the
//! app's side, so a preset writes its curve. Ten bands, 31.5 Hz to 16 kHz,
//! each written with vendor 0x001D command 0x0E01: the band count and the
//! band's number, a gain before the bands (-6 dB, as EarFun's app sends it),
//! the frequency, the gain and Q 0.7. The gain is one of the 21 positions
//! of the app's slider (-6 to +6 dB). Every band write is acknowledged
//! (0x0F81, 01); the gains show once all ten are, and the preset is the one
//! whose curve they equal. Until a write of this connection is
//! acknowledged, the gains are not known.
//!
//! While another app controls the earbuds, the mode is taken from the
//! earbuds' answers to that app's reads of both settings, and multipoint from
//! their answers to its multipoint reads. Noise cancelling shows as adaptive
//! only once the noise cancelling mode was read as one of the adaptive ones,
//! and the earbuds' answer to its firmware read named a model that has them.
//! Write answers carry no value and are passed over, as are the app's own
//! requests. The equalizer is not shown then: it cannot be read.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::{EqBand, EqStatus, NoiseMode};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 1] = [Place::Service(SERIAL_PORT)];

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch {
    codecs: &[CodecKind::Ldac, CodecKind::Aptx, CodecKind::AptxHd, CodecKind::AptxAdaptive],
    ask,
    set_back,
};

const START: u8 = 0xFF;
const VERSION: u8 = 0x04;
const VENDOR: u16 = 0x000A;
const ANSWER: u16 = 0x8000;
const CODEC_WRITE: u16 = 0x032E;
const CODEC_READ: u16 = 0x032F;

const STABLE: u8 = 0x00;
const APTX: u8 = 0x01;
const APTX_ADAPTIVE: u8 = 0x03;
const APTX_LOSSLESS: u8 = 0x13;
const LDAC: u8 = 0x08;

/// How long the answer to the read is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2000);
/// How long the earbuds are given to answer a write, or to restart for it
const WRITE_WAIT: Duration = Duration::from_secs(4);
/// Bytes kept while no packet fits (more: not EarFun's protocol)
const MAX_BUFFER: usize = 1024;
/// What the earbuds send about their hosts (part of each address, their
/// names), unasked or answered: never kept, never logged
const PRIVATE: [u16; 2] = [0x0358, 0x032C];

fn packet(command: u16, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(VENDOR.to_be_bytes());
    p.extend(command.to_be_bytes());
    p.extend(payload);
    p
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
            if !matches!(b[1], 0x03 | 0x04) || b[2] != 0x00 {
                self.buf.remove(0);
                continue;
            }
            let total = 8 + usize::from(b[3]);
            if b.len() < total {
                break;
            }
            let packet = Packet {
                vendor: u16::from_be_bytes([b[4], b[5]]),
                command: u16::from_be_bytes([b[6], b[7]]),
                payload: b[8..total].to_vec(),
            };
            // Lists of the earbuds' hosts: dropped before anything sees them
            if !(packet.vendor == VENDOR && PRIVATE.contains(&(packet.command & !ANSWER))) {
                out.push(packet);
            }
            self.buf.drain(..total);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// What an answer to `command` says
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reply {
    Value(u8),
    /// The top bit set and a status other than 0
    Refused(u8),
    /// No value in it
    Empty,
}

/// The packet as an answer to `command` (with or without the top bit)
fn reply(p: &Packet, command: u16) -> Option<Reply> {
    if p.vendor != VENDOR || p.command & !ANSWER != command {
        return None;
    }
    let acknowledged = p.command & ANSWER != 0;
    Some(match *p.payload.as_slice() {
        [status, ..] if acknowledged && status != 0x00 => Reply::Refused(status),
        [_, value, ..] => Reply::Value(value),
        _ => Reply::Empty,
    })
}

/// The codec setting's value that brings `codec`
fn value_for(codec: CodecKind) -> Option<u8> {
    match codec {
        CodecKind::Ldac => Some(LDAC),
        CodecKind::Aptx | CodecKind::AptxHd => Some(APTX),
        CodecKind::AptxAdaptive => Some(APTX_ADAPTIVE),
        _ => None,
    }
}

/// The values known; others are not written over (or back)
fn value_name(value: u8) -> Option<&'static str> {
    match value {
        STABLE => Some("stable connection"),
        APTX => Some("aptX"),
        APTX_ADAPTIVE => Some("aptX Adaptive"),
        APTX_LOSSLESS => Some("aptX Lossless"),
        LDAC => Some("LDAC"),
        _ => None,
    }
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// The control channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    packets: Packets,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "EarFun", &PLACES)?;
        Some(Link { channel, packets: Packets::default() })
    }

    fn send(&mut self, command: u16, payload: &[u8]) -> Result<(), Wait> {
        if self.channel.send(packet(command, payload)) { Ok(()) } else { Err(Wait::Closed) }
    }

    /// The first answer to `command` until `deadline`; other packets are
    /// passed over
    fn answer(&mut self, command: u16, deadline: Instant) -> Result<Reply, Wait> {
        loop {
            let data = match self.channel.receive(deadline) {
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
                tracing::debug!("EarFun: {others} other packets passed over");
            }
        }
    }

    /// The codec setting; None when not read as EarFun's earbuds answer
    fn read_codec(&mut self) -> Option<u8> {
        if self.send(CODEC_READ, &[]).is_err() {
            return None;
        }
        match self.answer(CODEC_READ, Instant::now() + ANSWER_TIMEOUT) {
            Ok(Reply::Value(v)) if value_name(v).is_some() => Some(v),
            Ok(Reply::Value(v)) => {
                tracing::info!("EarFun: codec setting {v:#04X} is not one known, left as it is");
                None
            }
            Ok(r) => {
                tracing::info!("EarFun: the codec setting was not read ({r:?})");
                None
            }
            Err(Wait::Timeout) => {
                tracing::info!("EarFun: no answer to the codec read");
                None
            }
            Err(Wait::Closed) => None,
        }
    }

    /// Writes the codec setting. True unless the earbuds refused it: they may
    /// restart for it (the channel closes) or answer it, and a new connection
    /// tells what they offer.
    fn write_codec(&mut self, value: u8) -> bool {
        let name = value_name(value).unwrap_or("not known");
        if self.send(CODEC_WRITE, &[value]).is_err() {
            tracing::info!("EarFun: the control channel closed at the write");
            return true;
        }
        let deadline = Instant::now() + WRITE_WAIT;
        let mut answered = false;
        loop {
            match self.answer(CODEC_WRITE, deadline) {
                Ok(Reply::Refused(status)) => {
                    tracing::warn!("EarFun: the earbuds refused codec setting {name} (status {status:#04X})");
                    return false;
                }
                // Answered: they may still restart
                Ok(_) => answered = true,
                Err(Wait::Closed) => {
                    tracing::info!("EarFun: codec setting {name} written, the earbuds restart");
                    return true;
                }
                Err(Wait::Timeout) => {
                    tracing::info!(
                        "EarFun: codec setting {name} written ({})",
                        if answered { "answered" } else { "no answer" }
                    );
                    return true;
                }
            }
        }
    }
}

/// Asks for the codec setting that brings `codec` ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    let Some(wanted) = value_for(codec) else { return Asked::Nothing };
    let Some(mut link) = Link::open(host, addr) else { return Asked::Nothing };
    let Some(value) = link.read_codec() else { return Asked::Nothing };
    let name = |v| value_name(v).unwrap_or("not known");
    tracing::info!("EarFun: codec setting is {}", name(value));
    if value == wanted {
        return Asked::AlreadySet;
    }
    if link.write_codec(wanted) { Asked::Written(u32::from(value)) } else { Asked::Nothing }
}

/// Sets the value read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let Some(before) = u8::try_from(before).ok().filter(|&b| value_name(b).is_some()) else { return false };
    let Some(mut link) = Link::open(host, addr) else { return false };
    let Some(value) = link.read_codec() else { return false };
    if value == before {
        return false;
    }
    link.write_codec(before)
}

/// Noise control while a stream runs ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

/// The serial port; named by its UUID where the address is in EarFun's own
/// block, which lets [`protocol`] try EarFun's own frame
fn places(_: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    match bt_host::parse_uuid(SERIAL_PORT) {
        Some(uuid) if earfun_address(addr) => vec![Place::Uuid(uuid)],
        _ => PLACES.to_vec(),
    }
}

/// The address is in the block EarFun was given (its first 28 bits)
fn earfun_address(addr: [u8; 6]) -> bool {
    addr[..3] == EARFUN_BLOCK[..3] && addr[3] & 0xF0 == EARFUN_BLOCK[3]
}

fn protocol(places: &[super::Place]) -> Box<dyn Protocol> {
    let own_address = matches!(places.first(), Some(Place::Uuid(_)));
    Box::new(Noise { own_frame_allowed: own_address, ..Noise::default() })
}

/// The first 28 bits of the addresses given to EarFun
const EARFUN_BLOCK: [u8; 4] = [0x70, 0x5A, 0x6F, 0x60];

/// EarFun's own frame, on models without Qualcomm's chip: `EF | command (2
/// bytes, big endian) | payload length | payload | checksum | FE`; the
/// checksum is the 8-bit sum of the length and the payload. A read carries
/// no payload and is answered with the same command and the value.
const OWN_START: u8 = 0xEF;
const OWN_END: u8 = 0xFE;
const OWN_FIRMWARE_READ: u16 = 0x1010;
const OWN_NOISE_READ: u16 = 0x2080;
const OWN_NOISE_WRITE: u16 = 0x2085;
/// The noise mode in EarFun's own frame, on the models in [`OWN_MODELS`]
const OWN_OFF: u8 = 0x01;
const OWN_AMBIENT: u8 = 0x02;
const OWN_ANC: u8 = 0x03;
/// The models whose own frame and noise values are known: the Air Pro 4i
const OWN_MODELS: [&str; 1] = ["TW230"];

fn own_packet(command: u16, payload: &[u8]) -> Vec<u8> {
    let len = payload.len() as u8;
    let mut p = vec![OWN_START];
    p.extend(command.to_be_bytes());
    p.push(len);
    p.extend(payload);
    p.push(payload.iter().fold(len, |sum, &b| sum.wrapping_add(b)));
    p.push(OWN_END);
    p
}

fn is_own(command: u16) -> bool {
    matches!(command, OWN_FIRMWARE_READ | OWN_NOISE_READ | OWN_NOISE_WRITE)
}

/// A read's frame, in the format of its command
fn read_frame(command: u16) -> Vec<u8> {
    if is_own(command) { own_packet(command, &[]) } else { packet(command, &[]) }
}

/// A packet of EarFun's own frame
#[derive(Debug, Clone, PartialEq, Eq)]
struct OwnPacket {
    command: u16,
    payload: Vec<u8>,
}

/// Cuts the bytes received into packets of EarFun's own frame: checked by
/// their end and checksum, as EF and FE also occur inside a payload
#[derive(Default)]
struct OwnPackets {
    buf: Vec<u8>,
}

impl OwnPackets {
    fn feed(&mut self, data: &[u8]) -> Vec<OwnPacket> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            let Some(start) = self.buf.iter().position(|&b| b == OWN_START) else {
                self.buf.clear();
                return out;
            };
            self.buf.drain(..start);
            let b = &self.buf;
            if b.len() < 6 {
                break;
            }
            let len = b[3];
            let total = usize::from(len) + 6;
            if b.len() < total {
                break;
            }
            let payload = &b[4..total - 2];
            let sum = payload.iter().fold(len, |sum, &x| sum.wrapping_add(x));
            if b[total - 1] != OWN_END || b[total - 2] != sum {
                self.buf.remove(0);
                continue;
            }
            out.push(OwnPacket { command: u16::from_be_bytes([b[1], b[2]]), payload: payload.to_vec() });
            self.buf.drain(..total);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

const AMBIENT_WRITE: u16 = 0x0314;
const AMBIENT_READ: u16 = 0x0315;
const ANC_WRITE: u16 = 0x033A;
const ANC_READ: u16 = 0x033B;
const MULTIPOINT_WRITE: u16 = 0x0327;
const MULTIPOINT_READ: u16 = 0x0326;
/// Sent only right after a multipoint write, which needs it
const RESTART: u16 = 0x0308;

/// The ambient sound setting
const AMBIENT_OFF: u8 = 0x00;
const AMBIENT_ANC: u8 = 0x01;
const AMBIENT_TRANSPARENCY: u8 = 0x02;
/// The noise cancelling mode: the two adaptive ones, and strong. Balanced
/// (03), wind (01) and the levels (05, 06) show as noise cancelling.
const ANC_EAR_ADAPTIVE: u8 = 0x00;
const ANC_STRONG: u8 = 0x02;
const ANC_ADAPTIVE: u8 = 0x04;
const ANC_LAST: u8 = 0x06;
/// The models whose noise cancelling modes 00 and 04 are the adaptive ones:
/// on others the same values mean other modes, so adaptive is offered only
/// once the firmware string named one of these
const ADAPTIVE_MODELS: [&str; 4] = ["TW600", "TW700", "TW700AI", "TW800"];

/// How long the answer to a read is waited for
const READ_WAIT: Duration = Duration::from_millis(1500);
/// How often a read is sent when no answer comes
const READ_TRIES: u8 = 2;
/// When the ambient setting's read went unanswered once every read went
/// out: the pauses before the reads are sent again, as the earbuds may take a while
/// to settle once connected. Then, if nothing of EarFun's answered, the
/// place counts as one where nothing answers.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From a write to its read-backs, until one shows the mode asked for: the
/// earbuds take up to about 3 seconds to change
const READ_BACKS: [Duration; 5] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(3),
    Duration::from_secs(4),
    Duration::from_secs(5),
];
/// Refusals before a mode is no longer offered: a refusal has not been seen,
/// and whether one is final is not known
const REFUSALS: usize = 2;
/// Between reads of the noise settings: the earbuds announce no change,
/// not even one made on them
const REFRESH: Duration = Duration::from_secs(10);
/// Multipoint is read with every third of them
const MULTIPOINT_EVERY: u8 = 3;
/// From a multipoint write to its read-back, should the channel outlast the
/// restart
const MULTIPOINT_BACK: Duration = Duration::from_secs(6);

fn is_adaptive(anc: Option<u8>) -> bool {
    matches!(anc, Some(ANC_EAR_ADAPTIVE | ANC_ADAPTIVE))
}

/// The firmware string, read once to tell the model
const FIRMWARE_READ: u16 = 0x0309;
/// The model code at the head of the Air Pro 4's firmware string: the one
/// model whose equalizer layout is known
const AIR_PRO_4: &str = "TW600";

/// The equalizer's frames: Qualcomm's vendor id, one write per band, each
/// acknowledged with a one-byte status (01: taken)
const EQ_VENDOR: u16 = 0x001D;
const EQ_WRITE: u16 = 0x0E01;
const EQ_ACK: u16 = 0x0F81;
const EQ_TAKEN: u8 = 0x01;
/// The band count in the high nibble of each band's first byte
const EQ_HEAD: u8 = 0xA0;
/// Gain before the bands, -6 dB in 1/60 dB, as EarFun's app sends it
const EQ_MASTER: i16 = -360;
/// Q 0.7 in 1/4096, on every band
const EQ_Q: u16 = 0x0B33;
const EQ_BANDS: usize = 10;
/// Band frequencies; the first is 31.5 Hz, shown as 31
const EQ_HZ: [u32; EQ_BANDS] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
/// Band frequencies as written, in 1/3 Hz (31.5 Hz cut to 94)
const EQ_WIRE_HZ: [u16; EQ_BANDS] = [94, 189, 375, 750, 1500, 3000, 6000, 12000, 24000, 48000];
/// The gains of the app's 21 slider positions, -10 to +10, in tenths of a
/// dB: 0.5 dB steps near 0, wider at the ends
const EQ_STEPS: [i16; 21] = [-60, -50, -40, -35, -30, -25, -20, -15, -10, -5, 0, 5, 10, 15, 20, 25, 30, 35, 40, 50, 60];
/// How long the band writes' acknowledgements are waited for
const EQ_ACK_WAIT: Duration = Duration::from_secs(3);

/// EarFun's app presets: only curves on the app's side (the earbuds hold no
/// preset), as slider positions from 31.5 Hz up
const EQ_PRESETS: [(&str, [i8; EQ_BANDS]); 30] = [
    ("Default", [0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    ("Rock", [4, 5, 2, 0, 0, 1, 2, 3, 3, 2]),
    ("Pop", [3, 4, 0, 0, 0, 0, 2, 3, 3, 3]),
    ("Country", [0, 1, 0, 0, 1, 0, 0, 2, 1, 2]),
    ("R&B", [2, 3, 1, 0, 0, 0, 1, 2, 0, 1]),
    ("Classical", [-3, -2, -1, 1, 1, 0, 1, 1, 2, 3]),
    ("Jazz", [0, 0, 0, 1, 1, 0, 1, 2, 1, 2]),
    ("Electronic", [1, 2, 0, 0, 2, 0, 2, 4, 6, 4]),
    ("Dance", [0, 4, 0, 0, 2, 0, 2, 4, 1, 0]),
    ("Hip-Hop", [2, 4, 0, 0, 3, 2, 1, 7, 0, 0]),
    ("Metal", [0, 2, 0, 2, 3, 0, 2, 4, 6, 7]),
    ("Blues", [0, 0, 0, 1, 2, 0, 1, 3, 1, 2]),
    ("Soul", [3, 3, 1, 0, 0, 0, 1, 2, 2, 2]),
    ("Hits", [2, 4, 1, -1, 0, 3, 1, 3, 0, 0]),
    ("Latin", [3, 3, 0, 0, 0, 3, 0, 2, 0, 2]),
    ("Natural", [-5, -4, -2, 0, -1, -1, 0, -1, 0, 0]),
    ("Vocal Enhancement", [0, 0, 0, 1, 4, 5, 4, 2, 0, 0]),
    ("Vocal Attenuation", [0, 0, 0, -1, -4, -5, -4, -2, 0, 0]),
    ("Bass Boost 1", [2, 3, 0, 0, 0, 0, 0, 0, 0, 0]),
    ("Bass Boost 2", [3, 6, 0, 0, 0, 0, 0, 0, 0, 0]),
    ("Bass Boost 3", [4, 9, 0, 0, 0, 0, 0, 0, 0, 0]),
    ("Bass Reducer 1", [-4, -3, -2, 0, 0, 0, 0, 0, 0, 0]),
    ("Bass Reducer 2", [-8, -6, -3, 0, 0, 0, 0, 0, 0, 0]),
    ("Bass Reducer 3", [-10, -10, -6, 0, 0, 0, 0, 0, 0, 0]),
    ("Treble Boost 1", [0, 0, 0, 0, 0, 0, 0, 2, 3, 3]),
    ("Treble Boost 2", [0, 0, 0, 0, 0, 0, 0, 3, 6, 6]),
    ("Treble Boost 3", [0, 0, 0, 0, 0, 0, 0, 6, 10, 10]),
    ("Treble Reducer 1", [0, 0, 0, 0, 0, 0, 0, -2, -3, -3]),
    ("Treble Reducer 2", [0, 0, 0, 0, 0, 0, 0, -3, -6, -6]),
    ("Treble Reducer 3", [0, 0, 0, 0, 0, 0, 0, -6, -10, -10]),
];

type Gains = [i16; EQ_BANDS];

/// A preset's gains, tenths of a dB
fn preset_gains(i: usize) -> Option<Gains> {
    let (_, positions) = EQ_PRESETS.get(i)?;
    Some(positions.map(|p| EQ_STEPS[(i16::from(p) + 10).clamp(0, 20) as usize]))
}

/// The slider step nearest to `tenths`; the one nearer 0 on a tie
fn nearest_step(tenths: i16) -> i16 {
    EQ_STEPS.iter().copied().min_by_key(|&s| ((s - tenths).abs(), s.abs())).unwrap_or(0)
}

/// One band's write: `band` from 0, `tenths` one of [`EQ_STEPS`]
fn eq_frame(band: usize, tenths: i16) -> Vec<u8> {
    let mut payload = vec![EQ_HEAD | (band as u8 + 1)];
    payload.extend(EQ_MASTER.to_be_bytes());
    payload.extend(EQ_WIRE_HZ[band].to_be_bytes());
    payload.extend((tenths * 6).to_be_bytes());
    payload.extend(EQ_Q.to_be_bytes());
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(EQ_VENDOR.to_be_bytes());
    p.extend(EQ_WRITE.to_be_bytes());
    p.extend(payload);
    p
}

/// The model code at the head of a firmware string's hardware part
/// (`TW600-3091_20250919_v0.4.1`: TW600); a status byte before it is
/// passed over
fn model_code(payload: &[u8]) -> Option<String> {
    let text = payload.iter().position(u8::is_ascii_alphanumeric).map(|i| &payload[i..])?;
    let text = std::str::from_utf8(text).ok()?;
    let code = text.split(['_', '-']).next()?;
    (!code.is_empty() && code.len() <= 16 && code.bytes().all(|b| b.is_ascii_alphanumeric())).then(|| code.to_owned())
}

/// The model code in an answer to the firmware read; none when refused
fn firmware_model(p: &Packet) -> Option<String> {
    let refused = p.command & ANSWER != 0 && p.payload.first() != Some(&0x00);
    if refused { None } else { model_code(&p.payload) }
}

/// The model codes of EarFun's earbuds on Qualcomm's chip, as their firmware
/// string starts (followed by `-`, `_` or nothing)
const QUALCOMM_CODES: [&str; 12] = [
    "TW600",
    "TW700AI",
    "TW700",
    "TW800",
    "TW500_3072",
    "TW500",
    "TW400",
    "TWA01",
    "TW201",
    "ATVEL_TW201",
    "TW101S",
    "HP1000",
];

/// What an answer to the firmware read says of the earbuds' maker
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Firmware {
    /// A string of the shape `<model>_<yyyymmdd>_v<x.y.z>` with one of
    /// [`QUALCOMM_CODES`]
    Known,
    /// That shape, with another code of EarFun's form (`TW...`)
    EarFunsForm,
    /// That shape, with a code that is not EarFun's (SoundPEATS' earbuds
    /// answer the same read in the same shape)
    Another,
    /// Refused, or a string not of that shape
    NoCode,
}

fn firmware_of(p: &Packet) -> Firmware {
    let refused = p.command & ANSWER != 0 && p.payload.first().is_some_and(|&s| s != 0x00);
    let text = p.payload.strip_prefix(&[0x00]).unwrap_or(&p.payload);
    let Some(code) = super::soundpeats::model_code(text).filter(|_| !refused) else { return Firmware::NoCode };
    let known = QUALCOMM_CODES
        .iter()
        .any(|k| code.strip_prefix(k).is_some_and(|rest| rest.is_empty() || rest.starts_with(['-', '_'])));
    match super::soundpeats::maker_of(code) {
        _ if known => Firmware::Known,
        super::soundpeats::Maker::EarFun => Firmware::EarFunsForm,
        _ => Firmware::Another,
    }
}

/// A band write waiting for its acknowledgements
struct EqWrite {
    gains: Gains,
    acks: usize,
    until: Instant,
}

/// Noise control's state on one channel
#[derive(Default)]
struct Noise {
    packets: Packets,
    /// Reads still to send, one at a time
    reads: VecDeque<u16>,
    /// The read sent: its command, when, and how often
    pending: Option<(u16, Instant, u8)>,
    /// The ambient setting once read as one of its values: noise control
    /// is offered
    offered: bool,
    ambient: Option<u8>,
    /// The noise cancelling mode once read as one of its values: adaptive
    /// is offered on the models that have it
    adaptive: bool,
    anc: Option<u8>,
    /// The firmware string named one of [`ADAPTIVE_MODELS`]
    adaptive_model: bool,
    /// Modes the earbuds refused, once per refusal ([`REFUSALS`])
    refused: Vec<NoiseMode>,
    /// The mode written last, until an answer or its read-back
    asked: Option<NoiseMode>,
    /// A write's next read-back; the write's time and the read-backs made
    read_back: Option<Instant>,
    backs: Option<(Instant, usize)>,
    refresh: Option<Instant>,
    /// Something of EarFun's answered on this channel
    answered: bool,
    /// The ambient setting's read was answered, whatever it said
    ambient_answered: bool,
    /// The firmware read was answered
    firmware: bool,
    /// The pauses taken while the noise settings were not read
    /// ([`SETTLE_AGAIN`]), and the end of the one running
    rounds: u8,
    wake: Option<Instant>,
    /// Nothing of EarFun's answered through every pause: nothing more is
    /// sent here
    wrong_place: bool,
    /// Another app's traffic is watched: nothing is sent
    watching: bool,
    /// Multipoint once read as on or off
    multipoint: Option<bool>,
    /// Multipoint written, until its read-back: not written again meanwhile
    multipoint_asked: Option<bool>,
    multipoint_back: Option<Instant>,
    /// The firmware string named a model whose equalizer is known: it is
    /// offered
    eq: bool,
    /// The gains in force: known only once a write of this channel was
    /// taken, as the equalizer cannot be read
    eq_gains: Option<Gains>,
    eq_write: Option<EqWrite>,
    /// Asked for while a write waits: sent once it ends
    eq_next: Option<Gains>,
    /// The address is in EarFun's own block: EarFun's own frame may be
    /// tried once nothing answers the first reads
    own_frame_allowed: bool,
    /// Its firmware read was sent: its packets are looked for
    own_probe: bool,
    own_packets: OwnPackets,
    /// The earbuds answered it with a model whose noise values are known:
    /// every read and write goes in that frame
    own_frame: bool,
    /// Reads of the settings made, for multipoint's ([`MULTIPOINT_EVERY`])
    refreshes: u8,
    /// Only the firmware read tells whether the earbuds are EarFun's
    /// ([`Protocol::probe`]): sent alone and once, and nothing else is
    /// sent unless it names a model of [`QUALCOMM_CODES`]
    probing: bool,
    /// While probing: the firmware string named one
    identified: bool,
}

impl Noise {
    fn queue(&mut self, command: u16) {
        if !self.wrong_place && self.pending.is_none_or(|(c, ..)| c != command) && !self.reads.contains(&command) {
            self.reads.push_back(command);
        }
    }

    /// Every read went out and the ambient setting's got no answer: it, and
    /// whatever else was not read, is read again after a pause. Once the
    /// pauses ran out with nothing of EarFun's answered, the session moves
    /// on to the next place.
    fn settle(&mut self, now: Instant) {
        if self.ambient_answered
            || (self.probing && !self.identified)
            || self.wrong_place
            || self.watching
            || self.wake.is_some()
            || self.pending.is_some()
            || !self.reads.is_empty()
        {
            return;
        }
        // Nothing answered the first reads: EarFun's own frame is tried once,
        // with its firmware read, where the address is EarFun's
        if self.own_frame_allowed && !self.own_probe && !self.answered {
            tracing::info!("EarFun: no answer yet, trying EarFun's own frame");
            self.own_probe = true;
            self.reads.push_back(OWN_FIRMWARE_READ);
        }
        match SETTLE_AGAIN.get(usize::from(self.rounds)) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("EarFun: no answer to the ambient read yet, reading again in {} s", pause.as_secs());
                self.wake = Some(now + pause);
            }
            None if !self.answered => {
                tracing::info!("EarFun: no answer in EarFun's format, no noise control here");
                self.wrong_place = true;
                self.read_back = None;
                self.backs = None;
                self.refresh = None;
            }
            None => {}
        }
    }

    /// Not EarFun's earbuds, or no answer to the probe: nothing more is sent
    /// on this channel, and the session moves on to the next place
    fn give_up(&mut self, why: &str) {
        tracing::info!("EarFun: {why}, no noise control here");
        self.wrong_place = true;
        self.reads.clear();
        self.pending = None;
        self.wake = None;
        self.read_back = None;
        self.backs = None;
        self.refresh = None;
    }

    /// The reads of what is not known yet, after a pause
    fn read_again(&mut self) {
        if !self.own_frame && !self.firmware {
            self.queue(FIRMWARE_READ);
        }
        self.read_all();
        if self.own_frame {
            return;
        }
        if self.multipoint.is_none() {
            self.queue(MULTIPOINT_READ);
        }
    }

    /// A write's read-back that is due, and the next one ([`READ_BACKS`])
    fn backs_due(&mut self, now: Instant) {
        if self.read_back.is_some_and(|t| t <= now) {
            self.backs = self.backs.map(|(at, made)| (at, made + 1));
            self.read_back = self.backs.and_then(|(at, made)| READ_BACKS.get(made).map(|&d| at + d));
            self.read_all();
        }
    }

    /// Adaptive is offered: read as a mode, on a model that has it
    fn has_adaptive(&self) -> bool {
        self.adaptive && self.adaptive_model
    }

    fn take_model(&mut self, model: Option<&str>) {
        if !self.adaptive_model && model.is_some_and(|m| ADAPTIVE_MODELS.contains(&m)) {
            tracing::info!("EarFun: a model with adaptive noise cancelling");
            self.adaptive_model = true;
        }
    }

    /// Sends the next read unless one is waiting for its answer
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.pending.is_none()
            && let Some(command) = self.reads.pop_front()
        {
            out.send(read_frame(command));
            self.pending = Some((command, now, 1));
        }
    }

    fn read_all(&mut self) {
        if self.own_frame {
            self.queue(OWN_NOISE_READ);
            return;
        }
        self.queue(AMBIENT_READ);
        if self.adaptive || !self.offered {
            self.queue(ANC_READ);
        }
    }

    fn mode(&self) -> Option<NoiseMode> {
        match self.ambient? {
            AMBIENT_OFF => Some(NoiseMode::Off),
            AMBIENT_TRANSPARENCY => Some(NoiseMode::Transparency),
            _ if self.adaptive_model && is_adaptive(self.anc) => Some(NoiseMode::Adaptive),
            _ => Some(NoiseMode::NoiseCancellation),
        }
    }

    fn modes(&self) -> Vec<NoiseMode> {
        if !self.offered {
            return Vec::new();
        }
        let mut modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        if self.has_adaptive() {
            modes.push(NoiseMode::Adaptive);
        }
        modes.retain(|m| self.refused.iter().filter(|r| *r == m).count() < REFUSALS);
        modes
    }

    fn show(&self, out: &mut Out) {
        let modes = self.modes();
        out.status.noise = if modes.is_empty() { None } else { self.mode() };
        out.status.noise_modes = modes;
        out.status.multipoint = self.multipoint;
        out.status.eq = self.eq.then(|| {
            let gains = self.eq_gains.map(|g| g.to_vec()).unwrap_or_default();
            EqStatus {
                presets: EQ_PRESETS.iter().map(|(name, _)| (*name).to_owned()).collect(),
                // The preset whose curve is in force
                preset: self
                    .eq_gains
                    .and_then(|g| (0..EQ_PRESETS.len()).find(|&i| preset_gains(i) == Some(g)))
                    .map(|i| i as u32),
                bands: EQ_HZ.iter().map(|&hz| EqBand { hz, min: -60, max: 60, step: 5 }).collect(),
                gains,
            }
        });
    }

    /// Writes all bands, one frame each; the gains show once every frame
    /// was taken
    fn write_eq(&mut self, gains: Gains, now: Instant, out: &mut Out) {
        if self.eq_write.is_some() {
            self.eq_next = Some(gains);
            return;
        }
        for (band, &g) in gains.iter().enumerate() {
            out.send(eq_frame(band, g));
        }
        self.eq_write = Some(EqWrite { gains, acks: 0, until: now + EQ_ACK_WAIT });
    }

    /// A band write's acknowledgement
    fn eq_acked(&mut self, payload: &[u8], now: Instant, out: &mut Out) {
        let Some(w) = self.eq_write.as_mut() else { return };
        if payload != [EQ_TAKEN] {
            tracing::warn!("EarFun: the earbuds refused an equalizer band ({payload:02X?})");
            self.eq_ended(None, now, out);
            return;
        }
        w.acks += 1;
        if w.acks == EQ_BANDS {
            let gains = w.gains;
            tracing::info!("EarFun: equalizer written");
            self.eq_ended(Some(gains), now, out);
        }
    }

    /// The write ended: confirmed with `gains`, or not (the bands in force
    /// are then not known)
    fn eq_ended(&mut self, gains: Option<Gains>, now: Instant, out: &mut Out) {
        self.eq_write = None;
        self.eq_gains = gains;
        if let Some(next) = self.eq_next.take() {
            self.write_eq(next, now, out);
        }
    }

    /// Multipoint as an answer to its read gives it
    fn take_multipoint(&mut self, r: Reply) {
        match r {
            Reply::Value(v @ 0..=1) => {
                let on = v == 1;
                if self.multipoint != Some(on) {
                    tracing::info!("EarFun: multipoint {}", if on { "on" } else { "off" });
                }
                self.multipoint = Some(on);
                if self.multipoint_asked == Some(on) {
                    // Confirmed: no read-back
                    self.multipoint_asked = None;
                    self.multipoint_back = None;
                }
            }
            r => tracing::info!("EarFun: {MULTIPOINT_READ:#06X} answered {r:?}"),
        }
    }

    /// The writes of the settings that bring `mode`, each once: never sent
    /// again
    fn write_mode(&self, mode: NoiseMode, out: &mut Out) {
        let mut writes = Vec::new();
        match mode {
            NoiseMode::Off => writes.push((AMBIENT_WRITE, AMBIENT_OFF)),
            NoiseMode::Transparency => writes.push((AMBIENT_WRITE, AMBIENT_TRANSPARENCY)),
            NoiseMode::NoiseCancellation | NoiseMode::Adaptive => {
                if self.ambient != Some(AMBIENT_ANC) {
                    writes.push((AMBIENT_WRITE, AMBIENT_ANC));
                }
                let adaptive = mode == NoiseMode::Adaptive;
                if self.has_adaptive() && is_adaptive(self.anc) != adaptive {
                    writes.push((ANC_WRITE, if adaptive { ANC_ADAPTIVE } else { ANC_STRONG }));
                }
            }
        }
        for (command, value) in writes {
            out.send(packet(command, &[value]));
        }
    }

    /// A packet of EarFun's own frame
    fn take_own(&mut self, p: &OwnPacket, now: Instant) {
        if self.pending.is_some_and(|(c, ..)| c == p.command) {
            self.pending = None;
        }
        let before = self.mode();
        match p.command {
            OWN_FIRMWARE_READ if !self.own_frame => {
                let model = model_code(&p.payload);
                match model.as_deref() {
                    Some(m) if OWN_MODELS.contains(&m) && !self.answered => {
                        tracing::info!("EarFun: model {m}, in EarFun's own frame");
                        self.own_frame = true;
                        self.answered = true;
                        self.reads.clear();
                        self.wake = None;
                        self.read_all();
                    }
                    m => tracing::info!(
                        "EarFun: EarFun's own frame, model {}; its noise values are not known",
                        m.unwrap_or("not known")
                    ),
                }
                return;
            }
            OWN_NOISE_READ if self.own_frame => {
                self.ambient_answered = true;
                if !self.offered {
                    tracing::info!("EarFun: noise control found");
                }
                self.offered = true;
                self.ambient = match *p.payload.as_slice() {
                    [OWN_OFF] => Some(AMBIENT_OFF),
                    [OWN_AMBIENT] => Some(AMBIENT_TRANSPARENCY),
                    [OWN_ANC] => Some(AMBIENT_ANC),
                    _ => {
                        tracing::info!("EarFun: noise mode of {} bytes not one known", p.payload.len());
                        None
                    }
                };
            }
            // Whatever comes back for a write tells nothing: read it back
            OWN_NOISE_WRITE if self.own_frame => self.read_back = Some(now),
            _ => return,
        }
        self.confirm(before);
    }

    /// The mode changed from `before`: logged, and a write asked for it ends
    fn confirm(&mut self, before: Option<NoiseMode>) {
        let after = self.mode();
        if after != before && self.offered {
            tracing::info!("EarFun: noise mode {after:?}");
            if after.is_some() && after == self.asked {
                // Confirmed: no further read-back
                self.asked = None;
                self.read_back = None;
                self.backs = None;
            }
        }
    }

    fn take(&mut self, p: &Packet, now: Instant, out: &mut Out) {
        if p.vendor == EQ_VENDOR && p.command == EQ_ACK {
            self.eq_acked(&p.payload, now, out);
            return;
        }
        if p.vendor != VENDOR {
            return;
        }
        let command = p.command & !ANSWER;
        if self.pending.is_some_and(|(c, ..)| c == command) {
            self.pending = None;
        }
        if !self.answered
            && [AMBIENT_READ, AMBIENT_WRITE, ANC_READ, ANC_WRITE, MULTIPOINT_READ, MULTIPOINT_WRITE, FIRMWARE_READ]
                .contains(&command)
        {
            self.answered = true;
        }
        if command == AMBIENT_READ {
            self.ambient_answered = true;
        }
        if command == FIRMWARE_READ {
            self.firmware = true;
            match firmware_of(p) {
                Firmware::Known => {}
                Firmware::Another => return self.give_up("the firmware string names another maker's earbuds"),
                _ if self.probing => return self.give_up("the firmware string names no model of EarFun's"),
                _ => {}
            }
            if self.probing && !self.identified {
                self.identified = true;
                self.read_all();
                self.queue(MULTIPOINT_READ);
                self.refresh = Some(now + REFRESH);
            }
            let model = firmware_model(p);
            tracing::info!("EarFun: model {}", model.as_deref().unwrap_or("not known"));
            self.take_model(model.as_deref());
            if model.as_deref() == Some(AIR_PRO_4) && !self.eq {
                tracing::info!("EarFun: equalizer found");
                self.eq = true;
            }
            return;
        }
        let Some(r) = reply(p, command) else { return };
        let before = self.mode();
        match (command, r) {
            (AMBIENT_READ, Reply::Value(v)) if v <= AMBIENT_TRANSPARENCY => {
                if !self.offered {
                    tracing::info!("EarFun: noise control found");
                }
                self.offered = true;
                self.ambient = Some(v);
            }
            (ANC_READ, Reply::Value(v)) if v <= ANC_LAST => {
                self.adaptive = true;
                self.anc = Some(v);
            }
            // Read, with a value not known: the modes are offered, none
            // shown as in force
            (AMBIENT_READ, Reply::Value(v)) => {
                tracing::info!("EarFun: ambient setting {v:#04X} is not one known");
                if !self.offered {
                    tracing::info!("EarFun: noise control found");
                }
                self.offered = true;
                self.ambient = None;
            }
            (AMBIENT_READ | ANC_READ, r) => {
                tracing::info!("EarFun: {command:#06X} answered {r:?}");
                if command == AMBIENT_READ {
                    self.ambient = None;
                }
            }
            (AMBIENT_WRITE | ANC_WRITE, Reply::Refused(status)) => {
                tracing::warn!("EarFun: the earbuds refused {:?} (status {status:#04X})", self.asked);
                if let Some(m) = self.asked.take() {
                    self.refused.push(m);
                    if self.refused.iter().filter(|&&r| r == m).count() == REFUSALS {
                        tracing::info!("EarFun: {m:?} refused {REFUSALS} times, no longer offered");
                    }
                }
                self.read_back = Some(now);
            }
            // Answered: read it back now
            (AMBIENT_WRITE | ANC_WRITE, _) => self.read_back = Some(now),
            (MULTIPOINT_READ, r) => self.take_multipoint(r),
            (MULTIPOINT_WRITE, Reply::Refused(status)) => {
                tracing::warn!("EarFun: the earbuds refused the multipoint write (status {status:#04X})");
                self.multipoint_back = Some(now);
            }
            // Answered: the restart follows
            _ => {}
        }
        self.confirm(before);
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "EarFun"
    }

    fn start(&mut self, out: &mut Out) {
        let now = Instant::now();
        // The firmware string first: it tells the model (and with it whether
        // the equalizer is known), and whose earbuds these are: SoundPEATS'
        // answer the same read in the same shape, and EarFun's other reads
        // are other settings of theirs
        self.queue(FIRMWARE_READ);
        if !self.probing {
            self.read_all();
            self.queue(MULTIPOINT_READ);
            self.refresh = Some(now + REFRESH);
        }
        self.pump(now, out);
        self.show(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for p in self.packets.feed(data) {
            self.take(&p, now, out);
        }
        if self.own_probe {
            for p in self.own_packets.feed(data) {
                self.take_own(&p, now);
            }
        }
        self.backs_due(now);
        self.settle(now);
        self.pump(now, out);
        self.show(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !self.modes().contains(&mode) {
            return;
        }
        if self.mode() == Some(mode) {
            tracing::info!("EarFun: {mode:?} in force already");
            return;
        }
        if self.own_frame {
            let value = match mode {
                NoiseMode::Off => OWN_OFF,
                NoiseMode::Transparency => OWN_AMBIENT,
                NoiseMode::NoiseCancellation | NoiseMode::Adaptive => OWN_ANC,
            };
            // Once: never sent again
            out.send(own_packet(OWN_NOISE_WRITE, &[value]));
        } else {
            self.write_mode(mode, out);
        }
        self.asked = Some(mode);
        let now = Instant::now();
        self.read_back = Some(now + READ_BACKS[0]);
        self.backs = Some((now, 0));
    }

    /// Writes multipoint and restarts the earbuds, which it needs; once only
    /// until read back
    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if self.multipoint.is_none() || self.multipoint_asked.is_some() || self.own_frame {
            return;
        }
        if self.multipoint == Some(on) {
            tracing::info!("EarFun: multipoint {} already", if on { "on" } else { "off" });
            return;
        }
        let mut frame = packet(MULTIPOINT_WRITE, &[u8::from(on)]);
        frame.extend(packet(RESTART, &[]));
        out.send(frame);
        tracing::info!("EarFun: multipoint written, the earbuds restart");
        self.multipoint_asked = Some(on);
        self.multipoint_back = Some(Instant::now() + MULTIPOINT_BACK);
    }
    /// Writes the preset's curve: the earbuds hold no preset of their own
    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if !self.eq {
            return;
        }
        let Some(gains) = preset_gains(preset) else { return };
        tracing::info!("EarFun: equalizer preset {preset} written");
        self.write_eq(gains, Instant::now(), out);
        self.show(out);
    }

    /// Each gain goes to the nearest slider position of EarFun's app
    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        if !self.eq {
            return;
        }
        let Ok(gains) = <Gains>::try_from(gains) else { return };
        self.write_eq(gains.map(nearest_step), Instant::now(), out);
        self.show(out);
    }

    /// Only the earbuds' answers to reads tell the mode: a request, or a
    /// write's answer, does not
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        self.watching = true;
        for p in self.packets.feed(data) {
            let command = p.command & !ANSWER;
            match (command, reply(&p, command)) {
                // The model tells whether a mode read means adaptive
                (FIRMWARE_READ, Some(_)) => self.take_model(firmware_model(&p).as_deref()),
                (AMBIENT_READ, Some(Reply::Value(v))) if v <= AMBIENT_TRANSPARENCY => self.ambient = Some(v),
                (ANC_READ, Some(Reply::Value(v))) if v <= ANC_LAST => self.anc = Some(v),
                (MULTIPOINT_READ, Some(Reply::Value(v @ 0..=1))) => self.multipoint = Some(v == 1),
                // Refused, empty, unknown values, other commands
                _ => {}
            }
        }
        out.status.noise = self.mode();
        out.status.multipoint = self.multipoint;
    }

    /// Nothing answered in EarFun's format through every pause, or the
    /// firmware string named another maker's earbuds
    fn wrong_place(&self) -> bool {
        self.wrong_place && !self.watching
    }

    /// The firmware read alone, once (1.5 s); never EarFun's own frame
    fn probe(&mut self) {
        self.probing = true;
        self.own_frame_allowed = false;
    }

    fn identified(&self) -> bool {
        self.identified
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.pending.map(|(_, at, _)| at + READ_WAIT),
            self.wake,
            self.read_back,
            self.multipoint_back,
            self.refresh,
            self.eq_write.as_ref().map(|w| w.until),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((command, at, tries)) = self.pending
            && at + READ_WAIT <= now
        {
            let probe_only = self.probing && !self.identified;
            if tries < READ_TRIES && !probe_only {
                out.send(read_frame(command));
                self.pending = Some((command, now, tries + 1));
            } else if probe_only {
                self.give_up("no answer to the firmware read");
            } else {
                tracing::info!("EarFun: no answer to {command:#06X}");
                self.pending = None;
            }
        }
        if self.wake.is_some_and(|t| t <= now) {
            // The pause after a round without an ambient answer
            self.wake = None;
            self.read_again();
        }
        self.backs_due(now);
        if self.multipoint_back.is_some_and(|t| t <= now) {
            // Read back; a new write may follow, whatever it gives
            self.multipoint_back = None;
            self.multipoint_asked = None;
            self.queue(MULTIPOINT_READ);
        }
        if self.refresh.is_some_and(|t| t <= now) {
            self.refresh = Some(now + REFRESH);
            // Until something of EarFun's answers, the pauses above read
            if self.answered {
                self.read_all();
                self.refreshes = self.refreshes.wrapping_add(1);
                if !self.own_frame && self.refreshes.is_multiple_of(MULTIPOINT_EVERY) {
                    self.queue(MULTIPOINT_READ);
                }
            }
        }
        if let Some(w) = self.eq_write.as_ref().filter(|w| w.until <= now) {
            tracing::info!("EarFun: {} of {EQ_BANDS} equalizer bands acknowledged", w.acks);
            self.eq_ended(None, now, out);
        }
        self.settle(now);
        self.pump(now, out);
        self.show(out);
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
    fn codec_packets() {
        assert_eq!(packet(CODEC_READ, &[]), hex("FF 04 00 00 00 0A 03 2F"));
        assert_eq!(packet(CODEC_WRITE, &[LDAC]), hex("FF 04 00 01 00 0A 03 2E 08"));
        assert_eq!(packet(CODEC_WRITE, &[APTX_ADAPTIVE]), hex("FF 04 00 01 00 0A 03 2E 03"));
    }

    #[test]
    fn answers_with_or_without_the_top_bit() {
        // With the top bit and a status byte
        let p = one(&hex("FF 04 00 02 00 0A 83 2F 00 08"));
        assert_eq!(reply(&p, CODEC_READ), Some(Reply::Value(LDAC)));
        // Without the top bit; the first byte is passed over
        let p = one(&hex("FF 03 00 02 00 0A 03 2F 05 01"));
        assert_eq!(reply(&p, CODEC_READ), Some(Reply::Value(APTX)));
        // Longer than needed
        let p = one(&hex("FF 04 00 03 00 0A 83 2F 00 03 00"));
        assert_eq!(reply(&p, CODEC_READ), Some(Reply::Value(APTX_ADAPTIVE)));
        // A refusal, a status alone, an empty answer
        assert_eq!(reply(&one(&hex("FF 04 00 01 00 0A 83 2E 01")), CODEC_WRITE), Some(Reply::Refused(1)));
        assert_eq!(reply(&one(&hex("FF 04 00 01 00 0A 83 2E 00")), CODEC_WRITE), Some(Reply::Empty));
        assert_eq!(reply(&one(&hex("FF 04 00 00 00 0A 83 2F")), CODEC_READ), Some(Reply::Empty));
        // Another command, another vendor
        assert_eq!(reply(&one(&hex("FF 04 00 02 00 0A 83 26 00 01")), CODEC_READ), None);
        assert_eq!(reply(&one(&hex("FF 04 00 02 00 1D 83 2F 00 08")), CODEC_READ), None);
    }

    #[test]
    fn packets_in_pieces_together_and_among_noise() {
        let mut stream = hex("FF 04 00 02 00 0A 83 26 00 00");
        stream.extend(hex("FF 04 00 02 00 0A 83 2F 00 08"));
        let mut packets = Packets::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(packets.feed(piece));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(reply(&got[1], CODEC_READ), Some(Reply::Value(LDAC)));
        // Bytes of another protocol, a stray FF, a flags byte not 00
        let mut noisy = hex("41 54 0D 0A FF FF 05 00 FF 04 02 00 00 0A");
        noisy.extend(hex("FF 04 00 02 00 0A 83 2F 00 01"));
        let got = Packets::default().feed(&noisy);
        assert_eq!(got.iter().filter_map(|p| reply(p, CODEC_READ)).collect::<Vec<_>>(), [Reply::Value(APTX)]);
        // Text that never makes a packet is not kept
        let mut p = Packets::default();
        assert!(p.feed(&[b'x'; 2000]).is_empty());
        assert!(p.buf.is_empty());
    }

    #[test]
    fn values_for_codecs() {
        assert_eq!(value_for(CodecKind::Ldac), Some(LDAC));
        assert_eq!(value_for(CodecKind::Aptx), Some(APTX));
        assert_eq!(value_for(CodecKind::AptxHd), Some(APTX));
        assert_eq!(value_for(CodecKind::AptxAdaptive), Some(APTX_ADAPTIVE));
        assert_eq!(value_for(CodecKind::Aac), None);
        for &k in SWITCH.codecs {
            assert!(value_for(k).is_some(), "{k:?}");
        }
        assert_eq!(value_name(APTX_LOSSLESS), Some("aptX Lossless"));
        assert_eq!(value_name(STABLE), Some("stable connection"));
        assert_eq!(value_name(0x02), None);
    }

    use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};

    #[test]
    fn noise_packets() {
        assert_eq!(packet(AMBIENT_WRITE, &[AMBIENT_ANC]), hex("FF 04 00 01 00 0A 03 14 01"));
        assert_eq!(packet(ANC_WRITE, &[ANC_STRONG]), hex("FF 04 00 01 00 0A 03 3A 02"));
        assert_eq!(packet(AMBIENT_READ, &[]), hex("FF 04 00 00 00 0A 03 15"));
        assert_eq!(packet(ANC_READ, &[]), hex("FF 04 00 00 00 0A 03 3B"));
    }

    /// A protocol past its first reads: ambient `ambient`, mode `anc`
    fn started(ambient: &str, anc: &str) -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        // The firmware string first: whose earbuds these are
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        // The Air Pro 4+'s firmware string: adaptive, no equalizer
        n.received(&firmware("TW700_20260805_v1.3.7"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        assert!(out.status.noise_modes.is_empty());
        n.received(&hex(ambient), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 3B")]);
        n.received(&hex(anc), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 26")]);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 00"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.eq, None);
        (n, out)
    }

    /// The answer to the firmware read
    fn firmware(text: &str) -> Vec<u8> {
        let mut p = vec![0xFF, 0x04, 0x00, (text.len() + 1) as u8, 0x00, 0x0A, 0x83, 0x09, 0x00];
        p.extend(text.as_bytes());
        p
    }

    #[test]
    fn modes_read_and_written() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert_eq!(out.status.noise, Some(Off));
        // Adaptive: noise cancelling on, then its adaptive mode
        n.set_noise(Adaptive, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 01"), hex("FF 04 00 01 00 0A 03 3A 04")]);
        assert_eq!(out.status.noise, Some(Off));
        // Answered: read back, in one piece and then two answers together
        n.received(&hex("FF 04 00 01 00 0A 83 14 00 FF 04 00 01 00 0A 83 3A 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 3B")]);
        assert_eq!(out.status.noise, Some(Anc));
        for b in hex("FF 04 00 02 00 0A 83 3B 00 04") {
            n.received(&[b], &mut out);
        }
        assert_eq!(out.status.noise, Some(Adaptive));
        // Back to noise cancelling: only the mode, strong
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 3A 02")]);
        // In force already: nothing sent
        n.set_noise(Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_mode_refused_twice_is_dropped() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 01", "FF 04 00 02 00 0A 83 3B 00 03");
        assert_eq!(out.status.noise, Some(Anc));
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 02")]);
        // Refused once: still offered, read back at once
        n.received(&hex("FF 04 00 01 00 0A 83 14 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 01"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 03"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        out.take_sent();
        // Asked for again: written again, refused again
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 02")]);
        n.received(&hex("FF 04 00 01 00 0A 83 14 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Adaptive]);
        assert_eq!(out.status.noise, Some(Anc));
        out.take_sent();
        // No longer offered: not written
        n.set_noise(Transparency, &mut out);
        assert!(out.take_sent().is_empty());
        // A refusal of another mode counts for that mode only
        n.received(&hex("FF 04 00 01 00 0A 83 14 01"), &mut out);
        n.set_noise(Off, &mut out);
        n.received(&hex("FF 04 00 01 00 0A 83 14 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Adaptive]);
    }

    #[test]
    fn a_write_is_read_back_until_it_shows() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        let before = Instant::now();
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 02")]);
        // No answer to the write: about a second later, still the old mode
        let first = n.deadline().unwrap();
        assert!(first >= before + READ_BACKS[0] && first < before + READ_BACKS[1]);
        n.timer(first, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 3B")]);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // About a second after that: the new mode; never written again
        let second = n.deadline().unwrap();
        assert!(second >= before + READ_BACKS[1] && second < before + REFRESH);
        n.timer(second, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 3B")]);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
        assert!(out.take_sent().is_empty());
        // Confirmed at the first read-back: no second one
        n.set_noise(Off, &mut out);
        out.take_sent();
        let first = n.deadline().unwrap();
        n.timer(first, &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 00"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        out.take_sent();
        assert_eq!(n.deadline(), n.refresh);
    }

    #[test]
    fn a_change_that_never_shows_is_read_back_for_five_seconds() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        let before = Instant::now();
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 01")]);
        let mut backs = Vec::new();
        while let Some(t) = n.deadline().filter(|&t| Some(t) != n.refresh) {
            n.timer(t, &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
            n.received(&hex("FF 04 00 02 00 0A 83 15 00 00"), &mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 3B")]);
            n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
            backs.push(t);
        }
        // Every second for five seconds, the write never sent again
        assert_eq!(backs.len(), READ_BACKS.len());
        for (t, d) in backs.iter().zip(READ_BACKS) {
            assert!(*t >= before + d && *t < before + d + Duration::from_millis(500));
        }
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn adaptive_only_on_models_that_have_it() {
        // Another model: 00 is not an adaptive mode there
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        n.received(&firmware("TW400_20240101_v1.0.0"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 01"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 00"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 00"), &mut out);
        out.take_sent();
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
        // Noise cancelling from off: the ambient setting only, never the mode
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 00"), &mut out);
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 01")]);
        n.set_noise(Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
        // The Air Pro 4: offered, and a level read as noise cancelling
        let (mut n, mut out) = air_pro_4();
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 01"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 06"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 04"), &mut out);
        assert_eq!(out.status.noise, Some(Adaptive));
        // Another app's reads, its firmware read not seen: noise cancelling
        let mut n = Noise::default();
        n.observe(&hex("FF 04 00 02 00 0A 83 15 00 01 FF 04 00 02 00 0A 83 3B 00 00"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
    }

    #[test]
    fn an_ambient_value_not_known_offers_the_modes() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 07", "FF 04 00 02 00 0A 83 3B 00 02");
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert_eq!(out.status.noise, None);
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 02")]);
    }

    #[test]
    fn without_the_mode_setting_no_adaptive() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 02", "FF 04 00 01 00 0A 83 3B 01");
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Transparency));
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 01")]);
        // No answer: read back after a moment, then every 30 seconds
        let at = n.deadline().unwrap();
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        n.timer(at + REFRESH, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
    }

    #[test]
    fn silent_earbuds_get_no_noise_control() {
        let mut n = Noise::default();
        let mut out = Out::default();
        let start = Instant::now();
        n.start(&mut out);
        let mut sent = vec![(start, out.take_sent())];
        // Every read twice, 1.5 s apart, then the pauses
        while let Some(t) = n.deadline() {
            assert!(!n.wrong_place());
            n.timer(t, &mut out);
            sent.push((t, out.take_sent()));
            assert!(t < start + Duration::from_secs(120));
        }
        let sent: Vec<_> = sent.into_iter().flat_map(|(t, s)| s.into_iter().map(move |p| (t, p))).collect();
        let round =
            [0x09, 0x09, 0x15, 0x15, 0x3B, 0x3B, 0x26, 0x26].map(|c| hex(&format!("FF 04 00 00 00 0A 03 {c:02X}")));
        assert_eq!(sent.len(), round.len() * (SETTLE_AGAIN.len() + 1));
        for (i, (_, p)) in sent.iter().enumerate() {
            assert_eq!(*p, round[i % round.len()], "{i}");
        }
        // Each round begins after its pause
        for (r, pause) in SETTLE_AGAIN.iter().enumerate() {
            let last = sent[round.len() * (r + 1) - 1].0;
            let next = sent[round.len() * (r + 1)].0;
            assert_eq!(next - last, READ_WAIT + *pause, "{r}");
        }
        // Nothing of EarFun's: the next place is tried
        assert!(n.wrong_place());
        assert_eq!(n.deadline(), None);
        assert_eq!(out.status.eq, None);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.multipoint, None);
        n.set_noise(Off, &mut out);
        n.set_multipoint(true, &mut out);
        n.timer(start + REFRESH * 10, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn earbuds_that_answer_late_get_noise_control() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        // A first round without an answer
        while n.wake.is_none() {
            let t = n.deadline().unwrap();
            n.timer(t, &mut out);
        }
        out.take_sent();
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        // Settled: answered after the pause
        n.received(&firmware("TW800_20260101_v1.0.0"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 01"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(out.status.multipoint, Some(false));
        assert!(!n.wrong_place());
        assert_eq!(n.deadline(), n.refresh);
    }

    #[test]
    fn an_unanswered_ambient_read_is_read_again_when_other_reads_answer() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        // A model code of EarFun's form, not one known
        n.received(&firmware("TW999_20240101_v1.0.0"), &mut out);
        // The ambient and mode reads go unanswered, multipoint answers
        for _ in 0..4 {
            let t = n.deadline().unwrap();
            n.timer(t, &mut out);
        }
        out.take_sent();
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 01"), &mut out);
        assert!(out.take_sent().is_empty());
        // After a pause: only what was not read
        let t = n.deadline().unwrap();
        n.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.timer(t + READ_WAIT, &mut out);
        n.timer(t + READ_WAIT * 2, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15"), hex("FF 04 00 00 00 0A 03 3B")]);
        // Still the earbuds' place: read again at the refresh
        while n.deadline().is_some_and(|d| n.refresh.is_none_or(|r| d < r)) {
            let d = n.deadline().unwrap();
            n.timer(d, &mut out);
        }
        assert!(!n.wrong_place());
        out.take_sent();
        let r = n.refresh.unwrap();
        n.timer(r, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.multipoint, Some(true));
    }

    #[test]
    fn another_apps_traffic_keeps_the_place() {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.observe(&hex("FF 04 00 02 00 0A 83 15 00 01"), true, &mut out);
        n.wrong_place = true;
        assert!(!n.wrong_place());
    }

    #[test]
    fn multipoint_packets() {
        assert_eq!(packet(MULTIPOINT_READ, &[]), hex("FF 04 00 00 00 0A 03 26"));
        let mut off = packet(MULTIPOINT_WRITE, &[0]);
        off.extend(packet(RESTART, &[]));
        assert_eq!(off, hex("FF 04 00 01 00 0A 03 27 00 FF 04 00 00 00 0A 03 08"));
    }

    #[test]
    fn multipoint_read_and_written_with_a_restart() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        assert_eq!(out.status.multipoint, Some(false));
        // Off already: nothing sent
        n.set_multipoint(false, &mut out);
        assert!(out.take_sent().is_empty());
        // The write and the restart in one send; nothing shown yet
        n.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 27 01 FF 04 00 00 00 0A 03 08")]);
        assert_eq!(out.status.multipoint, Some(false));
        // Never sent twice while waiting
        n.set_multipoint(true, &mut out);
        n.set_multipoint(false, &mut out);
        assert!(out.take_sent().is_empty());
        // Its answer changes nothing
        n.received(&hex("FF 04 00 01 00 0A 83 27 00"), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.multipoint, Some(false));
        // The channel outlived the restart: read back
        let at = n.deadline().unwrap();
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 26")]);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 01"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // After a restart: a fresh protocol reads it at start
        let (_, out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        assert_eq!(out.status.multipoint, Some(false));
    }

    #[test]
    fn a_refused_multipoint_write_is_read_back() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        n.set_multipoint(true, &mut out);
        out.take_sent();
        n.received(&hex("FF 04 00 01 00 0A 83 27 05"), &mut out);
        let at = n.deadline().unwrap();
        assert!(at <= Instant::now());
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 26")]);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 00"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // May be asked for again
        n.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent().len(), 1);
    }

    #[test]
    fn multipoint_only_once_read() {
        // Noise control answered, multipoint refused or not known
        for answer in ["FF 04 00 01 00 0A 83 26 01", "FF 04 00 02 00 0A 83 26 00 02", "FF 04 00 00 00 0A 83 26"] {
            let mut n = Noise::default();
            let mut out = Out::default();
            n.start(&mut out);
            n.received(&hex("FF 04 00 02 00 0A 83 15 00 00"), &mut out);
            n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
            out.take_sent();
            n.received(&hex(answer), &mut out);
            out.take_sent();
            assert_eq!(out.status.multipoint, None, "{answer}");
            assert!(!out.status.noise_modes.is_empty());
            n.set_multipoint(true, &mut out);
            assert!(out.take_sent().is_empty(), "{answer}");
        }
        // Was: both read again every 30 seconds. Now the noise settings
        // every 10 seconds, multipoint with every third of those reads
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        n.received(&firmware("TW600-3091_20250919_v0.4.1"), &mut out);
        n.received(&hex("FF 04 00 01 00 0A 83 15 01"), &mut out);
        n.received(&hex("FF 04 00 01 00 0A 83 3B 01"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 01"), &mut out);
        out.take_sent();
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.multipoint, Some(true));
        let at = n.deadline().unwrap();
        assert_eq!(n.deadline(), n.refresh);
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 04 00 01 00 0A 83 15 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 3B")]);
        n.received(&hex("FF 04 00 01 00 0A 83 3B 01"), &mut out);
        assert!(out.take_sent().is_empty());
        for _ in 0..2 {
            let at = n.deadline().unwrap();
            assert_eq!(at, n.refresh.unwrap());
            n.timer(at, &mut out);
            n.received(&hex("FF 04 00 01 00 0A 83 15 01"), &mut out);
            n.received(&hex("FF 04 00 01 00 0A 83 3B 01"), &mut out);
        }
        let sent = out.take_sent();
        assert_eq!(sent.last(), Some(&hex("FF 04 00 00 00 0A 03 26")));
        assert_eq!(sent.len(), 5);
        assert!(!n.wrong_place());
    }

    #[test]
    fn another_apps_multipoint_reads_show_multipoint() {
        let mut n = Noise::default();
        let mut out = Out::default();
        // The app's write and restart, the write's answer: nothing
        watch(&mut n, &mut out, &[(false, "FF 04 00 01 00 0A 03 27 01 FF 04 00 00 00 0A 03 08")]);
        watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 0A 83 27 00")]);
        assert_eq!(out.status.multipoint, None);
        // The earbuds' answer to its read
        watch(&mut n, &mut out, &[(false, "FF 04 00 00 00 0A 03 26"), (true, "FF 04 00 02 00 0A 83 26 00 01")]);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(out.status.noise, None);
        // Refused or a value not known: no change
        watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 0A 83 26 01"), (true, "FF 04 00 02 00 0A 83 26 00 03")]);
        assert_eq!(out.status.multipoint, Some(true));
        watch(&mut n, &mut out, &[(true, "FF 04 00 02 00 0A 83 26 00 00")]);
        assert_eq!(out.status.multipoint, Some(false));
    }

    /// Feeds another app's traffic: `(from_earbuds, bytes)` in order
    fn watch(n: &mut Noise, out: &mut Out, traffic: &[(bool, &str)]) {
        for &(from_earbuds, bytes) in traffic {
            n.observe(&hex(bytes), from_earbuds, out);
        }
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn another_apps_reads_show_the_mode() {
        let mut n = Noise::default();
        let mut out = Out::default();
        // The app's reads, then the answers, in pieces between its next requests
        let ambient = hex("FF 04 00 02 00 0A 83 15 00 01");
        let anc = hex("FF 04 00 02 00 0A 83 3B 00 00");
        // The answer to its firmware read: a model with adaptive modes
        n.observe(&firmware("TW600-3091_20250919_v0.4.1"), true, &mut out);
        n.observe(&hex("FF 04 00 00 00 0A 03 15 FF 04 00 00 00 0A 03 3B"), false, &mut out);
        n.observe(&ambient[..5], true, &mut out);
        n.observe(&hex("FF 04 00 00 00 0A 03 06"), false, &mut out);
        assert_eq!(out.status.noise, None);
        n.observe(&ambient[5..], true, &mut out);
        // Noise cancelling on, its mode not read yet
        assert_eq!(out.status.noise, Some(Anc));
        n.observe(&anc[..3], true, &mut out);
        n.observe(&hex("FF 04 00 01"), false, &mut out);
        n.observe(&anc[3..], true, &mut out);
        n.observe(&hex("00 0A 03 14 02"), false, &mut out);
        assert_eq!(out.status.noise, Some(Adaptive));
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        // The app's write and its answer: no change until the read-back
        watch(&mut n, &mut out, &[(true, "FF 04 00 01 00 0A 83 14 00")]);
        assert_eq!(out.status.noise, Some(Adaptive));
        watch(&mut n, &mut out, &[(false, "FF 04 00 00 00 0A 03 15"), (true, "FF 04 00 02 00 0A 83 15 00 02")]);
        assert_eq!(out.status.noise, Some(Transparency));
        // A change made on the earbuds, seen at the app's next read
        watch(&mut n, &mut out, &[(true, "FF 04 00 02 00 0A 83 15 00 00")]);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn another_apps_traffic_that_tells_nothing() {
        let mut n = Noise::default();
        let mut out = Out::default();
        // Requests alone, write answers, other settings, the mode without
        // the ambient setting
        watch(
            &mut n,
            &mut out,
            &[
                (false, "FF 04 00 01 00 0A 03 14 01"),
                (false, "FF 04 00 02 00 0A 83 15 00 01"),
                (true, "FF 04 00 01 00 0A 83 14 00"),
                (true, "FF 04 00 02 00 0A 83 2F 00 08"),
                (true, "FF 04 00 02 00 0A 83 3B 00 02"),
            ],
        );
        assert_eq!(out.status.noise, None);
        watch(&mut n, &mut out, &[(true, "FF 04 00 02 00 0A 83 15 00 02")]);
        assert_eq!(out.status.noise, Some(Transparency));
        // Garbage, refusals, values not known, another vendor: no change
        watch(
            &mut n,
            &mut out,
            &[
                (true, "41 54 0D 0A FF FF 05 00 12 34"),
                (true, "FF 04 00 01 00 0A 83 15 01"),
                (true, "FF 04 00 02 00 0A 83 15 00 07"),
                (true, "FF 04 00 02 00 1D 83 15 00 00"),
                (true, "FF 04 00 02 00 0A 83 3B 00 09"),
            ],
        );
        assert_eq!(out.status.noise, Some(Transparency));
        for b in 0..=255u8 {
            n.observe(&[b, 0xFF, b], b % 2 == 0, &mut out);
        }
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.status.left.is_none());
    }

    #[test]
    fn eq_frames() {
        assert_eq!(eq_frame(0, 0), hex("FF 04 00 09 00 1D 0E 01 A1 FE 98 00 5E 00 00 0B 33"));
        assert_eq!(eq_frame(9, 60), hex("FF 04 00 09 00 1D 0E 01 AA FE 98 BB 80 01 68 0B 33"));
        assert_eq!(eq_frame(1, -60), hex("FF 04 00 09 00 1D 0E 01 A2 FE 98 00 BD FE 98 0B 33"));
        assert_eq!(packet(FIRMWARE_READ, &[]), hex("FF 04 00 00 00 0A 03 09"));
    }

    #[test]
    fn eq_presets_and_steps() {
        assert_eq!(preset_gains(0), Some([0; EQ_BANDS]));
        // Rock: 4 5 2 0 0 1 2 3 3 2
        assert_eq!(preset_gains(1), Some([20, 25, 10, 0, 0, 5, 10, 15, 15, 10]));
        // Bass Boost 3: 4 9; Treble Reducer 3: -6 -10 -10
        assert_eq!(preset_gains(20).unwrap()[..2], [20, 50]);
        assert_eq!(preset_gains(29).unwrap()[7..], [-30, -60, -60]);
        assert_eq!(preset_gains(30), None);
        // No two presets share a curve
        for i in 0..EQ_PRESETS.len() {
            for j in 0..i {
                assert_ne!(preset_gains(i), preset_gains(j), "{i} {j}");
            }
        }
        assert_eq!(nearest_step(45), 40);
        assert_eq!(nearest_step(-45), -40);
        assert_eq!(nearest_step(55), 50);
        assert_eq!(nearest_step(60), 60);
        assert_eq!(nearest_step(-5), -5);
    }

    #[test]
    fn model_codes() {
        assert_eq!(model_code(b"\0TW600-3091_20250919_v0.4.1").as_deref(), Some("TW600"));
        assert_eq!(model_code(b"TW600_20250919_v0.4.1").as_deref(), Some("TW600"));
        assert_eq!(model_code(b"TW230-3071_v1").as_deref(), Some("TW230"));
        assert_eq!(model_code(b"\0"), None);
        assert_eq!(model_code(&[0, 0xC3, 0x28]), None);
    }

    /// A protocol past its first reads, the firmware read answered with
    /// the Air Pro 4's
    fn air_pro_4() -> (Noise, Out) {
        let mut n = Noise::default();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.status.eq, None);
        n.received(&firmware("TW600-3091_20250919_v0.4.1"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 15 00 00"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 3B 00 02"), &mut out);
        n.received(&hex("FF 04 00 02 00 0A 83 26 00 00"), &mut out);
        out.take_sent();
        (n, out)
    }

    const ACK: &str = "FF 04 00 01 00 1D 0F 81 01";

    #[test]
    fn eq_offered_on_the_air_pro_4_not_known_until_written() {
        let (_, out) = air_pro_4();
        let eq = out.status.eq.unwrap();
        assert_eq!(eq.presets.len(), 30);
        assert_eq!(eq.presets[0], "Default");
        assert_eq!(eq.presets[16], "Vocal Enhancement");
        assert_eq!(eq.presets[29], "Treble Reducer 3");
        assert_eq!(eq.preset, None);
        assert!(eq.gains.is_empty());
        assert_eq!(eq.bands.len(), 10);
        assert_eq!(eq.bands[0], EqBand { hz: 31, min: -60, max: 60, step: 5 });
        assert_eq!(eq.bands[9].hz, 16000);
    }

    #[test]
    fn a_preset_writes_its_curve_shown_once_acknowledged() {
        let (mut n, mut out) = air_pro_4();
        n.set_eq_preset(1, &mut out);
        let sent = out.take_sent();
        let rock = preset_gains(1).unwrap();
        assert_eq!(sent, (0..EQ_BANDS).map(|b| eq_frame(b, rock[b])).collect::<Vec<_>>());
        assert_eq!(sent[0], hex("FF 04 00 09 00 1D 0E 01 A1 FE 98 00 5E 00 78 0B 33"));
        for _ in 0..9 {
            n.received(&hex(ACK), &mut out);
        }
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        // The last one in pieces, the version byte 03
        let last = hex("FF 03 00 01 00 1D 0F 81 01");
        n.received(&last[..4], &mut out);
        n.received(&last[4..], &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.gains, rock);
        assert_eq!(eq.preset, Some(1));
        assert!(out.take_sent().is_empty());
        // Custom bands: each to the nearest slider position
        let mut gains = [0i16; EQ_BANDS];
        gains[0] = 45;
        gains[9] = -55;
        n.set_eq_gains(&gains, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent[0], eq_frame(0, 40));
        assert_eq!(sent[9], eq_frame(9, -50));
        n.received(&hex(&[ACK; 10].join(" ")), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.gains[0], 40);
        assert_eq!(eq.gains[9], -50);
        assert_eq!(eq.preset, None);
        // Back to flat: Default
        n.set_eq_gains(&[0; EQ_BANDS], &mut out);
        n.received(&hex(&[ACK; 10].join(" ")), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        assert_eq!(out.take_sent().len(), EQ_BANDS);
        // Not one gain per band: nothing
        n.set_eq_gains(&[0; 6], &mut out);
        n.set_eq_preset(30, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn eq_refused_or_not_acknowledged_is_not_known() {
        let (mut n, mut out) = air_pro_4();
        n.set_eq_preset(2, &mut out);
        n.received(&hex(&[ACK; 10].join(" ")), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        out.take_sent();
        // A refusal: the bands in force are no longer known
        n.set_eq_preset(3, &mut out);
        n.received(&hex(&format!("{ACK} FF 04 00 01 00 1D 0F 81 00")), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.preset, None);
        assert!(eq.gains.is_empty());
        // Acknowledgements that stop half way
        n.set_eq_preset(2, &mut out);
        n.received(&hex(&[ACK; 4].join(" ")), &mut out);
        let at = n.deadline().unwrap();
        n.timer(at, &mut out);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        // Stray acknowledgements change nothing
        n.received(&hex(ACK), &mut out);
        assert!(out.status.eq.unwrap().gains.is_empty());
    }

    #[test]
    fn eq_asked_for_while_a_write_waits_follows_it() {
        let (mut n, mut out) = air_pro_4();
        n.set_eq_preset(1, &mut out);
        assert_eq!(out.take_sent().len(), EQ_BANDS);
        n.set_eq_preset(4, &mut out);
        n.set_eq_preset(5, &mut out);
        assert!(out.take_sent().is_empty());
        n.received(&hex(&[ACK; 10].join(" ")), &mut out);
        // The last one asked for, at once
        let classical = preset_gains(5).unwrap();
        assert_eq!(out.take_sent(), (0..EQ_BANDS).map(|b| eq_frame(b, classical[b])).collect::<Vec<_>>());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        n.received(&hex(&[ACK; 10].join(" ")), &mut out);
        assert_eq!(out.status.eq.unwrap().preset, Some(5));
    }

    #[test]
    fn no_eq_written_to_other_models() {
        let (mut n, mut out) = started("FF 04 00 02 00 0A 83 15 00 00", "FF 04 00 02 00 0A 83 3B 00 02");
        n.set_eq_preset(1, &mut out);
        n.set_eq_gains(&[0; EQ_BANDS], &mut out);
        assert!(out.take_sent().is_empty());
        // A refused firmware read tells nothing either
        let mut n = Noise::default();
        n.received(&hex("FF 04 00 01 00 0A 83 09 01"), &mut out);
        assert_eq!(out.status.eq, None);
        // Nor does another app's traffic
        let mut n2 = Noise::default();
        n2.observe(&firmware("TW600-3091_20250919_v0.4.1"), true, &mut out);
        n2.observe(&hex(ACK), true, &mut out);
        assert_eq!(out.status.eq, None);
    }

    // The hardware's answers, EarFun's own frame, what is never kept

    #[test]
    fn the_hardware_answers() {
        // Answered with version 03, the status, the value; a write gets no
        // answer: read back every second until it shows
        let (mut n, mut out) = started("FF 03 00 02 00 0A 83 15 00 00", "FF 03 00 02 00 0A 83 3B 00 02");
        assert_eq!(out.status.noise, Some(Off));
        n.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 01 00 0A 03 14 01")]);
        let at = n.deadline().unwrap();
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        // Still the old value about 2 s on, then the new one
        n.received(&hex("FF 03 00 02 00 0A 83 15 00 00"), &mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 3B 00 02"), &mut out);
        out.take_sent();
        let at = n.deadline().unwrap();
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")]);
        n.received(&hex("FF 03 00 02 00 0A 83 15 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(n.asked.is_none() && n.read_back.is_none());
        // Unasked frames about the stream: passed over
        n.received(&hex("FF 03 00 02 00 0A 03 4D 00 03 FF 03 00 02 00 0A 03 50 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
    }

    #[test]
    fn lists_of_hosts_are_never_kept() {
        // Two unasked lists with part of each host's address, a list
        // answered, then a mode answer: only the last comes out
        let stream = hex("FF 03 00 05 00 0A 03 58 00 11 22 33 01 FF 03 00 05 00 0A 03 58 00 44 55 66 00 \
             FF 03 00 04 00 0A 83 2C 00 01 41 42 FF 03 00 02 00 0A 83 15 00 02");
        for size in 1..stream.len() {
            let mut packets = Packets::default();
            let got: Vec<_> = stream.chunks(size).flat_map(|c| packets.feed(c)).collect();
            assert_eq!(got, [Packet { vendor: VENDOR, command: 0x8315, payload: vec![0, 2] }], "pieces of {size}");
        }
        // Another vendor's command of the same number is not EarFun's list
        assert_eq!(Packets::default().feed(&hex("FF 03 00 01 00 1D 03 58 00")).len(), 1);
    }

    #[test]
    fn earfuns_own_frames() {
        assert_eq!(own_packet(OWN_FIRMWARE_READ, &[]), hex("EF 10 10 00 00 FE"));
        assert_eq!(own_packet(OWN_NOISE_READ, &[]), hex("EF 20 80 00 00 FE"));
        assert_eq!(own_packet(OWN_NOISE_WRITE, &[OWN_OFF]), hex("EF 20 85 01 01 02 FE"));
        assert_eq!(own_packet(OWN_NOISE_WRITE, &[OWN_AMBIENT]), hex("EF 20 85 01 02 03 FE"));
        assert_eq!(own_packet(OWN_NOISE_WRITE, &[OWN_ANC]), hex("EF 20 85 01 03 04 FE"));
        assert_eq!(read_frame(OWN_NOISE_READ), hex("EF 20 80 00 00 FE"));
        assert_eq!(read_frame(AMBIENT_READ), hex("FF 04 00 00 00 0A 03 15"));
        // The Air Pro 4i's firmware answer and battery answer, in pieces,
        // after noise and between broken frames
        let mut firmware = hex("EF 10 10 15");
        firmware.extend(b"TW230_20251017_v1.0.5");
        firmware.extend(hex("0D FE"));
        let mut stream = hex("FE EF 00 EF 20 80 01 03 05 FE");
        stream.extend(&firmware);
        stream.extend(hex("EF 10 14 02 64 64 CA FE EF 20 80 01 03 04 FE"));
        for size in 1..stream.len() {
            let mut packets = OwnPackets::default();
            let got: Vec<_> = stream.chunks(size).flat_map(|c| packets.feed(c)).collect();
            assert_eq!(got.len(), 3, "pieces of {size}");
            assert_eq!(model_code(&got[0].payload).as_deref(), Some("TW230"));
            assert_eq!(got[1], OwnPacket { command: 0x1014, payload: vec![0x64, 0x64] });
            assert_eq!(got[2], OwnPacket { command: OWN_NOISE_READ, payload: vec![OWN_ANC] });
        }
    }

    #[test]
    fn earfuns_address_block() {
        assert!(earfun_address([0x70, 0x5A, 0x6F, 0x61, 0x02, 0x03]));
        assert!(earfun_address([0x70, 0x5A, 0x6F, 0x6F, 0xFF, 0xFF]));
        // The rest of 70:5A:6F is other makers'
        assert!(!earfun_address([0x70, 0x5A, 0x6F, 0x51, 0x02, 0x03]));
        assert!(!earfun_address([0x70, 0x5A, 0x6E, 0x61, 0x02, 0x03]));
        // The protocol learns it from the place: the serial port by its UUID
        let uuid = bt_host::parse_uuid(SERIAL_PORT).unwrap();
        let mut out = Out::default();
        let mut own = protocol(&[Place::Uuid(uuid)]);
        let mut other = protocol(&PLACES);
        own.start(&mut out);
        other.start(&mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09"), hex("FF 04 00 00 00 0A 03 09")]);
    }

    /// Up to the first pause without any answer; the frames sent
    fn first_round(n: &mut Noise, out: &mut Out) -> Vec<Vec<u8>> {
        n.start(out);
        let mut sent = out.take_sent();
        while n.wake.is_none() || n.pending.is_some() || !n.reads.is_empty() {
            let t = n.deadline().unwrap();
            n.timer(t, out);
            sent.extend(out.take_sent());
        }
        sent
    }

    #[test]
    fn the_air_pro_4i_in_earfuns_own_frame() {
        let mut n = Noise { own_frame_allowed: true, ..Noise::default() };
        let mut out = Out::default();
        let sent = first_round(&mut n, &mut out);
        // Qualcomm's reads first, then EarFun's own firmware read, twice
        let own = hex("EF 10 10 00 00 FE");
        assert_eq!(sent.iter().filter(|s| **s == own).count(), 2);
        assert_eq!(sent.iter().position(|s| *s == own), Some(8));
        // Answered late, with the model: its noise mode read
        let mut firmware = hex("EF 10 10 15");
        firmware.extend(b"TW230_20251017_v1.0.5");
        firmware.extend(hex("0D FE"));
        n.received(&firmware, &mut out);
        assert!(n.own_frame && n.wake.is_none());
        assert_eq!(out.take_sent(), [hex("EF 20 80 00 00 FE")]);
        n.received(&hex("EF 20 80 01 03 04 FE"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(out.status.multipoint.is_none() && out.status.eq.is_none());
        // Written once, read back until it shows
        n.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("EF 20 85 01 02 03 FE")]);
        n.timer(n.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("EF 20 80 00 00 FE")]);
        n.received(&hex("EF 20 80 01 02 03 FE"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(n.asked.is_none());
        // Read again every 10 seconds; multipoint never
        n.set_multipoint(true, &mut out);
        let at = n.deadline().unwrap();
        assert_eq!(Some(at), n.refresh);
        n.timer(at, &mut out);
        assert_eq!(out.take_sent(), [hex("EF 20 80 00 00 FE")]);
        assert!(!n.wrong_place());
    }

    #[test]
    fn earfuns_own_frame_only_where_it_is_known() {
        // Not EarFun's address: never tried
        let mut n = Noise::default();
        let mut out = Out::default();
        assert!(!first_round(&mut n, &mut out).iter().any(|s| s[0] == OWN_START));
        // Another model, or numbers only: no noise control, and nothing of
        // EarFun's answers there
        for answer in ["EF 10 10 03 01 00 05 06 FE", "EF 10 10 05 54 57 32 32 30 2A FE"] {
            let mut n = Noise { own_frame_allowed: true, ..Noise::default() };
            let mut out = Out::default();
            first_round(&mut n, &mut out);
            n.received(&hex(answer), &mut out);
            assert!(!n.own_frame, "{answer}");
            while let Some(t) = n.deadline() {
                n.timer(t, &mut out);
            }
            assert!(n.wrong_place(), "{answer}");
            assert!(out.status.noise_modes.is_empty());
            assert!(!out.take_sent().iter().any(|s| s[..3] == [0xEF, 0x20, 0x85]));
        }
        // Qualcomm's answer first: the own frame is never tried
        let mut n = Noise { own_frame_allowed: true, ..Noise::default() };
        let mut out = Out::default();
        n.start(&mut out);
        n.received(&hex("FF 03 00 02 00 0A 83 15 00 00"), &mut out);
        while let Some(t) = n.deadline().filter(|_| n.pending.is_some() || !n.reads.is_empty()) {
            n.timer(t, &mut out);
        }
        assert!(!out.take_sent().iter().any(|s| s[0] == OWN_START));
        assert!(!n.own_probe);
    }

    #[test]
    fn soundpeats_firmware_string_is_not_earfuns() {
        // SoundPEATS' earbuds answer the firmware read in the same shape: no
        // other read of EarFun's goes to them (0x0315 is a write of theirs)
        for text in ["S27_20260811_v0.2.5", "S5_20250605_V0.4.9", "F3-3071_20240101_v1.0.0"] {
            let mut n = Noise::default();
            let mut out = Out::default();
            n.start(&mut out);
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
            n.received(&firmware(text), &mut out);
            assert!(n.wrong_place(), "{text}");
            assert!(out.take_sent().is_empty(), "{text}");
            assert_eq!(n.deadline(), None);
        }
    }

    /// A protocol probing: its firmware read sent, and nothing else
    fn probing() -> (Noise, Out) {
        let mut n = Noise { own_frame_allowed: true, ..Noise::default() };
        n.probe();
        let mut out = Out::default();
        n.start(&mut out);
        assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 09")]);
        (n, out)
    }

    #[test]
    fn a_probe_takes_only_earfuns_model_codes() {
        for text in
            ["TW600-3091_20250919_v0.4.1", "TW700_20260805_v1.3.7", "TW500_3072_20250101_v1.0", "HP1000_20250101_v1.0"]
        {
            let (mut n, mut out) = probing();
            n.received(&firmware(text), &mut out);
            assert!(n.identified() && !n.wrong_place(), "{text}");
            assert_eq!(out.take_sent(), [hex("FF 04 00 00 00 0A 03 15")], "{text}");
        }
        // SoundPEATS', another maker's, EarFun's form but not known, no
        // code, a refusal: given up, nothing more sent
        for answer in [
            firmware("S27_20260811_v0.2.5"),
            firmware("F3-3071_20240101_v1.0.0"),
            firmware("TW999_20240101_v1.0.0"),
            firmware("1.2.3"),
            hex("FF 03 00 01 00 0A 83 09 01"),
        ] {
            let (mut n, mut out) = probing();
            n.received(&answer, &mut out);
            assert!(n.wrong_place() && !n.identified(), "{answer:02X?}");
            assert!(out.take_sent().is_empty());
        }
    }

    #[test]
    fn a_probe_without_answer_sends_one_frame() {
        let (mut n, mut out) = probing();
        let first = n.deadline().unwrap();
        assert_eq!(first, n.pending.unwrap().1 + READ_WAIT);
        while let Some(t) = n.deadline() {
            n.timer(t, &mut out);
            assert!(t <= first);
        }
        // Once, and never EarFun's own frame (the address is not known then)
        assert!(out.take_sent().is_empty());
        assert!(n.wrong_place() && !n.identified());
    }
}

//! Soundcore earbuds and headphones (Anker) list LDAC only while LDAC is
//! turned on in the Soundcore app; otherwise they offer AAC and SBC. The app
//! sets it over the earbuds' own RFCOMM service. A profile that asks for LDAC
//! of such earbuds sets it the same way ([`super::CodecSwitch`]); earbuds that
//! had it off get it back off when no LDAC came of it.
//!
//! The service's UUID is the same for every model up to its last five digits,
//! which differ per model: the earbuds are told by that prefix, and the
//! channel is opened to the UUID their SDP records give. Older models list
//! only the Serial Port service, tried when there is no such UUID.
//!
//! A packet is `direction (5 bytes) | command (2 bytes) | length (2 bytes,
//! little endian) | body | checksum`. The direction is `08 EE 00 00 00` from
//! the host and `09 FF 00 00 01` from the earbuds; the length counts the
//! whole packet, and the checksum is the 8-bit sum of every byte before it.
//! No handshake comes first, and the host acknowledges nothing. The earbuds
//! answer each request with the same command: a read with its value, a write
//! with an empty body. They also send changes on their own (battery, LDAC).
//!
//! The LDAC setting is a byte, 0 off and 1 on. Its own read is answered by
//! few models; most report it only inside their state, at a place that
//! differs per model. So the state is asked for first (every model answers
//! it: that also tells their protocol is spoken), the setting read from it
//! for the models whose layout is known ([`MODELS`]), else from its own
//! read. A state is read only when it checks out as the model's: its
//! serial number starts with the model's number, its length is one seen
//! from the model, and a length byte leads to the sound mode. Earbuds that
//! answer neither get the write all the same, as off before: they are
//! asked only when they do not list LDAC, which they do whenever it is on.
//! Models known to have no LDAC, and those whose state is a list of records
//! (their writes are not known for certain), get no write. A value already
//! in force is never written. The earbuds drop the connection for a change
//! and come back with it. Turning LDAC on may end their multipoint
//! connection: that is never written back (the hint tells the user
//! instead), but the control session reads it again, so it shows as it is.
//!
//! Earbuds may refuse a command (`09 FF 00 00 00` before it): a valid
//! answer, the setting is not there. It is not offered again.
//! Commands that power the earbuds off, make them beep or forget a device
//! are never sent, nor anything the module does not use ([`allowed`]).
//!
//! While a stream runs, the same channel carries noise control ([`CONTROL`])
//! and, for the models whose state layout holds it, multipoint.
//! The sound mode is a few bytes whose first is the ambient mode (noise
//! cancelling, transparency, normal); the rest is laid out per model, and
//! the state holds it at a place of the model's. It is read from there:
//! a byte some way before it gives the length of the block in between, and
//! unless that length leads to the place the model keeps it at (another
//! firmware may lay the state out otherwise), nothing is written. The
//! sound mode's own read is sent after the state; many models never answer
//! it, which is no error. Only the models whose writes were seen taken
//! get the mode offered; the others' is only logged. A write sends the
//! whole sound mode back as the earbuds hold it, with only the ambient mode
//! and, where the model has one, the choice between manual and adaptive
//! noise cancelling changed (and a few bytes in the form their model takes
//! them): never fewer bytes. A sub-mode of noise cancelling changes only
//! while noise cancelling is on, so that comes first. A write is sent once
//! and acknowledged with an empty body; the earbuds may change other bytes
//! themselves and some report nothing, so the state is read back a moment
//! after. A report of what it wrote counts as both. A mode the earbuds do
//! not take, or whose write goes unacknowledged, stays offered; a second
//! time, it is not offered again until reported. Other models' ambient
//! mode (the first byte) is only logged.
//!
//! The first reads may go unanswered while the earbuds settle after
//! connecting: they are sent again after longer and longer pauses. A
//! channel where nothing answers them, or on a model with nothing known to
//! control, is closed ([`Protocol::wrong_place`]).
//!
//! Multipoint is read from the state, so only models whose state layout is
//! known offer it. A write is acknowledged without its value: the state is
//! read again before the new value is shown, and again when the earbuds
//! report an LDAC change. The batteries come from the state too, on the
//! model's own scale, and from the levels the earbuds report on their own.
//!
//! The equalizer is read from the state too: a preset id (FE FE: the custom
//! curve) and the curve in force, a byte per band (120 + tenths of a dB),
//! one or two channels. It is offered for the models whose state layout and
//! write are known and whose write carries no hearing test (HearID) data;
//! the others would need the user's HearID tuning copied from a state whose
//! layout is not known. A write carries the preset id and the whole curve:
//! for a preset its own curve (the earbuds do not look it up), the same on
//! both channels. Some models take a second, derived curve after it; it is
//! worked out from the eight bands. The two bands the app does not show go
//! back as the state reported them. The state is read again before a new
//! equalizer is shown.
//!
//! While another app controls the earbuds over a channel of its own, its
//! traffic is only watched ([`Protocol::observe`]): the mode comes from the
//! sound mode the earbuds report (only its ambient mode where the layout is
//! not known), multipoint from the state they answer, for the models whose
//! layout is known. A write they acknowledge leaves
//! that setting unknown until they report it.
//!
//! Not tried with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use codec::CodecKind;
use ipc::NoiseMode;

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};
use super::{Asked, CodecSwitch};

/// The service, its last five digits left out ([`super::Vendor::services`])
pub const SERVICES: &str = "0cf12d31-fac3-4553-bd80-d6832e7*";
/// The Serial Port service, for models without their own
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";

/// What the generic codec switch calls ([`super::Vendor::switch`])
pub const SWITCH: CodecSwitch = CodecSwitch { codecs: &[CodecKind::Ldac], ask, set_back };

const TO_EARBUDS: [u8; 5] = [0x08, 0xEE, 0x00, 0x00, 0x00];
const FROM_EARBUDS: [u8; 5] = [0x09, 0xFF, 0x00, 0x00, 0x01];
/// The earbuds' direction with a command they refuse: a valid answer, the
/// setting is not there
const REFUSED: [u8; 5] = [0x09, 0xFF, 0x00, 0x00, 0x00];
/// Direction, command and length
const HEADER: usize = 9;

const STATE: [u8; 2] = [0x01, 0x01];
const LDAC_READ: [u8; 2] = [0x01, 0x7F];
const LDAC_WRITE: [u8; 2] = [0x01, 0xFF];

const MULTIPOINT_WRITE: [u8; 2] = [0x0B, 0x84];
/// Battery levels and charging, reported when they change
const BATTERY: [u8; 2] = [0x01, 0x03];
const CHARGING: [u8; 2] = [0x01, 0x04];

/// Commands never sent: power off, a beep to find the earbuds, forgetting
/// a paired device. Nothing outside [`SENT`] is sent either (no reset or
/// firmware update).
const DENIED: [[u8; 2]; 3] = [[0x01, 0x89], [0x10, 0x89], [0x0B, 0x83]];

/// How a model reports a battery level
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scale {
    /// 0 to 5
    Fifths,
    /// 0 to 9, for 10 % to 100 %
    Tenths,
    /// 0 to 100
    Percent,
}

impl Scale {
    /// A level of another scale is not taken: no guess at what it means
    fn percent(self, level: u8) -> Option<u8> {
        match self {
            Scale::Fifths => (level <= 5).then(|| level * 20),
            Scale::Tenths => (level <= 9).then(|| (level + 1) * 10),
            Scale::Percent => (level <= 100).then_some(level),
        }
    }
}

/// How a model's state starts
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Head {
    /// Earbuds: the bud that holds the link (0 left, 1 right), both buds
    /// connected, levels left and right, charging left and right, two
    /// firmware versions, the serial number at 16
    Earbuds,
    /// Earbuds without the charging bytes: the serial number at 14
    EarbudsShort,
    /// Headphones: the level, charging (FF: not reported), a firmware
    /// version, the serial number at 7
    Headphones,
}

impl Head {
    fn serial(self) -> usize {
        match self {
            Head::Earbuds => 16,
            Head::EarbudsShort => 14,
            Head::Headphones => 7,
        }
    }
}

/// Where a model keeps its LDAC setting
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LdacAt {
    /// The model has no LDAC
    Nowhere,
    /// In its state, at this place
    State(usize),
    /// Only in the answer to its own read
    OwnRead,
}

/// What a model's state holds, and where. The state is read only when it
/// checks out ([`Model::check`]): the serial number starts with the model's
/// number, its length is one seen from the model, and the length byte
/// before the sound mode leads to it. Anything else (another firmware, say)
/// shows nothing.
struct Model {
    /// The model's digits in the service UUID
    id: u32,
    /// The model's number, as its serial number starts
    number: &'static [u8; 4],
    head: Head,
    /// The state's lengths seen from the model
    lengths: &'static [usize],
    /// The length byte before the sound mode, and where it must lead
    block: Option<(usize, usize)>,
    ldac: LdacAt,
    /// Multipoint, 1 on and 0 off
    dual: Option<usize>,
    /// The levels of the buds or headphones; None: not known
    scale: Option<Scale>,
    /// The case: its level, its charging byte, the scale
    case: Option<(usize, Option<usize>, Scale)>,
}

const MODELS: &[Model] = &[
    // Liberty 4 NC (A3947): LDAC only from its own read
    Model {
        id: 0xB3947,
        number: b"3947",
        head: Head::Earbuds,
        lengths: &[159],
        block: Some((108, 126)),
        ldac: LdacAt::OwnRead,
        dual: Some(147),
        scale: Some(Scale::Fifths),
        case: Some((139, Some(138), Scale::Fifths)),
    },
    // Liberty 4 (A3953)
    Model {
        id: 0xB3953,
        number: b"3953",
        head: Head::Earbuds,
        lengths: &[158],
        block: Some((103, 121)),
        ldac: LdacAt::State(138),
        dual: Some(139),
        scale: Some(Scale::Fifths),
        case: None,
    },
    // Liberty 4 Pro (A3954): older firmware sends 4 bytes less at the end
    Model {
        id: 0xB3954,
        number: b"3954",
        head: Head::Earbuds,
        lengths: &[161, 165],
        block: Some((115, 125)),
        ldac: LdacAt::State(141),
        dual: Some(142),
        scale: Some(Scale::Percent),
        case: Some((37, None, Scale::Tenths)),
    },
    // Liberty 5 (A3957)
    Model {
        id: 0xB3957,
        number: b"3957",
        head: Head::Earbuds,
        lengths: &[154],
        block: Some((109, 119)),
        ldac: LdacAt::State(129),
        dual: Some(130),
        scale: Some(Scale::Tenths),
        case: Some((37, None, Scale::Tenths)),
    },
    // P40i (A3955): no LDAC
    Model {
        id: 0xB3955,
        number: b"3955",
        head: Head::Earbuds,
        lengths: &[153, 155],
        block: Some((109, 119)),
        ldac: LdacAt::Nowhere,
        dual: Some(135),
        scale: Some(Scale::Fifths),
        case: None,
    },
    // Space A40 (A3936)
    Model {
        id: 0xB3936,
        number: b"3936",
        head: Head::Earbuds,
        lengths: &[143],
        block: Some((103, 117)),
        ldac: LdacAt::State(126),
        dual: Some(127),
        scale: Some(Scale::Fifths),
        case: None,
    },
    // P30i (A3959): no LDAC; its battery scale is not certain
    Model {
        id: 0xB3959,
        number: b"3959",
        head: Head::Earbuds,
        lengths: &[91],
        block: Some((54, 64)),
        ldac: LdacAt::Nowhere,
        dual: Some(73),
        scale: None,
        case: None,
    },
    // A20i (A3948), P20i (A3949): no noise control, no LDAC, no multipoint
    Model {
        id: 0xB3948,
        number: b"3948",
        head: Head::Earbuds,
        lengths: &[88],
        block: Some((54, 68)),
        ldac: LdacAt::Nowhere,
        dual: None,
        scale: Some(Scale::Fifths),
        case: None,
    },
    Model {
        id: 0xB3949,
        number: b"3949",
        head: Head::Earbuds,
        lengths: &[88],
        block: Some((54, 68)),
        ldac: LdacAt::Nowhere,
        dual: None,
        scale: Some(Scale::Fifths),
        case: None,
    },
    // Sport X20 (A3968): no LDAC
    Model {
        id: 0xB3968,
        number: b"3968",
        head: Head::Earbuds,
        lengths: &[143],
        block: Some((109, 117)),
        ldac: LdacAt::Nowhere,
        dual: Some(126),
        scale: Some(Scale::Fifths),
        case: None,
    },
    // Space Q45 (A3040)
    Model {
        id: 0xB3040,
        number: b"3040",
        head: Head::Headphones,
        lengths: &[142],
        block: Some((45, 49)),
        ldac: LdacAt::State(61),
        dual: Some(62),
        scale: Some(Scale::Fifths),
        case: None,
    },
    // Space One Pro (A3062)
    Model {
        id: 0xB3062,
        number: b"3062",
        head: Head::Headphones,
        lengths: &[95],
        block: Some((65, 69)),
        ldac: LdacAt::State(78),
        dual: Some(79),
        scale: Some(Scale::Tenths),
        case: None,
    },
    // Space One (A3035)
    Model {
        id: 0xB3035,
        number: b"3035",
        head: Head::Headphones,
        lengths: &[95],
        block: Some((65, 69)),
        ldac: LdacAt::State(81),
        dual: Some(82),
        scale: Some(Scale::Fifths),
        case: None,
    },
    // Space 2 (D1402)
    Model {
        id: 0xD1402,
        number: b"1402",
        head: Head::Headphones,
        lengths: &[103],
        block: Some((65, 71)),
        ldac: LdacAt::State(83),
        dual: Some(84),
        scale: Some(Scale::Tenths),
        case: None,
    },
    // P31i (D1202)
    Model {
        id: 0xD1202,
        number: b"1202",
        head: Head::Earbuds,
        lengths: &[152],
        block: Some((109, 119)),
        ldac: LdacAt::State(130),
        dual: Some(131),
        scale: Some(Scale::Tenths),
        case: Some((37, None, Scale::Tenths)),
    },
    // C50i (D1101): no sound mode; its battery scale is not known
    Model {
        id: 0xD1101,
        number: b"1101",
        head: Head::EarbudsShort,
        lengths: &[69],
        block: None,
        ldac: LdacAt::State(57),
        dual: Some(53),
        scale: None,
        case: None,
    },
];

/// Models whose state is a list of records (tag, length, value) rather than
/// fixed places: Liberty 5 Pro (its service ends in B3956) and newer
/// D-models. Their writes are not known for certain: nothing is written.
const RECORD_MODELS: &[u32] =
    &[0xB3956, 0xD1203, 0xD1204, 0xD1206, 0xD1406, 0xD1407, 0xD1105, 0xD1102, 0xD1302, 0xD1303];

impl Model {
    fn of(model: Option<u32>) -> Option<&'static Model> {
        MODELS.iter().find(|m| Some(m.id) == model)
    }

    /// Whether a state is laid out as this model's
    fn check(&self, state: &[u8]) -> bool {
        let serial = self.head.serial();
        self.lengths.contains(&state.len())
            && state.get(serial..serial + 4) == Some(&self.number[..])
            && self.block.is_none_or(|(at, to)| usize::from(state[at]) + at == to)
    }

    /// A flag of a state that checks out: 1 on, 0 off, else not read
    fn flag(&self, state: &[u8], at: Option<usize>) -> Option<bool> {
        match state.get(at.filter(|_| self.check(state))?)? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn ldac(&self, state: &[u8]) -> Option<bool> {
        match self.ldac {
            LdacAt::State(at) => self.flag(state, Some(at)),
            _ => None,
        }
    }

    fn dual(&self, state: &[u8]) -> Option<bool> {
        self.flag(state, self.dual)
    }

    /// The batteries of a state that checks out: left, right, case. Earbuds
    /// with one bud connected: only the one that holds the link.
    fn batteries(&self, state: &[u8]) -> Option<[Option<ipc::BudBattery>; 3]> {
        let scale = self.scale.filter(|_| self.check(state))?;
        let bud = |level: u8, charging: Option<u8>| {
            let charging = match charging {
                None | Some(0 | 0xFF) => false,
                Some(1) => true,
                Some(_) => return None,
            };
            Some(ipc::BudBattery { percent: scale.percent(level)?, charging })
        };
        let [left, right] = match self.head {
            Head::Headphones => [bud(state[0], Some(state[1])); 2],
            Head::Earbuds | Head::EarbudsShort => {
                let charging = |i: usize| (self.head == Head::Earbuds).then(|| state[4 + i]);
                let both = [bud(state[2], charging(0)), bud(state[3], charging(1))];
                match (state[1], state[0]) {
                    (1, _) => both,
                    (_, 0) => [both[0], None],
                    (_, 1) => [None, both[1]],
                    _ => [None, None],
                }
            }
        };
        let case = self.case.and_then(|(at, charging, scale)| {
            let charging = match charging.map(|i| state[i]) {
                None | Some(0) => false,
                Some(1) => true,
                Some(_) => return None,
            };
            Some(ipc::BudBattery { percent: scale.percent(state[at])?, charging })
        });
        Some([left, right, case])
    }

    /// Levels the earbuds report on their own ([`BATTERY`]): left and right
    /// (two more bytes may follow), or the headphones' one
    fn levels(&self, body: &[u8]) -> Option<[Option<u8>; 2]> {
        let scale = self.scale?;
        match (self.head, body) {
            (Head::Headphones, &[level]) => Some([scale.percent(level); 2]),
            (Head::Earbuds | Head::EarbudsShort, &[l, r] | &[l, r, _, _]) => Some([scale.percent(l), scale.percent(r)]),
            _ => None,
        }
    }
}

/// A state laid out as records (tag, length, value), the first three the
/// bud that holds the link, both connected and the left level, that end
/// with the state
fn is_records(state: &[u8]) -> bool {
    if !state.starts_with(&[0x01, 0x01])
        || state.get(3..5) != Some(&[0x02, 0x01])
        || state.get(6..8) != Some(&[0x03, 0x02])
    {
        return false;
    }
    let mut at = 0;
    while at + 2 <= state.len() {
        at += 2 + usize::from(state[at + 1]);
    }
    at == state.len()
}

/// The commands sent: the state, the LDAC setting, the sound mode, the
/// equalizer and multipoint
const SENT: [[u8; 2]; 8] =
    [STATE, LDAC_READ, LDAC_WRITE, NOISE_READ, NOISE_WRITE, MULTIPOINT_WRITE, EQ_WRITE, EQ_WRITE_DRC];

/// Whether a packet may go to the earbuds: only commands of [`SENT`], never
/// one of [`DENIED`]
fn allowed(bytes: &[u8]) -> bool {
    let Some(command) = bytes.get(5..7) else { return false };
    let command = [command[0], command[1]];
    let ok = SENT.contains(&command) && !DENIED.contains(&command);
    if !ok {
        tracing::warn!("Soundcore: command {command:02X?} is never sent");
    }
    ok
}

/// Waits for an answer, the request sent again after each
const STATE_WAITS: [Duration; 3] =
    [Duration::from_millis(500), Duration::from_millis(1000), Duration::from_millis(1500)];
/// The setting's own read: one try (no answer is common)
const LDAC_READ_WAITS: [Duration; 1] = [Duration::from_millis(1500)];
/// A write is sent once: its acknowledgement is waited for as long as a
/// read's three tries
const WRITE_WAIT: Duration = Duration::from_secs(3);
const WRITE_WAITS: [Duration; 1] = [WRITE_WAIT];
/// When the first reads of noise control went unanswered: the pauses before
/// they are sent again, as the earbuds may take a while to settle once
/// connected. Then the place counts as one where nothing answers.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// SDP records asked for while another query runs
const RECORDS_TRIES: usize = 5;
const RECORDS_RETRY: Duration = Duration::from_millis(500);
/// Longest packet accepted (the state is some 100 bytes)
const MAX_PACKET: usize = 1024;
/// Packets kept unread at most
const MAX_INBOX: usize = 32;

fn checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |sum, &b| sum.wrapping_add(b))
}

/// A packet to the earbuds
fn packet(command: [u8; 2], body: &[u8]) -> Vec<u8> {
    let mut out = TO_EARBUDS.to_vec();
    out.extend(command);
    out.extend(((HEADER + body.len() + 1) as u16).to_le_bytes());
    out.extend(body);
    out.push(checksum(&out));
    out
}

/// A packet from the earbuds
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    command: [u8; 2],
    body: Vec<u8>,
    /// The earbuds refused the command ([`REFUSED`])
    refused: bool,
}

/// Cuts the bytes received into packets: one may come in pieces, one piece
/// may hold several. Bytes that start no valid packet are skipped.
#[derive(Default)]
struct Packets {
    buf: Vec<u8>,
}

impl Packets {
    fn feed(&mut self, data: &[u8]) -> Vec<Packet> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            // To the next direction's start
            let start = self.buf.windows(2).position(|w| w == &FROM_EARBUDS[..2]);
            match start {
                Some(i) => drop(self.buf.drain(..i)),
                None => {
                    // A last byte may be the start of one
                    let keep = usize::from(self.buf.last() == Some(&FROM_EARBUDS[0]));
                    self.buf.drain(..self.buf.len() - keep);
                    return out;
                }
            }
            if self.buf.len() < HEADER {
                return out;
            }
            let length = usize::from(u16::from_le_bytes([self.buf[7], self.buf[8]]));
            let refused = self.buf[..5] == REFUSED;
            if (self.buf[..5] != FROM_EARBUDS && !refused) || !(HEADER + 1..=MAX_PACKET).contains(&length) {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < length {
                return out;
            }
            let (bytes, sum) = (&self.buf[..length - 1], self.buf[length - 1]);
            if checksum(bytes) != sum {
                tracing::debug!("Soundcore: a packet of {length} bytes is not valid");
                self.buf.drain(..1);
                continue;
            }
            out.push(Packet { command: [bytes[5], bytes[6]], body: bytes[HEADER..].to_vec(), refused });
            self.buf.drain(..length);
        }
    }
}

/// The setting's own read answered: one byte, 0 off
fn ldac_answer(p: &Packet) -> Option<bool> {
    match *p.body {
        [value] if p.command == LDAC_READ && !p.refused => Some(value != 0),
        _ => None,
    }
}

/// The model's digits in the service UUID (the last five)
fn model_digits(uuid: &str) -> Option<u32> {
    let digits = uuid.get(uuid.len().checked_sub(5)?..)?;
    u32::from_str_radix(digits, 16).ok()
}

/// The setting in the state of a model whose layout is known
#[cfg(test)]
fn ldac_in_state(model: Option<u32>, state: &[u8]) -> Option<bool> {
    Model::of(model)?.ldac(state)
}

/// Multipoint in the state of a model whose layout is known: 1 on, 0 off
fn multipoint_in_state(model: Option<u32>, state: &[u8]) -> Option<bool> {
    Model::of(model)?.dual(state)
}

/// The service UUID the records give, of the earbuds' own service
fn own_service(records: &[bt_host::SdpRecord]) -> Option<&str> {
    let prefix = SERVICES.trim_end_matches('*');
    records
        .iter()
        .flat_map(|r| &r.classes)
        .find(|c| c.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix)))
        .map(String::as_str)
}

/// Where the control channel is: the UUID of the earbuds' own service and
/// its model's digits, else the Serial Port; and whether the SDP records
/// were read
fn places(host: &BtHost, addr: [u8; 6]) -> (Vec<Place>, Option<u32>, bool) {
    let mut records = None;
    for _ in 0..RECORDS_TRIES {
        match host.device_services(addr) {
            Ok(r) => {
                records = Some(r);
                break;
            }
            Err(bt_host::ServicesError::Busy) => std::thread::sleep(RECORDS_RETRY),
            Err(e) => {
                tracing::info!("Soundcore: SDP records not known ({e:?})");
                break;
            }
        }
    }
    let own = records.as_deref().and_then(own_service);
    let mut places = Vec::new();
    if let Some(uuid) = own.and_then(bt_host::parse_uuid) {
        places.push(Place::Uuid(uuid));
    }
    places.push(Place::Service(SERIAL_PORT));
    let model = own.and_then(model_digits);
    tracing::info!(
        "Soundcore: {}",
        match model {
            Some(m) => format!("their own service, model digits {m:05X}"),
            None => "no service of their own listed, trying the Serial Port".into(),
        }
    );
    (places, model, records.is_some())
}

/// Why a wait ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wait {
    Timeout,
    /// The channel closed: the earbuds went away, or restart
    Closed,
}

/// The LDAC setting as read
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ldac {
    On,
    Off,
    /// The earbuds answer the state but report the setting nowhere known
    Unknown,
    /// The model has no such setting, the earbuds refuse it, or their state
    /// is a list of records (whose writes are not known): never written
    Unsupported,
}

/// The control channel to the earbuds; closed when dropped
struct Link<'a> {
    channel: Channel<'a>,
    packets: Packets,
    inbox: VecDeque<Packet>,
    model: Option<u32>,
}

impl<'a> Link<'a> {
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let (places, model, _) = places(host, addr);
        let channel = Channel::open(host, addr, "Soundcore", &places)?;
        Some(Link { channel, packets: Packets::default(), inbox: VecDeque::new(), model })
    }

    /// Reads what comes until `deadline` once
    fn pump(&mut self, deadline: Instant) -> Result<(), Wait> {
        let data = match self.channel.receive(deadline) {
            Received::Data(d) => d,
            Received::Timeout => return Err(Wait::Timeout),
            Received::Closed => return Err(Wait::Closed),
        };
        for p in self.packets.feed(&data) {
            tracing::debug!("Soundcore: received {:02X?} ({} bytes)", p.command, p.body.len());
            if self.inbox.len() == MAX_INBOX {
                self.inbox.pop_front();
            }
            self.inbox.push_back(p);
        }
        Ok(())
    }

    /// Sends a packet and waits for one that `wanted` accepts; the same
    /// packet again after each wait
    fn exchange(&mut self, bytes: &[u8], wanted: impl Fn(&Packet) -> bool, waits: &[Duration]) -> Result<Packet, Wait> {
        if !allowed(bytes) {
            return Err(Wait::Timeout);
        }
        for &wait in waits {
            if !self.channel.send(bytes.to_vec()) {
                return Err(Wait::Closed);
            }
            let deadline = Instant::now() + wait;
            loop {
                if let Some(i) = self.inbox.iter().position(&wanted) {
                    return Ok(self.inbox.remove(i).unwrap_or_else(|| unreachable!()));
                }
                match self.pump(deadline) {
                    Ok(()) => {}
                    Err(Wait::Timeout) => break,
                    Err(Wait::Closed) => return Err(Wait::Closed),
                }
            }
        }
        Err(Wait::Timeout)
    }

    /// The setting, from the state or its own read. Err: the state is not
    /// answered (not their protocol, or the channel closed).
    fn read_ldac(&mut self) -> Result<Ldac, Wait> {
        let state = match self.exchange(&packet(STATE, &[]), |p| p.command == STATE, &STATE_WAITS) {
            Ok(p) if p.refused => {
                tracing::info!("Soundcore: the state request refused");
                return Ok(Ldac::Unsupported);
            }
            Ok(p) => p.body,
            Err(e) => {
                if e == Wait::Timeout {
                    tracing::info!("Soundcore: no answer to the state request");
                }
                return Err(e);
            }
        };
        match ldac_from_state(self.model, &state) {
            FromState::Read(on) => return Ok(if on { Ldac::On } else { Ldac::Off }),
            FromState::Unsupported => return Ok(Ldac::Unsupported),
            FromState::OwnRead => {}
        }
        let wanted = |p: &Packet| ldac_answer(p).is_some() || (p.refused && p.command == LDAC_READ);
        match self.exchange(&packet(LDAC_READ, &[]), wanted, &LDAC_READ_WAITS) {
            Ok(p) if p.refused => {
                tracing::info!("Soundcore: the LDAC read refused, no such setting");
                Ok(Ldac::Unsupported)
            }
            Ok(p) => {
                let on = ldac_answer(&p) == Some(true);
                tracing::info!("Soundcore: LDAC is {}", on_off(on));
                Ok(if on { Ldac::On } else { Ldac::Off })
            }
            Err(Wait::Timeout) => {
                tracing::info!("Soundcore: the state ({} bytes) answered, the LDAC setting not reported", state.len());
                Ok(Ldac::Unknown)
            }
            Err(Wait::Closed) => Err(Wait::Closed),
        }
    }

    /// Writes the setting. True when the earbuds took it, also when they end
    /// the link for it, or when they do not answer: a new connection tells.
    fn write_ldac(&mut self, on: bool) -> bool {
        // A change they sent before is not the answer
        self.inbox.clear();
        let wanted = |p: &Packet| p.command == LDAC_WRITE || ldac_answer(p).is_some();
        match self.exchange(&packet(LDAC_WRITE, &[u8::from(on)]), wanted, &WRITE_WAITS) {
            Ok(p) if p.refused => {
                tracing::info!("Soundcore: the earbuds refused LDAC {}", on_off(on));
                false
            }
            Ok(p) => match ldac_answer(&p) {
                Some(now) if now != on => {
                    tracing::warn!(
                        "Soundcore: the earbuds did not take LDAC {} (they report it {})",
                        on_off(on),
                        on_off(now)
                    );
                    false
                }
                _ => {
                    tracing::info!("Soundcore: LDAC set {}", on_off(on));
                    true
                }
            },
            Err(Wait::Closed) => {
                tracing::info!("Soundcore: the control channel closed at the write");
                true
            }
            Err(Wait::Timeout) => {
                tracing::info!("Soundcore: no answer to the LDAC write");
                true
            }
        }
    }
}

/// What a state tells of the LDAC setting
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FromState {
    Read(bool),
    /// No such setting, or one whose write is not known: never written
    Unsupported,
    /// Not in the state: its own read is asked
    OwnRead,
}

fn ldac_from_state(model: Option<u32>, state: &[u8]) -> FromState {
    if model.is_some_and(|m| RECORD_MODELS.contains(&m)) || is_records(state) {
        tracing::info!("Soundcore: the state ({} bytes) is a list of records; LDAC is not written", state.len());
        return FromState::Unsupported;
    }
    let Some(m) = Model::of(model) else { return FromState::OwnRead };
    if m.ldac == LdacAt::Nowhere {
        tracing::info!("Soundcore: this model has no LDAC");
        return FromState::Unsupported;
    }
    // Turning LDAC on may end multipoint: the stream's control session
    // reads it again after the new connection
    if let Some(on) = m.dual(state) {
        tracing::info!("Soundcore: multipoint is {}", on_off(on));
    }
    if let Some(on) = m.ldac(state) {
        tracing::info!("Soundcore: LDAC is {} (state of {} bytes)", on_off(on), state.len());
        return FromState::Read(on);
    }
    if matches!(m.ldac, LdacAt::State(_)) {
        tracing::info!("Soundcore: the state ({} bytes) is not laid out as this model's", state.len());
    }
    FromState::OwnRead
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

/// Asks for LDAC turned on ([`CodecSwitch::ask`])
fn ask(host: &BtHost, addr: [u8; 6], codec: CodecKind) -> Asked {
    if codec != CodecKind::Ldac {
        return Asked::Nothing;
    }
    let Some(mut link) = Link::open(host, addr) else { return Asked::Nothing };
    match link.read_ldac() {
        Ok(Ldac::On) => Asked::AlreadySet,
        Ok(Ldac::Off) if link.write_ldac(true) => Asked::Written(0),
        // Not read: off, since the earbuds list LDAC whenever it is on, and
        // they are asked only when they do not
        Ok(Ldac::Unknown) => {
            tracing::info!("Soundcore: LDAC taken as off, as they do not list it");
            if link.write_ldac(true) { Asked::Written(0) } else { Asked::Nothing }
        }
        Ok(Ldac::Off | Ldac::Unsupported) | Err(_) => Asked::Nothing,
    }
}

/// Sets the value read before back ([`CodecSwitch::set_back`])
fn set_back(host: &BtHost, addr: [u8; 6], before: u32) -> bool {
    let before = before != 0;
    let Some(mut link) = Link::open(host, addr) else { return false };
    match link.read_ldac() {
        Ok(Ldac::On) if before => false,
        Ok(Ldac::Off) if !before => false,
        Ok(Ldac::Unsupported) => false,
        // Not read: written, it is not known to be as before
        Ok(_) => link.write_ldac(before),
        Err(_) => false,
    }
}

/// The equalizer's writes: the whole configuration, and the same with the
/// derived curve after it
const EQ_WRITE: [u8; 2] = [0x02, 0x81];
const EQ_WRITE_DRC: [u8; 2] = [0x02, 0x83];
/// The preset id of the custom curve
const EQ_CUSTOM: [u8; 2] = [0xFE, 0xFE];
/// A band's byte at 0 dB: the byte is 120 + tenths of a dB
const EQ_ZERO: i16 = 120;
/// The bands shown, low to high
const EQ_HZ: [u32; 8] = [100, 200, 400, 800, 1600, 3200, 6400, 12800];
/// The two bands a 10-band channel has beyond those, as presets carry them
const EQ_HIDDEN: [u8; 2] = [0x78, 0x00];

/// The presets, by id, as the app names them
const EQ_PRESETS: [&str; 22] = [
    "Soundcore Signature",
    "Acoustic",
    "Bass Booster",
    "Bass Reducer",
    "Classical",
    "Podcast",
    "Dance",
    "Deep",
    "Electronic",
    "Flat",
    "Hip Hop",
    "Jazz",
    "Latin",
    "Lounge",
    "Piano",
    "Pop",
    "RnB",
    "Rock",
    "Small Speakers",
    "Spoken Word",
    "Treble Booster",
    "Treble Reducer",
];

/// Each preset's curve, dB per band shown
const EQ_CURVES: [[i8; 8]; 22] = [
    [0, 0, 0, 0, 0, 0, 0, 0],
    [4, 1, 2, 2, 4, 4, 4, 2],
    [4, 3, 1, 0, 0, 0, 0, 0],
    [-4, -3, -1, 0, 0, 0, 0, 0],
    [3, 3, -2, -2, 0, 2, 3, 4],
    [-3, 2, 4, 4, 3, 2, 0, -2],
    [2, -3, -1, 1, 2, 2, 1, -3],
    [2, 1, 3, 3, 2, -2, -4, -5],
    [3, 2, -2, 2, 1, 2, 3, 3],
    [-2, -2, -1, 0, 0, 0, -2, -2],
    [2, 3, -1, -1, 2, -1, 2, 3],
    [2, 2, -2, -2, 0, 2, 3, 4],
    [0, 0, -2, -2, -2, 0, 3, 5],
    [-1, 2, 4, 3, 0, -2, 2, 1],
    [0, 3, 3, 2, 4, 5, 3, 4],
    [-1, 1, 3, 3, 1, -1, -2, -3],
    [6, 2, -2, -2, 2, 3, 3, 4],
    [3, 2, -1, -1, 1, 3, 3, 3],
    [4, 3, 1, 0, -2, -3, -4, -4],
    [-3, -2, 1, 2, 2, 1, 0, -3],
    [-2, -2, -2, -1, 1, 2, 2, 4],
    [0, 0, 0, -2, -3, -4, -4, -6],
];
/// Rock on the newer models: the rest of their presets are the same
const EQ_ROCK: usize = 0x11;
const EQ_ROCK_NEWER: [i8; 8] = [3, 2, -1, -1, 1, 3, 4, 5];

/// Where a model's state holds its equalizer, and how it is written
struct EqLayout {
    /// The model's digits in the service UUID
    model: u32,
    /// Where the state holds the serial number, which starts with the
    /// model's number and so confirms the layout; None: not checked
    serial: Option<usize>,
    /// Where the state holds the preset id (2 bytes), the channels after it
    at: usize,
    channels: usize,
    /// Bands per channel: the 8 shown, or 10
    bands: usize,
    /// The derived curve follows the gains ([`EQ_WRITE_DRC`])
    drc: bool,
    /// Custom bands can be set; else presets only
    custom: bool,
    /// The newer models' presets ([`EQ_ROCK_NEWER`])
    newer: bool,
}

const EQ_ROW: EqLayout =
    EqLayout { model: 0, serial: None, at: 0, channels: 1, bands: 8, drc: false, custom: true, newer: false };

const EQ_LAYOUTS: &[EqLayout] = &[
    // Life Q35 (A3027), Life Q30 (A3028), Life 2 Neo (A3033)
    EqLayout { model: 0xB3027, at: 2, ..EQ_ROW },
    EqLayout { model: 0xB3028, at: 2, ..EQ_ROW },
    // Life Q30 again: its service ends in 302A
    EqLayout { model: 0xB302A, at: 2, ..EQ_ROW },
    EqLayout { model: 0xB3033, at: 2, ..EQ_ROW },
    // Vortex (A3031)
    EqLayout { model: 0xB3031, at: 6, channels: 2, ..EQ_ROW },
    // Life Dot 2 NC (A3931)
    EqLayout { model: 0xB3931, at: 6, channels: 2, drc: true, ..EQ_ROW },
    // Q20i (A3004)
    EqLayout { model: 0xB3004, serial: Some(7), at: 23, bands: 10, drc: true, ..EQ_ROW },
    // P30i (A3959), A20i (A3948), P20i (A3949, presets only); their state
    // must check out as the model's too ([`Model::check`])
    EqLayout { model: 0xB3959, serial: Some(16), at: 32, bands: 10, drc: true, newer: true, ..EQ_ROW },
    EqLayout { model: 0xB3948, serial: Some(16), at: 32, bands: 10, drc: true, newer: true, ..EQ_ROW },
    EqLayout { model: 0xB3949, serial: Some(16), at: 32, bands: 10, drc: true, newer: true, custom: false, ..EQ_ROW },
];

/// An equalizer asked for: preset id, gains (tenths of a dB)
type EqAsked = ([u8; 2], [i16; 8]);

/// The equalizer as a state holds it
#[derive(Debug, Clone, PartialEq, Eq)]
struct Eq {
    preset: [u8; 2],
    /// The bands shown, tenths of a dB, of the first channel
    gains: [i16; 8],
    /// Each channel's bands beyond those shown (10-band layouts)
    hidden: Vec<[u8; 2]>,
}

impl EqLayout {
    fn of(model: Option<u32>) -> Option<&'static EqLayout> {
        EQ_LAYOUTS.iter().find(|l| Some(l.model) == model)
    }

    fn write(&self) -> [u8; 2] {
        if self.drc { EQ_WRITE_DRC } else { EQ_WRITE }
    }

    /// The equalizer in a state of this layout
    fn read(&self, state: &[u8]) -> Option<Eq> {
        if Model::of(Some(self.model)).is_some_and(|m| !m.check(state)) {
            return None;
        }
        if let Some(serial) = self.serial {
            let number = format!("{:04X}", self.model & 0xFFFF);
            (state.get(serial..serial + 4)? == number.as_bytes()).then_some(())?;
        }
        let bytes = state.get(self.at..self.at + 2 + self.channels * self.bands)?;
        let preset = [bytes[0], bytes[1]];
        // A preset id not known: not the layout thought
        if preset != EQ_CUSTOM && (preset[1] != 0 || usize::from(preset[0]) >= EQ_PRESETS.len()) {
            return None;
        }
        let channels: Vec<&[u8]> = bytes[2..].chunks(self.bands).collect();
        // A first channel of FF bytes: none
        if channels[0][..8].contains(&0xFF) {
            return None;
        }
        let mut gains = [0i16; 8];
        for (g, &b) in gains.iter_mut().zip(channels[0]) {
            *g = i16::from(b) - EQ_ZERO;
        }
        let hidden = channels.iter().filter(|c| c.len() == 10).map(|c| [c[8], c[9]]).collect();
        Some(Eq { preset, gains, hidden })
    }

    /// A write: `preset`, `gains` (tenths of a dB) on every channel; a
    /// 10-band channel's last two bands from `hidden`, else as presets
    /// carry them; the derived curve after it if the model takes one
    fn body(&self, preset: [u8; 2], gains: &[i16; 8], hidden: &[[u8; 2]]) -> Vec<u8> {
        let bytes = gains.map(|g| (g + EQ_ZERO).clamp(0, 254) as u8);
        let mut body = preset.to_vec();
        for c in 0..self.channels {
            body.extend(bytes);
            if self.bands == 10 {
                body.extend(hidden.get(c).copied().unwrap_or(EQ_HIDDEN));
            }
        }
        if self.drc {
            let curve = drc(gains);
            for _ in 0..self.channels {
                body.extend(curve);
                if self.bands == 10 {
                    body.extend(EQ_HIDDEN);
                }
            }
        }
        body
    }

    fn status(&self, eq: &Eq) -> ipc::EqStatus {
        ipc::EqStatus {
            presets: EQ_PRESETS.iter().map(|s| s.to_string()).collect(),
            preset: (eq.preset != EQ_CUSTOM).then_some(u32::from(eq.preset[0])),
            bands: if self.custom {
                EQ_HZ.iter().map(|&hz| ipc::EqBand { hz, min: -60, max: 60, step: 10 }).collect()
            } else {
                Vec::new()
            },
            gains: if self.custom { eq.gains.to_vec() } else { Vec::new() },
        }
    }

    /// A preset's curve in tenths of a dB
    fn curve(&self, id: usize) -> Option<[i16; 8]> {
        let curve = if self.newer && id == EQ_ROCK { &EQ_ROCK_NEWER } else { EQ_CURVES.get(id)? };
        Some(curve.map(|db| i16::from(db) * 10))
    }
}

/// The derived curve the earbuds take after the gains: each band a mix of
/// all eight, in tenths of a dB, as a byte (120 + tenths)
fn drc(gains: &[i16; 8]) -> [u8; 8] {
    const S: f64 = 0.85;
    const L: f64 = 0.95;
    const N: f64 = -0.81 * S;
    const MIX: [[f64; 8]; 8] = [
        [1.26, -0.71 * S, 0.177, -0.0494, 0.0345, -0.0197, 0.0075, -0.00217],
        [-0.71 * S, 1.73 * L, N, 0.204, -0.068, 0.045, -0.0235, 0.0075],
        [0.177, N, 1.73 * L, N, 0.208, -0.07, 0.045, -0.0197],
        [-0.0494, 0.204, N, 1.73 * L, -0.82 * S, 0.208, -0.068, 0.0345],
        [0.0345, -0.068, 0.208, -0.82 * S, 1.73 * L, N, 0.204, -0.0494],
        [-0.0197, 0.045, -0.07, 0.208, N, 1.73 * L, N, 0.177],
        [0.0075, -0.0235, 0.045, -0.068, 0.204, N, 1.83 * L, -0.71 * S],
        [-0.00217, 0.0075, -0.0197, 0.0345, -0.0494, 0.177, -0.71 * S, 1.5],
    ];
    MIX.map(|row| {
        let tenths: f64 = row.iter().zip(gains).map(|(a, &g)| a * f64::from(g) / 10.0).sum();
        (f64::from(EQ_ZERO) + tenths.round()).clamp(0.0, 254.0) as u8
    })
}

/// A preset's curve in tenths of a dB, as most models take it
#[cfg(test)]
fn preset_gains(id: usize) -> Option<[i16; 8]> {
    EQ_ROW.curve(id)
}

/// The batteries in a state of a model whose layout is known; a state that
/// does not check out changes nothing
fn batteries_in_state(model: Option<&Model>, state: &[u8], out: &mut Out) {
    if let Some([left, right, case]) = model.and_then(|m| m.batteries(state)) {
        [out.status.left, out.status.right, out.status.case] = [left, right, case];
    }
}

/// Levels or charging the earbuds report on their own, of a model whose
/// scale is known
fn on_battery(model: Option<&Model>, p: &Packet, out: &mut Out) {
    let Some(m) = model else { return };
    let buds = [&mut out.status.left, &mut out.status.right];
    match p.command {
        BATTERY => {
            let Some(levels) = m.levels(&p.body) else { return };
            for (bud, level) in buds.into_iter().zip(levels) {
                let charging = bud.is_some_and(|b| b.charging);
                *bud = level.map(|percent| ipc::BudBattery { percent, charging });
            }
        }
        // Earbuds only: left and right, 1 charging
        _ => {
            let (Head::Earbuds, &[l, r]) = (m.head, &p.body[..]) else { return };
            if l > 1 || r > 1 {
                return;
            }
            for (bud, charging) in buds.into_iter().zip([l, r]) {
                if let Some(b) = bud {
                    b.charging = charging == 1;
                }
            }
        }
    }
}

/// Noise control ([`super::Vendor::control`])
pub const CONTROL: Control =
    Control { places: control_places, protocol: |places| Box::new(Noise::new(model_of(places))) };

/// The model's digits, from their own service among the places
fn model_of(places: &[Place]) -> Option<u32> {
    places.iter().find_map(|p| match p {
        Place::Uuid(u) => model_digits(&bt_host::uuid_str(u)),
        _ => None,
    })
}

/// Where the control channel is ([`Control::places`]); their own service
/// first, which tells [`CONTROL`]'s protocol the model. SDP records not
/// read (another query busy, say): no place yet, so the next open looks
/// again, rather than the Serial Port alone for the rest of the stream.
fn control_places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    let (places, _, read) = places(host, addr);
    if read { places } else { Vec::new() }
}

/// The sound mode's read, answered by some models only, and its report when
/// it changes on the earbuds
const NOISE_READ: [u8; 2] = [0x06, 0x01];
const NOISE_WRITE: [u8; 2] = [0x06, 0x81];

/// The ambient mode, the sound mode's first byte
const AMBIENT_NC: u8 = 0x00;
const AMBIENT_TRANSPARENCY: u8 = 0x01;
const AMBIENT_NORMAL: u8 = 0x02;
/// Noise cancelling for flights, on the models that have it
const AMBIENT_NC_FLIGHT: u8 = 0x03;
/// Noise cancelling chosen by hand or adapting itself
const NC_MANUAL: u8 = 0x00;
const NC_ADAPTIVE: u8 = 0x01;

/// The sound mode's own read: one try, as many models never answer it
const NOISE_READ_WAIT: Duration = Duration::from_secs(1);
/// From a write's acknowledgement to its read-back: the earbuds may change
/// other bytes of the sound mode themselves, and some report nothing
const READ_BACK: Duration = Duration::from_millis(500);

/// The ambient mode, the first byte of every model's sound mode
fn ambient(bytes: &[u8]) -> Option<NoiseMode> {
    match *bytes.first()? {
        AMBIENT_NC => Some(NoiseMode::NoiseCancellation),
        AMBIENT_TRANSPARENCY => Some(NoiseMode::Transparency),
        AMBIENT_NORMAL => Some(NoiseMode::Off),
        _ => None,
    }
}

/// The writes: sent once, never again ([`WRITE_WAIT`])
fn is_write(command: [u8; 2]) -> bool {
    [NOISE_WRITE, MULTIPOINT_WRITE, EQ_WRITE, EQ_WRITE_DRC].contains(&command)
}

/// The sound mode of a model, and where its state holds it
struct Layout {
    /// The model's digits in the service UUID (a variant has digits of its
    /// own)
    model: u32,
    /// Where the state holds the sound mode
    at: usize,
    /// Where the state holds the length of the block before the sound mode,
    /// counted from this byte: it must lead to `at`, else the state is laid
    /// out otherwise (another firmware) and nothing is written. None: a
    /// layout without it, whose bytes are checked instead.
    length_at: Option<usize>,
    /// Its length in bytes: a write is always this long
    len: usize,
    /// Where it holds manual or adaptive noise cancelling, if it has both
    nc_mode: Option<usize>,
    /// Written; else the mode is only logged
    writable: bool,
    /// A byte written with its lowest bit only: the others report status
    low_bit: Option<usize>,
    /// A byte written as 1 where it reads 1, else as 0
    flag: Option<usize>,
    /// A byte written as FF
    ff: Option<usize>,
    /// A write starts from the sound mode the earbuds report, never from
    /// the one in their state (a byte there may read otherwise)
    from_report: bool,
    /// The ambient mode 3 is a kind of noise cancelling
    flight: bool,
}

const ROW: Layout = Layout {
    model: 0,
    at: 0,
    length_at: None,
    len: 0,
    nc_mode: None,
    writable: false,
    low_bit: None,
    flag: None,
    ff: None,
    from_report: false,
    flight: false,
};

/// A model of the older 4-byte layout: noise cancelling's scene,
/// transparency's kind, a level
const fn four(model: u32, at: usize, writable: bool) -> Layout {
    Layout { model, at, len: 4, writable, ..ROW }
}

/// Written only for the models whose writes were seen taken; the others'
/// mode is only logged
const LAYOUTS: &[Layout] = &[
    // Liberty 4 NC (A3947)
    Layout {
        model: 0xB3947,
        at: 126,
        length_at: Some(108),
        len: 7,
        nc_mode: Some(3),
        writable: true,
        low_bit: Some(4),
        ..ROW
    },
    // Liberty 4 (A3953): the wind byte's lowest bit only
    Layout { model: 0xB3953, at: 121, length_at: Some(103), len: 6, writable: true, low_bit: Some(4), ..ROW },
    // Liberty 4 Pro (A3954): a noise slider instead of a sub-mode
    Layout {
        model: 0xB3954,
        at: 125,
        length_at: Some(115),
        len: 5,
        writable: true,
        ff: Some(4),
        from_report: true,
        flight: true,
        ..ROW
    },
    // Liberty 5 (A3957)
    Layout { model: 0xB3957, at: 119, length_at: Some(109), len: 7, nc_mode: Some(3), writable: true, ..ROW },
    // Space A40 (A3936)
    Layout { model: 0xB3936, at: 117, length_at: Some(103), len: 6, nc_mode: Some(3), writable: true, ..ROW },
    // P40i (A3955)
    Layout { model: 0xB3955, at: 119, length_at: Some(109), len: 7, nc_mode: Some(3), ..ROW },
    // P30i (A3959), and R50i NC, a variant of it
    Layout {
        model: 0xB3959,
        at: 64,
        length_at: Some(54),
        len: 7,
        nc_mode: Some(3),
        writable: true,
        low_bit: Some(4),
        flag: Some(5),
        ..ROW
    },
    Layout { model: 0xB395B, at: 64, length_at: Some(54), len: 7, nc_mode: Some(3), ..ROW },
    // P31i (D1202), and R60i NC, a variant of it
    Layout { model: 0xD1202, at: 119, length_at: Some(109), len: 8, nc_mode: Some(3), ..ROW },
    Layout { model: 0x1202C, at: 119, length_at: Some(109), len: 8, nc_mode: Some(3), ..ROW },
    // Sport X20 (A3968): the last byte FF
    Layout {
        model: 0xB3968,
        at: 117,
        length_at: Some(109),
        len: 6,
        nc_mode: Some(3),
        writable: true,
        ff: Some(5),
        ..ROW
    },
    // Liberty 3 Pro (A3952)
    Layout { model: 0xB3952, at: 121, length_at: Some(103), len: 6, nc_mode: Some(3), writable: true, ..ROW },
    // Space One (A3035), Space One Pro (A3062)
    Layout { model: 0xB3035, at: 69, length_at: Some(65), len: 6, nc_mode: Some(3), writable: true, ..ROW },
    Layout { model: 0xB3062, at: 69, length_at: Some(65), len: 6, nc_mode: Some(3), writable: true, ..ROW },
    // Space Q45 (A3040)
    Layout { model: 0xB3040, at: 49, length_at: Some(45), len: 6, nc_mode: Some(3), writable: true, ..ROW },
    // Space 2 (D1402): no sub-mode
    Layout { model: 0xD1402, at: 71, length_at: Some(65), len: 6, writable: true, ..ROW },
    // Life Q30 (A3028, its service ending in 302A); Life Q35 (A3027),
    // Life Tune (A3029), Life Tune Pro (A3030), Life Q20+ (A3045)
    four(0xB302A, 35, true),
    four(0xB3027, 35, false),
    four(0xB3029, 35, false),
    four(0xB3030, 35, false),
    four(0xB3045, 35, false),
    // Life Note 3 (A3933), Life P3 (A3939), Sport X10 (A3961), Dot 3i
    // (A3982), Note 3i (A3983), A3i (A3992), P3i (A3993)
    four(0xB3933, 116, false),
    four(0xB3939, 116, false),
    four(0xB3961, 116, false),
    four(0xB3982, 116, false),
    four(0xB3983, 116, false),
    four(0xB3992, 116, false),
    four(0xB3993, 116, false),
    // Life Dot 2 NC (A3931), Life A2 NC (A3935), Vortex (A3031)
    four(0xB3931, 36, false),
    four(0xB3935, 36, false),
    four(0xB3031, 36, false),
    // Liberty Air 2 Pro (A3951)
    four(0xB3951, 77, false),
];

impl Layout {
    fn of(model: Option<u32>) -> Option<&'static Layout> {
        LAYOUTS.iter().find(|l| Some(l.model) == model)
    }

    fn modes(&self) -> Vec<NoiseMode> {
        let mut modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        if self.nc_mode.is_some() {
            modes.push(NoiseMode::Adaptive);
        }
        modes
    }

    /// The mode a sound mode of this layout holds. Only of its own length:
    /// written back, a sound mode of another length would send bytes no
    /// source has seen.
    fn mode(&self, bytes: &[u8]) -> Option<NoiseMode> {
        if bytes.len() != self.len {
            return None;
        }
        if self.flight && bytes[0] == AMBIENT_NC_FLIGHT {
            return Some(NoiseMode::NoiseCancellation);
        }
        match ambient(bytes)? {
            NoiseMode::NoiseCancellation if self.nc_mode.is_some_and(|i| bytes[i] == NC_ADAPTIVE) => {
                Some(NoiseMode::Adaptive)
            }
            mode => Some(mode),
        }
    }

    /// The sound mode in a state of this layout, once its place checks out
    fn in_state<'a>(&self, state: &'a [u8]) -> Option<&'a [u8]> {
        if let Some(l) = self.length_at {
            (usize::from(*state.get(l)?) + l == self.at).then_some(())?;
        }
        let bytes = state.get(self.at..self.at + self.len)?;
        self.mode(bytes)?;
        // The older layout: a scene, a kind of transparency and a level
        if self.length_at.is_none() && !(bytes[1] <= 3 && bytes[2] <= 1 && (bytes[3] <= 10 || bytes[3] == 0xFF)) {
            return None;
        }
        Some(bytes)
    }

    /// `current` with `mode` in force, every other byte as it is but for
    /// those the model takes in a form of their own
    fn with(&self, current: &[u8], mode: NoiseMode) -> Vec<u8> {
        let mut out = current.to_vec();
        out[0] = match mode {
            NoiseMode::Off => AMBIENT_NORMAL,
            NoiseMode::Transparency => AMBIENT_TRANSPARENCY,
            NoiseMode::NoiseCancellation | NoiseMode::Adaptive => AMBIENT_NC,
        };
        if let Some(i) = self.nc_mode {
            match mode {
                NoiseMode::Adaptive => out[i] = NC_ADAPTIVE,
                // Another sub-mode (by hand, or for travel) stays
                NoiseMode::NoiseCancellation if out[i] == NC_ADAPTIVE => out[i] = NC_MANUAL,
                _ => {}
            }
        }
        self.own_forms(&mut out);
        out
    }

    fn own_forms(&self, bytes: &mut [u8]) {
        if let Some(i) = self.low_bit {
            bytes[i] &= 1;
        }
        if let Some(i) = self.flag {
            bytes[i] = u8::from(bytes[i] == 1);
        }
        if let Some(i) = self.ff {
            bytes[i] = 0xFF;
        }
    }

    /// The next sound mode to write on the way from `current` to `mode`;
    /// None: there. A sub-mode changes only while noise cancelling is on:
    /// noise cancelling comes first, the rest as it is.
    fn next_write(&self, current: &[u8], mode: NoiseMode) -> Option<Vec<u8>> {
        if self.mode(current) == Some(mode) {
            return None;
        }
        let target = self.with(current, mode);
        if current[0] != AMBIENT_NC && target[0] == AMBIENT_NC && self.nc_mode.is_some_and(|i| target[i] != current[i])
        {
            let mut first = current.to_vec();
            first[0] = AMBIENT_NC;
            self.own_forms(&mut first);
            return Some(first);
        }
        Some(target)
    }
}

/// A packet sent and waited for
struct Sent {
    bytes: Vec<u8>,
    /// Times sent
    tries: usize,
    until: Instant,
}

/// The noise control and multipoint protocol on one channel ([`Protocol`])
struct Noise {
    packets: Packets,
    model: Option<u32>,
    /// What the model's state holds
    info: Option<&'static Model>,
    layout: Option<&'static Layout>,
    /// The sound mode as last read (state or report)
    current: Option<Vec<u8>>,
    /// The sound mode as the earbuds last reported it themselves
    report: Option<Vec<u8>>,
    /// The last state held the sound mode where the model keeps it
    checked: bool,
    /// The state's sound mode was not where the model keeps it, logged
    check_failed: bool,
    /// The mode asked for, until written in full or given up
    asked: Option<NoiseMode>,
    waiting: Option<Sent>,
    /// A report stood for the acknowledgement of the write waited for,
    /// until then: an acknowledgement of it that comes after is not the
    /// next write's
    late_ack: Option<Instant>,
    /// A sound mode write acknowledged, until read back
    step: Option<Vec<u8>>,
    /// The read-back of `step` is sent then
    read_back: Option<Instant>,
    /// Not taken once: still offered
    missed: Vec<NoiseMode>,
    /// Not taken twice: not offered again until reported
    refused: Vec<NoiseMode>,
    /// Requests sent once the one waited for is done
    queue: VecDeque<Vec<u8>>,
    /// Multipoint asked for, and whether the earbuds acknowledged it
    multipoint: Option<(bool, bool)>,
    /// The earbuds refused a write of multipoint, the equalizer, or the
    /// state's request: not offered again
    multipoint_refused: bool,
    eq_refused: bool,
    state_refused: bool,
    eq_layout: Option<&'static EqLayout>,
    /// The equalizer as the state last reported it
    eq: Option<Eq>,
    /// The equalizer asked for (preset id, gains), and whether the earbuds
    /// acknowledged it
    eq_asked: Option<(EqAsked, bool)>,
    /// Some packet of Soundcore's came on the channel
    answered: bool,
    /// The state answered once
    state_seen: bool,
    /// The first reads are sent again then ([`SETTLE_AGAIN`])
    wake: Option<Instant>,
    /// Pauses taken so far
    rounds: usize,
    /// The first reads went unanswered after every pause
    settled_out: bool,
    /// A mode not offered (a model not written, or not known), as last
    /// logged
    logged: Option<NoiseMode>,
}

impl Noise {
    fn new(model: Option<u32>) -> Noise {
        Noise {
            packets: Packets::default(),
            model,
            info: Model::of(model),
            layout: Layout::of(model),
            current: None,
            report: None,
            checked: false,
            check_failed: false,
            asked: None,
            waiting: None,
            late_ack: None,
            step: None,
            read_back: None,
            missed: Vec::new(),
            refused: Vec::new(),
            queue: VecDeque::new(),
            multipoint: None,
            multipoint_refused: false,
            eq_refused: false,
            state_refused: false,
            eq_layout: EqLayout::of(model),
            eq: None,
            eq_asked: None,
            answered: false,
            state_seen: false,
            wake: None,
            rounds: 0,
            settled_out: false,
            logged: None,
        }
    }

    /// Nothing is known to read or write on this model
    fn nothing_known(&self) -> bool {
        !self.reads_state()
    }

    /// Whether the sound mode is offered: a model written, whose state held
    /// it where the model keeps it, and, where a write starts from their
    /// report, once they reported it
    fn offered(&self) -> bool {
        self.layout.is_some_and(|l| l.writable && (!l.from_report || self.report.is_some())) && self.checked
    }

    /// The bytes a write starts from
    fn base(&self) -> Option<&Vec<u8>> {
        if self.layout?.from_report { self.report.as_ref() } else { self.current.as_ref() }
    }

    /// The reads that start noise control, while still unanswered
    fn first_reads(&self) -> Vec<[u8; 2]> {
        if self.reads_state() && !self.state_seen { vec![STATE] } else { Vec::new() }
    }

    /// A read given up on: while the first reads are unanswered, they are
    /// sent again after a pause, a longer one each round
    fn unanswered(&mut self, now: Instant) {
        if self.first_reads().is_empty() || self.wake.is_some() || self.settled_out {
            return;
        }
        match SETTLE_AGAIN.get(self.rounds) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("Soundcore: no answer yet, reading again in {} s", pause.as_secs());
                self.wake = Some(now + pause);
            }
            None => {
                self.settled_out = true;
                if !self.answered {
                    tracing::info!("Soundcore: nothing answers on this channel");
                }
            }
        }
    }

    /// A mode not offered: logged only
    fn log_mode(&mut self, mode: Option<NoiseMode>) {
        let Some(m) = mode.filter(|_| mode != self.logged) else { return };
        tracing::info!("Soundcore: the earbuds report {m:?}; not offered on this model");
        self.logged = mode;
    }

    /// The state answered: the equalizer, for the models whose layout is
    /// known
    fn on_eq_state(&mut self, body: &[u8], out: &mut Out) {
        if self.eq_refused {
            return;
        }
        let Some(eq) = self.eq_layout.and_then(|l| l.read(body).map(|eq| (l, eq))) else { return };
        let (layout, eq) = eq;
        if self.eq.is_none() {
            tracing::info!("Soundcore: equalizer reported");
        }
        if let Some((asked, true)) = self.eq_asked {
            if (eq.preset, eq.gains) == asked {
                tracing::info!("Soundcore: equalizer in force");
            } else {
                tracing::info!("Soundcore: equalizer not taken");
            }
            self.eq_asked = None;
        }
        out.status.eq = Some(layout.status(&eq));
        self.eq = Some(eq);
    }

    fn on_eq_ack(&mut self) {
        let Some(layout) = self.eq_layout else { return };
        if !self.waiting_for(layout.write()) {
            return;
        }
        self.waiting = None;
        if let Some((_, acked)) = self.eq_asked.as_mut() {
            *acked = true;
            self.queue.push_front(packet(STATE, &[]));
        }
    }

    /// Writes the equalizer: `preset` and its curve
    fn write_eq(&mut self, preset: [u8; 2], gains: [i16; 8], out: &mut Out) {
        let Some(layout) = self.eq_layout.filter(|_| !self.eq_refused) else { return };
        // The bands not shown as the state reported them: none read, none
        // written
        let Some(eq) = &self.eq else { return };
        let body = layout.body(preset, &gains, &eq.hidden);
        let write = layout.write();
        self.queue.retain(|b| b[5..7] != write);
        self.queue.push_back(packet(write, &body));
        self.eq_asked = Some(((preset, gains), false));
        self.next(out);
    }

    fn send(&mut self, bytes: Vec<u8>, out: &mut Out) {
        if !allowed(&bytes) {
            return;
        }
        out.send(bytes.clone());
        let command = [bytes[5], bytes[6]];
        let wait = if is_write(command) {
            WRITE_WAIT
        } else if command == NOISE_READ {
            NOISE_READ_WAIT
        } else {
            STATE_WAITS[0]
        };
        self.waiting = Some(Sent { bytes, tries: 1, until: Instant::now() + wait });
    }

    /// Once nothing is waited for: the next step of a sound mode asked
    /// for, else the next request queued
    fn next(&mut self, out: &mut Out) {
        if self.waiting.is_none() && self.step.is_none() && self.asked.is_some() {
            self.write_next(out);
        }
        if self.waiting.is_none()
            && let Some(bytes) = self.queue.pop_front()
        {
            self.send(bytes, out);
        }
    }

    fn has_multipoint(&self) -> bool {
        self.info.is_some_and(|m| m.dual.is_some()) && !self.multipoint_refused
    }

    /// The state is read: for the sound mode, the batteries, multipoint or
    /// the equalizer
    fn reads_state(&self) -> bool {
        (self.layout.is_some() || self.info.is_some() || self.eq_layout.is_some()) && !self.state_refused
    }

    /// A command the earbuds refused: the setting is not there
    fn on_refused(&mut self, command: [u8; 2], out: &mut Out) {
        if self.waiting_for(command) {
            self.waiting = None;
        }
        match command {
            NOISE_WRITE => {
                self.step = None;
                self.read_back = None;
                if let Some(mode) = self.asked.take() {
                    tracing::info!("Soundcore: {mode:?} refused, no longer offered");
                    self.refused.push(mode);
                    self.update_modes(out);
                }
            }
            MULTIPOINT_WRITE => {
                tracing::info!("Soundcore: multipoint refused, no longer offered");
                self.multipoint = None;
                self.multipoint_refused = true;
                out.status.multipoint = None;
            }
            EQ_WRITE | EQ_WRITE_DRC => {
                tracing::info!("Soundcore: equalizer refused, no longer offered");
                self.eq_asked = None;
                self.eq_refused = true;
                out.status.eq = None;
            }
            STATE => {
                tracing::info!("Soundcore: the state request refused, nothing to control");
                self.state_refused = true;
                self.queue.clear();
            }
            _ => tracing::debug!("Soundcore: {command:02X?} refused"),
        }
    }

    /// The LDAC setting changed (on their own, or by another device):
    /// multipoint may have changed with it, so the state is read again
    fn on_ldac_change(&mut self) {
        let state = packet(STATE, &[]);
        if self.has_multipoint()
            && self.state_seen
            && !self.queue.contains(&state)
            && !self.waiting.as_ref().is_some_and(|w| w.bytes == state)
        {
            self.queue.push_back(state);
        }
    }

    /// The state answered: the sound mode, multipoint and the equalizer,
    /// for the models whose layout is known
    fn on_state(&mut self, body: &[u8], out: &mut Out) {
        if self.waiting_for(STATE) {
            self.waiting = None;
        }
        self.state_seen = true;
        if let Some(layout) = self.layout {
            match layout.in_state(body) {
                Some(bytes) => {
                    if !self.checked && self.check_failed {
                        tracing::info!("Soundcore: the sound mode is where this model keeps it again");
                    }
                    self.checked = true;
                    self.check_failed = false;
                    self.on_sound_mode(layout, bytes, false, out);
                }
                None => self.not_in_place(body.len(), out),
            }
        }
        self.on_eq_state(body, out);
        batteries_in_state(self.info, body, out);
        if self.multipoint_refused {
            return;
        }
        let Some(on) = multipoint_in_state(self.model, body) else { return };
        if out.status.multipoint.is_none() {
            tracing::info!("Soundcore: multipoint reported ({})", on_off(on));
        }
        // Read back after the acknowledgement: the ask ends either way
        if let Some((asked, true)) = self.multipoint {
            if asked == on {
                tracing::info!("Soundcore: multipoint {} in force", on_off(on));
            } else {
                tracing::info!("Soundcore: multipoint stays {}", on_off(on));
            }
            self.multipoint = None;
        }
        out.status.multipoint = Some(on);
    }

    /// The state holds no sound mode where the model keeps it (another
    /// firmware may lay it out otherwise): nothing is written
    fn not_in_place(&mut self, len: usize, out: &mut Out) {
        if !self.check_failed {
            tracing::info!(
                "Soundcore: the state ({len} bytes) holds no sound mode where this model keeps it; nothing is written"
            );
        }
        self.checked = false;
        self.check_failed = true;
        let (asked, step) = (self.asked.take(), self.step.take());
        if asked.is_some() || step.is_some() {
            tracing::info!("Soundcore: the sound mode asked for is not written");
        }
        self.read_back = None;
        out.status.noise = None;
        self.update_modes(out);
    }

    fn on_multipoint_ack(&mut self) {
        if !self.waiting_for(MULTIPOINT_WRITE) {
            return;
        }
        self.waiting = None;
        if let Some((_, acked)) = self.multipoint.as_mut() {
            *acked = true;
            self.queue.push_front(packet(STATE, &[]));
        }
    }

    fn waiting_for(&self, command: [u8; 2]) -> bool {
        self.waiting.as_ref().is_some_and(|w| w.bytes[5..7] == command)
    }

    fn update_modes(&self, out: &mut Out) {
        out.status.noise_modes = match (self.layout, &self.current) {
            (Some(l), Some(_)) if self.offered() => {
                l.modes().into_iter().filter(|m| !self.refused.contains(m)).collect()
            }
            _ => Vec::new(),
        };
    }

    /// Writes the next step towards the mode asked for, or ends the ask
    fn write_next(&mut self, out: &mut Out) {
        let (Some(layout), Some(mode)) = (self.layout, self.asked) else { return };
        // In force as last read; else written from the bytes a write starts
        // from
        let now = self.current.as_deref().and_then(|c| layout.mode(c));
        let write = match self.base().filter(|_| self.offered()) {
            _ if now == Some(mode) => None,
            Some(base) => layout.next_write(base, mode),
            None => {
                tracing::info!("Soundcore: {mode:?} not written, the sound mode is not read");
                self.asked = None;
                return;
            }
        };
        match write {
            Some(bytes) => self.send(packet(NOISE_WRITE, &bytes), out),
            None => {
                tracing::info!("Soundcore: {mode:?} in force");
                self.asked = None;
                out.status.noise = now;
            }
        }
    }

    /// A mode written and acknowledged that the earbuds do not report, or
    /// one never acknowledged: offered still the first time, not the second
    fn not_taken(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.missed.contains(&mode) {
            tracing::info!("Soundcore: {mode:?} not taken again, no longer offered");
            self.refused.push(mode);
            self.update_modes(out);
        } else {
            self.missed.push(mode);
        }
    }

    /// A sound mode from the state (`report` false) or reported by the
    /// earbuds: what a write waited for compares with
    fn on_sound_mode(&mut self, layout: &Layout, body: &[u8], report: bool, out: &mut Out) {
        let Some(mode) = layout.mode(body) else {
            tracing::info!(
                "Soundcore: a sound mode of {} bytes not understood ({} expected, ambient mode {:?})",
                body.len(),
                layout.len,
                ambient(body)
            );
            return;
        };
        // While a write waits, a report of what it wrote, or of the mode
        // asked for, is its acknowledgement and its read-back: some earbuds
        // report the new mode at once
        if report
            && let Some(sent) = self.waiting.as_ref().filter(|w| w.bytes[5..7] == NOISE_WRITE)
            && (sent.bytes[HEADER..sent.bytes.len() - 1] == *body || self.asked == Some(mode))
        {
            tracing::info!("Soundcore: the sound mode write confirmed by a report");
            self.late_ack = Some(sent.until);
            self.waiting = None;
        }
        if report {
            self.report = Some(body.to_vec());
        }
        self.current = Some(body.to_vec());
        // The read-back of a write acknowledged: taken if the earbuds hold
        // the mode written
        if let Some(step) = self.step.take() {
            self.read_back = None;
            let wrote = layout.mode(&step);
            if wrote != Some(mode) {
                tracing::info!("Soundcore: {wrote:?} acknowledged, the earbuds report {mode:?}");
                if let Some(asked) = self.asked.take() {
                    self.not_taken(asked, out);
                }
            }
        }
        if !self.offered() {
            self.log_mode(Some(mode));
            return;
        }
        if out.status.noise_modes.is_empty() && self.asked.is_none() {
            tracing::info!("Soundcore: sound mode reported ({mode:?})");
        }
        self.missed.retain(|m| *m != mode);
        self.refused.retain(|m| *m != mode);
        // While a write runs, the mode shown waits for its end
        if self.asked.is_none() {
            out.status.noise = Some(mode);
        }
        self.update_modes(out);
    }

    fn on_mode(&mut self, body: &[u8], out: &mut Out) {
        if self.waiting_for(NOISE_READ) {
            self.waiting = None;
        }
        match self.layout {
            Some(layout) => self.on_sound_mode(layout, body, true, out),
            None => self.log_mode(ambient(body)),
        }
    }

    /// A write acknowledged (the body is empty): read back a moment later
    fn on_ack(&mut self) {
        // The acknowledgement of a write a report confirmed before
        if self.late_ack.take().is_some_and(|until| Instant::now() < until) {
            return;
        }
        if !self.waiting_for(NOISE_WRITE) {
            return;
        }
        let Some(sent) = self.waiting.take() else { return };
        // The body written, between the header and the checksum
        self.step = Some(sent.bytes[HEADER..sent.bytes.len() - 1].to_vec());
        self.read_back = Some(Instant::now() + READ_BACK);
    }

    /// The read-back of a write: the state, and the earbuds' own report
    /// where a write starts from it
    fn queue_read_back(&mut self) {
        if self.layout.is_some_and(|l| l.from_report) {
            self.queue.push_front(packet(NOISE_READ, &[]));
        }
        self.queue.push_front(packet(STATE, &[]));
    }
}

impl Protocol for Noise {
    fn name(&self) -> &'static str {
        "Soundcore"
    }

    /// Reads the state, then the sound mode's own read, which may go
    /// unanswered
    fn start(&mut self, out: &mut Out) {
        if self.nothing_known() {
            tracing::info!("Soundcore: nothing known to control on this model, the channel is closed");
            return;
        }
        if self.layout.is_none() {
            tracing::info!("Soundcore: sound mode layout not known for this model, no noise control");
        }
        self.queue.push_back(packet(STATE, &[]));
        if self.layout.is_some() {
            self.queue.push_back(packet(NOISE_READ, &[]));
        }
        self.next(out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for p in self.packets.feed(data) {
            self.answered = true;
            if p.refused {
                self.on_refused(p.command, out);
                continue;
            }
            match p.command {
                NOISE_READ => self.on_mode(&p.body, out),
                NOISE_WRITE => self.on_ack(),
                STATE => self.on_state(&p.body, out),
                MULTIPOINT_WRITE => self.on_multipoint_ack(),
                EQ_WRITE | EQ_WRITE_DRC => self.on_eq_ack(),
                LDAC_READ => self.on_ldac_change(),
                BATTERY | CHARGING => on_battery(self.info, &p, out),
                _ => {}
            }
        }
        self.next(out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        self.asked = Some(mode);
        // A request running goes on; its end brings the next step
        self.next(out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let Some(layout) = self.eq_layout else { return };
        let (Some(gains), Ok(id)) = (layout.curve(preset), u8::try_from(preset)) else { return };
        self.write_eq([id, 0x00], gains, out);
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let (Some(true), Ok(gains)) = (self.eq_layout.map(|l| l.custom), <[i16; 8]>::try_from(gains)) else { return };
        self.write_eq(EQ_CUSTOM, gains, out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if !self.has_multipoint() {
            return;
        }
        // A write not sent yet is replaced
        self.queue.retain(|b| b[5..7] != MULTIPOINT_WRITE);
        self.queue.push_back(packet(MULTIPOINT_WRITE, &[u8::from(on)]));
        self.multipoint = Some((on, false));
        self.next(out);
    }

    /// Nothing of Soundcore's answered the first reads through every pause,
    /// or nothing is known to control on this model: the channel is no use
    fn wrong_place(&self) -> bool {
        self.nothing_known() || (self.settled_out && !self.answered && self.waiting.is_none() && self.queue.is_empty())
    }

    fn deadline(&self) -> Option<Instant> {
        [self.waiting.as_ref().map(|w| w.until), self.wake, self.read_back].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        // The pause after unanswered first reads: they go again
        if self.wake.is_some_and(|t| t <= now) {
            self.wake = None;
            for command in self.first_reads() {
                let bytes = packet(command, &[]);
                if !self.queue.contains(&bytes) && self.waiting.as_ref().is_none_or(|w| w.bytes != bytes) {
                    self.queue.push_back(bytes);
                }
            }
        }
        if self.read_back.is_some_and(|t| t <= now) {
            self.read_back = None;
            self.queue_read_back();
        }
        let Some(w) = self.waiting.as_mut().filter(|w| w.until <= now) else {
            self.next(out);
            return;
        };
        let command = [w.bytes[5], w.bytes[6]];
        // The state is read again; the sound mode's own read and a write
        // never
        if command == STATE
            && let Some(&wait) = STATE_WAITS.get(w.tries)
        {
            w.tries += 1;
            w.until = now + wait;
            out.send(w.bytes.clone());
            return;
        }
        self.waiting = None;
        match command {
            NOISE_WRITE => {
                if let Some(mode) = self.asked.take() {
                    tracing::info!("Soundcore: {mode:?} not acknowledged, the sound mode read again");
                    self.not_taken(mode, out);
                    self.queue_read_back();
                }
            }
            MULTIPOINT_WRITE => {
                tracing::info!("Soundcore: multipoint write not acknowledged");
                self.multipoint = None;
            }
            EQ_WRITE | EQ_WRITE_DRC => {
                tracing::info!("Soundcore: equalizer write not acknowledged");
                self.eq_asked = None;
            }
            STATE => {
                tracing::info!("Soundcore: the state not answered");
                if self.multipoint.is_some_and(|(_, acked)| acked) {
                    self.multipoint = None;
                }
                if self.eq_asked.is_some_and(|(_, acked)| acked) {
                    self.eq_asked = None;
                }
                if self.step.take().is_some() {
                    tracing::info!("Soundcore: the sound mode write not read back");
                    self.asked = None;
                }
                self.unanswered(now);
            }
            // Many models never answer the sound mode's own read
            _ => tracing::debug!("Soundcore: no answer to the sound mode read"),
        }
        self.next(out);
    }

    /// The earbuds' packets only: the app's requests tell nothing the
    /// earbuds do not report themselves
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for p in self.packets.feed(data).into_iter().filter(|p| !p.refused) {
            match p.command {
                // Shown only, so the ambient mode will do where the rest of
                // the sound mode is not known
                NOISE_READ => {
                    if let Some(mode) = self.layout.and_then(|l| l.mode(&p.body)).or_else(|| ambient(&p.body)) {
                        out.status.noise = Some(mode);
                    }
                }
                // A write taken: the new mode is shown once reported
                NOISE_WRITE => out.status.noise = None,
                STATE => {
                    if let Some(l) = self.layout
                        && let Some(mode) = l.in_state(&p.body).and_then(|b| l.mode(b))
                    {
                        out.status.noise = Some(mode);
                    }
                    if let Some(on) = multipoint_in_state(self.model, &p.body) {
                        out.status.multipoint = Some(on);
                    }
                    batteries_in_state(self.info, &p.body, out);
                    if let Some(l) = self.eq_layout
                        && let Some(eq) = l.read(&p.body)
                    {
                        out.status.eq = Some(l.status(&eq));
                    }
                }
                MULTIPOINT_WRITE => out.status.multipoint = None,
                // Taken in: shown again once the state reports it
                EQ_WRITE | EQ_WRITE_DRC if self.eq_layout.is_some() => out.status.eq = None,
                BATTERY | CHARGING => on_battery(self.info, &p, out),
                _ => {}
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

    fn one(bytes: &[u8]) -> Packet {
        let got = Packets::default().feed(bytes);
        assert_eq!(got.len(), 1, "{bytes:02X?}");
        got.into_iter().next().unwrap()
    }

    #[test]
    fn requests() {
        assert_eq!(packet(STATE, &[]), hex("08 ee 00 00 00 01 01 0a 00 02"));
        assert_eq!(packet([0x01, 0x03], &[]), hex("08 ee 00 00 00 01 03 0a 00 04"));
        assert_eq!(packet([0x01, 0x05], &[]), hex("08 ee 00 00 00 01 05 0a 00 06"));
        assert_eq!(packet(LDAC_READ, &[]), hex("08 ee 00 00 00 01 7f 0a 00 80"));
        assert_eq!(packet(LDAC_WRITE, &[1]), hex("08 ee 00 00 00 01 ff 0b 00 01 02"));
        assert_eq!(packet(LDAC_WRITE, &[0]), hex("08 ee 00 00 00 01 ff 0b 00 00 01"));
        assert_eq!(packet([0x06, 0x81], &hex("02 00 01 00")), hex("08 ee 00 00 00 06 81 0e 00 02 00 01 00 8e"));
    }

    #[test]
    fn answers() {
        let ack = one(&hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(ack, Packet { command: LDAC_WRITE, body: vec![], refused: false });
        assert_eq!(ldac_answer(&ack), None);
        let on = one(&hex("09 ff 00 00 01 01 7f 0b 00 01 95"));
        assert_eq!(ldac_answer(&on), Some(true));
        assert_eq!(ldac_answer(&Packet { command: LDAC_READ, body: vec![0], refused: false }), Some(false));
        // Another command's byte, or more than one
        assert_eq!(ldac_answer(&Packet { command: [0x01, 0x11], body: vec![1], refused: false }), None);
        assert_eq!(ldac_answer(&Packet { command: LDAC_READ, body: vec![1, 0], refused: false }), None);
        let battery = one(&hex("09 ff 00 00 01 01 03 0c 00 03 04 20"));
        assert_eq!(battery, Packet { command: [0x01, 0x03], body: vec![3, 4], refused: false });
        let mode = one(&hex("09 ff 00 00 01 06 01 0e 00 02 02 01 00 23"));
        assert_eq!(mode.body, hex("02 02 01 00"));
        // Two firmware versions and a serial number
        let mut versions = hex("09 ff 00 00 01 01 05 24 00");
        versions.extend(b"12.3423.450123456789ABCDEF");
        versions.push(0xC9);
        assert_eq!(one(&versions).body, b"12.3423.450123456789ABCDEF");
    }

    #[test]
    fn packets_in_pieces_together_and_after_noise() {
        let mut stream = hex("00 09 13 09");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        stream.extend(hex("09 ff 00 00 01 01 7f 0b 00 01 95"));
        for size in 1..stream.len() {
            let mut packets = Packets::default();
            let got: Vec<_> = stream.chunks(size).flat_map(|c| packets.feed(c)).collect();
            assert_eq!(got.len(), 2, "pieces of {size}");
            assert_eq!(got[1].command, LDAC_READ);
        }
    }

    #[test]
    fn broken_packets_are_skipped() {
        // A wrong checksum, a length too short, the host's direction
        assert!(Packets::default().feed(&hex("09 ff 00 00 01 01 ff 0a 00 14")).is_empty());
        assert!(Packets::default().feed(&hex("09 ff 00 00 01 01 ff 05 00 13")).is_empty());
        assert!(Packets::default().feed(&hex("08 ee 00 00 00 01 7f 0a 00 80")).is_empty());
        // The next one counts
        let mut stream = hex("09 ff 00 00 01 01 ff 0a 00 14");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(Packets::default().feed(&stream), [Packet { command: LDAC_WRITE, body: vec![], refused: false }]);
        // A length beyond what is accepted does not hold back what follows
        let mut stream = hex("09 ff 00 00 01 01 01 ff ff");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(Packets::default().feed(&stream).len(), 1);
    }

    #[test]
    fn the_service_and_the_model() {
        let record = |class: &str| bt_host::SdpRecord { classes: vec![class.into()], ..Default::default() };
        let records = [record(SERIAL_PORT), record("0cf12d31-fac3-4553-bd80-d6832e7b3035")];
        let own = own_service(&records).unwrap();
        assert_eq!(own, "0cf12d31-fac3-4553-bd80-d6832e7b3035");
        assert_eq!(model_digits(own), Some(0xB3035));
        assert_eq!(own_service(&records[..1]), None);
        assert!(bt_host::parse_uuid(own).is_some());
    }

    #[test]
    fn ldac_in_a_known_state_layout() {
        // A Space One state as the headphones send it: 95 bytes, the
        // sound modes at 69, LDAC at 81, multipoint at 82
        let mut state = space_one_state(0);
        assert_eq!(ldac_in_state(Some(0xB3035), &state), Some(true));
        state[81] = 0;
        assert_eq!(ldac_in_state(Some(0xB3035), &state), Some(false));
        // The byte before it is not the setting
        state[80] = 1;
        assert_eq!(ldac_in_state(Some(0xB3035), &state), Some(false));
        // Another model, none known, a serial of another model, cut short
        assert_eq!(ldac_in_state(Some(0xB3947), &state), None);
        assert_eq!(ldac_in_state(None, &state), None);
        let mut other = state.clone();
        other[7..11].copy_from_slice(b"3947");
        assert_eq!(ldac_in_state(Some(0xB3035), &other), None);
        assert_eq!(ldac_in_state(Some(0xB3035), &state[..81]), None);
    }

    #[test]
    fn sound_mode_packets() {
        let normal = hex("02 50 01 00 01 01 03");
        assert_eq!(packet(NOISE_WRITE, &normal), hex("08 ee 00 00 00 06 81 11 00 02 50 01 00 01 01 03 e6"));
        assert_eq!(
            packet(NOISE_WRITE, &hex("00 30 01 00 01 01 03")),
            hex("08 ee 00 00 00 06 81 11 00 00 30 01 00 01 01 03 c4")
        );
        assert_eq!(packet(NOISE_READ, &[]), hex("08 ee 00 00 00 06 01 0a 00 07"));
        assert_eq!(
            one(&hex("09 ff 00 00 01 06 81 0a 00 9a")),
            Packet { command: NOISE_WRITE, body: vec![], refused: false }
        );
    }

    #[test]
    fn writes_of_the_models_written() {
        let write = |model: u32, current: &str, mode: NoiseMode| {
            let l = Layout::of(Some(model)).unwrap();
            packet(NOISE_WRITE, &l.next_write(&hex(current), mode).unwrap())
        };
        // Liberty 5: every byte back as read
        let reply = one(&hex("09 ff 00 00 01 06 01 11 00 01 50 00 00 00 00 00 72"));
        assert_eq!(reply.body, hex("01 50 00 00 00 00 00"));
        assert_eq!(
            write(0xB3957, "01 50 00 00 00 00 00", NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 11 00 00 50 00 00 00 00 00 de")
        );
        // Liberty 4 Pro: five bytes, the last one FF
        let reply = one(&hex("09 ff 00 00 01 06 01 0f 00 01 01 00 00 ff 20"));
        assert_eq!(
            write(0xB3954, &hex_str(&reply.body), NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 0f 00 00 01 00 00 ff 8c")
        );
        assert_eq!(packet(NOISE_WRITE, &hex("02 06 00 00 ff")), hex("08 ee 00 00 00 06 81 0f 00 02 06 00 00 ff 93"));
        let l = Layout::of(Some(0xB3954)).unwrap();
        // The slider moved by the earbuds, noise cancelling for flights
        assert_eq!(
            l.mode(&one(&hex("09 ff 00 00 01 06 01 0f 00 00 0b 00 00 ff 29")).body),
            Some(NoiseMode::NoiseCancellation)
        );
        assert_eq!(l.mode(&hex("03 0b 00 00 ff")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(l.next_write(&hex("03 0b 00 00 ff"), NoiseMode::NoiseCancellation), None);
        assert_eq!(l.next_write(&hex("01 01 00 00 00"), NoiseMode::Off), Some(hex("02 01 00 00 ff")));
        assert_eq!(l.modes().len(), 3);
        // Life Q30: four bytes
        assert_eq!(
            write(0xB302A, "02 01 00 00", NoiseMode::Transparency),
            hex("08 ee 00 00 00 06 81 0e 00 01 01 00 00 8d")
        );
        assert_eq!(one(&hex("09 ff 00 00 01 06 01 0e 00 00 02 00 00 20")).body, hex("00 02 00 00"));
        // Space A40, and its report after the write
        assert_eq!(
            write(0xB3936, "02 30 01 00 01 00", NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 10 00 00 30 01 00 01 00 bf")
        );
        assert_eq!(one(&hex("09 ff 00 00 01 06 01 10 00 00 30 01 00 01 00 52")).body, hex("00 30 01 00 01 00"));
        // P30i: the wind byte's lowest bit, the next one 0 or 1
        assert_eq!(
            write(0xB3959, "02 25 00 00 02 ff 00", NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 11 00 00 25 00 00 00 00 00 b3")
        );
        assert_eq!(one(&hex("09 ff 00 00 01 06 01 11 00 00 25 00 00 00 00 00 46")).body, hex("00 25 00 00 00 00 00"));
        // Space One Pro: normal with adaptive chosen, to noise cancelling
        // by hand: noise cancelling first
        let reply = one(&hex("09 ff 00 00 01 06 01 10 00 02 50 01 01 00 05 79"));
        assert_eq!(
            write(0xB3062, &hex_str(&reply.body), NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 10 00 00 50 01 01 00 05 e4")
        );
        assert_eq!(
            write(0xB3062, &hex_str(&reply.body), NoiseMode::Adaptive),
            write(0xB3062, "02 50 01 01 00 05", NoiseMode::NoiseCancellation)
        );
        // Space 2
        assert_eq!(
            write(0xD1402, "02 5f ff 00 00 01", NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 10 00 00 5f ff 00 00 01 ec")
        );
        assert_eq!(
            write(0xD1402, "00 5f ff 00 00 01", NoiseMode::Off),
            hex("08 ee 00 00 00 06 81 10 00 02 5f ff 00 00 01 ee")
        );
        // Liberty 4 NC: the wind byte's lowest bit only
        assert_eq!(
            write(0xB3947, "02 50 00 01 03 01 02", NoiseMode::Adaptive),
            hex("08 ee 00 00 00 06 81 11 00 00 50 00 01 01 01 02 e3")
        );
        // Space Q45, Liberty 3 Pro
        assert_eq!(
            write(0xB3040, "00 50 00 01 01 05", NoiseMode::Off),
            hex("08 ee 00 00 00 06 81 10 00 02 50 00 01 01 05 e6")
        );
        assert_eq!(
            write(0xB3952, "01 30 00 00 01 01", NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 10 00 00 30 00 00 01 01 bf")
        );
    }

    fn hex_str(bytes: &[u8]) -> String {
        bytes.iter().map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn layouts() {
        let l4 = Layout::of(Some(0xB3947)).unwrap();
        assert_eq!(l4.modes().len(), 4);
        assert_eq!(l4.mode(&hex("02 50 01 00 01 01 03")), Some(NoiseMode::Off));
        assert_eq!(l4.mode(&hex("00 30 01 00 01 01 03")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(l4.mode(&hex("00 30 01 01 01 01 03")), Some(NoiseMode::Adaptive));
        assert_eq!(l4.mode(&hex("00 30 01 02 01 01 03")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(l4.mode(&hex("01 30 01 00 01 01 03")), Some(NoiseMode::Transparency));
        // Another length, an ambient mode not known, flights not on this
        // model
        assert_eq!(l4.mode(&hex("02 50 01 00 01 01")), None);
        assert_eq!(l4.mode(&hex("05 50 01 00 01 01 03")), None);
        assert_eq!(l4.mode(&hex("03 50 01 00 01 01 03")), None);
        // Normal to adaptive: noise cancelling first, then the sub-mode
        let normal = hex("02 50 01 00 01 01 03");
        let first = l4.next_write(&normal, NoiseMode::Adaptive).unwrap();
        assert_eq!(first, hex("00 50 01 00 01 01 03"));
        assert_eq!(l4.next_write(&first, NoiseMode::Adaptive), Some(hex("00 50 01 01 01 01 03")));
        assert_eq!(l4.next_write(&normal, NoiseMode::NoiseCancellation), Some(first.clone()));
        assert_eq!(l4.next_write(&first, NoiseMode::NoiseCancellation), None);
        // Adaptive to noise cancelling by hand, and to transparency
        let adaptive = hex("00 50 01 01 01 01 03");
        assert_eq!(l4.next_write(&adaptive, NoiseMode::NoiseCancellation), Some(hex("00 50 01 00 01 01 03")));
        assert_eq!(l4.next_write(&adaptive, NoiseMode::Transparency), Some(hex("01 50 01 01 01 01 03")));
        // Space 2: the ambient mode only
        let space2 = Layout::of(Some(0xD1402)).unwrap();
        assert_eq!(space2.modes().len(), 3);
        assert_eq!(space2.mode(&hex("01 5f ff 00 00 01")), Some(NoiseMode::Transparency));
        assert_eq!(space2.mode(&hex("00 3f ff 00 00 01")), Some(NoiseMode::NoiseCancellation));
        assert_eq!(space2.next_write(&hex("01 5f ff 00 00 01"), NoiseMode::Off), Some(hex("02 5f ff 00 00 01")));
        // Variants by their own digits; one not known, none
        assert!(Layout::of(Some(0xB302A)).unwrap().writable);
        assert!(!Layout::of(Some(0xB3028)).is_some_and(|l| l.writable));
        assert!(!Layout::of(Some(0xB395B)).unwrap().writable);
        assert!(Layout::of(Some(0xB3956)).is_none());
        assert!(Layout::of(None).is_none());
        // Every row in its place: the length before it ends there
        for l in LAYOUTS {
            assert!(l.length_at.is_none_or(|at| at < l.at && l.at - at < 0x40), "{:05X}", l.model);
            assert!([l.nc_mode, l.low_bit, l.flag, l.ff].into_iter().flatten().all(|i| i > 0 && i < l.len));
        }
    }

    /// A state of a model with its sound mode where the model keeps it, and
    /// the length before it that leads there
    fn state_of(model: u32, sound_mode: &str) -> Vec<u8> {
        let l = Layout::of(Some(model)).unwrap();
        let mut state = vec![0u8; l.at + l.len + 12];
        if let Some(at) = l.length_at {
            state[at] = (l.at - at) as u8;
        }
        let bytes = hex(sound_mode);
        state[l.at..l.at + bytes.len()].copy_from_slice(&bytes);
        state
    }

    #[test]
    fn the_sound_mode_in_the_state() {
        let l5 = Layout::of(Some(0xB3957)).unwrap();
        let state = state_of(0xB3957, "01 50 00 00 00 00 00");
        assert_eq!(l5.in_state(&state), Some(&hex("01 50 00 00 00 00 00")[..]));
        // The length before it leads elsewhere (another firmware), an
        // ambient mode not known, cut short
        let mut moved = state.clone();
        moved[109] = 0x0B;
        assert_eq!(l5.in_state(&moved), None);
        let mut unknown = state.clone();
        unknown[119] = 0x07;
        assert_eq!(l5.in_state(&unknown), None);
        assert_eq!(l5.in_state(&state[..125]), None);
        // The older layout: its bytes checked instead
        let q30 = Layout::of(Some(0xB302A)).unwrap();
        assert_eq!(q30.in_state(&state_of(0xB302A, "01 02 00 0a")), Some(&hex("01 02 00 0a")[..]));
        assert_eq!(q30.in_state(&state_of(0xB302A, "01 02 00 ff")), Some(&hex("01 02 00 ff")[..]));
        assert_eq!(q30.in_state(&state_of(0xB302A, "01 04 00 00")), None);
        assert_eq!(q30.in_state(&state_of(0xB302A, "01 02 02 00")), None);
        assert_eq!(q30.in_state(&state_of(0xB302A, "01 02 00 0b")), None);
    }

    fn report(body: &str) -> Vec<u8> {
        let mut p = packet(NOISE_READ, &hex(body));
        p[..5].copy_from_slice(&FROM_EARBUDS);
        let last = p.len() - 1;
        p[last] = checksum(&p[..last]);
        p
    }

    const ACK: &str = "09 ff 00 00 01 06 81 0a 00 9a";

    /// Started on the state of a model; its own read sent after it and left
    /// unanswered
    fn started(model: u32, sound_mode: &str) -> (Noise, Out) {
        let mut p = Noise::new(Some(model));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        for piece in from_earbuds(STATE, &state_of(model, sound_mode)).chunks(9) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        assert!(!p.wrong_place());
        (p, out)
    }

    /// The read-back after an acknowledgement, a moment later
    fn read_back(p: &mut Noise, out: &mut Out, model: u32, sound_mode: &str) {
        p.received(&hex(ACK), out);
        assert!(out.take_sent().is_empty());
        let at = p.deadline().unwrap();
        assert!(at >= Instant::now() + READ_BACK - Duration::from_millis(100));
        p.timer(at, out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state_of(model, sound_mode)), out);
    }

    #[test]
    fn a_mode_is_read_from_the_state_written_and_read_back() {
        let (mut p, mut out) = started(0xB3957, "02 50 00 00 00 00 00");
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.noise_modes.len(), 4);
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("01 50 00 00 00 00 00"))]);
        // Shown once read back, with the bytes the earbuds changed
        read_back(&mut p, &mut out, 0xB3957, "01 55 00 00 00 00 00");
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(p.current, Some(hex("01 55 00 00 00 00 00")));
        assert_eq!(p.deadline(), None);
        // The next write starts from them
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("02 55 00 00 00 00 00"))]);
    }

    #[test]
    fn a_mode_is_written_step_by_step() {
        let (mut p, mut out) = started(0xB3947, "02 50 01 00 03 01 03");
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 50 01 00 01 01 03"))]);
        read_back(&mut p, &mut out, 0xB3947, "00 50 01 00 03 01 03");
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 50 01 01 01 01 03"))]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        read_back(&mut p, &mut out, 0xB3947, "00 50 01 01 01 01 03");
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        // Changed on the earbuds
        p.received(&report("01 50 01 01 01 01 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn a_mode_acknowledged_but_not_taken() {
        let (mut p, mut out) = started(0xB3957, "02 50 00 00 00 00 00");
        let write = packet(NOISE_WRITE, &hex("00 50 00 00 00 00 00"));
        // Acknowledged, the read-back shows the mode as it was: still
        // offered
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        read_back(&mut p, &mut out, 0xB3957, "02 50 00 00 00 00 00");
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.noise_modes.len(), 4);
        assert!(p.asked.is_none());
        // A second time: no longer offered, nothing written again
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [write]);
        read_back(&mut p, &mut out, 0xB3957, "02 50 00 00 00 00 00");
        assert!(out.take_sent().is_empty());
        assert!(!out.status.noise_modes.contains(&NoiseMode::NoiseCancellation));
        assert_eq!(p.deadline(), None);
        // Reported, offered again
        p.received(&report("00 50 00 00 00 00 00"), &mut out);
        assert_eq!(out.status.noise_modes.len(), 4);
    }

    #[test]
    fn a_write_never_acknowledged_goes_on_the_second_time() {
        let (mut p, mut out) = started(0xD1402, "00 3f ff 00 00 01");
        let write = packet(NOISE_WRITE, &hex("01 3f ff 00 00 01"));
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), std::slice::from_ref(&write));
        // Sent once, then the state read back: still offered
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state_of(0xD1402, "00 3f ff 00 00 01")), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 3);
        // Again not acknowledged: no longer offered
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [write]);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        p.received(&from_earbuds(STATE, &state_of(0xD1402, "00 3f ff 00 00 01")), &mut out);
        assert_eq!(p.deadline(), None);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Reported, offered again
        p.received(&report("01 3f ff 00 00 01"), &mut out);
        assert_eq!(out.status.noise_modes.len(), 3);
        assert!(!p.wrong_place());
    }

    #[test]
    fn a_report_of_the_mode_written_is_its_acknowledgement() {
        let (mut p, mut out) = started(0xB3936, "02 30 01 00 01 00");
        // Normal to adaptive: each step confirmed by a report alone
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 30 01 00 01 00"))]);
        p.received(&report("00 30 01 00 01 00"), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("00 30 01 01 01 00"))]);
        // The first step's acknowledgement, late: not the second's
        p.received(&hex(ACK), &mut out);
        assert!(p.waiting_for(NOISE_WRITE));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        p.received(&report("00 30 01 01 01 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
        // Another mode reported while a write waits: not its answer
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("01 30 01 01 01 00"))]);
        p.received(&report("02 30 01 01 01 00"), &mut out);
        assert!(p.waiting_for(NOISE_WRITE));
        p.received(&report("01 30 01 01 01 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.noise_modes.len(), 4);
        p.received(&hex(ACK), &mut out);
        // A report after an acknowledgement is the read-back
        p.set_noise(NoiseMode::Off, &mut out);
        out.take_sent();
        p.received(&hex(ACK), &mut out);
        assert!(p.read_back.is_some());
        p.received(&report("02 30 01 01 01 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_state_laid_out_otherwise_is_read_only() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        let mut state = state_of(0xB3947, "02 50 01 00 01 01 03");
        state[108] = 0x18;
        p.received(&from_earbuds(STATE, &state), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        // Its own report: logged, not offered, nothing written
        p.received(&report("02 50 01 00 01 01 03"), &mut out);
        assert_eq!(p.logged, Some(NoiseMode::Off));
        assert!(out.status.noise_modes.is_empty());
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[]), packet(NOISE_READ, &[])]);
        assert!(!p.wrong_place());
        // A state in place: offered
        p.received(&from_earbuds(STATE, &state_of(0xB3947, "02 50 01 00 01 01 03")), &mut out);
        assert_eq!(out.status.noise_modes.len(), 4);
        // A write running when it no longer checks out ends
        p.set_noise(NoiseMode::Transparency, &mut out);
        out.take_sent();
        p.received(&hex(ACK), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state), &mut out);
        assert!(p.asked.is_none() && p.step.is_none());
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn a_write_starts_from_their_report_where_the_model_needs_it() {
        // Liberty 4 Pro: the state's wind byte reads otherwise; nothing
        // offered until the earbuds report their sound mode
        let mut p = Noise::new(Some(0xB3954));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&from_earbuds(STATE, &state_of(0xB3954, "01 01 00 67 ff")), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.take_sent(), [packet(STATE, &[]), packet(NOISE_READ, &[])]);
        p.received(&hex("09 ff 00 00 01 06 01 0f 00 01 01 00 00 ff 20"), &mut out);
        assert_eq!(out.status.noise_modes.len(), 3);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("08 ee 00 00 00 06 81 0f 00 00 01 00 00 ff 8c")]);
        // Read back: the state, then their report
        p.received(&hex(ACK), &mut out);
        p.timer(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state_of(0xB3954, "00 0b 00 67 ff")), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        p.received(&hex("09 ff 00 00 01 06 01 0f 00 00 0b 00 00 ff 29"), &mut out);
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("02 0b 00 00 ff"))]);
    }

    #[test]
    fn nothing_offered_without_a_known_layout_or_a_state() {
        // A model not known, or none: nothing asked, a report ignored, the
        // channel is no use
        for model in [Some(0xB3956), None] {
            let mut p = Noise::new(model);
            let mut out = Out::default();
            p.start(&mut out);
            assert!(p.wrong_place());
            p.received(&report("00 30 01 00 01 01 03"), &mut out);
            assert!(out.take_sent().is_empty());
            assert_eq!(out.status, ipc::BudsStatus::default());
        }
        // No answer to the state: nothing offered, though a report comes
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.start(&mut out);
        assert!(!p.wrong_place());
        while let Some(at) = p.deadline() {
            assert!(!p.wrong_place());
            p.timer(at, &mut out);
        }
        // The state three times, first and after every pause, its own read
        // once
        let sent = out.take_sent();
        assert_eq!(sent.len(), 3 * (SETTLE_AGAIN.len() + 1) + 1);
        assert_eq!(sent[3], packet(NOISE_READ, &[]));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.multipoint, None);
        assert!(p.wrong_place());
        p.received(&report("00 30 00 01 00 03"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(p.logged, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn the_first_reads_go_again_after_pauses() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        let mut sent = out.take_sent();
        // Three tries, the sound mode's own read once, a pause of 3 s,
        // then the state again
        while p.wake.is_none() || p.waiting.is_some() {
            p.timer(p.deadline().unwrap(), &mut out);
        }
        let paused = p.deadline().unwrap();
        p.timer(paused, &mut out);
        sent.extend(out.take_sent());
        let state = packet(STATE, &[]);
        assert_eq!(sent, [state.clone(), state.clone(), state.clone(), packet(NOISE_READ, &[]), state]);
        // Answered in the second round: offered, nothing read again
        p.received(&from_earbuds(STATE, &state_of(0xB3947, "02 50 01 00 01 01 03")), &mut out);
        assert_eq!(out.status.noise_modes.len(), 4);
        assert_eq!(p.deadline(), None);
        assert!(!p.wrong_place());
        // Anything of Soundcore's that answered keeps the channel, though
        // the state never is
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&hex("09 ff 00 00 01 01 03 0c 00 03 04 20"), &mut out);
        let mut pauses = Vec::new();
        while let Some(at) = p.deadline() {
            let before = p.wake;
            p.timer(at, &mut out);
            if let Some(wake) = p.wake.filter(|_| before.is_none()) {
                pauses.push(wake - at);
            }
        }
        assert_eq!(out.take_sent().len(), 3 * (SETTLE_AGAIN.len() + 1) + 1);
        assert!(!p.wrong_place());
        // Bounded: a longer pause each round, then no more
        assert_eq!(pauses, SETTLE_AGAIN);
        assert!(p.settled_out);
    }

    #[test]
    fn a_model_not_written_is_logged_only() {
        // P40i: the mode from the state, multipoint too, nothing offered
        // or written
        let mut state = model_state(0xB3955, Some("01 32 01 00 00 ff 00"));
        state[135] = 1;
        let mut p = Noise::new(Some(0xB3955));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state), &mut out);
        assert_eq!(p.logged, Some(NoiseMode::Transparency));
        assert_eq!(out.status.multipoint, Some(true));
        p.received(&report("00 30 01 00 01 ff 00"), &mut out);
        assert_eq!(p.logged, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise, None);
        assert!(out.status.noise_modes.is_empty());
        out.take_sent();
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(!p.wrong_place());
        // A written model's sound mode of another length: not taken, not
        // written
        let (mut p, mut out) = started(0xB3952, "01 50 01 00 01 01");
        p.received(&report("02 50 01 00 01 01 03"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("02 50 01 00 01 01"))]);
    }

    #[test]
    fn another_apps_traffic_is_watched() {
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        // The app's requests, in pieces, between pieces of the earbuds'
        // answers: neither direction disturbs the other
        let app = [packet([0x01, 0x03], &[]), packet(NOISE_READ, &[])].concat();
        let earbuds = [hex("09 ff 00 00 01 01 03 0c 00 03 04 20"), report("01 50 01 00 01 01 03")].concat();
        let mut pieces = earbuds.chunks(3);
        for a in app.chunks(4) {
            p.observe(a, false, &mut out);
            if let Some(e) = pieces.next() {
                p.observe(e, true, &mut out);
            }
        }
        for e in pieces {
            p.observe(e, true, &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // The app's write alone changes nothing; its acknowledgement leaves
        // the mode unknown, the report brings it
        p.observe(&packet(NOISE_WRITE, &hex("00 50 01 01 01 01 03")), false, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        p.observe(&hex(ACK), true, &mut out);
        assert_eq!(out.status.noise, None);
        p.observe(&report("00 50 01 01 01 01 03"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        // From the state, where it checks out
        p.observe(&from_earbuds(STATE, &state_of(0xB3947, "02 50 01 01 01 01 03")), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        let mut moved = state_of(0xB3947, "01 50 01 01 01 01 03");
        moved[108] = 0;
        p.observe(&from_earbuds(STATE, &moved), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
        // The older layout's report of the sheet, to Space 2
        let mut p = Noise::new(Some(0xD1402));
        p.observe(&report("00 3f ff 00 00 01"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn watching_ignores_what_it_cannot_place() {
        // A model whose layout is not known, or none: the ambient mode only
        for model in [Some(0xB3956), None] {
            let mut p = Noise::new(model);
            let mut out = Out::default();
            p.observe(&hex("09 ff 00 00 01 06 01 0e 00 02 02 01 00 23"), true, &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::Off));
            p.observe(&report("00 30 01 01 01 01 03"), true, &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
            p.observe(&report("07 30 01 00 01 01 03"), true, &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
            assert!(out.status.noise_modes.is_empty() && out.status.multipoint.is_none());
        }
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.observe(&report("00 30 01 00 01 01 03"), true, &mut out);
        let before = out.status.clone();
        // A report as the app's, an ambient mode not known, a wrong
        // checksum, another command, garbage
        p.observe(&packet(NOISE_READ, &hex("01 30 01 00 01 01 03")), false, &mut out);
        p.observe(&report("07 30 01 00 01 01 03"), true, &mut out);
        let mut bad = report("01 30 01 00 01 01 03");
        *bad.last_mut().unwrap() ^= 1;
        p.observe(&bad, true, &mut out);
        p.observe(&hex("09 ff 00 00 01 01 7f 0b 00 01 95"), true, &mut out);
        p.observe(&(0..=255u8).collect::<Vec<_>>(), true, &mut out);
        assert_eq!(out.status, before);
    }

    /// A packet as the earbuds send it
    fn from_earbuds(command: [u8; 2], body: &[u8]) -> Vec<u8> {
        let mut p = packet(command, body);
        p[..5].copy_from_slice(&FROM_EARBUDS);
        let last = p.len() - 1;
        p[last] = checksum(&p[..last]);
        p
    }

    /// A Space One state with multipoint as given, its sound mode normal,
    /// LDAC on where the codec switch reads it
    fn space_one_state(multipoint: u8) -> Vec<u8> {
        let mut state = state_of(0xB3035, "02 50 02 00 01 03");
        state.resize(95, 0);
        state[0] = 4;
        state[1] = 0xFF;
        state[2..7].copy_from_slice(b"01.23");
        state[7..23].copy_from_slice(b"3035ABCDEF012345");
        state[81] = 1;
        state[82] = multipoint;
        state
    }

    #[test]
    fn multipoint_packets_and_state() {
        assert_eq!(packet(MULTIPOINT_WRITE, &[1]), hex("08 ee 00 00 00 0b 84 0b 00 01 91"));
        assert_eq!(packet(MULTIPOINT_WRITE, &[0]), hex("08 ee 00 00 00 0b 84 0b 00 00 90"));
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(1)), Some(true));
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(0)), Some(false));
        // A value not known, another model, a serial of another model, cut
        // short
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(2)), None);
        assert_eq!(multipoint_in_state(Some(0xB3947), &space_one_state(1)), None);
        let mut other = space_one_state(1);
        other[7..11].copy_from_slice(b"3947");
        assert_eq!(multipoint_in_state(Some(0xB3035), &other), None);
        assert_eq!(multipoint_in_state(Some(0xB3035), &space_one_state(1)[..82]), None);
        // The LDAC setting is read where it was
        assert_eq!(ldac_in_state(Some(0xB3035), &space_one_state(0)), Some(true));
    }

    /// Space One started: sound mode normal, multipoint off
    fn space_one() -> (Noise, Out) {
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        // The state in pieces
        for piece in from_earbuds(STATE, &space_one_state(0)).chunks(7) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.take_sent(), [packet(NOISE_READ, &[])]);
        p.received(&report("02 50 02 00 01 03"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        (p, out)
    }

    #[test]
    fn multipoint_is_written_and_read_back() {
        let (mut p, mut out) = space_one();
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[1])]);
        // A state before the acknowledgement does not end the ask
        p.received(&from_earbuds(STATE, &space_one_state(0)), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        assert_eq!(out.status.multipoint, Some(false));
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert_eq!(p.deadline(), None);
        // Not taken: the read-back shows it as it is
        p.set_multipoint(false, &mut out);
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(p.multipoint.is_none());
        // A sound mode asked for while the write runs follows it; one state
        // reads both back
        out.take_sent();
        p.set_multipoint(false, &mut out);
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[0])]);
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("01 50 02 00 01 03"))]);
        p.received(&from_earbuds(NOISE_WRITE, &[]), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        let mut state = space_one_state(0);
        state[69] = AMBIENT_TRANSPARENCY;
        p.received(&from_earbuds(STATE, &state), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.multipoint, Some(false));
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn multipoint_never_acknowledged() {
        let (mut p, mut out) = space_one();
        p.set_multipoint(true, &mut out);
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
        }
        // Sent once, never again
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[1])]);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(p.multipoint.is_none());
    }

    #[test]
    fn multipoint_only_for_a_known_state_layout() {
        // Liberty 4 NC: a state answer gives no multipoint, nothing written
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert_eq!(out.status.multipoint, None);
        out.take_sent();
        p.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_multipoint_is_watched() {
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.observe(&packet(STATE, &[]), false, &mut out);
        p.observe(&from_earbuds(STATE, &space_one_state(1)), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // The app's write alone changes nothing; the acknowledgement leaves
        // it unknown, the state brings it
        p.observe(&packet(MULTIPOINT_WRITE, &[0]), false, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        p.observe(&from_earbuds(MULTIPOINT_WRITE, &[]), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        p.observe(&from_earbuds(STATE, &space_one_state(0)), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // A value not known: left as it is; another model: not read
        p.observe(&from_earbuds(STATE, &space_one_state(5)), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.observe(&from_earbuds(STATE, &space_one_state(1)), true, &mut out);
        assert_eq!(out.status.multipoint, None);
        assert!(out.take_sent().is_empty());
    }

    /// A layout for the sheet's examples, which name no model
    const fn test_layout(channels: usize, bands: usize, drc: bool) -> EqLayout {
        EqLayout { channels, bands, drc, ..EQ_ROW }
    }

    #[test]
    fn equalizer_packets() {
        let one = test_layout(1, 8, false);
        let custom = [-60, 60, 23, 40, 22, 60, -4, 16];
        assert_eq!(
            packet(one.write(), &one.body(EQ_CUSTOM, &custom, &[])),
            hex("08 ee 00 00 00 02 81 14 00 fe fe 3c b4 8f a0 8e b4 74 88 e6")
        );
        assert_eq!(
            packet(one.write(), &one.body([0, 0], &preset_gains(0).unwrap(), &[])),
            hex("08 ee 00 00 00 02 81 14 00 00 00 78 78 78 78 78 78 78 78 4d")
        );
        assert_eq!(
            packet(one.write(), &one.body([0x15, 0], &preset_gains(0x15).unwrap(), &[])),
            hex("08 ee 00 00 00 02 81 14 00 15 00 78 78 78 64 5a 50 50 3c a4")
        );
        let two = test_layout(2, 8, false);
        assert_eq!(
            packet(two.write(), &two.body([0x15, 0], &preset_gains(0x15).unwrap(), &[])),
            hex("08 ee 00 00 00 02 81 1c 00 15 00 78 78 78 64 5a 50 50 3c 78 78 78 64 5a 50 50 3c ae")
        );
        // With the derived curve
        let drc_one = test_layout(1, 8, true);
        assert_eq!(
            packet(drc_one.write(), &drc_one.body(EQ_CUSTOM, &[-60, 60, 23, 120, 22, -120, -4, 16], &[])),
            hex("08 ee 00 00 00 02 83 1c 00 fe fe 3c b4 8f f0 8e 00 74 88 6d 86 70 88 7b 66 7e 79 4f")
        );
        assert_eq!(drc(&[120; 8]), [130, 126, 127, 127, 127, 127, 127, 133]);
        assert_eq!(drc(&[0; 8]), [120; 8]);
        // The presets' curves: Bass Booster as earbuds reported it
        assert_eq!(preset_gains(2).unwrap().map(|g| (g + EQ_ZERO) as u8), hex("a0 96 82 78 78 78 78 78")[..]);
        assert_eq!(preset_gains(22), None);
        assert_eq!(EQ_PRESETS[0x0A], "Hip Hop");
    }

    /// A Q20i (A3004) state: the serial number, then the equalizer
    fn q20i_state(preset: [u8; 2], gains: &[u8; 8], hidden: [u8; 2]) -> Vec<u8> {
        let mut state = vec![0u8; 40];
        state[0] = 4;
        state[1] = 0xFF;
        state[2..7].copy_from_slice(b"01.23");
        state[7..23].copy_from_slice(b"3004ABCDEF012345");
        state[23..25].copy_from_slice(&preset);
        state[25..33].copy_from_slice(gains);
        state[33..35].copy_from_slice(&hidden);
        state
    }

    #[test]
    fn equalizer_in_the_state() {
        let q20i = EqLayout::of(Some(0xB3004)).unwrap();
        let bass = hex("a0 96 82 78 78 78 78 78").try_into().unwrap();
        let eq = q20i.read(&q20i_state([0x02, 0x00], &bass, [0x78, 0x00])).unwrap();
        assert_eq!(eq, Eq { preset: [2, 0], gains: [40, 30, 10, 0, 0, 0, 0, 0], hidden: vec![[0x78, 0x00]] });
        let status = q20i.status(&eq);
        assert_eq!((status.preset, status.presets[2].as_str()), (Some(2), "Bass Booster"));
        assert_eq!(status.bands.len(), 8);
        assert_eq!(status.bands[7], ipc::EqBand { hz: 12800, min: -60, max: 60, step: 10 });
        assert_eq!(status.gains, [40, 30, 10, 0, 0, 0, 0, 0]);
        // The custom curve: no preset
        let custom = q20i.read(&q20i_state(EQ_CUSTOM, &[0x78; 8], [0x78, 0x78])).unwrap();
        assert_eq!(q20i.status(&custom).preset, None);
        // A serial of another model, a preset id not known, no first
        // channel, cut short: not read
        let mut other = q20i_state([0, 0], &[0x78; 8], [0x78, 0x00]);
        other[7..11].copy_from_slice(b"3035");
        assert_eq!(q20i.read(&other), None);
        assert_eq!(q20i.read(&q20i_state([0x16, 0], &[0x78; 8], [0x78, 0])), None);
        assert_eq!(q20i.read(&q20i_state([0x01, 0x01], &[0x78; 8], [0x78, 0])), None);
        assert_eq!(q20i.read(&q20i_state([0, 0], &[0xFF; 8], [0xFF, 0xFF])), None);
        assert_eq!(q20i.read(&q20i_state([0, 0], &[0x78; 8], [0x78, 0])[..34]), None);
        // The write: the hidden bands as reported, the derived curve after
        let body = q20i.body(EQ_CUSTOM, &[10; 8], &custom.hidden);
        let mut want = hex("fe fe 82 82 82 82 82 82 82 82 78 78");
        want.extend(drc(&[10; 8]));
        want.extend(EQ_HIDDEN);
        assert_eq!(body, want);
        // Two channels, a Vortex (A3031): both the same, no derived curve
        let vortex = EqLayout::of(Some(0xB3031)).unwrap();
        let mut state = vec![0u8; 22];
        state[6..8].copy_from_slice(&[0x15, 0x00]);
        state[8..24 - 2].copy_from_slice(&hex("78 78 78 64 5a 50 50 3c 78 78 78 64 5a 50"));
        assert_eq!(vortex.read(&state), None);
        state.extend(hex("50 3c"));
        assert_eq!(vortex.read(&state).unwrap().gains, preset_gains(0x15).unwrap());
        assert_eq!(vortex.write(), EQ_WRITE);
        assert!(EqLayout::of(Some(0xB3947)).is_none());
    }

    /// Q20i started: no sound mode known, the state answered
    fn q20i() -> (Noise, Out) {
        let mut p = Noise::new(Some(0xB3004));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        for piece in from_earbuds(STATE, &q20i_state([0, 0], &[0x78; 8], [0x78, 0x00])).chunks(5) {
            p.received(piece, &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.multipoint, None);
        assert_eq!(p.deadline(), None);
        (p, out)
    }

    #[test]
    fn equalizer_written_and_read_back() {
        let (mut p, mut out) = q20i();
        let q20i = EqLayout::of(Some(0xB3004)).unwrap();
        // Bass Booster: its id and its curve
        p.set_eq_preset(2, &mut out);
        let gains = preset_gains(2).unwrap();
        assert_eq!(out.take_sent(), [packet(EQ_WRITE_DRC, &q20i.body([2, 0], &gains, &[[0x78, 0x00]]))]);
        p.received(&from_earbuds(EQ_WRITE_DRC, &[]), &mut out);
        // Shown once the state is read again
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        let bass = gains.map(|g| (g + EQ_ZERO) as u8);
        p.received(&from_earbuds(STATE, &q20i_state([2, 0], &bass, [0x78, 0x00])), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert_eq!(out.status.eq.as_ref().unwrap().gains, gains);
        assert!(p.eq_asked.is_none());
        // Custom bands, ignored by the earbuds: the state shows them as
        // they are
        p.set_eq_gains(&[60, 0, 0, 0, 0, 0, 0, -60], &mut out);
        let sent = out.take_sent();
        assert_eq!(sent[0][5..9], [0x02, 0x83, 0x20, 0x00]);
        assert_eq!(sent[0][9..11], EQ_CUSTOM);
        p.received(&from_earbuds(EQ_WRITE_DRC, &[]), &mut out);
        p.received(&from_earbuds(STATE, &q20i_state([2, 0], &bass, [0x78, 0x00])), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert!(p.eq_asked.is_none());
        assert_eq!(p.deadline(), None);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        // Not one gain per band, a preset not offered: nothing sent
        p.set_eq_gains(&[0; 7], &mut out);
        p.set_eq_preset(22, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn equalizer_never_acknowledged() {
        let (mut p, mut out) = q20i();
        p.set_eq_preset(1, &mut out);
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
        }
        // Sent once, never again
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1);
        assert!(sent.iter().all(|s| s[5..7] == EQ_WRITE_DRC));
        assert!(p.eq_asked.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn equalizer_only_for_a_known_layout() {
        // Liberty 4 NC: its write carries HearID data, not offered
        let mut p = Noise::new(Some(0xB3947));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&from_earbuds(STATE, &q20i_state([0, 0], &[0x78; 8], [0x78, 0])), &mut out);
        assert_eq!(out.status.eq, None);
        p.set_eq_preset(1, &mut out);
        p.set_eq_gains(&[0; 8], &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[]), packet(NOISE_READ, &[])]);
        // A Q20i whose state is not read yet: nothing written
        let mut p = Noise::new(Some(0xB3004));
        let mut out = Out::default();
        p.set_eq_preset(1, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_equalizer_is_watched() {
        let mut p = Noise::new(Some(0xB3004));
        let mut out = Out::default();
        p.observe(&from_earbuds(STATE, &q20i_state([0x15, 0], &[0x78; 8], [0x78, 0])), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0x15));
        // The app's write alone changes nothing; the acknowledgement leaves
        // it unknown, the state brings it
        p.observe(&packet(EQ_WRITE_DRC, &hex("fe fe 78 78 78 78 78 78 78 78 78 00")), false, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0x15));
        p.observe(&from_earbuds(EQ_WRITE_DRC, &[]), true, &mut out);
        assert_eq!(out.status.eq, None);
        p.observe(&from_earbuds(STATE, &q20i_state(EQ_CUSTOM, &[0x82; 8], [0x78, 0])), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [10; 8]);
        assert!(out.take_sent().is_empty());
    }

    /// A state of a model as its table lays it out: its first length, the
    /// serial number, the length byte before the sound mode, the sound mode
    /// if given; every other byte 0
    fn model_state(id: u32, sound_mode: Option<&str>) -> Vec<u8> {
        let m = Model::of(Some(id)).unwrap();
        let mut state = vec![0u8; m.lengths[0]];
        let serial = m.head.serial();
        state[serial..serial + 4].copy_from_slice(m.number);
        state[serial + 4..serial + 16].copy_from_slice(b"ABCDEF012345");
        if let Some((at, to)) = m.block {
            state[at] = (to - at) as u8;
            if let Some(bytes) = sound_mode.map(hex) {
                state[to..to + bytes.len()].copy_from_slice(&bytes);
            }
        }
        state
    }

    #[test]
    fn multipoint_of_newer_models() {
        let mut l5 = model_state(0xB3957, None);
        l5[130] = 1;
        assert_eq!(multipoint_in_state(Some(0xB3957), &l5), Some(true));
        assert_eq!(multipoint_in_state(Some(0xB3968), &model_state(0xB3968, None)), Some(false));
        let mut other = model_state(0xB3968, None);
        other[16..20].copy_from_slice(b"3957");
        assert_eq!(multipoint_in_state(Some(0xB3968), &other), None);
        // Read at the start; the sound mode is not where the model keeps
        // it, so not offered
        let mut x20 = model_state(0xB3968, None);
        x20[126] = 1;
        x20[109] = 0;
        let mut p = Noise::new(Some(0xB3968));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &x20), &mut out);
        assert_eq!(out.status.multipoint, None);
        x20[109] = 8;
        p.received(&from_earbuds(STATE, &x20), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
    }

    #[test]
    fn every_model_read_at_its_places() {
        for m in MODELS {
            let id = Some(m.id);
            let state = model_state(m.id, None);
            assert!(m.check(&state), "{:05X}", m.id);
            // Every place inside the state, after the serial number
            let places = [m.dual, m.case.map(|c| c.0), m.case.and_then(|c| c.1)];
            let ldac = match m.ldac {
                LdacAt::State(at) => Some(at),
                _ => None,
            };
            for at in places.into_iter().chain([ldac]).flatten() {
                assert!(at >= m.head.serial() + 16, "{:05X} {at}", m.id);
                assert!(m.lengths.iter().all(|&l| at < l), "{:05X} {at}", m.id);
            }
            // Each flag as written, 0 and 1; another value is not read
            for (at, read) in
                [(ldac, ldac_in_state as fn(Option<u32>, &[u8]) -> Option<bool>), (m.dual, multipoint_in_state)]
            {
                let Some(at) = at else {
                    assert_eq!(read(id, &state), None, "{:05X}", m.id);
                    continue;
                };
                let mut s = state.clone();
                for (value, want) in [(0, Some(false)), (1, Some(true)), (2, None), (0xFF, None)] {
                    s[at] = value;
                    assert_eq!(read(id, &s), want, "{:05X} {at}", m.id);
                    // Another model's id reads nothing from it
                    assert_eq!(read(Some(0xB3999), &s), None);
                }
                s[at] = 1;
                // Cut short or too long, a serial number of another model,
                // the length byte leading elsewhere: nothing
                assert_eq!(read(id, &s[..s.len() - 1]), None);
                let mut long = s.clone();
                long.push(0);
                if !m.lengths.contains(&long.len()) {
                    assert_eq!(read(id, &long), None);
                }
                let mut serial = s.clone();
                serial[m.head.serial()] ^= 1;
                assert_eq!(read(id, &serial), None);
                if let Some((block, _)) = m.block {
                    let mut moved = s.clone();
                    moved[block] += 1;
                    assert_eq!(read(id, &moved), None);
                }
            }
            // Every length the model is known to send
            for &len in m.lengths {
                let mut s = state.clone();
                s.resize(len, 0);
                assert!(m.check(&s));
            }
        }
        // The Liberty 4 NC's setting is not in its state
        let l4 = Model::of(Some(0xB3947)).unwrap();
        assert_eq!(l4.ldac, LdacAt::OwnRead);
        assert_eq!(ldac_in_state(Some(0xB3947), &model_state(0xB3947, None)), None);
        // A Space One state: LDAC at 81, multipoint at 82
        let mut s = model_state(0xB3035, None);
        s[81] = 1;
        assert_eq!(
            (ldac_in_state(Some(0xB3035), &s), multipoint_in_state(Some(0xB3035), &s)),
            (Some(true), Some(false))
        );
        // Each model's own places
        let places: Vec<_> = MODELS
            .iter()
            .map(|m| {
                let ldac = match m.ldac {
                    LdacAt::State(at) => at as i32,
                    LdacAt::OwnRead => -1,
                    LdacAt::Nowhere => 0,
                };
                (m.id, ldac, m.dual.unwrap_or(0))
            })
            .collect();
        assert_eq!(
            places,
            [
                (0xB3947, -1, 147),
                (0xB3953, 138, 139),
                (0xB3954, 141, 142),
                (0xB3957, 129, 130),
                (0xB3955, 0, 135),
                (0xB3936, 126, 127),
                (0xB3959, 0, 73),
                (0xB3948, 0, 0),
                (0xB3949, 0, 0),
                (0xB3968, 0, 126),
                (0xB3040, 61, 62),
                (0xB3062, 78, 79),
                (0xB3035, 81, 82),
                (0xD1402, 83, 84),
                (0xD1202, 130, 131),
                (0xD1101, 57, 53),
            ]
        );
        // Each model's sound mode where its length byte leads
        for m in MODELS {
            if let (Some((_, to)), Some(l)) = (m.block, Layout::of(Some(m.id))) {
                assert_eq!(l.at, to, "{:05X}", m.id);
                assert_eq!(l.length_at, m.block.map(|b| b.0), "{:05X}", m.id);
            }
        }
    }

    #[test]
    fn what_the_codec_switch_reads() {
        let mut space_one = model_state(0xB3035, None);
        assert_eq!(ldac_from_state(Some(0xB3035), &space_one), FromState::Read(false));
        space_one[81] = 1;
        assert_eq!(ldac_from_state(Some(0xB3035), &space_one), FromState::Read(true));
        // Laid out otherwise: its own read
        assert_eq!(ldac_from_state(Some(0xB3035), &space_one[..90]), FromState::OwnRead);
        // The Liberty 4 NC, a model not known: its own read
        assert_eq!(ldac_from_state(Some(0xB3947), &model_state(0xB3947, None)), FromState::OwnRead);
        assert_eq!(ldac_from_state(Some(0xB3999), &space_one), FromState::OwnRead);
        assert_eq!(ldac_from_state(None, &[0; 40]), FromState::OwnRead);
        // Models without LDAC: never written, whatever the state
        for id in [0xB3955, 0xB3959, 0xB3948, 0xB3949, 0xB3968] {
            assert_eq!(ldac_from_state(Some(id), &[]), FromState::Unsupported, "{id:05X}");
        }
        // A list of records, by its service or by its state: never written
        assert_eq!(ldac_from_state(Some(0xB3956), &[0; 40]), FromState::Unsupported);
        assert_eq!(ldac_from_state(None, &records()), FromState::Unsupported);
        assert_eq!(ldac_from_state(Some(0xB3999), &records()), FromState::Unsupported);
    }

    /// A state of records: tag, length, value
    fn records() -> Vec<u8> {
        hex("01 01 00 02 01 01 03 02 00 50 04 02 00 3c 05 05 30 31 2e 30 30 1b 05 08 00 00 00 00")
    }

    #[test]
    fn a_state_of_records() {
        let tlv = records();
        assert!(is_records(&tlv));
        // Cut short, one byte too many, a fixed state
        assert!(!is_records(&tlv[..tlv.len() - 1]));
        let mut long = tlv.clone();
        long.push(0);
        assert!(!is_records(&long));
        assert!(!is_records(&model_state(0xB3957, None)));
        assert!(!is_records(&[]));
        // Nothing read from it, the channel no use
        let mut p = Noise::new(Some(0xB3956));
        let mut out = Out::default();
        p.start(&mut out);
        assert!(p.wrong_place());
        p.received(&from_earbuds(STATE, &tlv), &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        assert!(out.take_sent().is_empty());
    }

    fn battery(percent: u8, charging: bool) -> Option<ipc::BudBattery> {
        Some(ipc::BudBattery { percent, charging })
    }

    #[test]
    fn batteries_per_model() {
        let read = |id: u32, f: &dyn Fn(&mut Vec<u8>)| {
            let mut s = model_state(id, None);
            f(&mut s);
            Model::of(Some(id)).unwrap().batteries(&s)
        };
        // Liberty 4 NC: fifths, the case at 139, its charging at 138
        let l4 = read(0xB3947, &|s| {
            s[..6].copy_from_slice(&[0, 1, 3, 5, 1, 0]);
            s[138] = 1;
            s[139] = 2;
        });
        assert_eq!(l4, Some([battery(60, true), battery(100, false), battery(40, true)]));
        // One bud connected: only the one that holds the link
        let right = read(0xB3947, &|s| s[..6].copy_from_slice(&[1, 0, 3, 4, 0, 0]));
        assert_eq!(right.unwrap()[..2], [None, battery(80, false)]);
        // Liberty 4 Pro: percent, its case 0 to 9
        let pro = read(0xB3954, &|s| {
            s[..6].copy_from_slice(&[0, 1, 99, 60, 0, 1]);
            s[37] = 4;
        });
        assert_eq!(pro, Some([battery(99, false), battery(60, true), battery(50, false)]));
        // Liberty 5: 0 to 9
        let l5 = read(0xB3957, &|s| {
            s[..6].copy_from_slice(&[0, 1, 9, 0, 0, 0]);
            s[37] = 9;
        });
        assert_eq!(l5, Some([battery(100, false), battery(10, false), battery(100, false)]));
        // Headphones: one level for both sides, charging FF not reported
        let space_one = read(0xB3035, &|s| s[..2].copy_from_slice(&[4, 0xFF]));
        assert_eq!(space_one, Some([battery(80, false), battery(80, false), None]));
        let space2 = read(0xD1402, &|s| s[..2].copy_from_slice(&[9, 1]));
        assert_eq!(space2, Some([battery(100, true), battery(100, true), None]));
        // Past the model's scale, a charging byte not known: not shown
        let past = read(0xB3936, &|s| s[..6].copy_from_slice(&[0, 1, 6, 5, 0, 7]));
        assert_eq!(past, Some([None, None, None]));
        // A scale not known, a state that does not check out
        assert_eq!(read(0xB3959, &|s| s[..6].copy_from_slice(&[0, 1, 3, 3, 0, 0])), None);
        assert_eq!(read(0xD1101, &|_| {}), None);
        assert_eq!(read(0xB3947, &|s| s[108] = 0x11), None);
        // Reported on their own: levels and charging
        let mut p = Noise::new(Some(0xB3954));
        let mut out = Out::default();
        p.received(&from_earbuds(BATTERY, &[80, 70]), &mut out);
        assert_eq!([out.status.left, out.status.right], [battery(80, false), battery(70, false)]);
        p.received(&from_earbuds(CHARGING, &[1, 0]), &mut out);
        assert_eq!([out.status.left, out.status.right], [battery(80, true), battery(70, false)]);
        p.received(&from_earbuds(BATTERY, &[81, 70, 0, 0]), &mut out);
        assert_eq!(out.status.left, battery(81, true));
        // A length not known, a charging byte not known: nothing changes
        let before = out.status.clone();
        p.received(&from_earbuds(BATTERY, &[50]), &mut out);
        p.received(&from_earbuds(BATTERY, &[50, 50, 50]), &mut out);
        p.received(&from_earbuds(CHARGING, &[2, 0]), &mut out);
        assert_eq!(out.status, before);
        // Past the scale: that one not shown
        let mut p = Noise::new(Some(0xB3947));
        p.received(&from_earbuds(BATTERY, &[3, 6]), &mut out);
        assert_eq!([out.status.left, out.status.right], [battery(60, true), None]);
        // Headphones: one byte
        let mut p = Noise::new(Some(0xB3062));
        let mut out = Out::default();
        p.received(&from_earbuds(BATTERY, &[4]), &mut out);
        assert_eq!([out.status.left, out.status.right], [battery(50, false), battery(50, false)]);
        p.received(&from_earbuds(CHARGING, &[1, 1]), &mut out);
        assert_eq!(out.status.left, battery(50, false));
        // A model whose scale is not known, none known
        for id in [Some(0xB3959), Some(0xB3999), None] {
            let mut p = Noise::new(id);
            let mut out = Out::default();
            p.received(&from_earbuds(BATTERY, &[3, 3]), &mut out);
            assert_eq!(out.status, ipc::BudsStatus::default());
        }
        // From the state too, also another app's
        let mut s = model_state(0xB3957, Some("02 50 00 00 00 00 00"));
        s[..6].copy_from_slice(&[0, 1, 4, 5, 0, 0]);
        let mut p = Noise::new(Some(0xB3957));
        let mut out = Out::default();
        p.observe(&from_earbuds(STATE, &s), true, &mut out);
        assert_eq!([out.status.left, out.status.right], [battery(50, false), battery(60, false)]);
        p.start(&mut out);
        p.received(&from_earbuds(STATE, &s), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.left, battery(50, false));
    }

    #[test]
    fn refusals() {
        // Byte 4 is 0: valid, the command refused
        let refused = one(&hex("09 ff 00 00 00 01 87 0a 00 9a"));
        assert_eq!(refused, Packet { command: [0x01, 0x87], body: vec![], refused: true });
        assert!(one(&hex("09 ff 00 00 00 10 85 0a 00 a7")).refused);
        // Not taken for an answer, nor a valid one for a refusal
        let ldac = one(&refusal(LDAC_READ));
        assert!(ldac.refused);
        assert_eq!(ldac_answer(&ldac), None);
        assert!(Packets::default().feed(&hex("09 ff 00 00 00 01 87 0a 00 9b")).is_empty());
        // Among others
        let mut stream = hex("09 ff 00 00 00 01 87 0a 00 9a");
        stream.extend(hex("09 ff 00 00 01 01 ff 0a 00 13"));
        assert_eq!(Packets::default().feed(&stream).iter().map(|p| p.refused).collect::<Vec<_>>(), [true, false]);
    }

    fn refusal(command: [u8; 2]) -> Vec<u8> {
        let mut p = from_earbuds(command, &[]);
        p[4] = 0;
        let last = p.len() - 1;
        p[last] = checksum(&p[..last]);
        p
    }

    #[test]
    fn a_refused_write_is_not_offered_again() {
        // Multipoint refused: no longer shown, never written again
        let (mut p, mut out) = space_one();
        p.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), [packet(MULTIPOINT_WRITE, &[1])]);
        p.received(&refusal(MULTIPOINT_WRITE), &mut out);
        assert_eq!(out.status.multipoint, None);
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
        p.set_multipoint(false, &mut out);
        p.received(&from_earbuds(STATE, &space_one_state(1)), &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.multipoint, None);
        // A sound mode refused: no longer offered, the others still
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [packet(NOISE_WRITE, &hex("01 50 02 00 01 03"))]);
        p.received(&refusal(NOISE_WRITE), &mut out);
        assert!(!out.status.noise_modes.contains(&NoiseMode::Transparency));
        assert!(out.status.noise_modes.contains(&NoiseMode::NoiseCancellation));
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(p.deadline(), None);
        // The equalizer refused
        let (mut p, mut out) = q20i();
        p.set_eq_preset(2, &mut out);
        out.take_sent();
        p.received(&refusal(EQ_WRITE_DRC), &mut out);
        assert_eq!(out.status.eq, None);
        p.received(&from_earbuds(STATE, &q20i_state([0, 0], &[0x78; 8], [0x78, 0x00])), &mut out);
        assert_eq!(out.status.eq, None);
        p.set_eq_preset(1, &mut out);
        assert!(out.take_sent().is_empty());
        // The state refused: nothing to control, the channel no use
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&refusal(STATE), &mut out);
        assert!(p.wrong_place());
        assert_eq!(p.deadline(), None);
        assert!(out.take_sent().is_empty());
        // Another app's refused write changes nothing shown
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        p.observe(&from_earbuds(STATE, &space_one_state(1)), true, &mut out);
        p.observe(&refusal(MULTIPOINT_WRITE), true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
    }

    #[test]
    fn denied_commands_are_never_sent() {
        for command in DENIED {
            assert!(!SENT.contains(&command));
            assert!(!allowed(&packet(command, &[])));
            assert!(!allowed(&packet(command, &[1])));
        }
        // Firmware, reset or anything else not sent: neither
        for command in
            [[0x01, 0x05], [0x01, 0x87], [0x10, 0x85], [0x0B, 0x81], [0x0B, 0x82], [0x0B, 0x85], [0x41, 0x88]]
        {
            assert!(!allowed(&packet(command, &[])), "{command:02X?}");
        }
        assert!(!allowed(&[0x08, 0xEE]));
        for command in SENT {
            assert!(allowed(&packet(command, &[])));
        }
        // The session drops one
        let mut p = Noise::new(Some(0xB3035));
        let mut out = Out::default();
        for command in DENIED {
            p.send(packet(command, &[]), &mut out);
        }
        assert!(out.take_sent().is_empty());
        assert!(p.waiting.is_none());
        // Everything a session sends is of SENT
        let (mut p, mut out) = space_one();
        p.set_multipoint(true, &mut out);
        p.received(&from_earbuds(MULTIPOINT_WRITE, &[]), &mut out);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        while let Some(at) = p.deadline() {
            p.timer(at, &mut out);
        }
        let sent = out.take_sent();
        assert!(!sent.is_empty());
        assert!(sent.iter().all(|b| SENT.contains(&[b[5], b[6]])));
    }

    #[test]
    fn an_ldac_change_reads_multipoint_again() {
        let (mut p, mut out) = space_one();
        p.received(&from_earbuds(LDAC_READ, &[1]), &mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        // Once: not while the read waits
        p.received(&from_earbuds(LDAC_READ, &[1]), &mut out);
        assert!(out.take_sent().is_empty());
        p.received(&from_earbuds(STATE, &space_one_state(0)), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // A model without multipoint, or a state not read yet: nothing read
        let mut p = Noise::new(Some(0xB3949));
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&from_earbuds(STATE, &model_state(0xB3949, None)), &mut out);
        out.take_sent();
        p.received(&from_earbuds(LDAC_READ, &[1]), &mut out);
        assert!(out.take_sent().is_empty());
        let mut p = Noise::new(Some(0xB3035));
        p.received(&from_earbuds(LDAC_READ, &[1]), &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn writes_of_the_models_added() {
        let write = |model: u32, current: &str, mode: NoiseMode| {
            let l = Layout::of(Some(model)).unwrap();
            packet(NOISE_WRITE, &l.next_write(&hex(current), mode).unwrap())
        };
        // Liberty 4: the wind byte's lowest bit
        assert_eq!(
            write(0xB3953, "02 11 00 00 03 01", NoiseMode::NoiseCancellation),
            hex("08 ee 00 00 00 06 81 10 00 00 11 00 00 01 01 a0")
        );
        assert_eq!(Layout::of(Some(0xB3953)).unwrap().modes().len(), 3);
        // Sport X20: the last byte FF
        assert_eq!(
            write(0xB3968, "02 32 01 00 00 00", NoiseMode::Transparency),
            hex("08 ee 00 00 00 06 81 10 00 01 32 01 00 00 ff c0")
        );
        assert_eq!(Layout::of(Some(0xB3968)).unwrap().modes().len(), 4);
    }

    #[test]
    fn equalizer_of_the_newer_models() {
        // P30i: one channel of ten, the derived curve after it
        let p30i = EqLayout::of(Some(0xB3959)).unwrap();
        let gains = [-19, 0, 41, 51, 51, 32, 13, -35];
        assert_eq!(
            packet(p30i.write(), &p30i.body(EQ_CUSTOM, &gains, &[[0x78, 0x78]])),
            hex("08 ee 00 00 00 02 83 20 00 fe fe 65 78 a1 ab ab 98 85 55 78 78 \
                 76 77 7c 7b 7c 79 7b 72 78 00 0b")
        );
        // Read from a state that checks out as the model's
        let mut state = model_state(0xB3959, None);
        state[32..44].copy_from_slice(&hex("11 00 96 8c 6e 6e 82 96 a0 aa 78 00"));
        let eq = p30i.read(&state).unwrap();
        assert_eq!(eq.preset, [0x11, 0]);
        assert_eq!(eq.gains, p30i.curve(0x11).unwrap());
        // Its Rock is the newer one
        assert_eq!(p30i.curve(EQ_ROCK).unwrap(), [30, 20, -10, -10, 10, 30, 40, 50]);
        assert_eq!(preset_gains(EQ_ROCK).unwrap(), [30, 20, -10, -10, 10, 30, 30, 30]);
        assert_eq!(p30i.curve(2), preset_gains(2));
        let status = p30i.status(&eq);
        assert_eq!((status.preset, status.bands.len()), (Some(0x11), 8));
        // Not as the model's: not read
        let mut moved = state.clone();
        moved[54] = 0x0b;
        assert_eq!(p30i.read(&moved), None);
        assert_eq!(p30i.read(&state[..90]), None);
        // P20i: presets only
        let p20i = EqLayout::of(Some(0xB3949)).unwrap();
        let mut state = model_state(0xB3949, None);
        state[32..44].copy_from_slice(&hex("02 00 a0 96 82 78 78 78 78 78 78 00"));
        let eq = p20i.read(&state).unwrap();
        let status = p20i.status(&eq);
        assert_eq!(status.preset, Some(2));
        assert!(status.bands.is_empty() && status.gains.is_empty());
        let mut p = Noise::new(Some(0xB3949));
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [packet(STATE, &[])]);
        p.received(&from_earbuds(STATE, &state), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        p.set_eq_gains(&[0; 8], &mut out);
        assert!(out.take_sent().is_empty());
        p.set_eq_preset(EQ_ROCK, &mut out);
        let rock = p20i.body([0x11, 0], &p20i.curve(EQ_ROCK).unwrap(), &[[0x78, 0x00]]);
        assert_eq!(out.take_sent(), [packet(EQ_WRITE_DRC, &rock)]);
        assert_eq!(rock.len(), 22);
    }
}

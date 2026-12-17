//! Shokz headphones: the battery, the equalizer and multipoint over their
//! own control service while a stream runs ([`CONTROL`]).
//!
//! Written from a fact sheet on Shokz' control protocol (docs/clean-room.md,
//! "Exception: headphone control messages").
//!
//! The service is an RFCOMM one, 0xFEF0, whose channel SDP gives. Their
//! Device ID record names only their chip's maker, so the service tells
//! Shokz headphones apart; as another maker's device may list the same
//! service, the channel counts as Shokz' only once the firmware read is
//! answered in Shokz' format, and is given up otherwise.
//!
//! A frame is an 8-byte link header (`A5 5A`, the length after it, the
//! fragment count and number, two zero bytes), then, in a first fragment,
//! the payload's length and its CRC-16/MAXIM, then the payload. A payload
//! cut into fragments goes on in later ones, which carry only the link
//! header: the CRC covers the payload joined again. The payload is ten
//! 32-bit words (constants, the group and the code, the arguments' length)
//! and the arguments. Group 1 writes, group 2 reads, group 3 is what the
//! headphones push; an answer carries the request's code with 0x8000.
//!
//! One request is out at a time. A read is sent again twice after two
//! seconds without an answer, then given up: what it reads is not offered.
//! A write is never sent again: its acknowledgement, or the lack of one, is
//! followed by a read of what it set, and only that read shows it. The
//! battery has no push and is read every minute.
//!
//! The equalizer's presets carry tuning bytes that differ per model. The
//! model comes from the firmware string's prefix: for one known model the
//! presets and the five custom bands are offered; for others, only the
//! presets whose bytes the headphones reported themselves. Multipoint off
//! names the host that stays: this adapter, so it is offered only once the
//! adapter's address is known. Noise control, the case battery and other
//! settings are not used.
//!
//! Only reads, the equalizer and multipoint are ever sent ([`ALLOWED`]):
//! never a reset, a pairing, a language, a name or a firmware update.
//! Addresses and names in what the headphones send are never logged.
//!
//! Not tried with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{self, Control, Out};

/// The control service
pub const SERVICE: &str = "0000fef0-0000-1000-8000-00805f9b34fb";

/// What the stream's control session uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    vec![Place::Service(SERVICE)]
}

fn protocol(_: &[Place]) -> Box<dyn control::Protocol> {
    Box::new(Shokz::default())
}

const MAGIC: [u8; 2] = [0xA5, 0x5A];
/// `A5 5A`, length, fragment count and number, two zero bytes
const LINK_HEADER: usize = 8;
/// And the payload's length and CRC, in a first fragment
const HEADER: usize = 12;
/// The payload's ten words before the arguments
const TLV: usize = 40;
/// Longer than any frame expected: a length beyond it is junk
const MAX_LENGTH: usize = 4096;

const WRITE: u32 = 1;
const READ: u32 = 2;
const PUSH: u32 = 3;
/// An answer's code: the request's with this bit
const ANSWER: u16 = 0x8000;

const FIRMWARE: u16 = 0x0002;
const BATTERY: u16 = 0x0003;
const EQ: u16 = 0x0008;
/// Pushed with the preset's code when it changes on the headphones
const EQ_PUSH: u16 = 0x0009;
const EQ_SET: u16 = 0x000E;
/// Multipoint's state read, and the write that turns it off
const MULTIPOINT: u16 = 0x0010;
const MULTIPOINT_ON: u16 = 0x0011;

/// The only (group, code) pairs ever sent
const ALLOWED: [(u32, u16); 7] = [
    (READ, FIRMWARE),
    (READ, BATTERY),
    (READ, EQ),
    (READ, MULTIPOINT),
    (WRITE, EQ_SET),
    (WRITE, MULTIPOINT),
    (WRITE, MULTIPOINT_ON),
];

/// How long a request's answer is waited for
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// Sends of a read before it is given up
const READ_TRIES: u32 = 3;
/// Between battery reads
const BATTERY_EVERY: Duration = Duration::from_secs(60);

/// CRC-16/MAXIM: reflected polynomial 0xA001, start 0, result inverted
fn crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for &b in data {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
    }
    !crc
}

/// A whole frame of one fragment for `group`/`code` with `args`, whatever
/// they are (see [`request`])
fn encode(group: u32, code: u16, args: &[u8]) -> Vec<u8> {
    let args_len = args.len() as u32;
    let mut payload = Vec::with_capacity(TLV + args.len());
    for word in [1, 32 + args_len, 2, 4, group, 3, 4, u32::from(code), 4, args_len] {
        payload.extend(word.to_le_bytes());
    }
    payload.extend(args);
    let mut f = MAGIC.to_vec();
    f.extend((payload.len() as u16 + 4).to_le_bytes());
    // One fragment of one; two zero bytes
    f.extend([0x01, 0x00, 0x00, 0x00]);
    f.extend((payload.len() as u16).to_le_bytes());
    f.extend(crc16(&payload).to_le_bytes());
    f.extend(payload);
    f
}

/// A request's frame; None for any (group, code) not in [`ALLOWED`]
fn request(group: u32, code: u16, args: &[u8]) -> Option<Vec<u8>> {
    ALLOWED.contains(&(group, code)).then(|| encode(group, code, args))
}

/// A message from a payload whose CRC was right
#[derive(Debug, Clone, PartialEq, Eq)]
struct Message {
    group: u32,
    code: u16,
    args: Vec<u8>,
}

/// The ten words, checked, and the arguments
fn message(payload: &[u8]) -> Option<Message> {
    let words: Vec<u32> = payload.get(..TLV)?.as_chunks::<4>().0.iter().map(|w| u32::from_le_bytes(*w)).collect();
    let args = &payload[TLV..];
    let args_len = args.len() as u32;
    let fits = words[0] == 1
        && words[1] == 32 + args_len
        && words[2] == 2
        && words[3] == 4
        && words[5] == 3
        && words[6] == 4
        && words[8] == 4
        && words[9] == args_len;
    if !fits {
        return None;
    }
    Some(Message { group: words[4], code: u16::try_from(words[7]).ok()?, args: args.to_vec() })
}

/// A payload whose first fragment came, waiting for the rest
#[derive(Debug)]
struct Part {
    count: u8,
    next: u8,
    length: usize,
    crc: u16,
    data: Vec<u8>,
}

/// Cuts frames out of what comes in pieces and joins fragments
#[derive(Debug, Default)]
struct Reader {
    buf: Vec<u8>,
    part: Option<Part>,
    /// Frames or payloads dropped: junk, a wrong CRC, fragments out of order
    bad: u32,
}

impl Reader {
    fn push(&mut self, data: &[u8]) -> Vec<Message> {
        self.buf.extend(data);
        let mut done = Vec::new();
        loop {
            // To the next start
            let skip = self.buf.windows(2).position(|w| w == MAGIC).unwrap_or(self.buf.len().saturating_sub(1));
            if skip > 0 {
                self.bad += 1;
                self.buf.drain(..skip);
            }
            if self.buf.len() < LINK_HEADER {
                break;
            }
            let length = usize::from(u16::from_le_bytes([self.buf[2], self.buf[3]]));
            if length > MAX_LENGTH {
                self.bad += 1;
                self.buf.drain(..2);
                continue;
            }
            if self.buf.len() < LINK_HEADER + length {
                break;
            }
            let frame: Vec<u8> = self.buf.drain(..LINK_HEADER + length).collect();
            if let Some(m) = self.fragment(&frame) {
                done.push(m);
            }
        }
        done
    }

    /// One frame; the message once its payload is whole and right
    fn fragment(&mut self, frame: &[u8]) -> Option<Message> {
        let (count, mut number) = (frame[4], frame[5]);
        // A request's whole frame carries number 0
        if count == 1 && number == 0 {
            number = 1;
        }
        if count == 0 || number == 0 || number > count {
            self.bad += 1;
            return None;
        }
        if number == 1 {
            if self.part.take().is_some() {
                // The rest of an earlier payload never came
                self.bad += 1;
            }
            let Some(head) = frame.get(LINK_HEADER..HEADER) else {
                self.bad += 1;
                return None;
            };
            let length = usize::from(u16::from_le_bytes([head[0], head[1]]));
            let crc = u16::from_le_bytes([head[2], head[3]]);
            let data = frame[HEADER..].to_vec();
            if data.len() > length || (count == 1 && data.len() != length) {
                self.bad += 1;
                return None;
            }
            let part = Part { count, next: 2, length, crc, data };
            if count == 1 {
                return self.whole(part);
            }
            self.part = Some(part);
            return None;
        }
        let Some(mut part) = self.part.take().filter(|p| p.count == count && p.next == number) else {
            // Out of order, or no first fragment
            self.bad += 1;
            return None;
        };
        part.data.extend(&frame[LINK_HEADER..]);
        if part.data.len() > part.length {
            self.bad += 1;
            return None;
        }
        if number < count {
            part.next += 1;
            self.part = Some(part);
            return None;
        }
        if part.data.len() != part.length {
            self.bad += 1;
            return None;
        }
        self.whole(part)
    }

    fn whole(&mut self, part: Part) -> Option<Message> {
        let m = (crc16(&part.data) == part.crc).then(|| message(&part.data)).flatten();
        if m.is_none() {
            self.bad += 1;
        }
        m
    }
}

/// A request of ours
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Req {
    Read(u16),
    /// A preset's code and tuning bytes
    Eq([u8; 8]),
    MultipointOn,
    /// The address of the host that stays, as sent (reversed)
    MultipointOff([u8; 6]),
}

impl Req {
    fn frame(self) -> Option<Vec<u8>> {
        match self {
            Req::Read(code) => request(READ, code, &[]),
            Req::Eq(bytes) => request(WRITE, EQ_SET, &bytes),
            Req::MultipointOn => request(WRITE, MULTIPOINT_ON, &[]),
            Req::MultipointOff(addr) => request(WRITE, MULTIPOINT, &addr),
        }
    }

    /// The answer's (group, code)
    fn answer(self) -> (u32, u16) {
        match self {
            Req::Read(code) => (READ, code | ANSWER),
            Req::Eq(_) => (WRITE, EQ_SET | ANSWER),
            Req::MultipointOn => (WRITE, MULTIPOINT_ON | ANSWER),
            Req::MultipointOff(_) => (WRITE, MULTIPOINT | ANSWER),
        }
    }

    /// The read that shows what a write set
    fn read_back(self) -> Option<Req> {
        match self {
            Req::Read(_) => None,
            Req::Eq(_) => Some(Req::Read(EQ)),
            Req::MultipointOn | Req::MultipointOff(_) => Some(Req::Read(MULTIPOINT)),
        }
    }
}

/// The model, by the firmware string's prefix
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Model {
    #[default]
    Unknown,
    /// OpenRun Pro 2
    OpenRunPro2,
}

impl Model {
    fn of(firmware: &str) -> Model {
        if firmware.starts_with("BOS_") { Model::OpenRunPro2 } else { Model::Unknown }
    }

    /// Its presets, as Shokz' app names them, with their tuning bytes;
    /// empty: only those the headphones report ([`Shokz::learned`])
    fn presets(self) -> &'static [(&'static str, [u8; 8])] {
        match self {
            Model::OpenRunPro2 => &[
                ("Standard", [0x01, 0, 0, 0, 0, 0, 0, 0]),
                ("Vocal", [0x02, 0xFA, 0xFE, 0x04, 0x05, 0x01, 0, 0]),
                ("Bass Boost", [0x03, 0x09, 0xF9, 0, 0, 0, 0, 0]),
                ("Treble Boost", [0x04, 0, 0, 0x01, 0x04, 0x05, 0, 0]),
                ("Classic", [0x08, 0, 0, 0, 0, 0, 0, 0]),
            ],
            Model::Unknown => &[],
        }
    }

    /// Whether the five custom bands are offered
    fn custom(self) -> bool {
        self == Model::OpenRunPro2
    }
}

/// The custom preset's code
const CUSTOM: u8 = 0x05;
const CUSTOM_BANDS: usize = 5;
/// A custom band's range, in the headphones' steps
const CUSTOM_MAX: i16 = 5;
/// A custom band: -5 to +5 steps, one step shown as 1 dB
const CUSTOM_BAND: EqBand = EqBand { hz: 0, min: -CUSTOM_MAX * 10, max: CUSTOM_MAX * 10, step: 10 };

/// A preset's name by its code, for presets learned from the headphones.
/// The custom ones and the swimming one (a player mode) are left out.
fn preset_name(code: u8) -> Option<&'static str> {
    Some(match code {
        1 => "Standard",
        2 => "Vocal",
        3 => "Bass Boost",
        4 => "Treble Boost",
        8 => "Classic",
        9 => "Privacy",
        10 => "Volume Boost",
        _ => return None,
    })
}

#[derive(Default)]
struct Shokz {
    reader: Reader,
    /// Another app's traffic, from the headphones
    watched: Reader,
    local: Option<[u8; 6]>,
    /// The firmware read was answered in Shokz' format
    identified: bool,
    /// The firmware read went unanswered: not Shokz' protocol here
    wrong: bool,
    model: Model,
    queue: VecDeque<Req>,
    /// The request out, until when its answer is waited for, its sends
    pending: Option<(Req, Instant, u32)>,
    next_battery: Option<Instant>,
    /// The preset's code in force, once read
    eq_code: Option<u8>,
    /// Presets the headphones reported, with their tuning bytes
    learned: Vec<[u8; 8]>,
    /// The custom bands as read, in the headphones' steps
    custom: Vec<i8>,
    /// Multipoint as read
    multipoint: Option<bool>,
}

impl Shokz {
    fn ask(&mut self, req: Req) {
        if self.pending.map(|p| p.0) != Some(req) && !self.queue.contains(&req) {
            self.queue.push_back(req);
        }
    }

    /// Sends the next request unless one is out
    fn send_next(&mut self, now: Instant, out: &mut Out) {
        while self.pending.is_none() {
            let Some(req) = self.queue.pop_front() else { return };
            let Some(frame) = req.frame() else { continue };
            out.send(frame);
            self.pending = Some((req, now + ANSWER_WAIT, 1));
        }
    }

    /// The presets offered, with their tuning bytes
    fn presets(&self) -> Vec<(&'static str, [u8; 8])> {
        let fixed = self.model.presets();
        if !fixed.is_empty() {
            return fixed.to_vec();
        }
        self.learned.iter().filter_map(|b| Some((preset_name(b[0])?, *b))).collect()
    }

    /// The equalizer shown, once its read was answered
    fn eq_status(&self) -> Option<EqStatus> {
        let code = self.eq_code?;
        let presets = self.presets();
        let custom = self.model.custom();
        if presets.is_empty() && !custom {
            return None;
        }
        let preset = presets.iter().position(|p| p.1[0] == code).map(|i| i as u32);
        let gains = if custom && code == CUSTOM && self.custom.len() == CUSTOM_BANDS {
            self.custom.iter().map(|&g| i16::from(g) * 10).collect()
        } else {
            Vec::new()
        };
        Some(EqStatus {
            presets: presets.iter().map(|p| p.0.to_owned()).collect(),
            preset,
            bands: if custom { vec![CUSTOM_BAND; CUSTOM_BANDS] } else { Vec::new() },
            gains,
        })
    }

    fn show(&self, out: &mut Out, watching: bool) {
        out.status.eq = self.eq_status();
        // Off names this adapter: not offered while its address is unknown
        out.status.multipoint = self.multipoint.filter(|_| watching || self.local.is_some());
    }

    /// One message from the headphones; `watching`: another app's, nothing
    /// is asked for
    fn handle(&mut self, m: Message, now: Instant, out: &mut Out, watching: bool) {
        if !watching
            && let Some((req, ..)) = self.pending
            && req.answer() == (m.group, m.code)
        {
            self.pending = None;
            if let Some(back) = req.read_back() {
                if m.args.iter().any(|&b| b != 0) {
                    tracing::info!("Shokz: {} answered with a status other than 0", Kind(req));
                }
                self.ask(back);
            }
        }
        match (m.group, m.code) {
            (READ, c) if c == FIRMWARE | ANSWER => self.firmware(&m.args, now, watching),
            (READ, c) if c == BATTERY | ANSWER => battery(&m.args, out),
            (READ, c) if c == EQ | ANSWER => self.eq(&m.args),
            (READ, c) if c == MULTIPOINT | ANSWER => {
                // `00`, the flag, then more of a layout not known
                if let [0, flag @ (0 | 1), ..] = m.args[..] {
                    self.multipoint = Some(flag == 1);
                }
            }
            (PUSH, EQ_PUSH) => {
                if let Some(&code) = m.args.first() {
                    self.eq_code = Some(code);
                    if !watching && self.model.presets().is_empty() && !self.learned.iter().any(|b| b[0] == code) {
                        // Its tuning bytes, to offer it again
                        self.ask(Req::Read(EQ));
                    }
                }
            }
            // Acknowledgements (handled above), host connection pushes
            // (addresses and names: never read), anything else
            _ => {}
        }
        self.show(out, watching);
    }

    fn firmware(&mut self, args: &[u8], now: Instant, watching: bool) {
        let text: String = args
            .iter()
            .skip_while(|&&b| !b.is_ascii_graphic())
            .take_while(|&&b| b.is_ascii_graphic())
            .take(48)
            .map(|&b| char::from(b))
            .collect();
        self.model = Model::of(&text);
        if watching {
            return;
        }
        if !self.identified {
            tracing::info!("Shokz: firmware {text} ({:?})", self.model);
        }
        self.identified = true;
        for code in [BATTERY, EQ, MULTIPOINT] {
            self.ask(Req::Read(code));
        }
        self.next_battery = Some(now + BATTERY_EVERY);
        if self.local.is_none() {
            tracing::info!("Shokz: the adapter's address not known, multipoint not offered");
        }
    }

    /// `00`, the preset's code, then its tuning bytes (where given)
    fn eq(&mut self, args: &[u8]) {
        let [0, code, tuning @ ..] = args else { return };
        self.eq_code = Some(*code);
        if *code == CUSTOM {
            self.custom = tuning
                .iter()
                .take(CUSTOM_BANDS)
                .map(|&b| b as i8)
                .filter(|g| i16::from(*g).abs() <= CUSTOM_MAX)
                .collect();
        }
        // A preset's five band bytes at least; the rest is zero in every
        // preset known
        if preset_name(*code).is_some() && tuning.len() >= CUSTOM_BANDS {
            let mut bytes = [0u8; 8];
            bytes[0] = *code;
            for (b, t) in bytes[1..].iter_mut().zip(tuning) {
                *b = *t;
            }
            match self.learned.iter_mut().find(|b| b[0] == *code) {
                Some(b) => *b = bytes,
                None => self.learned.push(bytes),
            }
        }
    }
}

/// A request for the log, without the address multipoint off carries
struct Kind(Req);

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.0 {
            Req::Read(code) => write!(f, "read {code:#06X}"),
            Req::Eq(b) => write!(f, "equalizer {}", b[0]),
            Req::MultipointOn => f.write_str("multipoint on"),
            Req::MultipointOff(_) => f.write_str("multipoint off"),
        }
    }
}

/// `00`, then one level per unit (0 to 9, a tenth each, the first tenth
/// counted), then other bytes: one level shows for both sides, two as left
/// and right
fn battery(args: &[u8], out: &mut Out) {
    let [0, rest @ ..] = args else { return };
    let levels: Vec<BudBattery> = rest
        .iter()
        .take_while(|&&raw| raw <= 9)
        .take(2)
        .map(|&raw| BudBattery { percent: (raw + 1) * 10, charging: false })
        .collect();
    match levels[..] {
        [one] => (out.status.left, out.status.right) = (Some(one), Some(one)),
        [left, right] => (out.status.left, out.status.right) = (Some(left), Some(right)),
        _ => {}
    }
}

impl control::Protocol for Shokz {
    fn name(&self) -> &'static str {
        "Shokz"
    }

    fn local_address(&mut self, addr: [u8; 6]) {
        self.local = Some(addr);
    }

    fn start(&mut self, out: &mut Out) {
        self.ask(Req::Read(FIRMWARE));
        self.send_next(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for m in self.reader.push(data) {
            self.handle(m, now, out, false);
        }
        self.send_next(now, out);
    }

    fn set_noise(&mut self, _mode: NoiseMode, _out: &mut Out) {}

    fn deadline(&self) -> Option<Instant> {
        let battery = self.next_battery.filter(|_| self.identified);
        [self.pending.map(|p| p.1), battery].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some((req, until, sends)) = self.pending
            && now >= until
        {
            self.pending = None;
            match req {
                Req::Read(_) if sends < READ_TRIES => {
                    if let Some(frame) = req.frame() {
                        out.send(frame);
                        self.pending = Some((req, now + ANSWER_WAIT, sends + 1));
                    }
                }
                Req::Read(FIRMWARE) => {
                    tracing::info!("Shokz: no answer to the firmware read");
                    self.wrong = true;
                }
                Req::Read(code) => tracing::info!("Shokz: no answer to read {code:#06X}, not offered"),
                // A write is not sent again: what it set is read instead
                _ => {
                    tracing::info!("Shokz: no answer to {}, reading it back", Kind(req));
                    if let Some(back) = req.read_back() {
                        self.ask(back);
                    }
                }
            }
        }
        if self.identified
            && let Some(at) = self.next_battery
            && now >= at
        {
            self.ask(Req::Read(BATTERY));
            self.next_battery = Some(now + BATTERY_EVERY);
        }
        self.send_next(now, out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let Some(&(_, bytes)) = self.presets().get(preset) else { return };
        self.ask(Req::Eq(bytes));
        self.send_next(Instant::now(), out);
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        if !self.model.custom() || gains.len() != CUSTOM_BANDS {
            return;
        }
        let mut bytes = [CUSTOM, 0, 0, 0, 0, 0, 0, 0];
        for (b, &g) in bytes[1..].iter_mut().zip(gains) {
            *b = ((g / 10).clamp(-CUSTOM_MAX, CUSTOM_MAX) as i8) as u8;
        }
        self.ask(Req::Eq(bytes));
        self.send_next(Instant::now(), out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        let req = match (on, self.local) {
            (true, _) => Req::MultipointOn,
            (false, Some(mut addr)) => {
                addr.reverse();
                Req::MultipointOff(addr)
            }
            (false, None) => return,
        };
        self.ask(req);
        self.send_next(Instant::now(), out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        // The other app's requests show nothing
        if !from_earbuds {
            return;
        }
        let now = Instant::now();
        for m in self.watched.push(data) {
            self.handle(m, now, out, true);
        }
    }

    fn wrong_place(&self) -> bool {
        self.wrong && !self.identified
    }

    fn identified(&self) -> bool {
        self.identified
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vendor::control::Protocol;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// A read's frame as the sheet's examples give it: the header bytes,
    /// then the payload with `group` and `code`
    fn read_frame(header_crc: &str, group: u8, code: u8) -> Vec<u8> {
        [
            hex("A5 5A 2C 00 01 00 00 00 28 00"),
            hex(header_crc),
            hex(&format!(
                "01 00 00 00 20 00 00 00 02 00 00 00 04 00 00 00 {group:02X} 00 00 00 \
                 03 00 00 00 04 00 00 00 {code:02X} 00 00 00 04 00 00 00 00 00 00 00"
            )),
        ]
        .concat()
    }

    /// An answer from the headphones, one fragment
    fn answer(group: u32, code: u16, args: &[u8]) -> Vec<u8> {
        let mut f = encode(group, code, args);
        f[5] = 0x01;
        f
    }

    #[test]
    fn crc16_maxim() {
        assert_eq!(crc16(b"123456789"), 0x44C2);
        assert_eq!(crc16(&[]), 0xFFFF);
    }

    #[test]
    fn the_example_frames() {
        assert_eq!(encode(2, 0x0002, &[]), read_frame("5A B7", 2, 0x02));
        assert_eq!(encode(2, 0x0003, &[]), read_frame("A7 74", 2, 0x03));
        assert_eq!(encode(2, 0x0010, &[]), read_frame("62 8F", 2, 0x10));
        assert_eq!(encode(2, 0x0004, &[]), read_frame("52 BF", 2, 0x04));
        assert_eq!(encode(1, 0x0011, &[]), read_frame("7B B3", 1, 0x11));
        assert_eq!(encode(2, 0x000B, &[]), read_frame("46 AB", 2, 0x0B));
        assert_eq!(encode(2, 0x0043, &[]), read_frame("A6 4B", 2, 0x43));
        assert_eq!(encode(2, 0x003E, &[]), read_frame("0A E7", 2, 0x3E));
        assert_eq!(encode(2, 0x003D, &[]), read_frame("0E E3", 2, 0x3D));
        assert_eq!(encode(2, 0x0022, &[]), read_frame("DB 08", 2, 0x22));
        assert_eq!(
            encode(1, 0x0010, &hex("66 55 44 33 22 11")),
            hex("A5 5A 32 00 01 00 00 00 2E 00 76 01 \
                 01 00 00 00 26 00 00 00 02 00 00 00 04 00 00 00 01 00 00 00 \
                 03 00 00 00 04 00 00 00 10 00 00 00 04 00 00 00 06 00 00 00 \
                 66 55 44 33 22 11")
        );
        assert_eq!(
            encode(1, 0x003E, &hex("01 00 00 00")),
            hex("A5 5A 30 00 01 00 00 00 2C 00 FB 21 \
                 01 00 00 00 24 00 00 00 02 00 00 00 04 00 00 00 01 00 00 00 \
                 03 00 00 00 04 00 00 00 3E 00 00 00 04 00 00 00 04 00 00 00 01 00 00 00")
        );
        // Header CRCs of the other examples
        for (group, code, args, crc) in [
            (1, 0x003E, "00 00 00 00", "FA DD"),
            (1, 0x003F, "32 00 00 00", "35 F5"),
            (1, 0x001F, "00 00 00 00", "22 95"),
        ] {
            assert_eq!(encode(group, code, &hex(args))[10..12], hex(crc)[..], "{code:#06X}");
        }
        let standard = encode(1, 0x000E, &hex("01 00 00 00 00 00 00 00"));
        assert_eq!(standard[..12], hex("A5 5A 34 00 01 00 00 00 30 00 C2 18")[..]);
        assert_eq!(standard[40..], hex("0E 00 00 00 04 00 00 00 08 00 00 00 01 00 00 00 00 00 00 00")[..]);
    }

    #[test]
    fn the_battery_answer_captured() {
        let frame = hex("A5 5A 30 00 01 01 00 00 2C 00 FD 0D \
             01 00 00 00 24 00 00 00 02 00 00 00 04 00 00 00 02 00 00 00 \
             03 00 00 00 04 00 00 00 03 80 00 00 04 00 00 00 04 00 00 00 00 05 FF 00");
        let mut r = Reader::default();
        let m = r.push(&frame);
        assert_eq!(m, [Message { group: 2, code: 0x8003, args: hex("00 05 FF 00") }]);
        let mut out = Out::default();
        battery(&m[0].args, &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 60, charging: false }));
        assert_eq!(out.status.right, out.status.left);
        // Two buds
        battery(&hex("00 09 03"), &mut out);
        assert_eq!((out.status.left.unwrap().percent, out.status.right.unwrap().percent), (100, 40));
        // Nothing of a level: nothing changes
        for args in ["", "01 05", "00", "00 FF"] {
            battery(&hex(args), &mut out);
        }
        assert_eq!(out.status.left.unwrap().percent, 100);
    }

    #[test]
    fn frames_in_pieces_and_together() {
        let a = answer(2, 0x8003, &hex("00 05 FF 00"));
        let b = answer(3, 0x0009, &[3]);
        let both = [a.clone(), b.clone()].concat();
        let mut r = Reader::default();
        let mut got = Vec::new();
        for byte in &both {
            got.extend(r.push(&[*byte]));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(Reader::default().push(&both).len(), 2);
        // Junk before a frame is skipped
        let mut r = Reader::default();
        assert_eq!(r.push(&[hex("00 A5 11 5A"), a.clone()].concat()).len(), 1);
        assert!(r.bad > 0);
    }

    /// `payload` cut into fragments of `sizes` bytes (the first one's
    /// header carries the whole payload's length and CRC)
    fn fragments(payload: &[u8], sizes: &[usize]) -> Vec<Vec<u8>> {
        let count = sizes.len() as u8;
        let mut at = 0;
        sizes
            .iter()
            .enumerate()
            .map(|(i, &n)| {
                let data = &payload[at..at + n];
                at += n;
                let mut f = MAGIC.to_vec();
                let extra = if i == 0 { 4 } else { 0 };
                f.extend(((n + extra) as u16).to_le_bytes());
                f.extend([count, i as u8 + 1, 0, 0]);
                if i == 0 {
                    f.extend((payload.len() as u16).to_le_bytes());
                    f.extend(crc16(payload).to_le_bytes());
                }
                f.extend(data);
                f
            })
            .collect()
    }

    fn list_payload() -> Vec<u8> {
        // A device list's answer: long enough to come in parts
        encode(2, 0x8004, &[0x5Au8; 60])[HEADER..].to_vec()
    }

    #[test]
    fn fragments_are_joined_before_the_crc() {
        let payload = list_payload();
        let parts = fragments(&payload, &[50, 30, payload.len() - 80]);
        let mut r = Reader::default();
        assert!(r.push(&parts[0]).is_empty());
        assert!(r.push(&parts[1]).is_empty());
        let m = r.push(&parts[2]);
        assert_eq!(m.len(), 1);
        assert_eq!((m[0].group, m[0].code, m[0].args.len()), (2, 0x8004, 60));
        assert_eq!(r.bad, 0);
        // All at once
        assert_eq!(Reader::default().push(&parts.concat()).len(), 1);
    }

    #[test]
    fn bad_fragments_are_dropped() {
        let payload = list_payload();
        let parts = fragments(&payload, &[50, 30, payload.len() - 80]);
        // Out of order
        let mut r = Reader::default();
        assert!(r.push(&[parts[0].clone(), parts[2].clone(), parts[1].clone()].concat()).is_empty());
        assert!(r.bad >= 2);
        // One missing; the next whole frame still reads
        let mut r = Reader::default();
        assert!(r.push(&[parts[0].clone(), parts[2].clone()].concat()).is_empty());
        assert_eq!(r.push(&answer(2, 0x8003, &hex("00 05"))).len(), 1);
        // A first fragment again before the rest came
        let mut r = Reader::default();
        let again = [parts[0].clone(), parts[0].clone(), parts[1].clone(), parts[2].clone()].concat();
        assert_eq!(r.push(&again).len(), 1);
        assert_eq!(r.bad, 1);
        // More data than the payload's length
        let mut long = fragments(&payload, &[50, 30, payload.len() - 80]);
        long[2].extend([0, 0]);
        long[2][2] += 2;
        assert!(Reader::default().push(&long.concat()).is_empty());
        let mut first = parts[0].clone();
        first[8] = 10;
        assert!(Reader::default().push(&first).is_empty());
        // Short of it
        let mut short = fragments(&payload, &[50, 30, payload.len() - 80]);
        let cut = short[2].len() - 2;
        short[2].truncate(cut);
        short[2][2] -= 2;
        assert!(Reader::default().push(&short.concat()).is_empty());
        // Fragment number 0, or beyond the count
        for (count, number) in [(2, 0), (2, 3), (0, 0), (0, 1)] {
            let mut f = answer(2, 0x8003, &hex("00 05"));
            f[4] = count;
            f[5] = number;
            assert!(Reader::default().push(&f).is_empty(), "{count} {number}");
        }
        // A later fragment with no first one
        assert!(Reader::default().push(&parts[1]).is_empty());
    }

    #[test]
    fn malformed_and_truncated_frames() {
        let good = answer(2, 0x8003, &hex("00 05"));
        // A wrong CRC
        let mut f = good.clone();
        f[10] ^= 1;
        assert!(Reader::default().push(&f).is_empty());
        // Truncated: nothing yet, and nothing wrong
        let mut r = Reader::default();
        assert!(r.push(&good[..good.len() - 1]).is_empty());
        assert_eq!(r.push(&good[good.len() - 1..]).len(), 1);
        // A length beyond any frame
        let mut f = good.clone();
        f[3] = 0xFF;
        let mut r = Reader::default();
        assert!(r.push(&f).is_empty());
        assert_eq!(r.push(&good).len(), 1);
        // A whole frame whose payload is shorter than its header says
        let mut f = good.clone();
        f[8] += 1;
        assert!(Reader::default().push(&f).is_empty());
        // Words that do not fit: a wrong constant, a wrong length
        for at in [0, 4, 8, 36] {
            let mut payload = good[HEADER..].to_vec();
            payload[at] ^= 0x01;
            assert_eq!(message(&payload), None, "{at}");
        }
        assert_eq!(message(&good[HEADER..HEADER + 39]), None);
        // A first fragment without its CRC
        assert!(Reader::default().push(&hex("A5 5A 02 00 01 01 00 00 28 00")).is_empty());
    }

    #[test]
    fn only_allowed_requests_are_built() {
        for (group, code) in ALLOWED {
            assert!(request(group, code, &[]).is_some());
        }
        // Factory reset, language, pairing, a host's connect, disconnect or
        // removal, the name, the player mode and source, noise control, wear
        // detection, and anything else
        for (group, code) in [
            (1, 0x0012),
            (1, 0x0002),
            (1, 0x001D),
            (1, 0x0023),
            (1, 0x0009),
            (1, 0x000B),
            (1, 0x000C),
            (1, 0x0064),
            (2, 0x001E),
            (1, 0x0025),
            (1, 0x003E),
            (1, 0x003F),
            (1, 0x001F),
            (1, 0x0063),
            (2, 0x0004),
            (3, 0x0009),
            (1, 0x0003),
        ] {
            assert_eq!(request(group, code, &[]), None, "{group}/{code:#06X}");
        }
    }

    const HOST: [u8; 6] = [0x11, 0x22, 0x33, 0x44, 0x55, 0x66];

    fn messages(sent: &[Vec<u8>]) -> Vec<(u32, u16, Vec<u8>)> {
        let mut r = Reader::default();
        sent.iter().flat_map(|f| r.push(f)).map(|m| (m.group, m.code, m.args)).collect()
    }

    /// Identified as OpenRun Pro 2, its reads answered: battery, equalizer
    /// Standard, multipoint on
    fn ready() -> (Shokz, Out) {
        let mut p = Shokz::default();
        p.local_address(HOST);
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(messages(&out.take_sent()), [(2, FIRMWARE, vec![])]);
        p.received(&answer(2, 0x8002, b"BOS_HU_R_47_20251023"), &mut out);
        assert!(p.identified());
        assert_eq!(p.model, Model::OpenRunPro2);
        assert_eq!(messages(&out.take_sent()), [(2, BATTERY, vec![])]);
        p.received(&answer(2, 0x8003, &hex("00 07 FF 00")), &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, EQ, vec![])]);
        p.received(&answer(2, 0x8008, &hex("00 01 00 00 00 00 00 00 00")), &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, MULTIPOINT, vec![])]);
        p.received(&answer(2, 0x8010, &hex("00 01 01 00")), &mut out);
        assert!(out.take_sent().is_empty());
        (p, out)
    }

    #[test]
    fn a_session() {
        let (mut p, mut out) = ready();
        assert_eq!(out.status.left.unwrap().percent, 80);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(out.status.noise_modes.is_empty());
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Standard", "Vocal", "Bass Boost", "Treble Boost", "Classic"]);
        assert_eq!(eq.preset, Some(0));
        assert_eq!(eq.bands.len(), 5);
        // A preset: written once, shown once read back
        p.set_eq_preset(1, &mut out);
        assert_eq!(messages(&out.take_sent()), [(1, EQ_SET, hex("02 FA FE 04 05 01 00 00"))]);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        p.received(&answer(1, 0x800E, &hex("00 00 00 00")), &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, EQ, vec![])]);
        p.received(&answer(2, 0x8008, &hex("00 02 FA FE 04 05 01 00 00")), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        // Custom bands, in whole steps
        p.set_eq_gains(&[-50, -20, 0, 30, 50], &mut out);
        assert_eq!(messages(&out.take_sent()), [(1, EQ_SET, hex("05 FB FE 00 03 05 00 00"))]);
        p.received(&answer(1, 0x800E, &hex("00 00 00 00")), &mut out);
        out.take_sent();
        p.received(&answer(2, 0x8008, &hex("00 05 FB FE 00 03 05 00 00")), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!((eq.preset, eq.gains), (None, vec![-50, -20, 0, 30, 50]));
        // Multipoint off names this adapter, reversed; on names none
        p.set_multipoint(false, &mut out);
        assert_eq!(messages(&out.take_sent()), [(1, MULTIPOINT, hex("66 55 44 33 22 11"))]);
        p.received(&answer(1, 0x8010, &hex("00 00 00 00")), &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, MULTIPOINT, vec![])]);
        assert_eq!(out.status.multipoint, Some(true));
        p.received(&answer(2, 0x8010, &hex("00 00 01 00")), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        p.set_multipoint(true, &mut out);
        assert_eq!(messages(&out.take_sent()), [(1, MULTIPOINT_ON, vec![])]);
        // The preset changed on the headphones
        p.received(&answer(3, EQ_PUSH, &[3]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
    }

    #[test]
    fn reads_are_tried_three_times_writes_once() {
        let (mut p, mut out) = ready();
        let t = Instant::now();
        // The battery read every minute; unanswered, sent three times
        p.timer(t + BATTERY_EVERY + ANSWER_WAIT, &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, BATTERY, vec![])]);
        let mut at = t + BATTERY_EVERY + ANSWER_WAIT;
        for _ in 0..2 {
            at += ANSWER_WAIT;
            p.timer(at, &mut out);
            assert_eq!(messages(&out.take_sent()), [(2, BATTERY, vec![])]);
        }
        at += ANSWER_WAIT;
        p.timer(at, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(!p.wrong_place());
        // A write without an answer: read back, not sent again
        p.set_eq_preset(2, &mut out);
        assert_eq!(messages(&out.take_sent()).len(), 1);
        at += ANSWER_WAIT;
        p.timer(at, &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, EQ, vec![])]);
        at += ANSWER_WAIT;
        p.timer(at, &mut out);
        assert_eq!(messages(&out.take_sent()), [(2, EQ, vec![])]);
    }

    #[test]
    fn no_shokz_answer_is_the_wrong_place() {
        let mut p = Shokz::default();
        let mut out = Out::default();
        p.start(&mut out);
        let mut at = Instant::now();
        // Junk, and a frame of another code, do not identify
        p.received(&hex("01 02 03 A5 5A 00"), &mut out);
        p.received(&answer(2, 0x8003, &hex("00 05")), &mut out);
        // The language acknowledgement shares the firmware answer's code
        p.received(&answer(1, 0x8002, &hex("00 00 00 00")), &mut out);
        assert!(!p.identified());
        for _ in 0..2 {
            at += ANSWER_WAIT;
            p.timer(at, &mut out);
            assert!(!p.wrong_place());
        }
        at += ANSWER_WAIT;
        p.timer(at, &mut out);
        assert!(p.wrong_place());
        assert_eq!(messages(&out.take_sent()).len(), 3);
    }

    #[test]
    fn unknown_models_offer_only_presets_they_report() {
        let mut p = Shokz::default();
        p.local_address(HOST);
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&answer(2, 0x8002, b"HC_HU_V_01_20250101"), &mut out);
        assert_eq!(p.model, Model::Unknown);
        out.take_sent();
        p.received(&answer(2, 0x8003, &hex("00 04 FF 00")), &mut out);
        // An answer without tuning bytes: nothing to offer
        p.received(&answer(2, 0x8008, &hex("00 02")), &mut out);
        assert_eq!(out.status.eq, None);
        // With them: that preset, and no custom bands
        p.received(&answer(2, 0x8008, &hex("00 02 FC 00 03 02 02 00 00")), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!((eq.presets, eq.preset, eq.bands.len()), (vec!["Vocal".to_string()], Some(0), 0));
        // Custom bands are never written to them
        p.set_eq_gains(&[0; 5], &mut out);
        // A preset changed on the headphones: its bytes are read
        out.take_sent();
        p.received(&answer(3, EQ_PUSH, &[3]), &mut out);
        assert!(messages(&out.take_sent()).iter().all(|m| m.0 == READ));
        p.set_eq_preset(0, &mut out);
        let sent = messages(&out.take_sent());
        assert!(sent.iter().all(|m| m.1 != EQ_SET || m.2 == hex("02 FC 00 03 02 02 00 00")));
    }

    #[test]
    fn multipoint_waits_for_the_adapters_address() {
        let mut p = Shokz::default();
        let mut out = Out::default();
        p.start(&mut out);
        p.received(&answer(2, 0x8002, b"BOS_HU_R_47"), &mut out);
        p.received(&answer(2, 0x8010, &hex("00 01 01")), &mut out);
        assert_eq!(out.status.multipoint, None);
        out.take_sent();
        p.set_multipoint(false, &mut out);
        assert!(messages(&out.take_sent()).iter().all(|m| m.0 == READ));
    }

    #[test]
    fn another_apps_traffic_is_only_watched() {
        let mut p = Shokz::default();
        let mut out = Out::default();
        // Its requests show nothing; the answers do
        p.observe(&encode(2, 0x0003, &[]), false, &mut out);
        p.observe(&answer(2, 0x8002, b"BOS_HU_R_47"), true, &mut out);
        p.observe(&answer(2, 0x8003, &hex("00 02 FF 00")), true, &mut out);
        p.observe(&answer(2, 0x8008, &hex("00 03 09 F9 00 00 00 00 00")), true, &mut out);
        p.observe(&answer(2, 0x8010, &hex("00 00 01 00")), true, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.left.unwrap().percent, 30);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        assert_eq!(out.status.multipoint, Some(false));
        assert!(!p.identified());
    }

    #[test]
    fn every_frame_sent_is_allowed() {
        let (mut p, mut out) = ready();
        for i in 0..5 {
            p.set_eq_preset(i, &mut out);
            p.received(&answer(1, 0x800E, &hex("00 00 00 00")), &mut out);
        }
        p.set_eq_gains(&[10, 20, 30, 40, 50], &mut out);
        p.set_multipoint(false, &mut out);
        p.set_multipoint(true, &mut out);
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        p.timer(Instant::now() + Duration::from_secs(600), &mut out);
        for (group, code, _) in messages(&out.take_sent()) {
            assert!(ALLOWED.contains(&(group, code)), "{group}/{code:#06X}");
        }
    }
}

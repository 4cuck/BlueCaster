//! Earbuds on Zhuhai Jieli's chips that keep the chip maker's own control
//! protocol: many low-cost brands ship it unchanged. It runs over the serial
//! port service (its record is named `JL_SPP` in the chip maker's SDK).
//!
//! A frame is `FE DC BA | flags | opcode | length (2 bytes) | body | EF`, with
//! multi-byte fields big-endian and the length counting the body only. There
//! is no checksum and no escaping: the body may hold any byte, so frames are
//! cut by their length and taken only when the byte after the body is EF.
//! Flags: bit 7 set for a command, bit 6 set when it wants an answer, the
//! rest zero; 00 is an answer. A command's body is `sequence number |
//! parameters`, an answer's `status | sequence number | data`, with the
//! command's opcode and sequence number (status 0: done).
//!
//! What BlueCaster sends, and nothing else ([`permitted`]):
//!
//! - 0x03, the device's info: the protocol version, its product id and the
//!   sizes it takes. This read identifies the earbuds: a valid answer in
//!   this format is the only thing that makes them Jieli's. Nothing else
//!   goes out before it, and only the login (below) while it goes
//!   unanswered.
//! - 0x07 with function FF, the shared settings: the noise control mode in
//!   force (attribute 13), the modes the earbuds have (14), the equalizer
//!   (4) and its bands (12). Each value is `length | type | value`, the
//!   length counting the type byte.
//! - 0xC1, each bud's and the case's battery (attribute 0).
//! - 0x08 with function FF writes attribute 13 or 4, only when the user
//!   changes a setting.
//! - An answer to the commands the earbuds send by themselves (0x09 a
//!   setting changed, 0xC2 a status change, 0xC4 a request to read again).
//!
//! Noise control is 9 bytes: the mode (0 off, 1 noise cancelling, 2
//! transparency), then each side's maximum level and the level in force
//! (2 bytes each). A mode is offered only when the earbuds list it, and is
//! written with the block they list for it, the maxima as read.
//!
//! The equalizer is 10 bands of 1 dB steps between -12 and +12 dB, either a
//! mode byte and 10 gains, or (bit 7 of the mode set) a mode byte, a band
//! count and that many gains. Custom bands are written in the form the
//! earbuds report, under the custom mode; some firmware loads its own curve
//! instead, so the gains shown are always those the earbuds read back.
//!
//! The chip maker's SDK can make the earbuds ask for a login first. Such
//! earbuds stay silent until it is done. When the info read gets no byte
//! back at all, BlueCaster logs in once with the chip maker's fixed key, then reads again.
//! The login is not framed: each side sends `00` and a random 16-byte
//! challenge, the other answers `01` and the Bluetooth specification's E1
//! of it with the fixed key and address ([`super::safer::e1`]), then `02`
//! and "pass" once the answer is right. An answer that is not the chip
//! maker's ends the session. Nothing is ever sent that resets, restarts,
//! powers off, disconnects or updates the earbuds (the chip maker's apps
//! reset the login with a frame that disconnects earbuds without one: it is
//! never sent).
//!
//! The chip maker's Device ID or the record's name only makes the earbuds a
//! candidate ([`super::probe`]): makers with their own protocol on these
//! chips are probed first. Not tried with real earbuds yet: used only in
//! developer mode ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

use super::control::{Control, Out, Protocol};
use super::safer;

/// Shown, and in the log: no brand is known, only the chip
pub const NAME: &str = "Jieli chip";

/// Noise control, equalizer and batteries over the serial port service
/// ([`super::Vendor::control`])
pub const CONTROL: Control = Control {
    places: |host, addr| super::probe::places(host, addr, NAME),
    protocol: |_| Box::new(ChipProtocol::default()),
};

const START: [u8; 3] = [0xFE, 0xDC, 0xBA];
const END: u8 = 0xEF;
/// Start, flags, opcode, length
const HEADER: usize = 7;
/// Flags: a command, and one that wants an answer; 00 is an answer
const COMMAND: u8 = 0x80;
const WANTS_ANSWER: u8 = 0x40;
/// The longest body taken: the earbuds' buffers are about half of it
const MAX_BODY: usize = 1024;
/// Bytes kept while no whole frame came
const MAX_BUFFER: usize = 4096;

const INFO: u8 = 0x03;
const SETTINGS_READ: u8 = 0x07;
const SETTINGS_WRITE: u8 = 0x08;
/// The earbuds tell a setting changed (also after a write)
const SETTINGS_CHANGED: u8 = 0x09;
const STATUS_READ: u8 = 0xC1;
/// The earbuds tell a status change: read the batteries again
const STATUS_CHANGED: u8 = 0xC2;
/// The earbuds ask to be read again
const READ_AGAIN: u8 = 0xC4;

/// The function of the shared settings
const SHARED: u8 = 0xFF;
const EQ: u8 = 4;
const EQ_BANDS: u8 = 12;
const NOISE: u8 = 13;
const NOISE_MODES: u8 = 14;
/// Status attribute: left, right, case
const BATTERY: u8 = 0;

/// Info attributes: protocol version, product id, sizes. Never the
/// addresses, the name or the product key.
const INFO_VERSION: u8 = 0;
const INFO_PRODUCT: u8 = 10;
const INFO_SIZES: u8 = 13;
const INFO_MASK: u32 = 1 << INFO_VERSION | 1 << INFO_PRODUCT | 1 << INFO_SIZES;
const NOISE_MASK: u32 = 1 << NOISE | 1 << NOISE_MODES;
const EQ_MASK: u32 = 1 << EQ | 1 << EQ_BANDS;
const BATTERY_MASK: u32 = 1 << BATTERY;
/// The platform byte of the info read
const PLATFORM: u8 = 0x00;

const NOISE_BLOCK: usize = 9;
const MODE_OFF: u8 = 0;
const MODE_CANCELLING: u8 = 1;
const MODE_TRANSPARENCY: u8 = 2;
/// The modes offered, in this order, when the earbuds list them
const MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

/// The equalizer's custom mode; bit 7 of the mode byte: a band count follows
const EQ_CUSTOM: u8 = 6;
const EQ_COUNTED: u8 = 0x80;
const EQ_FIXED_BANDS: usize = 10;
const EQ_MAX_BANDS: usize = 32;
const EQ_LIMIT_DB: i8 = 12;
/// The bands' centres when the earbuds do not list them
const DEFAULT_HZ: [u32; EQ_FIXED_BANDS] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

/// From a request to its answer given up on
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// Reads sent in a row before one counts as not answered
const READ_TRIES: u32 = 2;
/// While the info read goes unanswered (outside a probe): the pauses before
/// it is read again, as the earbuds may take a while to settle. Then the
/// place is given up.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From a write's answer to its read-back
const READ_BACK: Duration = Duration::from_millis(500);
/// Between battery reads
const BATTERY_EVERY: Duration = Duration::from_secs(60);
/// The least time between reads the earbuds ask for, which some firmware
/// asks for every few seconds
const ASKED_READS_GAP: Duration = Duration::from_secs(30);
/// The least time between battery reads after a status change
const STATUS_READS_GAP: Duration = Duration::from_secs(10);

/// The chip maker's fixed login key, as its firmware SDK sets it
const LOGIN_KEY: [u8; 16] =
    [0x06, 0x77, 0x5F, 0x87, 0x91, 0x8D, 0xD4, 0x23, 0x00, 0x5D, 0xF1, 0xD8, 0xCF, 0x0C, 0x14, 0x2B];
/// The fixed address of the login's E1
const LOGIN_ADDRESS: [u8; 6] = [0x11, 0x22, 0x33, 0x33, 0x22, 0x11];
/// Login messages: a challenge, an answer, and "pass"
const LOGIN_CHALLENGE: u8 = 0x00;
const LOGIN_ANSWER: u8 = 0x01;
const PASS: [u8; 5] = [0x02, b'p', b'a', b's', b's'];
/// A challenge or an answer: the type byte and 16 bytes
const LOGIN_MESSAGE: usize = 17;
/// From a login message to the earbuds' next one, given up on
const LOGIN_STEP: Duration = Duration::from_secs(4);

/// Where the login is
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Login {
    #[default]
    NotTried,
    /// Our challenge sent
    Asked([u8; 16]),
    /// Their answer was right, "pass" sent: their challenge awaited
    Passed,
    /// Our answer sent: their "pass" awaited
    Answered,
    /// Logged in, or given up on
    Over,
}

/// Whether BlueCaster may send `message` during the login: a challenge, an
/// answer or "pass", nothing else
fn login_permitted(message: &[u8]) -> bool {
    match message {
        [LOGIN_CHALLENGE | LOGIN_ANSWER, rest @ ..] => rest.len() == LOGIN_MESSAGE - 1,
        m => m == PASS,
    }
}

fn login_answer(challenge: &[u8; 16]) -> [u8; 16] {
    safer::e1(&LOGIN_KEY, challenge, &LOGIN_ADDRESS)
}

/// A frame as it travels
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    flags: u8,
    opcode: u8,
    body: Vec<u8>,
}

impl Frame {
    fn command(&self) -> bool {
        self.flags & COMMAND != 0
    }

    /// An answer's status, sequence number and data
    fn answer(&self) -> Option<(u8, u8, &[u8])> {
        match (self.command(), &self.body[..]) {
            (false, [status, sn, data @ ..]) => Some((*status, *sn, data)),
            _ => None,
        }
    }

    /// A command's sequence number and parameters
    fn params(&self) -> Option<(u8, &[u8])> {
        match (self.command(), &self.body[..]) {
            (true, [sn, params @ ..]) => Some((*sn, params)),
            _ => None,
        }
    }
}

fn encode(flags: u8, opcode: u8, body: &[u8]) -> Vec<u8> {
    let mut f = START.to_vec();
    f.extend([flags, opcode]);
    f.extend((body.len() as u16).to_be_bytes());
    f.extend(body);
    f.push(END);
    f
}

/// Cuts frames out of the bytes as they come: in pieces, several at once,
/// or with other bytes between them
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
    /// Bytes passed over that were no frame's
    stray: usize,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            match self.buf.windows(START.len()).position(|w| w == START) {
                Some(at) => self.skip(at),
                None => {
                    // A start may be cut after its first bytes
                    let keep = self.buf.len().min(START.len() - 1);
                    self.skip(self.buf.len() - keep);
                    break;
                }
            }
            if self.buf.len() < HEADER {
                break;
            }
            let len = usize::from(u16::from_be_bytes([self.buf[5], self.buf[6]]));
            // Unused flag bits set, or longer than anything the earbuds send
            if self.buf[3] & !(COMMAND | WANTS_ANSWER) != 0 || len > MAX_BODY {
                self.skip(1);
                continue;
            }
            if self.buf.len() < HEADER + len + 1 {
                break;
            }
            if self.buf[HEADER + len] != END {
                self.skip(1);
                continue;
            }
            frames.push(Frame {
                flags: self.buf[3],
                opcode: self.buf[4],
                body: self.buf[HEADER..HEADER + len].to_vec(),
            });
            self.buf.drain(..HEADER + len + 1);
        }
        if self.buf.len() > MAX_BUFFER {
            self.skip(self.buf.len());
        }
        frames
    }

    fn skip(&mut self, n: usize) {
        self.stray += n;
        self.buf.drain(..n);
    }
}

/// One frame, whole and alone
fn parse_one(bytes: &[u8]) -> Option<Frame> {
    let mut frames = Frames::default();
    let parsed = frames.feed(bytes);
    match &parsed[..] {
        [f] if frames.stray == 0 && frames.buf.is_empty() => Some(f.clone()),
        _ => None,
    }
}

/// `length | type | value` items, each length counting its type byte; None
/// when they do not end with the data exactly
fn items(mut data: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut list = Vec::new();
    while let [len, rest @ ..] = data {
        let len = usize::from(*len);
        if len == 0 || rest.len() < len {
            return None;
        }
        list.push((rest[0], &rest[1..len]));
        data = &rest[len..];
    }
    Some(list)
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

fn item(type_: u8, value: &[u8]) -> Vec<u8> {
    let mut v = vec![value.len() as u8 + 1, type_];
    v.extend(value);
    v
}

fn mask(bytes: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.try_into().ok()?))
}

/// Whether BlueCaster may send `frame`: the reads and writes listed at the
/// top of this module, and answers to what the earbuds send, nothing else.
/// Every frame goes through it before it is sent.
fn permitted(frame: &[u8]) -> bool {
    let Some(f) = parse_one(frame) else { return false };
    if f.flags == COMMAND | WANTS_ANSWER {
        let Some((_, p)) = f.params() else { return false };
        return match (f.opcode, p) {
            (INFO, [m @ .., PLATFORM]) => mask(m).is_some_and(|m| m != 0 && m & !INFO_MASK == 0),
            (SETTINGS_READ, [SHARED, m @ ..]) => mask(m).is_some_and(|m| m != 0 && m & !(NOISE_MASK | EQ_MASK) == 0),
            (STATUS_READ, m) => mask(m) == Some(BATTERY_MASK),
            (SETTINGS_WRITE, [SHARED, rest @ ..]) => match items(rest).as_deref() {
                Some([(NOISE, v)]) => NoiseBlock::parse(v).is_some(),
                Some([(EQ, v)]) => EqValue::parse(v).is_some(),
                _ => false,
            },
            _ => false,
        };
    }
    f.flags == 0
        && matches!(f.opcode, SETTINGS_CHANGED | STATUS_CHANGED | READ_AGAIN)
        && matches!(f.answer(), Some((0, _, [])))
}

/// One noise control mode's levels, as the earbuds list them
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct NoiseBlock {
    mode: u8,
    /// Left, right
    max: [u16; 2],
    level: [u16; 2],
}

impl NoiseBlock {
    fn parse(v: &[u8]) -> Option<NoiseBlock> {
        let v: &[u8; NOISE_BLOCK] = v.try_into().ok()?;
        let at = |i: usize| u16::from_be_bytes([v[i], v[i + 1]]);
        Some(NoiseBlock { mode: v[0], max: [at(1), at(3)], level: [at(5), at(7)] })
    }

    fn list(v: &[u8]) -> Option<Vec<NoiseBlock>> {
        if v.is_empty() || !v.len().is_multiple_of(NOISE_BLOCK) {
            return None;
        }
        v.chunks(NOISE_BLOCK).map(NoiseBlock::parse).collect()
    }

    fn bytes(&self) -> Vec<u8> {
        let mut v = vec![self.mode];
        for x in self.max.iter().chain(&self.level) {
            v.extend(x.to_be_bytes());
        }
        v
    }

    fn noise(&self) -> Option<NoiseMode> {
        match self.mode {
            MODE_OFF => Some(NoiseMode::Off),
            MODE_CANCELLING => Some(NoiseMode::NoiseCancellation),
            MODE_TRANSPARENCY => Some(NoiseMode::Transparency),
            _ => None,
        }
    }

    /// For a write: levels within the maxima as read
    fn written(mut self) -> NoiseBlock {
        for (l, m) in self.level.iter_mut().zip(self.max) {
            *l = (*l).min(m);
        }
        self
    }
}

fn mode_byte(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(MODE_OFF),
        NoiseMode::NoiseCancellation => Some(MODE_CANCELLING),
        NoiseMode::Transparency => Some(MODE_TRANSPARENCY),
        _ => None,
    }
}

/// The equalizer as the earbuds report it
#[derive(Debug, Clone, PartialEq, Eq)]
struct EqValue {
    /// A band count follows the mode byte
    counted: bool,
    mode: u8,
    /// dB
    gains: Vec<i8>,
}

impl EqValue {
    fn parse(v: &[u8]) -> Option<EqValue> {
        let (&mode, rest) = v.split_first()?;
        let counted = mode & EQ_COUNTED != 0;
        let gains = if counted {
            let (&n, gains) = rest.split_first()?;
            (usize::from(n) == gains.len() && (1..=EQ_MAX_BANDS).contains(&gains.len())).then_some(gains)?
        } else {
            (rest.len() == EQ_FIXED_BANDS).then_some(rest)?
        };
        Some(EqValue { counted, mode: mode & !EQ_COUNTED, gains: gains.iter().map(|&g| g as i8).collect() })
    }

    fn bytes(&self) -> Vec<u8> {
        let mut v = Vec::new();
        if self.counted {
            v.extend([self.mode | EQ_COUNTED, self.gains.len() as u8]);
        } else {
            v.push(self.mode);
        }
        v.extend(self.gains.iter().map(|&g| g as u8));
        v
    }
}

/// The bands' centres the earbuds list, before their presets (which are
/// not offered: their meaning differs per product)
fn band_centres(v: &[u8]) -> Option<Vec<u32>> {
    let (&n, rest) = v.split_first()?;
    let n = usize::from(n);
    if !(1..=EQ_MAX_BANDS).contains(&n) || rest.len() < 2 * n {
        return None;
    }
    Some(rest[..2 * n].chunks(2).map(|c| u32::from(u16::from_be_bytes([c[0], c[1]]))).collect())
}

/// A bud's or the case's battery byte: bit 7 charging, the rest the percent.
/// 0 is taken as not known (a bud not connected).
fn battery(b: u8) -> Option<BudBattery> {
    let percent = b & 0x7F;
    (1..=100).contains(&percent).then_some(BudBattery { percent, charging: b & 0x80 != 0 })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Info,
    Noise,
    Eq,
    Battery,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Setting {
    Noise(NoiseMode),
    /// dB per band
    Eq(Vec<i8>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Request {
    Read(Read),
    Write(Setting),
}

struct Pending {
    request: Request,
    opcode: u8,
    sn: u8,
    until: Instant,
}

#[derive(Default)]
struct ChipProtocol {
    frames: Frames,
    /// The last sequence number used
    sn: u8,
    pending: Option<Pending>,
    /// Sends of the read pending in a row
    tries: u32,
    queue: VecDeque<Request>,
    /// Only the info read tells whether the earbuds are Jieli's
    /// ([`Protocol::probe`]): sent once, then the login once if it goes
    /// unanswered; nothing else goes out
    probing: bool,
    /// A valid answer to the info read came
    identified: bool,
    wrong_place: bool,
    /// Pauses taken while the info read went unanswered
    rounds: usize,
    /// The end of such a pause
    wake: Option<Instant>,
    /// A write's read-back
    back: Option<(Instant, Read)>,
    /// The read pending is a write's read-back
    backing: bool,
    next_battery: Option<Instant>,
    /// Reads asked for by the earbuds, last
    asked_reads: Option<Instant>,
    status_reads: Option<Instant>,
    /// Written, not seen read back yet
    asked: Option<Setting>,
    noise: Option<NoiseBlock>,
    noise_list: Vec<NoiseBlock>,
    eq: Option<EqValue>,
    hz: Vec<u32>,
    /// Logged once: what the earbuds offer
    told_noise: bool,
    told_eq: bool,
    /// Another app's traffic is read ([`Protocol::observe`])
    watching: bool,
    login: Login,
    /// The end of the wait for the earbuds' next login message
    login_until: Option<Instant>,
    /// Login bytes, not a whole message yet
    raw: Vec<u8>,
    /// The earbuds sent something: they are not waiting for a login
    heard: bool,
}

impl ChipProtocol {
    fn request(&mut self, r: Request, now: Instant, out: &mut Out) {
        if self.pending.is_some() {
            // One of a kind: a newer setting replaces one not sent yet
            let same = |q: &Request| match (q, &r) {
                (Request::Write(Setting::Noise(_)), Request::Write(Setting::Noise(_)))
                | (Request::Write(Setting::Eq(_)), Request::Write(Setting::Eq(_))) => true,
                (q, r) => q == r,
            };
            self.queue.retain(|q| !same(q));
            self.queue.push_back(r);
            return;
        }
        let (opcode, params) = match &r {
            Request::Read(Read::Info) => (INFO, cat(&[&INFO_MASK.to_be_bytes(), &[PLATFORM]])),
            Request::Read(Read::Noise) => (SETTINGS_READ, cat(&[&[SHARED], &NOISE_MASK.to_be_bytes()])),
            Request::Read(Read::Eq) => (SETTINGS_READ, cat(&[&[SHARED], &EQ_MASK.to_be_bytes()])),
            Request::Read(Read::Battery) => (STATUS_READ, BATTERY_MASK.to_be_bytes().to_vec()),
            Request::Write(Setting::Noise(mode)) => {
                let Some(block) = self.block_for(*mode) else { return self.next(now, out) };
                (SETTINGS_WRITE, cat(&[&[SHARED], &item(NOISE, &block.bytes())]))
            }
            Request::Write(Setting::Eq(gains)) => {
                let Some(eq) = &self.eq else { return self.next(now, out) };
                let v = EqValue { counted: eq.counted, mode: EQ_CUSTOM, gains: gains.clone() };
                (SETTINGS_WRITE, cat(&[&[SHARED], &item(EQ, &v.bytes())]))
            }
        };
        if let Request::Write(s) = &r {
            self.asked = Some(s.clone());
            self.back = None;
        }
        self.sn = self.sn.wrapping_add(1);
        let frame = encode(COMMAND | WANTS_ANSWER, opcode, &cat(&[&[self.sn], &params]));
        if !permitted(&frame) {
            tracing::warn!("{NAME}: a request not sent ({opcode:#04X})");
            return self.next(now, out);
        }
        out.send(frame);
        self.tries = 1;
        self.pending = Some(Pending { request: r, opcode, sn: self.sn, until: now + ANSWER_TIMEOUT });
    }

    /// The pending request is done: the next one queued goes out
    fn next(&mut self, now: Instant, out: &mut Out) {
        self.pending = None;
        if let Some(r) = self.queue.pop_front() {
            self.request(r, now, out);
        }
    }

    /// The block written for `mode`: the one the earbuds list for it, else
    /// the one in force with the mode changed
    fn block_for(&self, mode: NoiseMode) -> Option<NoiseBlock> {
        let byte = mode_byte(mode)?;
        let listed = self.noise_list.iter().find(|b| b.mode == byte).copied();
        let block = listed.or_else(|| self.noise.map(|b| NoiseBlock { mode: byte, ..b }))?;
        Some(block.written())
    }

    fn offered(&self) -> Vec<NoiseMode> {
        MODES.into_iter().filter(|&m| self.noise_list.iter().any(|b| b.noise() == Some(m))).collect()
    }

    fn eq_status(&self) -> Option<EqStatus> {
        let eq = self.eq.as_ref()?;
        let hz = if self.hz.len() == eq.gains.len() {
            self.hz.clone()
        } else if eq.gains.len() == DEFAULT_HZ.len() {
            DEFAULT_HZ.to_vec()
        } else {
            return None;
        };
        let limit = i16::from(EQ_LIMIT_DB) * 10;
        Some(EqStatus {
            presets: Vec::new(),
            preset: None,
            bands: hz.into_iter().map(|hz| EqBand { hz, min: -limit, max: limit, step: 10 }).collect(),
            gains: eq.gains.iter().map(|&g| (i16::from(g) * 10).clamp(-limit, limit)).collect(),
        })
    }

    fn show(&mut self, out: &mut Out) {
        let offered = self.offered();
        if !self.told_noise && !self.watching && self.noise.is_some() {
            self.told_noise = true;
            match offered.len() {
                0 => tracing::info!("{NAME}: a noise control mode read, no list of modes: not offered"),
                n => tracing::info!("{NAME}: noise control, {n} modes, {:?}", self.noise.and_then(|b| b.noise())),
            }
        }
        out.status.noise = self.noise.and_then(|b| b.noise()).filter(|_| !offered.is_empty() || self.watching);
        out.status.noise_modes = offered;
        out.status.eq = self.eq_status();
        if !self.told_eq && !self.watching && self.eq.is_some() {
            self.told_eq = true;
            match &out.status.eq {
                Some(eq) => tracing::info!("{NAME}: equalizer, {} bands", eq.bands.len()),
                None => tracing::info!("{NAME}: an equalizer read with bands not known: not offered"),
            }
        }
        // A setting asked for shows: no read-back needed
        let shown = match &self.asked {
            Some(Setting::Noise(m)) => out.status.noise == Some(*m),
            Some(Setting::Eq(g)) => self.eq.as_ref().is_some_and(|e| e.gains == *g),
            None => false,
        };
        if shown {
            self.asked = None;
            self.back = None;
        }
    }

    /// Shared settings read or told: `function | items`
    fn settings(&mut self, data: &[u8], out: &mut Out) -> bool {
        let Some((&SHARED, rest)) = data.split_first() else { return false };
        let Some(list) = items(rest) else { return false };
        for (t, v) in list {
            match t {
                NOISE => {
                    if let Some(b) = NoiseBlock::parse(v) {
                        self.noise = Some(b);
                    }
                }
                NOISE_MODES => {
                    if let Some(l) = NoiseBlock::list(v) {
                        self.noise_list = l;
                    }
                }
                EQ => {
                    if let Some(e) = EqValue::parse(v) {
                        self.eq = Some(e);
                    }
                }
                EQ_BANDS => {
                    if let Some(hz) = band_centres(v) {
                        self.hz = hz;
                    }
                }
                _ => {}
            }
        }
        self.show(out);
        true
    }

    /// Status items: the batteries
    fn status(&mut self, data: &[u8], out: &mut Out) -> bool {
        let Some(list) = items(data) else { return false };
        for (t, v) in list {
            if t == BATTERY && v.len() >= 2 {
                out.status.left = battery(v[0]);
                out.status.right = battery(v[1]);
                out.status.case = v.get(2).and_then(|&b| battery(b));
            }
        }
        true
    }

    /// The answer to the info read: the earbuds are Jieli's when it is valid
    fn info(&mut self, status: u8, data: &[u8], now: Instant) {
        let list = items(data).filter(|l| status == 0 && !l.is_empty());
        let Some(list) = list else {
            tracing::info!("{NAME}: the info read answered with status {status} and {} bytes, no controls", data.len());
            self.wrong_place = true;
            return;
        };
        let version = list.iter().find(|(t, _)| *t == INFO_VERSION).and_then(|(_, v)| v.first().copied());
        let product: Option<String> =
            list.iter().find(|(t, _)| *t == INFO_PRODUCT).map(|(_, v)| v.iter().map(|b| format!("{b:02X}")).collect());
        tracing::info!(
            "{NAME}: the earbuds answered the info read ({} items, protocol version {version:?}, product {product:?})",
            list.len()
        );
        self.identified = true;
        self.wake = None;
        self.login_until = None;
        if self.login != Login::NotTried {
            self.login = Login::Over;
        }
        self.next_battery = Some(now + BATTERY_EVERY);
        for r in [Read::Noise, Read::Eq, Read::Battery] {
            self.queue.push_back(Request::Read(r));
        }
    }

    fn answer(&mut self, f: &Frame, now: Instant, out: &mut Out) {
        let Some((status, sn, data)) = f.answer() else { return };
        let Some(p) = self.pending.as_ref().filter(|p| p.opcode == f.opcode && p.sn == sn) else { return };
        let request = p.request.clone();
        match request {
            Request::Read(Read::Info) => self.info(status, data, now),
            Request::Read(r @ (Read::Noise | Read::Eq)) => {
                if status != 0 || !self.settings(data, out) {
                    tracing::info!("{NAME}: the {r:?} read answered with status {status}, not understood");
                }
                if std::mem::take(&mut self.backing) && self.asked.take().is_some() {
                    tracing::info!("{NAME}: {r:?} written, the earbuds keep another value");
                }
            }
            Request::Read(Read::Battery) => {
                if status != 0 || !self.status(data, out) {
                    tracing::info!("{NAME}: the battery read answered with status {status}, not read again");
                    self.next_battery = None;
                }
            }
            Request::Write(s) => {
                let read = match s {
                    Setting::Noise(_) => Read::Noise,
                    Setting::Eq(_) => Read::Eq,
                };
                if status != 0 {
                    tracing::info!("{NAME}: {read:?} write refused (status {status})");
                    self.asked = None;
                } else if self.asked.is_some() {
                    self.back = Some((now + READ_BACK, read));
                }
            }
        }
        if self.wrong_place {
            self.pending = None;
            self.queue.clear();
            return;
        }
        self.next(now, out);
    }

    /// A command the earbuds sent by themselves
    fn command(&mut self, f: &Frame, now: Instant, out: &mut Out) {
        let Some((sn, params)) = f.params() else { return };
        match f.opcode {
            SETTINGS_CHANGED => {
                self.settings(params, out);
            }
            STATUS_CHANGED => {
                if self.status_reads.is_none_or(|t| now >= t + STATUS_READS_GAP) {
                    self.status_reads = Some(now);
                    self.request(Request::Read(Read::Battery), now, out);
                }
            }
            READ_AGAIN => {
                if self.asked_reads.is_none_or(|t| now >= t + ASKED_READS_GAP) {
                    self.asked_reads = Some(now);
                    for r in [Read::Noise, Read::Eq, Read::Battery] {
                        self.request(Request::Read(r), now, out);
                    }
                }
            }
            _ => return,
        }
        if f.flags & WANTS_ANSWER != 0 {
            let ack = encode(0x00, f.opcode, &[0x00, sn]);
            if permitted(&ack) {
                out.send(ack);
            }
        }
    }

    fn received_at(&mut self, data: &[u8], now: Instant, out: &mut Out) {
        self.heard |= !data.is_empty();
        let data = if matches!(self.login, Login::Asked(_) | Login::Passed | Login::Answered) {
            self.raw.extend_from_slice(data);
            self.login_messages(now, out)
        } else {
            data.to_vec()
        };
        let stray = self.frames.stray;
        for f in self.frames.feed(&data) {
            if self.wrong_place {
                break;
            }
            if !f.command() {
                self.answer(&f, now, out);
            } else if self.identified {
                self.command(&f, now, out);
            }
        }
        if self.frames.stray > stray && !self.identified {
            tracing::info!("{NAME}: {} bytes not in this format", self.frames.stray - stray);
        }
    }

    /// Starts the login with our challenge `challenge`
    fn log_in(&mut self, challenge: [u8; 16], now: Instant, out: &mut Out) {
        tracing::info!("{NAME}: no answer to the info read, logging in with the chip maker's key");
        let message = [&[LOGIN_CHALLENGE][..], &challenge].concat();
        if !login_permitted(&message) {
            return;
        }
        out.send(message);
        self.login = Login::Asked(challenge);
        self.login_until = Some(now + LOGIN_STEP);
        self.raw.clear();
    }

    /// The login messages in [`ChipProtocol::raw`], taken out and answered;
    /// the bytes after the login's end, for the frames
    fn login_messages(&mut self, now: Instant, out: &mut Out) -> Vec<u8> {
        loop {
            let need = match self.raw.first() {
                None => return Vec::new(),
                Some(&(LOGIN_CHALLENGE | LOGIN_ANSWER)) => LOGIN_MESSAGE,
                Some(&0x02) => PASS.len(),
                // A frame: the earbuds speak the protocol after all
                Some(&0xFE) => return std::mem::take(&mut self.raw),
                Some(_) => {
                    self.raw.remove(0);
                    continue;
                }
            };
            if self.raw.len() < need {
                return Vec::new();
            }
            let message: Vec<u8> = self.raw.drain(..need).collect();
            let reply = match (self.login, &message[..]) {
                (Login::Asked(c), [LOGIN_ANSWER, answer @ ..]) => {
                    if answer != login_answer(&c) {
                        tracing::info!("{NAME}: the login answer is not the chip maker's: no controls");
                        self.login = Login::Over;
                        self.login_until = None;
                        self.wrong_place = true;
                        return Vec::new();
                    }
                    self.login = Login::Passed;
                    PASS.to_vec()
                }
                (Login::Passed, [LOGIN_CHALLENGE, challenge @ ..]) => {
                    let Ok(c) = <[u8; 16]>::try_from(challenge) else { continue };
                    self.login = Login::Answered;
                    [&[LOGIN_ANSWER][..], &login_answer(&c)].concat()
                }
                (Login::Answered, m) if m == PASS => {
                    tracing::info!("{NAME}: logged in");
                    self.login = Login::Over;
                    self.login_until = None;
                    self.tries = 0;
                    self.request(Request::Read(Read::Info), now, out);
                    return std::mem::take(&mut self.raw);
                }
                _ => continue,
            };
            if login_permitted(&reply) {
                out.send(reply);
            }
            self.login_until = Some(now + LOGIN_STEP);
        }
    }

    /// The info read went unanswered
    fn no_info(&mut self, now: Instant, out: &mut Out) {
        self.pending = None;
        if self.login == Login::NotTried && !self.heard {
            return self.log_in(safer::challenge(), now, out);
        }
        match SETTLE_AGAIN.get(self.rounds).filter(|_| !self.probing) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("{NAME}: no answer to the info read yet, reading it again in {} s", pause.as_secs());
                self.wake = Some(now + pause);
            }
            None => {
                tracing::info!("{NAME}: no answer to the info read: no controls");
                self.wrong_place = true;
            }
        }
    }
}

impl Protocol for ChipProtocol {
    fn name(&self) -> &'static str {
        NAME
    }

    fn start(&mut self, out: &mut Out) {
        self.request(Request::Read(Read::Info), Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.received_at(data, Instant::now(), out);
    }

    /// The info read alone, once
    fn probe(&mut self) {
        self.probing = true;
    }

    fn identified(&self) -> bool {
        self.identified
    }

    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.identified && out.status.noise_modes.contains(&mode) {
            self.request(Request::Write(Setting::Noise(mode)), Instant::now(), out);
        }
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Some(eq) = self.eq.as_ref().filter(|_| self.identified && out.status.eq.is_some()) else { return };
        if gains.len() != eq.gains.len() {
            return;
        }
        let limit = i16::from(EQ_LIMIT_DB);
        let db = gains.iter().map(|&g| ((f32::from(g) / 10.0).round() as i16).clamp(-limit, limit) as i8).collect();
        self.request(Request::Write(Setting::Eq(db)), Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        if self.wrong_place {
            return None;
        }
        [self.pending.as_ref().map(|p| p.until), self.wake, self.back.map(|b| b.0), self.next_battery, self.login_until]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.wrong_place {
            return;
        }
        if let Some(p) = self.pending.as_ref().filter(|p| p.until <= now) {
            match p.request.clone() {
                Request::Read(Read::Info) if self.probing && self.login == Login::NotTried && !self.heard => {
                    self.pending = None;
                    self.log_in(safer::challenge(), now, out);
                }
                Request::Read(Read::Info) if self.probing => {
                    tracing::info!("{NAME}: no answer to the probe");
                    self.pending = None;
                    self.wrong_place = true;
                    return;
                }
                Request::Read(r) if self.tries < READ_TRIES => self.request_again(Request::Read(r), now, out),
                Request::Read(Read::Info) => self.no_info(now, out),
                Request::Read(r) => {
                    tracing::info!("{NAME}: no answer to the {r:?} read");
                    self.backing = false;
                    if r == Read::Battery {
                        self.next_battery = None;
                    }
                    self.next(now, out);
                }
                // A write is never sent twice: read back instead
                Request::Write(s) => {
                    let read = if matches!(s, Setting::Noise(_)) { Read::Noise } else { Read::Eq };
                    self.back = Some((now, read));
                    self.next(now, out);
                }
            }
        }
        if self.login_until.is_some_and(|t| t <= now) {
            self.login_until = None;
            if let Login::Asked(_) = self.login {
                tracing::info!("{NAME}: no answer to the login either");
                self.login = Login::Over;
                self.raw.clear();
                if self.probing {
                    self.wrong_place = true;
                    return;
                }
                self.no_info(now, out);
            } else {
                tracing::info!("{NAME}: the earbuds did not finish the login: no controls");
                self.login = Login::Over;
                self.wrong_place = true;
                return;
            }
        }
        if self.wake.is_some_and(|t| t <= now) {
            self.wake = None;
            self.tries = 0;
            self.request(Request::Read(Read::Info), now, out);
        }
        if let Some((_, read)) = self.back.filter(|b| b.0 <= now) {
            self.back = None;
            self.backing = self.pending.is_none();
            self.request(Request::Read(read), now, out);
        }
        if self.identified && self.next_battery.is_some_and(|t| t <= now) {
            self.next_battery = Some(now + BATTERY_EVERY);
            self.request(Request::Read(Read::Battery), now, out);
        }
    }

    /// Only the earbuds' frames are read: a setting shows from their
    /// answers and their own reports, never from the other app's requests
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        self.watching = true;
        for f in self.frames.feed(data) {
            match (f.command(), f.opcode) {
                (false, SETTINGS_READ) => {
                    if let Some((0, _, d)) = f.answer() {
                        self.settings(d, out);
                    }
                }
                (false, STATUS_READ) => {
                    if let Some((0, _, d)) = f.answer() {
                        self.status(d, out);
                    }
                }
                (true, SETTINGS_CHANGED) => {
                    if let Some((_, p)) = f.params() {
                        self.settings(p, out);
                    }
                }
                _ => {}
            }
        }
    }
}

impl ChipProtocol {
    /// The read pending, sent again
    fn request_again(&mut self, r: Request, now: Instant, out: &mut Out) {
        let tries = self.tries;
        self.pending = None;
        self.request(r, now, out);
        self.tries = tries + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// A protocol that answered the info read, its reads sent: the frames
    /// sent after the info read
    fn identified(now: Instant) -> (ChipProtocol, Out, Vec<Vec<u8>>) {
        let mut p = ChipProtocol::default();
        let mut out = Out::default();
        p.request(Request::Read(Read::Info), now, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 03 00 06 01 00 00 24 01 00 EF")]);
        p.received_at(&hex("FE DC BA 00 03 00 08 00 01 05 0D 01 10 02 1C EF"), now, &mut out);
        assert!(p.identified());
        let sent = out.take_sent();
        (p, out, sent)
    }

    /// The noise and EQ reads answered as on earbuds with the three modes
    /// and ten bands: maxima 0x4000, transparency at half
    fn ready(now: Instant) -> (ChipProtocol, Out) {
        let (mut p, mut out, sent) = identified(now);
        // Noise read with sn 2
        assert_eq!(sent, [hex("FE DC BA C0 07 00 06 02 FF 00 00 60 00 EF")]);
        let modes = "00 40 00 40 00 00 00 00 00 01 40 00 40 00 40 00 40 00 02 40 00 40 00 20 00 20 00";
        let body = format!("00 02 FF 0A 0D 01 40 00 40 00 40 00 40 00 1C 0E {modes}");
        p.received_at(&answer(SETTINGS_READ, &body), now, &mut out);
        // EQ read with sn 3
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 07 00 06 03 FF 00 00 10 10 EF")]);
        let bands = "0A 00 1F 00 3F 00 7D 00 FA 01 F4 03 E8 07 D0 0F A0 1F 40 3E 80";
        let body = format!("00 03 FF 0C 04 00 00 00 00 00 00 00 00 00 00 00 16 0C {bands}");
        p.received_at(&answer(SETTINGS_READ, &body), now, &mut out);
        // Battery read with sn 4
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 C1 00 05 04 00 00 00 01 EF")]);
        p.received_at(&answer(STATUS_READ, "00 04 04 00 55 D0 64"), now, &mut out);
        assert!(out.take_sent().is_empty());
        (p, out)
    }

    fn answer(opcode: u8, body: &str) -> Vec<u8> {
        encode(0x00, opcode, &hex(body))
    }

    #[test]
    fn frames_as_documented() {
        let cases = [
            (0xC0, INFO, "01 00 00 24 01 00", "FE DC BA C0 03 00 06 01 00 00 24 01 00 EF"),
            (0xC0, SETTINGS_READ, "03 FF 00 00 20 00", "FE DC BA C0 07 00 06 03 FF 00 00 20 00 EF"),
            (0xC0, SETTINGS_READ, "05 FF 00 00 10 10", "FE DC BA C0 07 00 06 05 FF 00 00 10 10 EF"),
            (0xC0, STATUS_READ, "01 00 00 00 01", "FE DC BA C0 C1 00 05 01 00 00 00 01 EF"),
            (
                0xC0,
                SETTINGS_WRITE,
                "06 FF 0A 0D 01 40 00 40 00 40 00 40 00",
                "FE DC BA C0 08 00 0D 06 FF 0A 0D 01 40 00 40 00 40 00 40 00 EF",
            ),
            (
                0xC0,
                SETTINGS_WRITE,
                "07 FF 0A 0D 02 40 00 40 00 20 00 20 00",
                "FE DC BA C0 08 00 0D 07 FF 0A 0D 02 40 00 40 00 20 00 20 00 EF",
            ),
            (
                0xC0,
                SETTINGS_WRITE,
                "08 FF 0A 0D 00 40 00 40 00 00 00 00 00",
                "FE DC BA C0 08 00 0D 08 FF 0A 0D 00 40 00 40 00 00 00 00 00 EF",
            ),
            (
                0xC0,
                SETTINGS_WRITE,
                "09 FF 0C 04 09 03 02 01 00 00 00 00 01 02 03",
                "FE DC BA C0 08 00 0F 09 FF 0C 04 09 03 02 01 00 00 00 00 01 02 03 EF",
            ),
            (
                0xC0,
                SETTINGS_WRITE,
                "0A FF 0D 04 86 0A 00 00 00 00 00 00 00 00 00 00",
                "FE DC BA C0 08 00 10 0A FF 0D 04 86 0A 00 00 00 00 00 00 00 00 00 00 EF",
            ),
            (0x00, READ_AGAIN, "00 05", "FE DC BA 00 C4 00 02 00 05 EF"),
        ];
        for (flags, opcode, body, wire) in cases {
            let frame = encode(flags, opcode, &hex(body));
            assert_eq!(frame, hex(wire), "{wire}");
            assert!(permitted(&frame), "{wire}");
            let f = parse_one(&frame).unwrap();
            assert_eq!((f.flags, f.opcode, f.body), (flags, opcode, hex(body)));
        }
    }

    #[test]
    fn answers_as_documented() {
        // The sizes only: 272 to send, 540 to receive
        let f = parse_one(&hex("FE DC BA 00 03 00 08 00 01 05 0D 01 10 02 1C EF")).unwrap();
        let (status, sn, data) = f.answer().unwrap();
        assert_eq!((status, sn), (0, 1));
        assert_eq!(items(data).unwrap(), [(13, &[0x01, 0x10, 0x02, 0x1C][..])]);
        // Noise cancelling, maxima and levels 0x4000
        let f = parse_one(&hex("FE DC BA 00 07 00 0E 00 03 FF 0A 0D 01 40 00 40 00 40 00 40 00 EF")).unwrap();
        let (_, sn, data) = f.answer().unwrap();
        assert_eq!(sn, 3);
        let mut p = ChipProtocol::default();
        let mut out = Out::default();
        assert!(p.settings(data, &mut out));
        assert_eq!(p.noise, Some(NoiseBlock { mode: 1, max: [0x4000; 2], level: [0x4000; 2] }));
        // A write's answer
        let f = parse_one(&hex("FE DC BA 00 08 00 02 00 06 EF")).unwrap();
        assert_eq!(f.answer(), Some((0, 6, &[][..])));
        // The earbuds' report after an EQ write: mode 0, every gain 0
        let push = hex("FE DC BA 80 09 00 0F 05 FF 0C 04 00 00 00 00 00 00 00 00 00 00 00 EF");
        let f = parse_one(&push).unwrap();
        let (sn, params) = f.params().unwrap();
        assert_eq!(sn, 5);
        assert!(p.settings(params, &mut out));
        assert_eq!(p.eq, Some(EqValue { counted: false, mode: 0, gains: vec![0; 10] }));
        // The ack of a write (status, sn, result)
        let f = parse_one(&hex("FE DC BA 00 C0 00 03 00 83 00 EF")).unwrap();
        assert_eq!(f.answer(), Some((0, 0x83, &[0x00][..])));
    }

    #[test]
    fn frames_in_pieces_together_and_among_other_bytes() {
        let a = hex("FE DC BA 00 03 00 08 00 01 05 0D 01 10 02 1C EF");
        // A body holding the start and end bytes
        let b = encode(0x00, SETTINGS_READ, &hex("00 02 FF 04 7F FE DC BA EF"));
        let mut both = vec![0x11, 0xFE, 0xDC];
        both.extend(&a);
        both.extend([0xEF, 0x00]);
        both.extend(&b);
        // Byte by byte
        let mut frames = Frames::default();
        let mut got = Vec::new();
        for &byte in &both {
            got.extend(frames.feed(&[byte]));
        }
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].body, hex("00 01 05 0D 01 10 02 1C"));
        assert_eq!(got[1].body, hex("00 02 FF 04 7F FE DC BA EF"));
        assert_eq!(frames.stray, 5);
        // All at once, and split at every place
        for cut in 0..both.len() {
            let mut frames = Frames::default();
            let mut got = frames.feed(&both[..cut]);
            got.extend(frames.feed(&both[cut..]));
            assert_eq!(got.len(), 2, "cut at {cut}");
        }
        // The start cut after its first two bytes
        let mut frames = Frames::default();
        assert!(frames.feed(&a[..2]).is_empty());
        assert_eq!(frames.feed(&a[2..]).len(), 1);
    }

    #[test]
    fn malformed_and_truncated_input() {
        let good = hex("FE DC BA 00 03 00 08 00 01 05 0D 01 10 02 1C EF");
        // Truncated: nothing yet
        for n in 0..good.len() {
            assert!(Frames::default().feed(&good[..n]).is_empty(), "{n}");
        }
        // A wrong end byte: passed over, the frame after it taken
        let mut bad = good.clone();
        *bad.last_mut().unwrap() = 0xEE;
        let mut frames = Frames::default();
        let mut stream = bad.clone();
        stream.extend(&good);
        assert_eq!(frames.feed(&stream).len(), 1);
        // Unused flag bits, a length beyond any frame
        assert!(parse_one(&hex("FE DC BA 01 03 00 00 EF")).is_none());
        assert!(Frames::default().feed(&hex("FE DC BA 00 03 FF FF 00")).is_empty());
        // Endless bytes with no frame are not all kept
        let mut frames = Frames::default();
        frames.feed(&vec![0x55; MAX_BUFFER * 2]);
        assert!(frames.buf.len() < START.len());
        // Items that do not end with the data, or of length 0
        assert!(items(&hex("03 05 05")).is_none());
        assert!(items(&hex("00 05")).is_none());
        assert!(items(&hex("02 05 05 01")).is_none());
        assert_eq!(items(&[]).unwrap(), []);
        // A noise block of another size, a list not of whole blocks
        assert!(NoiseBlock::parse(&hex("01 40 00 40 00 40 00 40")).is_none());
        assert!(NoiseBlock::list(&hex("01 40 00 40 00 40 00 40 00 02")).is_none());
        assert!(NoiseBlock::list(&[]).is_none());
        // EQ: 10 gains without a count; with one, exactly that many
        assert!(EqValue::parse(&hex("00 01 02")).is_none());
        assert!(EqValue::parse(&hex("86 03 01 02")).is_none());
        assert!(EqValue::parse(&hex("86 00")).is_none());
        assert_eq!(EqValue::parse(&hex("86 02 FF 01")).unwrap().gains, [-1, 1]);
        assert!(band_centres(&hex("02 00 1F")).is_none());
        assert!(band_centres(&hex("00")).is_none());
        // Answers too short to hold a status and sequence number
        assert!(parse_one(&hex("FE DC BA 00 03 00 01 00 EF")).unwrap().answer().is_none());
        // Shared settings of another function, or broken items: not taken
        let mut p = ChipProtocol::default();
        let mut out = Out::default();
        assert!(!p.settings(&hex("07 0A 0D 01 40 00 40 00 40 00 40 00"), &mut out));
        assert!(!p.settings(&hex("FF 0A 0D 01 40"), &mut out));
        assert!(p.noise.is_none());
    }

    #[test]
    fn only_the_listed_frames_may_go_out() {
        // Reset, disconnect, restart, power off, updates, files, function
        // commands, vendor tunnels, the work mode write: never, whatever
        // their body
        let denied = [
            0x06, 0x0A, 0x0B, 0x0E, 0x12, 0x16, 0x1A, 0x1F, 0x22, 0x23, 0x27, 0x28, 0x35, 0xC0, 0xC3, 0xC5, 0xD1, 0xD4,
            0xE1, 0xE2, 0xE3, 0xE4, 0xE5, 0xE6, 0xE7, 0xE8, 0xF0, 0xFF,
        ];
        let bodies = ["00 01", "01", "01 00", "01 02 05 02", "01 FF 0A 0D 01 40 00 40 00 40 00 40 00", "00"];
        for op in 0..=0xFF_u8 {
            for flags in [0x00, 0x80, 0xC0, 0x40] {
                for body in bodies {
                    let frame = encode(flags, op, &hex(body));
                    if denied.contains(&op) {
                        assert!(!permitted(&frame), "{op:#04X} {flags:#04X} {body}");
                    }
                    if permitted(&frame) {
                        let allowed = match flags {
                            0xC0 => matches!(op, SETTINGS_WRITE),
                            0x00 => matches!(op, SETTINGS_CHANGED | STATUS_CHANGED | READ_AGAIN),
                            _ => false,
                        };
                        assert!(allowed, "{op:#04X} {flags:#04X} {body}");
                    }
                }
            }
        }
        // The login reset frame in particular
        assert!(!permitted(&hex("FE DC BA C0 06 00 02 00 01 EF")));
        // Reads of anything but the listed items: the addresses, the name,
        // the product key, other functions' settings, other status items
        assert!(!permitted(&hex("FE DC BA C0 03 00 06 01 FF FF FF FF 00 EF")));
        assert!(!permitted(&hex("FE DC BA C0 03 00 06 01 00 01 00 04 00 EF")));
        assert!(!permitted(&hex("FE DC BA C0 07 00 06 02 FF 00 00 00 01 EF")));
        assert!(!permitted(&hex("FE DC BA C0 07 00 06 02 07 00 00 10 10 EF")));
        assert!(!permitted(&hex("FE DC BA C0 C1 00 05 0C FF FF FF FF EF")));
        assert!(!permitted(&hex("FE DC BA C0 C1 00 05 0C 00 00 00 02 EF")));
        // Writes of other settings, or two at once
        assert!(!permitted(&hex("FE DC BA C0 08 00 06 0B FF 03 17 00 02 EF")));
        assert!(!permitted(&hex("FE DC BA C0 08 00 05 0B FF 02 01 32 EF")));
        let two = encode(
            0xC0,
            SETTINGS_WRITE,
            &hex("01 FF 0A 0D 01 40 00 40 00 40 00 40 00 0A 0D 01 40 00 40 00 40 00 40 00"),
        );
        assert!(!permitted(&two));
        // An answer that says anything but done
        assert!(!permitted(&hex("FE DC BA 00 C4 00 02 02 05 EF")));
        assert!(!permitted(&hex("FE DC BA 00 C4 00 03 00 05 00 EF")));
        // Two frames, or stray bytes, are not one frame
        let mut double = hex("FE DC BA C0 03 00 06 01 00 00 24 01 00 EF");
        double.extend(double.clone());
        assert!(!permitted(&double));
        assert!(!permitted(&hex("00 FE DC BA C0 03 00 06 01 00 00 24 01 00 EF")));
    }

    /// Every frame sent through a session's whole life, settings changed
    /// and reports answered
    #[test]
    fn a_whole_session_sends_only_permitted_frames() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        let mut sent = Vec::new();
        for mode in [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation] {
            p.set_noise(mode, &mut out);
            sent.extend(out.take_sent());
            p.received_at(&answer(SETTINGS_WRITE, &format!("00 {:02X}", p.sn)), t, &mut out);
        }
        p.set_eq_gains(&[10; 10], &mut out);
        for report in ["FE DC BA C0 C4 00 02 07 03", "FE DC BA C0 C2 00 03 08 01 02", "FE DC BA 80 09 00 02 09 FF"] {
            let mut f = hex(report);
            f.push(END);
            p.received_at(&f, t, &mut out);
        }
        let mut at = t;
        for _ in 0..40 {
            at += Duration::from_secs(5);
            p.timer(at, &mut out);
            sent.extend(out.take_sent());
        }
        sent.extend(out.take_sent());
        assert!(!sent.is_empty());
        for f in &sent {
            assert!(permitted(f), "{f:02X?}");
            assert_ne!(f[4], 0x06);
        }
    }

    #[test]
    fn a_probe_sends_the_info_read_once_then_the_login_once() {
        let t = Instant::now();
        // Silence: the login after one wait, given up after another
        let mut p = ChipProtocol::default();
        p.probe();
        let mut out = Out::default();
        p.request(Request::Read(Read::Info), t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 03 00 06 01 00 00 24 01 00 EF")]);
        p.timer(p.deadline().unwrap(), &mut out);
        let sent = out.take_sent();
        assert!(sent.len() == 1 && sent[0].len() == LOGIN_MESSAGE && sent[0][0] == LOGIN_CHALLENGE);
        assert!(!p.wrong_place());
        p.timer(p.deadline().unwrap(), &mut out);
        assert!(p.wrong_place() && !p.identified());
        assert!(out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        // Answers that are not a valid info answer: an unknown-command
        // status, the generic echo of the request, another maker's frames,
        // a reply to another sequence number
        for reply in [
            "FE DC BA 00 03 00 02 02 01 EF",
            "FE DC BA 00 03 00 07 00 01 00 00 24 01 00 EF",
            "DD EE FF 04 01 13 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00",
            "FE DC BA 00 03 00 08 00 02 05 0D 01 10 02 1C EF",
        ] {
            let mut p = ChipProtocol::default();
            p.probe();
            let mut out = Out::default();
            p.request(Request::Read(Read::Info), t, &mut out);
            out.take_sent();
            p.received_at(&hex(reply), t, &mut out);
            assert!(!p.identified(), "{reply}");
            assert!(out.take_sent().is_empty(), "{reply}");
            if !p.wrong_place() {
                p.timer(p.deadline().unwrap(), &mut out);
            }
            assert!(p.wrong_place(), "{reply}");
            assert!(out.take_sent().is_empty(), "{reply}");
        }
        // Commands the earbuds send before the answer are not answered
        let mut p = ChipProtocol::default();
        p.probe();
        let mut out = Out::default();
        p.request(Request::Read(Read::Info), t, &mut out);
        out.take_sent();
        p.received_at(&hex("FE DC BA C0 C4 00 02 07 03 EF"), t, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn outside_a_probe_the_info_read_waits_for_the_earbuds_then_gives_up() {
        let t = Instant::now();
        let mut p = ChipProtocol::default();
        let mut out = Out::default();
        p.start(&mut out);
        let info = hex("FE DC BA C0 03 00 06 01 00 00 24 01 00 EF");
        assert_eq!(out.take_sent(), std::slice::from_ref(&info));
        let mut infos = 1;
        let mut logins = 0;
        while !p.wrong_place() {
            let at = p.deadline().unwrap();
            p.timer(at, &mut out);
            for f in out.take_sent() {
                // The info read only, and the login's challenge once
                if f.len() == LOGIN_MESSAGE && f[0] == LOGIN_CHALLENGE {
                    logins += 1;
                    continue;
                }
                assert_eq!(f[3..5], info[3..5]);
                infos += 1;
            }
            assert!(infos < 20);
        }
        assert_eq!(logins, 1);
        // Twice, then once after each of three pauses, twice each
        assert_eq!(infos, 2 + 2 * SETTLE_AGAIN.len());
        assert!(!p.identified());
        let _ = t;
    }

    /// A login as captured on real earbuds
    const OURS: &str = "67 C6 69 73 51 FF 4A EC 29 CD BA AB F2 FB E3 46";
    const THEIR_ANSWER: &str = "02 3A 02 12 6F A2 84 87 92 36 E9 DA 27 BA 0B 8D";
    const THEIRS: &str = "14 39 E3 6F 5C B1 81 11 A4 45 38 23 2A 5F 9E E5";
    const OUR_ANSWER: &str = "F0 50 C8 1C 51 DE A6 4A DB C5 5A E6 92 72 9B 0C";

    /// A probe that went unanswered, the login started with [`OURS`]
    fn asked(now: Instant) -> (ChipProtocol, Out) {
        let mut p = ChipProtocol::default();
        p.probe();
        let mut out = Out::default();
        p.request(Request::Read(Read::Info), now, &mut out);
        p.pending = None;
        p.log_in(hex(OURS).try_into().unwrap(), now, &mut out);
        assert_eq!(out.take_sent()[1], hex(&format!("00 {OURS}")));
        (p, out)
    }

    #[test]
    fn the_login_as_captured_then_the_info_read() {
        let t = Instant::now();
        let (mut p, mut out) = asked(t);
        p.received_at(&hex(&format!("01 {THEIR_ANSWER}")), t, &mut out);
        assert_eq!(out.take_sent(), [PASS.to_vec()]);
        // Their challenge in two pieces
        let theirs = hex(&format!("00 {THEIRS}"));
        p.received_at(&theirs[..5], t, &mut out);
        assert!(out.take_sent().is_empty());
        p.received_at(&theirs[5..], t, &mut out);
        assert_eq!(out.take_sent(), [hex(&format!("01 {OUR_ANSWER}"))]);
        // "pass", the info read again, and its answer right behind
        let mut pass = PASS.to_vec();
        p.received_at(&pass, t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 03 00 06 02 00 00 24 01 00 EF")]);
        pass = hex("FE DC BA 00 03 00 08 00 02 05 0D 01 10 02 1C EF");
        p.received_at(&pass, t, &mut out);
        assert!(p.identified() && !p.wrong_place());
        assert_eq!(p.login, Login::Over);
    }

    #[test]
    fn a_login_answer_not_the_chip_makers_or_an_unfinished_login_ends_the_session() {
        let t = Instant::now();
        let (mut p, mut out) = asked(t);
        p.received_at(&hex(&format!("01 {OUR_ANSWER}")), t, &mut out);
        assert!(p.wrong_place() && out.take_sent().is_empty());
        assert_eq!(p.deadline(), None);
        // "pass" sent, their challenge never comes
        let (mut p, mut out) = asked(t);
        p.received_at(&hex(&format!("01 {THEIR_ANSWER}")), t, &mut out);
        out.take_sent();
        p.timer(t + LOGIN_STEP, &mut out);
        assert!(p.wrong_place() && out.take_sent().is_empty());
    }

    #[test]
    fn only_login_messages_go_out_during_the_login() {
        assert!(login_permitted(&hex(&format!("00 {OURS}"))));
        assert!(login_permitted(&hex(&format!("01 {OUR_ANSWER}"))));
        assert!(login_permitted(&PASS));
        assert!(!login_permitted(&hex("02 70 61 73 74")));
        assert!(!login_permitted(&hex("00 01 02")));
        assert!(!login_permitted(&hex("03 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00")));
        // The login reset frame
        assert!(!login_permitted(&hex("FE DC BA C0 06 00 02 00 01 EF")));
    }

    #[test]
    fn noise_control_offers_the_listed_modes_and_writes_their_levels() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        let s = &out.status;
        assert_eq!(s.noise_modes, MODES);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(s.left, Some(BudBattery { percent: 85, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 80, charging: true }));
        assert_eq!(s.case, Some(BudBattery { percent: 100, charging: false }));
        // Transparency with its listed levels (half), maxima as read
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 08 00 0D 05 FF 0A 0D 02 40 00 40 00 20 00 20 00 EF")]);
        // Not shown on the write's answer alone
        p.received_at(&hex("FE DC BA 00 08 00 02 00 05 EF"), t, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The report the earbuds send shows it, and ends the read-back
        p.received_at(&hex("FE DC BA 80 09 00 0D 07 FF 0A 0D 02 40 00 40 00 20 00 20 00 EF"), t, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(out.take_sent().is_empty());
        assert!(p.back.is_none() && p.asked.is_none());
        // Off, then a read-back when no report comes
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 08 00 0D 06 FF 0A 0D 00 40 00 40 00 00 00 00 00 EF")]);
        p.received_at(&hex("FE DC BA 00 08 00 02 00 06 EF"), t, &mut out);
        p.timer(t + READ_BACK, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 07 00 06 07 FF 00 00 60 00 EF")]);
        // A mode not listed is not written
        p.noise_list.retain(|b| b.mode != MODE_TRANSPARENCY);
        p.show(&mut out);
        p.pending = None;
        p.set_noise(NoiseMode::Transparency, &mut out);
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_level_above_its_maximum_is_written_at_the_maximum() {
        let b = NoiseBlock { mode: 1, max: [0x100, 0x4000], level: [0x200, 0x10] }.written();
        assert_eq!(b.level, [0x100, 0x10]);
        assert_eq!(b.bytes(), hex("01 01 00 40 00 01 00 00 10"));
    }

    #[test]
    fn no_list_of_modes_means_no_noise_control() {
        let t = Instant::now();
        let (mut p, mut out, _) = identified(t);
        p.received_at(&answer(SETTINGS_READ, "00 02 FF 0A 0D 01 40 00 40 00 40 00 40 00"), t, &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        p.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 07 00 06 03 FF 00 00 10 10 EF")]);
    }

    #[test]
    fn custom_bands_are_written_in_the_form_read_and_shown_once_read_back() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        let eq = out.status.eq.clone().unwrap();
        assert!(eq.presets.is_empty() && eq.preset.is_none());
        assert_eq!(eq.bands.len(), 10);
        assert_eq!(eq.bands[0], EqBand { hz: 31, min: -120, max: 120, step: 10 });
        assert_eq!(eq.bands[9].hz, 16000);
        assert_eq!(eq.gains, [0; 10]);
        // Ten gains, the custom mode; beyond 12 dB clamped
        p.set_eq_gains(&[30, 20, 10, 0, 0, 0, 0, 10, 20, 300], &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 08 00 0F 05 FF 0C 04 06 03 02 01 00 00 00 00 01 02 0C EF")]);
        p.received_at(&hex("FE DC BA 00 08 00 02 00 05 EF"), t, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0; 10]);
        // Read back: the earbuds kept them
        p.timer(t + READ_BACK, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 07 00 06 06 FF 00 00 10 10 EF")]);
        p.received_at(&answer(SETTINGS_READ, "00 06 FF 0C 04 06 03 02 01 00 00 00 00 01 02 0C"), t, &mut out);
        assert_eq!(out.status.eq.unwrap().gains, [30, 20, 10, 0, 0, 0, 0, 10, 20, 120]);
        // Earbuds that report a band count get one back
        let mut p = ChipProtocol { identified: true, ..ChipProtocol::default() };
        let mut out = Out::default();
        p.settings(&hex("FF 0D 04 86 0A 00 00 00 00 00 00 00 00 00 00"), &mut out);
        p.set_eq_gains(&[-10; 10], &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 08 00 10 01 FF 0D 04 86 0A FF FF FF FF FF FF FF FF FF FF EF")]);
        // Not one gain per band
        p.pending = None;
        p.set_eq_gains(&[0; 9], &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn bands_not_known_offer_no_equalizer() {
        let mut p = ChipProtocol { identified: true, ..ChipProtocol::default() };
        let mut out = Out::default();
        // Five gains with no list of bands
        p.settings(&hex("FF 08 04 86 05 00 00 00 00 00"), &mut out);
        assert!(out.status.eq.is_none());
        p.set_eq_gains(&[0; 5], &mut out);
        assert!(out.take_sent().is_empty());
        // Their bands listed
        p.settings(&hex("FF 0C 0C 05 00 64 01 F4 03 E8 0B B8 1F 40"), &mut out);
        assert_eq!(out.status.eq.unwrap().bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [100, 500, 1000, 3000, 8000]);
    }

    #[test]
    fn reports_and_requests_of_the_earbuds_are_answered_and_read() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        // "Read again": answered, then the settings and batteries read
        p.received_at(&hex("FE DC BA C0 C4 00 02 07 03 EF"), t, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent[0], hex("FE DC BA C0 07 00 06 05 FF 00 00 60 00 EF"));
        assert_eq!(sent[1], hex("FE DC BA 00 C4 00 02 00 07 EF"));
        // Asked again soon after: answered, not read again
        p.pending = None;
        p.queue.clear();
        p.received_at(&hex("FE DC BA C0 C4 00 02 08 03 EF"), t + Duration::from_secs(4), &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA 00 C4 00 02 00 08 EF")]);
        // A status change: the batteries read; no answer when none is wanted
        p.received_at(&hex("FE DC BA 80 C2 00 03 09 01 02 EF"), t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 C1 00 05 06 00 00 00 01 EF")]);
        // A command not known: neither answered nor read
        p.pending = None;
        p.received_at(&hex("FE DC BA C0 0E 00 03 0A 01 02 EF"), t, &mut out);
        assert!(out.take_sent().is_empty());
        // The batteries are read again now and then
        p.timer(t + BATTERY_EVERY, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C0 C1 00 05 07 00 00 00 01 EF")]);
    }

    #[test]
    fn another_apps_traffic_shows_what_the_earbuds_report() {
        let mut p = ChipProtocol::default();
        let mut out = Out::default();
        // The other app's request: nothing shown
        p.observe(&hex("FE DC BA C0 08 00 0D 06 FF 0A 0D 02 40 00 40 00 20 00 20 00 EF"), false, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        // The earbuds' answers and reports, in pieces
        let noise = hex("FE DC BA 00 07 00 0E 00 03 FF 0A 0D 01 40 00 40 00 40 00 40 00 EF");
        p.observe(&noise[..5], true, &mut out);
        p.observe(&noise[5..], true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        p.observe(&answer(STATUS_READ, "00 04 04 00 32 B2 00"), true, &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 50, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 50, charging: true }));
        assert_eq!(out.status.case, None);
        p.observe(&hex("FE DC BA 80 09 00 0F 05 FF 0C 04 00 01 02 03 04 05 06 07 08 09 0A EF"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [10, 20, 30, 40, 50, 60, 70, 80, 90, 100]);
        // Nothing is ever sent while watching
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn batteries() {
        assert_eq!(battery(0x55), Some(BudBattery { percent: 85, charging: false }));
        assert_eq!(battery(0xE4), Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(battery(0x00), None);
        assert_eq!(battery(0x80), None);
        assert_eq!(battery(0x65), None);
    }

    #[test]
    fn sequence_numbers_wrap() {
        let t = Instant::now();
        let mut p = ChipProtocol { sn: 0xFF, ..ChipProtocol::default() };
        let mut out = Out::default();
        p.request(Request::Read(Read::Info), t, &mut out);
        assert_eq!(out.take_sent()[0][7], 0x00);
        p.received_at(&hex("FE DC BA 00 03 00 08 00 00 05 0D 01 10 02 1C EF"), t, &mut out);
        assert!(p.identified());
    }

    mod identification {
        use bt_host::{DeviceId, SdpRecord};

        use super::super::super::{JIELI, UGREEN, probe, vendor};

        const ADDR: [u8; 6] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];

        fn serial(channel: u8, name: Option<&str>) -> SdpRecord {
            SdpRecord {
                classes: vec!["00001101-0000-1000-8000-00805f9b34fb".into()],
                name: name.map(str::to_owned),
                rfcomm_channel: Some(channel),
                ..Default::default()
            }
        }

        fn device_id(vendor: u16, product: u16) -> SdpRecord {
            SdpRecord { device_id: Some(DeviceId { source: 1, vendor, product }), ..Default::default() }
        }

        #[test]
        fn by_the_chip_makers_device_id_or_record_name_after_ugreen() {
            for records in [
                vec![device_id(0x05D6, 0x000A), serial(1, Some("JL_SPP"))],
                vec![device_id(0x05D6, 0x000A), serial(1, None)],
                vec![serial(1, Some("JL_SPP"))],
                vec![serial(1, Some("jl_spp"))],
            ] {
                let c = probe::candidates(ADDR, &records, None, &[]);
                let ugreen = c.iter().position(|&v| v == UGREEN).unwrap();
                let jieli = c.iter().position(|&v| v == JIELI).unwrap();
                assert!(ugreen < jieli, "{c:?}");
                assert_eq!(c.last(), Some(&JIELI));
            }
        }

        #[test]
        fn never_by_the_device_name_nor_on_other_chips() {
            // Another chip maker's Device ID, a serial port of another name
            for records in [
                vec![device_id(0x000A, 0xFFFF), serial(11, None)],
                vec![device_id(0x02B0, 0), serial(18, Some("Spp1"))],
                vec![serial(1, Some("My JL earbuds"))],
                vec![serial(1, None)],
            ] {
                assert!(!probe::candidates(ADDR, &records, None, &[]).contains(&JIELI));
            }
            // The chip maker's Device ID without a serial port to open
            assert!(!probe::candidates(ADDR, &[device_id(0x05D6, 0x000A)], None, &[]).contains(&JIELI));
        }

        #[test]
        fn makers_with_their_own_entry_keep_their_earbuds() {
            // UGREEN's own Device ID: UGREEN's alone, nothing probed
            let ugreen = [device_id(0x0FA6, 1), serial(1, Some("JL_SPP"))];
            assert!(probe::candidates(ADDR, &ugreen, None, &[]).is_empty());
            // OPPO's service over the chip maker's Device ID (realme): realme's
            let realme = [
                device_id(0x05D6, 0x000A),
                SdpRecord { classes: vec![super::super::super::oppo::OWN_SERVICE.into()], ..Default::default() },
                serial(1, Some("JL_SPP")),
            ];
            assert!(probe::candidates(ADDR, &realme, None, &[]).is_empty());
            // An address block of a maker (TOZO)
            let jl = [device_id(0x05D6, 0x000A), serial(1, Some("JL_SPP"))];
            assert!(probe::candidates([0x94, 0x4B, 0xF8, 1, 2, 3], &jl, None, &[]).is_empty());
            // A maker an earlier connection's Device ID gave
            assert!(
                probe::candidates(ADDR, &[serial(1, Some("JL_SPP"))], Some(super::super::super::HUAWEI), &[])
                    .is_empty()
            );
        }

        #[test]
        fn in_developer_mode_only_and_named_plainly() {
            let v = vendor(JIELI).unwrap();
            assert!(v.untested && v.ids.is_empty() && v.services.is_empty());
            assert!(v.control.is_some() && v.switch.is_none());
            assert_eq!(v.name, super::NAME);
        }

        #[test]
        fn a_ugreen_answer_and_a_jieli_answer_each_identify_only_their_maker() {
            use super::super::super::control::Out;
            let chip_answer = super::hex("FE DC BA 00 03 00 08 00 01 05 0D 01 10 02 1C EF");
            // UGREEN's probe gets the chip maker's answer: not UGREEN's
            let ugreen = vendor(UGREEN).unwrap().control.as_ref().unwrap();
            let mut p = (ugreen.protocol)(&[]);
            p.probe();
            let mut out = Out::default();
            p.start(&mut out);
            assert!(!out.take_sent().is_empty());
            p.received(&chip_answer, &mut out);
            assert!(!p.identified());
            // The chip maker's probe takes it
            let jieli = vendor(JIELI).unwrap().control.as_ref().unwrap();
            let mut p = (jieli.protocol)(&[]);
            p.probe();
            p.start(&mut out);
            assert_eq!(out.take_sent(), [super::hex("FE DC BA C0 03 00 06 01 00 00 24 01 00 EF")]);
            p.received(&chip_answer, &mut out);
            assert!(p.identified() && !p.wrong_place());
        }
    }
}

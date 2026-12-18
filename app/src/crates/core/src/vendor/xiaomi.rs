//! Xiaomi, Redmi and POCO earbuds: the batteries, noise control, low latency
//! and multipoint over Xiaomi's RFCOMM service (0xFD2D, a Xiaomi member
//! UUID). The Device ID record of these earbuds names their chip's maker, so
//! the service alone tells them apart ([`super::Vendor::service_over_device_id`]).
//!
//! A frame is `FE DC BA | flags | opcode | length (2 bytes) | body | EF`, big
//! endian, the length counting the body only, with no checksum and no
//! escaping: frames are cut by their length. Flags: bit 7 set for a
//! command, bit 6 when it wants an answer, bits 0-2 the app it is for
//! (ignored on what comes in). A command's body is `sequence number |
//! parameters`, an answer's `status | sequence number | data`.
//!
//! Most models answer nothing until a login is done. Each side sends a
//! random 16-byte challenge (0x50) and checks the other's answer, then
//! tells the result (0x51). The answer is the Bluetooth specification's
//! E21 of the challenge with a fixed address ([`super::safer::e21`]); there
//! is no secret of the earbuds or the user in it. Earbuds that never answer
//! the challenge are read without it (some models need none).
//!
//! What BlueCaster sends, and nothing else ([`permitted`]):
//!
//! - the login: our challenge, our result, our answers to theirs
//! - 0x02, the earbuds' info (model and batteries; never logged but the
//!   model), and 0x09, the state in force (the noise mode)
//! - 0xF3 reads, 0xF2 writes of three settings: noise control (0x000B, mode
//!   and level), multipoint (0x0004) and low latency (0x002F); writes only
//!   when the user changes one
//! - 0x08 with the noise mode, after its setting: some models switch only
//!   then
//! - answers to the earbuds' own reports (0x0E batteries, 0xF4 a setting
//!   changed)
//!
//! An unknown setting reads 00 and its write is answered as done, so a
//! write shows only once it is read back. Nothing is ever sent that
//! restarts, disconnects or updates the earbuds. Not tried with real
//! earbuds yet: used only in developer mode ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use ipc::{BudBattery, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};
use super::safer;

pub const NAME: &str = "Xiaomi";

/// Xiaomi's control service
pub const SERVICE: &str = "0000fd2d-0000-1000-8000-00805f9b34fb";

const PLACES: [Place; 1] = [Place::Service(SERVICE)];

/// The batteries, noise control, low latency and multipoint
/// ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Buds::default()) };

const START: [u8; 3] = [0xFE, 0xDC, 0xBA];
const END: u8 = 0xEF;
const HEADER: usize = 7;
const COMMAND: u8 = 0x80;
const WANTS_ANSWER: u8 = 0x40;
/// The app a frame is for
const APP: u8 = 0x07;
/// Our commands: for the earbuds' app (4)
const REQUEST: u8 = COMMAND | WANTS_ANSWER | 0x04;
/// Our answers to the earbuds' commands
const ANSWER: u8 = 0x04;
const MAX_BODY: usize = 1024;
const MAX_BUFFER: usize = 4096;

const INFO: u8 = 0x02;
const SET_INFO: u8 = 0x08;
const STATE: u8 = 0x09;
/// The earbuds report their batteries
const REPORT: u8 = 0x0E;
const LOGIN: u8 = 0x50;
const LOGIN_RESULT: u8 = 0x51;
const SET_CONFIG: u8 = 0xF2;
const GET_CONFIG: u8 = 0xF3;
/// The earbuds report a setting changed
const CONFIG_CHANGED: u8 = 0xF4;

/// The login's version byte
const LOGIN_VERSION: u8 = 0x01;
/// The fixed address of the login's E21
const LOGIN_ADDRESS: [u8; 6] = [0x11, 0x22, 0x33, 0x33, 0x22, 0x11];
/// Login results: the other side's answer was right, or wrong
const RIGHT: u8 = 0x00;
const WRONG: u8 = 0x01;

/// Info and state reads: every item
const ALL: [u8; 4] = [0xFF; 4];
/// Info items: the model (vendor and product id), the batteries
const INFO_MODEL: u8 = 0x03;
const INFO_BATTERY: u8 = 0x07;
/// State item: the noise mode in force, and its level
const STATE_NOISE: u8 = 0x09;
/// The noise mode item of 0x08
const SET_INFO_NOISE: u8 = 0x04;
/// Report item: the batteries
const REPORT_BATTERY: u8 = 0x00;

const NOISE: u16 = 0x000B;
const MULTIPOINT: u16 = 0x0004;
const LOW_LATENCY: u16 = 0x002F;

const MODE_OFF: u8 = 0;
const MODE_CANCELLING: u8 = 1;
const MODE_TRANSPARENCY: u8 = 2;

/// Xiaomi Buds 5: noise cancelling, no transparency
const CANCELLING_ONLY: [u16; 2] = [0x5081, 0x5082];
/// Xiaomi's USB vendor id, and the one of models built by ZiMi
const VENDOR_IDS: [u16; 2] = [0x2717, 0x5A4D];

/// From a request to its answer given up on
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// Sends of our challenge before the earbuds count as needing no login
const LOGIN_TRIES: u32 = 3;
/// From our result to the earbuds' challenge and result, given up on
const THEIR_LOGIN: Duration = Duration::from_secs(12);
/// Sends of a read before it counts as not answered
const READ_TRIES: u32 = 2;
/// From a write's answer to its read-back
const READ_BACK: Duration = Duration::from_millis(500);
/// Between info reads, for the batteries (the earbuds also report them)
const INFO_EVERY: Duration = Duration::from_secs(120);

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

    fn answer(&self) -> Option<(u8, u8, &[u8])> {
        match (self.command(), &self.body[..]) {
            (false, [status, sn, data @ ..]) => Some((*status, *sn, data)),
            _ => None,
        }
    }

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

/// Cuts frames out of the bytes as they come
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut frames = Vec::new();
        loop {
            match self.buf.windows(START.len()).position(|w| w == START) {
                Some(at) => {
                    self.buf.drain(..at);
                }
                None => {
                    let keep = self.buf.len().min(START.len() - 1);
                    self.buf.drain(..self.buf.len() - keep);
                    break;
                }
            }
            if self.buf.len() < HEADER {
                break;
            }
            let len = usize::from(u16::from_be_bytes([self.buf[5], self.buf[6]]));
            if self.buf[3] & !(COMMAND | WANTS_ANSWER | APP) != 0 || len > MAX_BODY {
                self.buf.drain(..1);
                continue;
            }
            if self.buf.len() < HEADER + len + 1 {
                break;
            }
            if self.buf[HEADER + len] != END {
                self.buf.drain(..1);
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
            self.buf.clear();
        }
        frames
    }
}

fn parse_one(bytes: &[u8]) -> Option<Frame> {
    let mut frames = Frames::default();
    match &frames.feed(bytes)[..] {
        [f] if frames.buf.is_empty() && bytes.starts_with(&START) => Some(f.clone()),
        _ => None,
    }
}

/// `length | type | value` items, the length counting the type byte; None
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

/// `length | id (2 bytes) | value` settings, the length counting the id
fn settings(mut data: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut list = Vec::new();
    while let [len, rest @ ..] = data {
        let len = usize::from(*len);
        if len < 2 || rest.len() < len {
            return None;
        }
        list.push((u16::from_be_bytes([rest[0], rest[1]]), &rest[2..len]));
        data = &rest[len..];
    }
    Some(list)
}

fn setting(id: u16, value: &[u8]) -> Vec<u8> {
    let mut v = vec![value.len() as u8 + 2];
    v.extend(id.to_be_bytes());
    v.extend(value);
    v
}

fn noise_of(byte: u8) -> Option<NoiseMode> {
    match byte {
        MODE_OFF => Some(NoiseMode::Off),
        MODE_CANCELLING => Some(NoiseMode::NoiseCancellation),
        MODE_TRANSPARENCY => Some(NoiseMode::Transparency),
        _ => None,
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

/// A bud's or the case's battery byte: FF not known, bit 7 charging, the
/// rest the percent
fn battery(b: u8) -> Option<BudBattery> {
    let percent = b & 0x7F;
    (b != 0xFF && percent <= 100).then_some(BudBattery { percent, charging: b & 0x80 != 0 })
}

fn bool_of(v: &[u8]) -> Option<bool> {
    match v {
        [0] => Some(false),
        [1] => Some(true),
        _ => None,
    }
}

/// Whether BlueCaster may send `frame`: the requests listed at the top of
/// this module and answers to the earbuds' commands, nothing else. Every
/// frame goes through it before it is sent.
fn permitted(frame: &[u8]) -> bool {
    let Some(f) = parse_one(frame) else { return false };
    if f.flags == REQUEST {
        let Some((_, p)) = f.params() else { return false };
        return match (f.opcode, p) {
            (LOGIN, [LOGIN_VERSION, challenge @ ..]) => challenge.len() == 16,
            (LOGIN_RESULT, [LOGIN_VERSION, RIGHT | WRONG]) => true,
            (INFO | STATE, p) => p == ALL,
            (GET_CONFIG, [hi, lo]) => matches!(u16::from_be_bytes([*hi, *lo]), NOISE | MULTIPOINT | LOW_LATENCY),
            (SET_CONFIG, p) => match settings(p).as_deref() {
                Some([(NOISE, [mode, _level])]) => noise_of(*mode).is_some(),
                Some([(MULTIPOINT | LOW_LATENCY, v)]) => bool_of(v).is_some(),
                _ => false,
            },
            (SET_INFO, [2, SET_INFO_NOISE, mode]) => noise_of(*mode).is_some(),
            _ => false,
        };
    }
    if f.flags != ANSWER {
        return false;
    }
    match (f.opcode, f.answer()) {
        (LOGIN, Some((0, _, [LOGIN_VERSION, answer @ ..]))) => answer.len() == 16,
        (LOGIN_RESULT, Some((0, _, [LOGIN_VERSION]))) => true,
        (REPORT | CONFIG_CHANGED, Some((0, _, []))) => true,
        _ => false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Login {
    /// Our challenge sent
    Asked([u8; 16]),
    /// Our result sent: the earbuds' challenge and result awaited
    Theirs,
    Done,
    /// No answer to our challenge: read without a login
    Skipped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    Challenge,
    Result,
    Info,
    State,
    Get(u16),
    /// Noise mode and level
    SetNoise(u8, u8),
    /// The noise mode switched, after its setting
    SwitchNoise(u8),
    Set(u16, bool),
}

struct Pending {
    request: Request,
    opcode: u8,
    sn: u8,
    until: Instant,
}

/// A setting written, not seen read back yet
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    Noise(NoiseMode),
    Set(u16, bool),
}

struct Buds {
    frames: Frames,
    sn: u8,
    pending: Option<Pending>,
    tries: u32,
    queue: VecDeque<Request>,
    login: Login,
    /// The earbuds' result: our answer was right
    accepted: bool,
    /// The end of the wait for the earbuds' side of the login
    theirs_until: Option<Instant>,
    /// The login is over (or skipped) and the reads went out
    ready: bool,
    wrong_place: bool,
    model: Option<u16>,
    /// The earbuds have noise control (its setting reads a mode and a level)
    noise_control: bool,
    /// The earbuds report the mode in force in their state
    noise_in_state: bool,
    noise: Option<NoiseMode>,
    /// The level last seen of each mode
    levels: [u8; 3],
    asked: Option<Asked>,
    back: Option<(Instant, Request)>,
    /// The read pending is a write's read-back
    backing: bool,
    next_info: Option<Instant>,
    told_noise: bool,
    watching: bool,
}

impl Default for Buds {
    fn default() -> Buds {
        Buds {
            frames: Frames::default(),
            sn: 0,
            pending: None,
            tries: 0,
            queue: VecDeque::new(),
            login: Login::Skipped,
            accepted: false,
            theirs_until: None,
            ready: false,
            wrong_place: false,
            model: None,
            noise_control: false,
            noise_in_state: false,
            noise: None,
            levels: [0; 3],
            asked: None,
            back: None,
            backing: false,
            next_info: None,
            told_noise: false,
            watching: false,
        }
    }
}

impl Buds {
    fn begin(&mut self, challenge: [u8; 16], now: Instant, out: &mut Out) {
        self.login = Login::Asked(challenge);
        self.request(Request::Challenge, now, out);
    }

    fn request(&mut self, r: Request, now: Instant, out: &mut Out) {
        if self.pending.is_some() {
            let same = |q: &Request| match (q, &r) {
                (Request::SetNoise(..) | Request::SwitchNoise(_), Request::SetNoise(..)) => true,
                (Request::Set(a, _), Request::Set(b, _)) => a == b,
                (q, r) => q == r,
            };
            self.queue.retain(|q| !same(q));
            self.queue.push_back(r);
            return;
        }
        let (opcode, params) = match r {
            Request::Challenge => {
                let Login::Asked(c) = self.login else { return self.next(now, out) };
                (LOGIN, [&[LOGIN_VERSION][..], &c].concat())
            }
            Request::Result => (LOGIN_RESULT, vec![LOGIN_VERSION, RIGHT]),
            Request::Info => (INFO, ALL.to_vec()),
            Request::State => (STATE, ALL.to_vec()),
            Request::Get(id) => (GET_CONFIG, id.to_be_bytes().to_vec()),
            Request::SetNoise(mode, level) => (SET_CONFIG, setting(NOISE, &[mode, level])),
            Request::SwitchNoise(mode) => (SET_INFO, vec![2, SET_INFO_NOISE, mode]),
            Request::Set(id, on) => (SET_CONFIG, setting(id, &[u8::from(on)])),
        };
        self.sn = self.sn.wrapping_add(1);
        let frame = encode(REQUEST, opcode, &[&[self.sn][..], &params].concat());
        if !permitted(&frame) {
            tracing::warn!("{NAME}: a request not sent ({opcode:#04X})");
            return self.next(now, out);
        }
        out.send(frame);
        self.tries = 1;
        self.pending = Some(Pending { request: r, opcode, sn: self.sn, until: now + ANSWER_TIMEOUT });
    }

    fn again(&mut self, r: Request, now: Instant, out: &mut Out) {
        let tries = self.tries;
        self.pending = None;
        self.request(r, now, out);
        self.tries = tries + 1;
    }

    fn next(&mut self, now: Instant, out: &mut Out) {
        self.pending = None;
        if let Some(r) = self.queue.pop_front() {
            self.request(r, now, out);
        }
    }

    /// The login is over, or not needed: the first reads
    fn read_all(&mut self, now: Instant, out: &mut Out) {
        if self.ready {
            return;
        }
        self.ready = true;
        self.theirs_until = None;
        self.next_info = Some(now + INFO_EVERY);
        for r in
            [Request::Info, Request::State, Request::Get(NOISE), Request::Get(MULTIPOINT), Request::Get(LOW_LATENCY)]
        {
            self.request(r, now, out);
        }
    }

    fn offered(&self) -> Vec<NoiseMode> {
        if !self.noise_control {
            return Vec::new();
        }
        if self.model.is_some_and(|m| CANCELLING_ONLY.contains(&m)) {
            vec![NoiseMode::Off, NoiseMode::NoiseCancellation]
        } else {
            vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]
        }
    }

    fn show(&mut self, out: &mut Out) {
        out.status.noise_modes = if self.watching { Vec::new() } else { self.offered() };
        out.status.noise = self.noise.filter(|_| self.noise_control || self.watching);
        if !self.told_noise && !self.watching && self.noise_control && self.noise.is_some() {
            self.told_noise = true;
            tracing::info!("{NAME}: noise control, {:?}", self.noise);
        }
        let shown = match self.asked {
            Some(Asked::Noise(m)) => self.noise == Some(m),
            Some(Asked::Set(MULTIPOINT, on)) => out.status.multipoint == Some(on),
            Some(Asked::Set(LOW_LATENCY, on)) => out.status.low_latency == Some(on),
            _ => false,
        };
        if shown {
            self.asked = None;
            self.back = None;
        }
    }

    /// The noise mode and its level, as read or reported
    fn noise_pair(&mut self, v: &[u8], out: &mut Out) {
        if let [mode, level, ..] = *v
            && let Some(m) = noise_of(mode)
        {
            self.levels[usize::from(mode)] = level;
            self.noise = Some(m);
            self.show(out);
        }
    }

    /// A setting read or reported; `read`: the answer to our read of it
    fn config(&mut self, id: u16, v: &[u8], read: bool, out: &mut Out) {
        match id {
            NOISE => {
                // An unknown setting reads one byte, 00
                if v.len() >= 2 {
                    if !self.noise_control && !self.watching {
                        self.noise_control = true;
                    }
                    if !self.noise_in_state || !read {
                        self.noise_pair(v, out);
                    } else if let [mode, level, ..] = *v
                        && noise_of(mode).is_some()
                    {
                        self.levels[usize::from(mode)] = level;
                    }
                }
            }
            MULTIPOINT | LOW_LATENCY => {
                let Some(on) = bool_of(v) else { return };
                let place = if id == MULTIPOINT { &mut out.status.multipoint } else { &mut out.status.low_latency };
                if read && place.is_none() && !self.watching {
                    let what = if id == MULTIPOINT { "multipoint" } else { "low latency" };
                    tracing::info!("{NAME}: {what} {}", if on { "on" } else { "off" });
                }
                *place = Some(on);
                if read
                    && let Some(Asked::Set(asked, want)) = self.asked
                    && asked == id
                    && want != on
                    && self.backing
                {
                    // Read back unchanged: not a setting of these earbuds
                    tracing::info!("{NAME}: setting {id:#06X} written, the earbuds keep another value: not offered");
                    *place = None;
                    self.asked = None;
                }
            }
            _ => {}
        }
        self.show(out);
    }

    fn info(&mut self, data: &[u8], out: &mut Out) {
        let Some(list) = items(data) else { return };
        for (t, v) in list {
            match (t, v) {
                (INFO_MODEL, [v0, v1, p0, p1, ..]) => {
                    let (vendor, product) = (u16::from_be_bytes([*v0, *v1]), u16::from_be_bytes([*p0, *p1]));
                    if self.model.is_none() && !self.watching {
                        let theirs = if VENDOR_IDS.contains(&vendor) { "" } else { ", not Xiaomi's vendor id" };
                        tracing::info!("{NAME}: model {vendor:04X}:{product:04X}{theirs}");
                    }
                    self.model = Some(product);
                }
                (INFO_BATTERY, [l, r, c, ..]) => {
                    out.status.left = battery(*l);
                    out.status.right = battery(*r);
                    out.status.case = battery(*c);
                }
                _ => {}
            }
        }
        self.show(out);
    }

    fn state(&mut self, data: &[u8], out: &mut Out) {
        let Some(list) = items(data) else { return };
        if let Some((_, v)) = list.iter().find(|(t, _)| *t == STATE_NOISE) {
            self.noise_in_state = true;
            self.noise_pair(v, out);
        }
    }

    fn report(&mut self, params: &[u8], out: &mut Out) {
        let Some(list) = items(params) else { return };
        if let Some((_, [l, r, c, ..])) = list.iter().find(|(t, _)| *t == REPORT_BATTERY) {
            out.status.left = battery(*l);
            out.status.right = battery(*r);
            out.status.case = battery(*c);
        }
    }

    fn answer(&mut self, f: &Frame, now: Instant, out: &mut Out) {
        let Some((status, sn, data)) = f.answer() else { return };
        let Some(p) = self.pending.as_ref().filter(|p| p.opcode == f.opcode && p.sn == sn) else { return };
        let request = p.request;
        match request {
            Request::Challenge => {
                let Login::Asked(c) = self.login else { return };
                let right = matches!(data, [LOGIN_VERSION, a @ ..] if *a == safer::e21(&c, &LOGIN_ADDRESS));
                if status != 0 || !right {
                    tracing::info!("{NAME}: the earbuds' login answer is not Xiaomi's (status {status}): no controls");
                    self.wrong_place = true;
                    self.pending = None;
                    self.queue.clear();
                    return;
                }
                self.login = Login::Theirs;
                self.theirs_until = Some(now + THEIR_LOGIN);
                self.pending = None;
                self.request(Request::Result, now, out);
                // The earbuds may have accepted our answer already
                self.logged_in(now, out);
                return;
            }
            Request::Result => {}
            Request::Info => {
                if status == 0 {
                    self.info(data, out);
                } else {
                    tracing::info!("{NAME}: the info read answered with status {status}");
                }
            }
            Request::State => {
                if status == 0 {
                    self.state(data, out);
                }
                if std::mem::take(&mut self.backing) && self.asked.take().is_some() {
                    tracing::info!("{NAME}: noise control written, the earbuds keep another mode");
                }
            }
            Request::Get(id) => {
                if status == 0 {
                    if let Some(list) = settings(data) {
                        for (i, v) in list {
                            if i == id {
                                self.config(i, v, true, out);
                            }
                        }
                    }
                } else if id != NOISE {
                    tracing::info!("{NAME}: setting {id:#06X} not read (status {status}): not offered");
                }
                if std::mem::take(&mut self.backing) && self.asked.take().is_some() {
                    tracing::info!("{NAME}: setting {id:#06X} written, not read back");
                }
            }
            Request::SetNoise(mode, _) => {
                if status != 0 {
                    tracing::info!("{NAME}: noise control write refused (status {status})");
                }
                // The switch, whatever the setting's answer
                self.pending = None;
                self.request(Request::SwitchNoise(mode), now, out);
                return;
            }
            Request::SwitchNoise(_) => {
                if self.asked.is_some() {
                    let read = if self.noise_in_state { Request::State } else { Request::Get(NOISE) };
                    self.back = Some((now + READ_BACK, read));
                }
            }
            Request::Set(id, _) => {
                if status != 0 {
                    tracing::info!("{NAME}: setting {id:#06X} write refused (status {status})");
                    self.asked = None;
                } else if self.asked.is_some() {
                    self.back = Some((now + READ_BACK, Request::Get(id)));
                }
            }
        }
        self.next(now, out);
    }

    /// A command the earbuds sent by themselves
    fn command(&mut self, f: &Frame, now: Instant, out: &mut Out) {
        let Some((sn, params)) = f.params() else { return };
        let data = match (f.opcode, params) {
            (LOGIN, [LOGIN_VERSION, challenge @ ..]) => {
                let Ok(c) = <[u8; 16]>::try_from(challenge) else { return };
                [&[LOGIN_VERSION][..], &safer::e21(&c, &LOGIN_ADDRESS)].concat()
            }
            (LOGIN_RESULT, [LOGIN_VERSION, result]) => {
                if *result == RIGHT {
                    self.accepted = true;
                } else {
                    tracing::info!("{NAME}: the earbuds refused the login: no controls");
                    self.wrong_place = true;
                }
                vec![LOGIN_VERSION]
            }
            (REPORT, p) => {
                self.report(p, out);
                Vec::new()
            }
            (CONFIG_CHANGED, p) => {
                if let Some(list) = settings(p) {
                    for (id, v) in list {
                        self.config(id, v, false, out);
                    }
                }
                Vec::new()
            }
            _ => return,
        };
        let ack = encode(ANSWER, f.opcode, &[&[0, sn][..], &data].concat());
        if permitted(&ack) {
            out.send(ack);
        }
        if self.wrong_place {
            self.pending = None;
            self.queue.clear();
            return;
        }
        self.logged_in(now, out);
    }

    /// Both sides' answers were right: the reads
    fn logged_in(&mut self, now: Instant, out: &mut Out) {
        if self.accepted && self.login == Login::Theirs {
            self.login = Login::Done;
            tracing::info!("{NAME}: logged in");
            self.read_all(now, out);
        }
    }

    fn received_at(&mut self, data: &[u8], now: Instant, out: &mut Out) {
        for f in self.frames.feed(data) {
            if self.wrong_place {
                break;
            }
            if f.command() {
                self.command(&f, now, out);
            } else {
                self.answer(&f, now, out);
            }
        }
    }

    fn timer_at(&mut self, now: Instant, out: &mut Out) {
        if self.wrong_place {
            return;
        }
        if let Some(p) = self.pending.as_ref().filter(|p| p.until <= now) {
            match p.request {
                Request::Challenge if self.tries < LOGIN_TRIES => self.again(Request::Challenge, now, out),
                Request::Challenge => {
                    tracing::info!("{NAME}: no answer to the login, reading without it");
                    self.login = Login::Skipped;
                    self.pending = None;
                    self.read_all(now, out);
                }
                Request::Result => self.next(now, out),
                Request::Info if self.tries < READ_TRIES => self.again(Request::Info, now, out),
                Request::Info if self.model.is_none() && out.status.left.is_none() => {
                    tracing::info!("{NAME}: no answer to the info read: no controls");
                    self.wrong_place = true;
                    self.pending = None;
                    self.queue.clear();
                    return;
                }
                r @ (Request::State | Request::Get(_) | Request::Info) if self.tries < READ_TRIES => {
                    self.again(r, now, out)
                }
                Request::SetNoise(mode, _) => {
                    self.pending = None;
                    self.request(Request::SwitchNoise(mode), now, out);
                }
                Request::SwitchNoise(_) | Request::Set(..) => {
                    // A write is never sent twice: read back instead
                    let read = match p.request {
                        Request::Set(id, _) => Request::Get(id),
                        _ if self.noise_in_state => Request::State,
                        _ => Request::Get(NOISE),
                    };
                    if self.asked.is_some() {
                        self.back = Some((now, read));
                    }
                    self.next(now, out);
                }
                _ => {
                    self.backing = false;
                    self.next(now, out);
                }
            }
        }
        if self.theirs_until.is_some_and(|t| t <= now) && !self.ready {
            tracing::info!("{NAME}: the earbuds did not finish the login, reading anyway");
            self.read_all(now, out);
        }
        if let Some((_, read)) = self.back.filter(|b| b.0 <= now) {
            self.back = None;
            self.backing = self.pending.is_none();
            self.request(read, now, out);
        }
        if self.next_info.is_some_and(|t| t <= now) {
            self.next_info = Some(now + INFO_EVERY);
            self.request(Request::Info, now, out);
        }
    }
}

impl Protocol for Buds {
    fn name(&self) -> &'static str {
        NAME
    }

    fn start(&mut self, out: &mut Out) {
        self.begin(safer::challenge(), Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.received_at(data, Instant::now(), out);
    }

    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let Some(byte) = mode_byte(mode).filter(|_| out.status.noise_modes.contains(&mode)) else { return };
        self.asked = Some(Asked::Noise(mode));
        self.back = None;
        let level = self.levels[usize::from(byte)];
        self.request(Request::SetNoise(byte, level), Instant::now(), out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        self.asked = Some(Asked::Set(MULTIPOINT, on));
        self.back = None;
        self.request(Request::Set(MULTIPOINT, on), Instant::now(), out);
    }

    fn set_low_latency(&mut self, on: bool, out: &mut Out) {
        self.asked = Some(Asked::Set(LOW_LATENCY, on));
        self.back = None;
        self.request(Request::Set(LOW_LATENCY, on), Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        if self.wrong_place {
            return None;
        }
        [
            self.pending.as_ref().map(|p| p.until),
            self.theirs_until.filter(|_| !self.ready),
            self.back.map(|b| b.0),
            self.next_info,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        self.timer_at(now, out);
    }

    /// Only the earbuds' frames are read
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        self.watching = true;
        for f in self.frames.feed(data) {
            match (f.command(), f.opcode) {
                (false, INFO) => {
                    if let Some((0, _, d)) = f.answer() {
                        self.info(d, out);
                    }
                }
                (false, STATE) => {
                    if let Some((0, _, d)) = f.answer() {
                        self.state(d, out);
                    }
                }
                (true, REPORT) => {
                    if let Some((_, p)) = f.params() {
                        self.report(p, out);
                    }
                }
                (true, CONFIG_CHANGED) | (false, GET_CONFIG) => {
                    let list = if f.command() {
                        f.params().map(|(_, p)| p)
                    } else {
                        f.answer().and_then(|(s, _, d)| (s == 0).then_some(d))
                    };
                    if let Some(list) = list.and_then(settings) {
                        for (id, v) in list {
                            self.config(id, v, false, out);
                        }
                    }
                }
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

    fn arr(s: &str) -> [u8; 16] {
        hex(s).try_into().unwrap()
    }

    /// A captured challenge and the earbuds' answer to it
    const OURS: &str = "97 62 E8 A1 83 6D 32 CC 4B 7B 86 05 C5 53 54 5F";
    const THEIR_ANSWER: &str = "F7 FE 2D 02 11 BA B7 15 EF E4 C3 3A C7 40 57 4D";
    /// A captured challenge of the earbuds and the right answer
    const THEIRS: &str = "38 5C 2A EC B0 3B FB 32 AF 3C 54 EC 18 DB 5C 02";
    const OUR_ANSWER: &str = "99 A1 67 82 B8 E0 5D F0 00 09 9B C2 CB 34 17 BF";

    /// A login as captured on real earbuds; the reads it starts, sent
    fn logged_in(now: Instant) -> (Buds, Out, Vec<Vec<u8>>) {
        let mut p = Buds::default();
        let mut out = Out::default();
        p.begin(arr(OURS), now, &mut out);
        assert_eq!(out.take_sent(), [hex(&format!("FE DC BA C4 50 00 12 01 01 {OURS} EF"))]);
        p.received_at(&hex(&format!("FE DC BA 04 50 00 13 00 01 01 {THEIR_ANSWER} EF")), now, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 51 00 03 02 01 00 EF")]);
        p.received_at(&hex("FE DC BA 04 51 00 03 00 02 01 EF"), now, &mut out);
        assert!(out.take_sent().is_empty());
        p.received_at(&hex(&format!("FE DC BA C0 50 00 12 2A 01 {THEIRS} EF")), now, &mut out);
        assert_eq!(out.take_sent(), [hex(&format!("FE DC BA 04 50 00 13 00 2A 01 {OUR_ANSWER} EF"))]);
        assert!(!p.ready);
        p.received_at(&hex("FE DC BA C0 51 00 03 2B 01 00 EF"), now, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent[0], hex("FE DC BA 04 51 00 03 00 2B 01 EF"));
        assert!(p.ready && p.login == Login::Done);
        (p, out, sent[1..].to_vec())
    }

    fn answer(opcode: u8, body: &str) -> Vec<u8> {
        encode(0x04, opcode, &hex(body))
    }

    /// The reads answered as on earbuds with noise control, both settings
    fn ready(now: Instant) -> (Buds, Out) {
        let (mut p, mut out, sent) = logged_in(now);
        assert_eq!(sent, [hex("FE DC BA C4 02 00 05 03 FF FF FF FF EF")]);
        // Model 2717:506D, batteries L 100 % charging, R 100 % charging, case 50 %
        p.received_at(&answer(INFO, "00 03 05 03 27 17 50 6D 04 07 E4 E4 32"), now, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 09 00 05 04 FF FF FF FF EF")]);
        p.received_at(&answer(STATE, "00 04 07 00 01 02 03 04 05 06 03 09 01 00"), now, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F3 00 03 05 00 0B EF")]);
        p.received_at(&answer(GET_CONFIG, "00 05 04 00 0B 01 00"), now, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F3 00 03 06 00 04 EF")]);
        p.received_at(&answer(GET_CONFIG, "00 06 03 00 04 01"), now, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F3 00 03 07 00 2F EF")]);
        p.received_at(&answer(GET_CONFIG, "00 07 03 00 2F 00"), now, &mut out);
        assert!(out.take_sent().is_empty() && p.pending.is_none());
        (p, out)
    }

    #[test]
    fn the_login_as_captured_then_the_reads() {
        let t = Instant::now();
        let (p, out) = ready(t);
        let s = &out.status;
        assert_eq!(p.model, Some(0x506D));
        assert_eq!(s.left, Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(s.case, Some(BudBattery { percent: 50, charging: false }));
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!((s.multipoint, s.low_latency), (Some(true), Some(false)));
    }

    #[test]
    fn a_wrong_login_answer_or_a_refusal_ends_the_session() {
        let t = Instant::now();
        let mut p = Buds::default();
        let mut out = Out::default();
        p.begin(arr(OURS), t, &mut out);
        out.take_sent();
        p.received_at(&hex(&format!("FE DC BA 04 50 00 13 00 01 01 {OUR_ANSWER} EF")), t, &mut out);
        assert!(p.wrong_place() && out.take_sent().is_empty());
        // The earbuds refuse our answer
        let mut p = Buds::default();
        p.begin(arr(OURS), t, &mut out);
        p.received_at(&hex(&format!("FE DC BA 04 50 00 13 00 01 01 {THEIR_ANSWER} EF")), t, &mut out);
        out.take_sent();
        p.received_at(&hex("FE DC BA C0 51 00 03 2B 01 01 EF"), t, &mut out);
        assert!(p.wrong_place());
        assert_eq!(out.take_sent(), [hex("FE DC BA 04 51 00 03 00 2B 01 EF")]);
        assert_eq!(p.deadline(), None);
    }

    #[test]
    fn earbuds_without_a_login_are_read_after_three_challenges() {
        let t = Instant::now();
        let mut p = Buds::default();
        let mut out = Out::default();
        p.begin(arr(OURS), t, &mut out);
        let first = out.take_sent();
        let mut at = t;
        for _ in 1..LOGIN_TRIES {
            at = p.deadline().unwrap();
            p.timer_at(at, &mut out);
            assert_eq!(out.take_sent()[0][9..25], first[0][9..25]);
        }
        p.timer_at(p.deadline().unwrap(), &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 02 00 05 04 FF FF FF FF EF")]);
        assert_eq!(p.login, Login::Skipped);
        // No answer to the info read either: not these earbuds' place
        for _ in 0..READ_TRIES {
            p.timer_at(p.deadline().unwrap(), &mut out);
        }
        assert!(p.wrong_place());
        let _ = at;
    }

    #[test]
    fn the_earbuds_side_of_the_login_may_come_first_or_never() {
        let t = Instant::now();
        // Their challenge before our answer
        let mut p = Buds::default();
        let mut out = Out::default();
        p.begin(arr(OURS), t, &mut out);
        out.take_sent();
        p.received_at(&hex(&format!("FE DC BA C0 50 00 12 2A 01 {THEIRS} EF")), t, &mut out);
        assert_eq!(out.take_sent(), [hex(&format!("FE DC BA 04 50 00 13 00 2A 01 {OUR_ANSWER} EF"))]);
        p.received_at(&hex("FE DC BA C0 51 00 03 2B 01 00 EF"), t, &mut out);
        out.take_sent();
        assert!(!p.ready);
        p.received_at(&hex(&format!("FE DC BA 04 50 00 13 00 01 01 {THEIR_ANSWER} EF")), t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 51 00 03 02 01 00 EF")]);
        assert!(p.ready);
        p.received_at(&hex("FE DC BA 04 51 00 03 00 02 01 EF"), t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 02 00 05 03 FF FF FF FF EF")]);
        // Never: read anyway after the wait
        let mut p = Buds::default();
        p.begin(arr(OURS), t, &mut out);
        p.received_at(&hex(&format!("FE DC BA 04 50 00 13 00 01 01 {THEIR_ANSWER} EF")), t, &mut out);
        p.received_at(&hex("FE DC BA 04 51 00 03 00 02 01 EF"), t, &mut out);
        out.take_sent();
        p.timer_at(t + THEIR_LOGIN, &mut out);
        assert!(p.ready);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 02 00 05 03 FF FF FF FF EF")]);
    }

    #[test]
    fn noise_control_writes_the_setting_then_the_switch_and_reads_back() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        p.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F2 00 06 08 04 00 0B 02 00 EF")]);
        p.received_at(&answer(SET_CONFIG, "00 08"), t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 08 00 04 09 02 04 02 EF")]);
        p.received_at(&answer(SET_INFO, "00 09"), t, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Read back from the state
        p.timer_at(t + READ_BACK, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 09 00 05 0A FF FF FF FF EF")]);
        p.received_at(&answer(STATE, "00 0A 03 09 02 01"), t, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(p.asked.is_none());
        // The earbuds' report shows a change, and is answered
        p.received_at(&hex("FE DC BA C7 F4 00 06 52 04 00 0B 01 02 EF"), t, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(out.take_sent(), [hex("FE DC BA 04 F4 00 02 00 52 EF")]);
        // Cancelling again: with its level last seen
        p.set_noise(NoiseMode::Off, &mut out);
        p.pending = None;
        p.queue.clear();
        p.set_noise(NoiseMode::NoiseCancellation, &mut out);
        let sent = out.take_sent();
        assert_eq!(sent.last().unwrap(), &hex("FE DC BA C4 F2 00 06 0C 04 00 0B 01 02 EF"));
        // A mode not offered
        p.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn a_setting_shows_once_read_back_and_one_not_kept_is_withdrawn() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        p.set_low_latency(true, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F2 00 05 08 03 00 2F 01 EF")]);
        p.received_at(&answer(SET_CONFIG, "00 08"), t, &mut out);
        assert_eq!(out.status.low_latency, Some(false));
        p.timer_at(t + READ_BACK, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F3 00 03 09 00 2F EF")]);
        p.received_at(&answer(GET_CONFIG, "00 09 03 00 2F 01"), t, &mut out);
        assert_eq!(out.status.low_latency, Some(true));
        // Multipoint off, read back on: not a setting of these earbuds
        p.set_multipoint(false, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F2 00 05 0A 03 00 04 00 EF")]);
        p.received_at(&answer(SET_CONFIG, "00 0A"), t, &mut out);
        p.timer_at(t + READ_BACK, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 F3 00 03 0B 00 04 EF")]);
        p.received_at(&answer(GET_CONFIG, "00 0B 03 00 04 01"), t, &mut out);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn earbuds_without_noise_control_or_with_cancelling_only() {
        let t = Instant::now();
        let (mut p, mut out, _) = logged_in(t);
        p.received_at(&answer(INFO, "00 03 05 03 27 17 50 9B"), t, &mut out);
        p.received_at(&answer(STATE, "00 04"), t, &mut out);
        // An unknown setting reads one byte; multipoint not supported
        p.received_at(&answer(GET_CONFIG, "00 05 03 00 0B 00"), t, &mut out);
        p.received_at(&answer(GET_CONFIG, "09 06"), t, &mut out);
        assert!(out.status.noise_modes.is_empty() && out.status.noise.is_none());
        assert_eq!(out.status.multipoint, None);
        p.set_noise(NoiseMode::Off, &mut out);
        assert!(!out.take_sent().iter().any(|f| f[4] == SET_CONFIG));
        // Xiaomi Buds 5
        let (mut p, mut out, _) = logged_in(t);
        p.received_at(&answer(INFO, "00 03 05 03 27 17 50 82"), t, &mut out);
        p.received_at(&answer(STATE, "00 04"), t, &mut out);
        p.received_at(&answer(GET_CONFIG, "00 05 04 00 0B 00 00"), t, &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn battery_reports_are_read_and_answered() {
        let t = Instant::now();
        let (mut p, mut out) = ready(t);
        p.received_at(&hex("FE DC BA C7 0E 00 06 17 04 00 5E 2C FF EF"), t, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA 04 0E 00 02 00 17 EF")]);
        assert_eq!(out.status.left, Some(BudBattery { percent: 94, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 44, charging: false }));
        assert_eq!(out.status.case, None);
        // Read again now and then
        p.timer_at(t + INFO_EVERY, &mut out);
        assert_eq!(out.take_sent(), [hex("FE DC BA C4 02 00 05 08 FF FF FF FF EF")]);
    }

    #[test]
    fn frames_in_pieces_and_with_the_end_byte_inside() {
        let a = hex(&format!("FE DC BA 04 50 00 13 00 01 01 {THEIR_ANSWER} EF"));
        let b = hex("FE DC BA C7 0E 00 06 17 04 00 5E 2C FF EF");
        let mut both = vec![0x11, 0xFE];
        both.extend(&a);
        both.extend(&b);
        for cut in 0..both.len() {
            let mut frames = Frames::default();
            let mut got = frames.feed(&both[..cut]);
            got.extend(frames.feed(&both[cut..]));
            assert_eq!(got.len(), 2, "cut at {cut}");
            assert_eq!(got[0].body.len(), 0x13);
        }
        // Flag bits beyond the app's, a wrong end byte
        assert!(parse_one(&hex("FE DC BA 0C 0E 00 02 00 17 EF")).is_none());
        assert!(parse_one(&hex("FE DC BA 04 0E 00 02 00 17 EE")).is_none());
    }

    #[test]
    fn only_the_listed_frames_may_go_out() {
        // Restart, disconnect, logs, voice, updates, vendor blobs: never
        for op in [0x03, 0x06, 0x0B, 0xC1, 0xC4, 0xD0, 0xE1, 0xE7, 0xF0, 0xFA, 0xFB] {
            for body in ["01", "01 FF FF FF FF", "01 00 0B"] {
                assert!(!permitted(&encode(REQUEST, op, &hex(body))), "{op:#04X}");
            }
        }
        // Other settings: the clock, find the buds, the serial number
        for id in ["00 28", "00 09", "00 27", "00 05", "EE EE"] {
            assert!(!permitted(&hex(&format!("FE DC BA C4 F3 00 03 01 {id} EF"))));
        }
        assert!(!permitted(&hex("FE DC BA C4 F2 00 05 01 03 00 09 01 EF")));
        // A noise mode that is none, ear detection through 0x08, two at once
        assert!(!permitted(&hex("FE DC BA C4 F2 00 06 01 04 00 0B 05 00 EF")));
        assert!(!permitted(&hex("FE DC BA C4 08 00 04 01 02 06 00 EF")));
        assert!(!permitted(&hex("FE DC BA C4 F2 00 09 01 03 00 2F 01 03 00 04 01 EF")));
        // Reads of a part of the info, answers that say anything but done
        assert!(!permitted(&hex("FE DC BA C4 02 00 05 01 00 00 00 01 EF")));
        assert!(!permitted(&hex("FE DC BA 04 0E 00 02 01 17 EF")));
        // Other flags, stray bytes
        assert!(!permitted(&hex("FE DC BA C0 02 00 05 01 FF FF FF FF EF")));
        assert!(!permitted(&hex("00 FE DC BA C4 02 00 05 01 FF FF FF FF EF")));
    }

    /// Every frame sent through a session's whole life
    #[test]
    fn a_whole_session_sends_only_permitted_frames() {
        let t = Instant::now();
        let mut p = Buds::default();
        let mut out = Out::default();
        p.begin(arr(OURS), t, &mut out);
        let mut sent = out.take_sent();
        let (mut p2, mut out2) = ready(t);
        for mode in [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation] {
            p2.set_noise(mode, &mut out2);
        }
        p2.set_multipoint(false, &mut out2);
        p2.set_low_latency(true, &mut out2);
        for report in ["FE DC BA C7 0E 00 06 17 04 00 5E 2C FF EF", "FE DC BA C7 F4 00 06 52 04 00 0B 01 02 EF"] {
            p2.received_at(&hex(report), t, &mut out2);
        }
        let mut at = t;
        for _ in 0..80 {
            at += Duration::from_secs(5);
            p2.timer_at(at, &mut out2);
            p.timer_at(at, &mut out);
        }
        sent.extend(out.take_sent());
        sent.extend(out2.take_sent());
        assert!(sent.len() > 5);
        for f in &sent {
            assert!(permitted(f), "{f:02X?}");
        }
    }

    #[test]
    fn another_apps_traffic_shows_what_the_earbuds_report() {
        let mut p = Buds::default();
        let mut out = Out::default();
        p.observe(&hex("FE DC BA C4 08 00 04 09 02 04 02 EF"), false, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        p.observe(&hex("FE DC BA C7 F4 00 06 52 04 00 0B 02 00 EF"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(out.status.noise_modes.is_empty());
        p.observe(&hex("FE DC BA C7 0E 00 06 17 04 00 5E 2C FF EF"), true, &mut out);
        assert_eq!(out.status.left.map(|b| b.percent), Some(94));
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn batteries() {
        assert_eq!(battery(0xE4), Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(battery(0x32), Some(BudBattery { percent: 50, charging: false }));
        assert_eq!(battery(0xFF), None);
        assert_eq!(battery(0x7F), None);
    }

    mod identification {
        use bt_host::DeviceId;

        use super::super::super::{Claim, XIAOMI, vendor};

        #[test]
        fn by_its_service_over_the_chip_makers_device_id() {
            let v = vendor(XIAOMI).unwrap();
            assert!(v.untested && v.control.is_some());
            let bes = DeviceId { source: 1, vendor: 0x02B0, product: 0 };
            assert_eq!(v.claim(Some(bes), true, false), Claim::ServiceOverDeviceId);
            assert_eq!(v.claim(None, true, false), Claim::ServiceWithoutDeviceId);
            assert_eq!(v.claim(Some(bes), false, false), Claim::Neither);
        }
    }
}

//! vivo TWS 5 Pro earbuds support LE Audio, yet advertise no LE Audio service
//! to a PC: only vivo's own data and Swift Pair (issue #814). Their LE Audio
//! seems to come with game mode, which vivo's app sets over the earbuds' own
//! protocol on their RFCOMM service. With an adapter that has LE Audio, the
//! first connection to such earbuds turns game mode on, then looks whether
//! they advertise LE Audio now, or list it in their GATT services (the look
//! every classic device with LE keys gets, [`crate::le_gatt_check`]).
//! Earbuds that show none get game mode back as it was. Once per earbuds:
//! the record keeps that they were asked. Earbuds whose LE Audio side was
//! saved get game mode on again on a later classic connection when it went
//! off ([`keep_game_on`]).
//!
//! The protocol as vivo-tws documents it (ex1side, MIT,
//! THIRD_PARTY_LICENSES.md). A packet is `FF | version | flags | length |
//! vendor (2 bytes) | command (2 bytes) | payload`, big endian; flags bit 1
//! makes the length 2 bytes, bit 0 adds a checksum byte after the payload.
//! The session starts with GAIA's (vendor 0x000A) command 0x0300, version 4;
//! vivo's commands (vendor 0x001B) are version 3. An answer has the
//! command's top bit set, its payload starts with a status (0: fine). The
//! earbuds may ask for the time (0x8509): answered with century, year,
//! month, day, hour, minute and second.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::{BtHost, LeKeys, LeScanResult};
use ipc::{BudBattery, BudsStatus, EqStatus, NoiseMode};

use crate::le_gatt_check::{self, Outcome};

use super::channel::{Channel, Place, Received};
use super::control::{Control, Out, Protocol};

/// The service of vivo's protocol, named after vivo's company id
pub const OWN_SERVICE: &str = "00000837-d102-11e1-9b23-00025b00a5a5";

/// The service, then the channels vivo's earbuds were seen serving it on
const PLACES: [Place; 3] = [Place::Service(OWN_SERVICE), Place::Channel(11), Place::Channel(13)];

const START: u8 = 0xFF;
const GAIA: u16 = 0x000A;
const VIVO: u16 = 0x001B;
const ANSWER: u16 = 0x8000;
const HANDSHAKE: u16 = 0x0300;
const TIME_ASKED: u16 = 0x8509;
const TIME: u16 = 0x0509;
const GAME_WRITE: u16 = 0x0151;
const GAME_READ: u16 = 0x0251;

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(2500);
/// How long the earbuds' adverts are gathered after game mode changed: the
/// whole time, as their usual advert comes at once and LE Audio may follow
/// (3.1.5-beta.3 stopped at the first advert, 0.2 s after the change,
/// issue #814)
const LOOK_WINDOW: Duration = Duration::from_secs(10);

fn packet(version: u8, vendor: u16, command: u16, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, version, 0, payload.len() as u8];
    p.extend(vendor.to_be_bytes());
    p.extend(command.to_be_bytes());
    p.extend(payload);
    p
}

/// A packet read
#[derive(Debug, PartialEq, Eq)]
struct Packet {
    vendor: u16,
    command: u16,
    payload: Vec<u8>,
}

/// Cuts the bytes received into packets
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
                return out;
            }
            let flags = b[2];
            let (length, header) = if flags & 0x02 != 0 {
                if b.len() < 5 {
                    return out;
                }
                (usize::from(u16::from_be_bytes([b[3], b[4]])), 9)
            } else {
                (usize::from(b[3]), 8)
            };
            if b.len() < header {
                return out;
            }
            // A stray FF: no packet starts there
            let vendor = u16::from_be_bytes([b[header - 4], b[header - 3]]);
            if flags & !0x03 != 0 || (vendor != GAIA && vendor != VIVO) {
                self.buf.remove(0);
                continue;
            }
            let total = header + length + usize::from(flags & 0x01 != 0);
            if b.len() < total {
                return out;
            }
            out.push(Packet {
                vendor,
                command: u16::from_be_bytes([b[header - 2], b[header - 1]]),
                payload: b[header..header + length].to_vec(),
            });
            self.buf.drain(..total);
        }
    }
}

/// The answer to the earbuds' time request
fn time_answer() -> Vec<u8> {
    let now = time::OffsetDateTime::now_local().unwrap_or_else(|_| time::OffsetDateTime::now_utc());
    let year = now.year().clamp(0, 9999) as u16;
    packet(
        3,
        VIVO,
        TIME,
        &[
            (year / 100) as u8,
            (year % 100) as u8,
            u8::from(now.month()),
            now.day(),
            now.hour(),
            now.minute(),
            now.second(),
        ],
    )
}

/// What came of a read
enum Read {
    Value(u8),
    NoAnswer,
    Closed,
}

/// The control channel and what came over it
struct Link<'a> {
    channel: Channel<'a>,
    packets: Packets,
    received: VecDeque<Packet>,
}

impl<'a> Link<'a> {
    /// The channel, once the earbuds answered the handshake
    fn open(host: &'a BtHost, addr: [u8; 6]) -> Option<Link<'a>> {
        let channel = Channel::open(host, addr, "vivo", &PLACES)?;
        let mut link = Link { channel, packets: Packets::default(), received: VecDeque::new() };
        if !link.channel.send(packet(4, GAIA, HANDSHAKE, &[])) {
            return None;
        }
        match link.wait_for(GAIA, HANDSHAKE | ANSWER) {
            Ok(_) => Some(link),
            Err(Read::NoAnswer) => {
                tracing::info!("vivo: the earbuds did not answer the handshake");
                None
            }
            Err(_) => None,
        }
    }

    /// The next packet of `vendor`'s `command`, until the answer timeout
    fn wait_for(&mut self, vendor: u16, command: u16) -> Result<Packet, Read> {
        let deadline = Instant::now() + ANSWER_TIMEOUT;
        loop {
            while let Some(p) = self.received.pop_front() {
                tracing::debug!("vivo: received {:04X}/{:04X} {:02X?}", p.vendor, p.command, p.payload);
                if p.vendor == VIVO && p.command == TIME_ASKED && !self.channel.send(time_answer()) {
                    return Err(Read::Closed);
                }
                if p.vendor == vendor && p.command == command {
                    return Ok(p);
                }
            }
            match self.channel.receive(deadline) {
                Received::Data(data) => self.received.extend(self.packets.feed(&data)),
                Received::Timeout => return Err(Read::NoAnswer),
                Received::Closed => return Err(Read::Closed),
            }
        }
    }

    /// Game mode (1: on) as the earbuds report it
    fn read_game(&mut self) -> Read {
        if !self.channel.send(packet(3, VIVO, GAME_READ, &[])) {
            return Read::Closed;
        }
        match self.wait_for(VIVO, GAME_READ | ANSWER) {
            Ok(p) => match p.payload[..] {
                [0, on, ..] if on <= 1 => Read::Value(on),
                _ => Read::NoAnswer,
            },
            Err(r) => r,
        }
    }

    /// Sets game mode. True when the earbuds took it, also when they ended
    /// the link for it.
    fn write_game(&mut self, on: u8) -> bool {
        if !self.channel.send(packet(3, VIVO, GAME_WRITE, &[on])) {
            tracing::info!("vivo: game mode could not be sent");
            return false;
        }
        match self.wait_for(VIVO, GAME_WRITE | ANSWER) {
            Err(Read::Closed) => return true,
            Ok(p) if p.payload.first().is_some_and(|&s| s != 0) => {
                tracing::info!("vivo: the earbuds refused game mode {on} (status {})", p.payload[0]);
                return false;
            }
            _ => {}
        }
        match self.read_game() {
            Read::Value(v) if v != on => {
                tracing::warn!("vivo: the earbuds did not take game mode {on} (they report {v})");
                false
            }
            Read::Closed => true,
            _ => {
                tracing::info!("vivo: game mode set to {on}");
                true
            }
        }
    }
}

/// Where the earbuds showed LE Audio
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Found {
    /// In what they advertise: their LE Audio entry shows on the next scan
    Advertised,
    /// In their GATT services only
    Services,
}

/// What came of looking for the earbuds' LE Audio
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Looked {
    pub found: Option<Found>,
    /// The earbuds ended the link: a new connection is due
    pub link_closed: bool,
    /// Game mode is to be set back off on that new connection
    /// ([`set_game_off`])
    pub set_back: bool,
    /// What the look at their services came to, when it was made (with LE
    /// keys only)
    pub checked: Option<Outcome>,
}

/// Turns game mode on in the connected earbuds and looks whether they show
/// LE Audio then. Game mode is set back off when it was off and showed
/// nothing. `keys`: their LE keys, for a look at their services. None: the
/// earbuds do not speak the protocol or report no game mode (nothing
/// written).
pub fn look_for_le_audio(
    host: &BtHost,
    addr: [u8; 6],
    keys: Option<&LeKeys>,
    stopped: &dyn Fn() -> bool,
) -> Option<Looked> {
    let mut link = Link::open(host, addr)?;
    let before = match link.read_game() {
        Read::Value(v) => v,
        Read::NoAnswer => {
            tracing::info!("vivo: these earbuds report no game mode");
            return None;
        }
        Read::Closed => return None,
    };
    tracing::info!("vivo: game mode is {before}");
    if before == 0 && !link.write_game(1) {
        return None;
    }
    let mut link_closed = link.channel.closed();
    drop(link);
    let (found, checked) = look_over_le(host, addr, keys, stopped);
    let mut set_back = false;
    match found {
        Some(f) => tracing::info!("vivo: LE Audio found with game mode on ({f:?})"),
        None if before == 0 => {
            tracing::info!("vivo: no LE Audio with game mode on either, setting it back off");
            // Gone with the link: set back on the new connection
            if link_closed {
                set_back = true;
            } else {
                match set_game_off(host, addr) {
                    Some(closed) => link_closed = closed,
                    None => (set_back, link_closed) = (true, true),
                }
            }
        }
        None => tracing::info!("vivo: no LE Audio, game mode stays on as it was"),
    }
    Some(Looked { found, link_closed, set_back, checked })
}

/// Turns game mode on in the connected earbuds when it is off: earbuds whose
/// LE Audio side was found with game mode on lose it with game mode off
/// (issue #947: their LE Audio side failed until BlueCaster was installed
/// again). Whether they ended the link for it. None: no channel to them, or
/// no game mode reported.
pub fn keep_game_on(host: &BtHost, addr: [u8; 6]) -> Option<bool> {
    let mut link = Link::open(host, addr)?;
    match link.read_game() {
        Read::Value(1) => {
            tracing::info!("vivo: game mode is on, for their LE Audio side");
            Some(false)
        }
        Read::Value(_) => {
            tracing::info!("vivo: game mode is off, turning it on for their LE Audio side");
            link.write_game(1);
            Some(link.channel.closed())
        }
        Read::NoAnswer => {
            tracing::info!("vivo: these earbuds report no game mode");
            None
        }
        Read::Closed => None,
    }
}

/// Sets game mode off in the connected earbuds: whether they ended the link
/// for it. None: no channel to them.
pub fn set_game_off(host: &BtHost, addr: [u8; 6]) -> Option<bool> {
    let mut link = Link::open(host, addr)?;
    link.write_game(0);
    Some(link.channel.closed())
}

/// Whether the earbuds advertise LE Audio, else whether their GATT services
/// list it; with what the look at their services came to (with LE keys
/// only: never a pairing)
fn look_over_le(
    host: &BtHost,
    addr: [u8; 6],
    keys: Option<&LeKeys>,
    stopped: &dyn Fn() -> bool,
) -> (Option<Found>, Option<Outcome>) {
    let seen: Vec<LeScanResult> = host.le_scan(LOOK_WINDOW).into_iter().filter(|r| is_theirs(r, addr)).collect();
    if seen.is_empty() {
        // Nothing to connect to either
        tracing::info!("vivo: the earbuds were not seen over LE");
        return (None, keys.map(|_| Outcome::Failed));
    }
    let advertised = seen.iter().any(|r| r.le_audio && !r.appearance_only);
    if !advertised {
        let mut uuids: Vec<u16> = seen.iter().flat_map(|r| r.uuids16.iter().copied()).collect();
        uuids.sort_unstable();
        uuids.dedup();
        tracing::info!("vivo: no LE Audio advertised in {} s (UUIDs {uuids:04X?})", LOOK_WINDOW.as_secs());
    }
    let Some(keys) = keys else {
        tracing::info!("vivo: no LE keys from their pairing, their services are not looked at");
        return (advertised.then_some(Found::Advertised), None);
    };
    // Their adverts take turns between connectable and not: else the look
    // finds a connectable one again
    let at = seen.iter().find(|r| r.connectable).map(|r| r.addr);
    let checked = le_gatt_check::look(host, keys, at, stopped);
    let found = match checked {
        Outcome::LeAudio if !advertised => Some(Found::Services),
        _ if advertised => Some(Found::Advertised),
        _ => None,
    };
    (found, Some(checked))
}

/// An advertiser that is these earbuds: their address, or a private one
/// that resolves to it
fn is_theirs(r: &LeScanResult, addr: [u8; 6]) -> bool {
    r.addr.addr == addr || r.identity.is_some_and(|i| i.addr == addr)
}

/// vivo's earbuds' batteries, noise control and equalizer presets while a
/// stream runs ([`super::control`]), at the places game mode uses. The
/// session starts once the stream runs, after the game mode and LE Audio
/// steps above closed their channel: it never sends their frames.
///
/// After the handshake it reads the model the earbuds report (their project
/// code). Noise control is offered only on models whose noise payload is
/// known ([`NOISE_MODELS`]): its read comes first, and a write sends the
/// payload read back with only the mode byte changed, as the earbuds may
/// carry levels after it. The earbuds may ack a mode while the last one is
/// still switching and drop it, so the mode is read back and written again
/// a few times when it did not change. The presets offered are the four
/// every model has. Only reads, the time answer and these two writes ever
/// go out: never the find tone, multipoint, codec, gesture or any other
/// command.
///
/// Not tried with real earbuds yet: developer mode only
/// ([`super::Vendor::control_untested`]).
pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Buds::new()) };

const BATTERY_READ: u16 = 0x0207;
const MODEL_READ: u16 = 0x021B;
const NOISE_READ: u16 = 0x0230;
const NOISE_WRITE: u16 = 0x0130;
const EQ_READ: u16 = 0x0218;
const EQ_WRITE: u16 = 0x0118;

/// Project codes (the start of the model read) of the models whose noise
/// payload is known: TWS 4, TWS Air3 Pro, TWS 5 and TWS 5 Hi-Fi
const NOISE_MODELS: [&str; 3] = ["DPD2327", "DPD2431", "DPD2523"];

// The mode byte of the noise payload
const NC: u8 = 0x00;
const OFF: u8 = 0x01;
const TRANSPARENCY: u8 = 0x02;

/// The presets every model has, by id
const PRESETS: [&str; 4] = ["Standard", "Clear Vocals", "Super Bass", "Bright Treble"];

/// Between requests
const REQUEST_GAP: Duration = Duration::from_millis(200);
/// Handshakes sent before nothing of vivo's counts as at this place
const HANDSHAKE_TRIES: u8 = 2;
/// Reads gone unanswered in a row before the setting counts as missing
const MISSES: u8 = 2;
/// From a write taken to its read-backs
const READ_BACKS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(3)];
/// Noise writes of one mode, when the read-back shows another
const NOISE_WRITES: u8 = 3;
/// Between reads of the mode, batteries and preset
const POLL: Duration = Duration::from_secs(20);

/// A request: version, vendor, command, payload
type Request = (u8, u16, u16, Vec<u8>);

/// The mode the first byte of a noise payload stands for
fn noise_mode(byte: u8) -> Option<NoiseMode> {
    match byte {
        NC => Some(NoiseMode::NoiseCancellation),
        OFF => Some(NoiseMode::Off),
        TRANSPARENCY => Some(NoiseMode::Transparency),
        _ => None,
    }
}

fn noise_byte(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::NoiseCancellation => Some(NC),
        NoiseMode::Off => Some(OFF),
        NoiseMode::Transparency => Some(TRANSPARENCY),
        NoiseMode::Adaptive => None,
    }
}

/// The project code in a model read's answer: status 0, its length, the
/// code (then the chip's, not used)
fn read_model(payload: &[u8]) -> Option<String> {
    let [0, n, rest @ ..] = payload else { return None };
    let code = rest.get(..usize::from(*n))?;
    (!code.is_empty() && code.iter().all(|b| b.is_ascii_alphanumeric())).then(|| String::from_utf8_lossy(code).into())
}

/// Whether a model's noise payload is known
fn noise_known(model: &str) -> bool {
    NOISE_MODELS.iter().any(|m| model.starts_with(m))
}

/// One bud's or the case's battery: above 100, not known
fn battery(percent: u8, charging: bool) -> Option<BudBattery> {
    (percent <= 100).then_some(BudBattery { percent, charging })
}

/// Left, right and case from a battery read's answer (status 0, left,
/// right, case, then their charging bits)
fn read_batteries(payload: &[u8], status: &mut BudsStatus) -> bool {
    let [0, left, right, case, rest @ ..] = payload else { return false };
    let bits = rest.first().copied().unwrap_or(0);
    status.left = battery(*left, bits & 1 != 0);
    status.right = battery(*right, bits & 2 != 0);
    status.case = battery(*case, bits & 4 != 0);
    true
}

/// The preset in force from a read's answer (status 0, the id); Some(None):
/// another preset than those offered
fn read_preset(payload: &[u8]) -> Option<Option<u32>> {
    match payload {
        [0, id, ..] => Some((usize::from(*id) < PRESETS.len()).then_some(u32::from(*id))),
        _ => None,
    }
}

fn eq_status(preset: Option<u32>) -> EqStatus {
    EqStatus { presets: PRESETS.map(str::to_owned).to_vec(), preset, ..EqStatus::default() }
}

/// A request waiting for its answer
struct Waiting {
    vendor: u16,
    command: u16,
    until: Instant,
}

/// The session's state ([`CONTROL`])
struct Buds {
    packets: Packets,
    /// The earbuds' side of another app's channel
    buds_packets: Packets,
    queue: VecDeque<Request>,
    waiting: Option<Waiting>,
    next_send: Instant,
    handshakes: u8,
    /// Something of vivo's protocol came on the channel
    heard: bool,
    /// The handshake went unanswered and nothing else came: not vivo's place
    silent: bool,
    /// The handshake was answered
    open: bool,
    model_misses: u8,
    /// The noise payload is known for the model: noise control is read
    noise: bool,
    /// The version the noise read is answered to (3, else 4)
    noise_version: u8,
    noise_misses: u8,
    /// The noise payload last read, after its status
    noise_payload: Vec<u8>,
    batteries: bool,
    battery_misses: u8,
    /// The presets are offered (their read was answered)
    presets: bool,
    /// The mode asked for, and how often it was written
    wanted: Option<(NoiseMode, u8)>,
    read_back: Vec<Instant>,
    eq_read_back: Vec<Instant>,
    poll: Option<Instant>,
}

impl Buds {
    fn new() -> Buds {
        Buds {
            packets: Packets::default(),
            buds_packets: Packets::default(),
            queue: VecDeque::new(),
            waiting: None,
            next_send: Instant::now(),
            handshakes: 0,
            heard: false,
            silent: false,
            open: false,
            model_misses: 0,
            noise: false,
            noise_version: 3,
            noise_misses: 0,
            noise_payload: Vec::new(),
            batteries: true,
            battery_misses: 0,
            presets: false,
            wanted: None,
            read_back: Vec::new(),
            eq_read_back: Vec::new(),
            poll: None,
        }
    }

    fn ask(&mut self, request: Request) {
        if !self.queue.contains(&request) {
            self.queue.push_back(request);
        }
    }

    fn noise_read(&self) -> Request {
        // The longer form asks with a payload of its own
        let payload = if self.noise_version == 3 { Vec::new() } else { vec![0] };
        (self.noise_version, VIVO, NOISE_READ, payload)
    }

    fn start(&mut self, now: Instant) {
        self.next_send = now;
        self.ask((4, GAIA, HANDSHAKE, Vec::new()));
    }

    /// The reads of a poll
    fn ask_reads(&mut self) {
        if self.noise {
            self.ask(self.noise_read());
        }
        if self.batteries {
            self.ask((4, VIVO, BATTERY_READ, Vec::new()));
        }
        if self.presets {
            self.ask((3, VIVO, EQ_READ, Vec::new()));
        }
    }

    fn send_due(&mut self, now: Instant, sent: &mut Vec<Vec<u8>>) {
        if self.waiting.is_some() || now < self.next_send {
            return;
        }
        let Some((version, vendor, command, payload)) = self.queue.pop_front() else { return };
        sent.push(packet(version, vendor, command, &payload));
        self.waiting = Some(Waiting { vendor, command: command | ANSWER, until: now + ANSWER_TIMEOUT });
    }

    fn deadline(&self) -> Option<Instant> {
        let send = match &self.waiting {
            Some(w) => Some(w.until),
            None => (!self.queue.is_empty()).then_some(self.next_send),
        };
        [send, self.poll].into_iter().flatten().chain(self.read_back.iter().chain(&self.eq_read_back).copied()).min()
    }

    fn timer(&mut self, now: Instant, status: &mut BudsStatus, sent: &mut Vec<Vec<u8>>) {
        if let Some(w) = self.waiting.take_if(|w| w.until <= now) {
            self.next_send = now;
            self.missed(w.command & !ANSWER, now, status);
        }
        if due(&mut self.read_back, now) && self.noise {
            self.ask(self.noise_read());
            // The last read-back's answer may still show another mode: written
            // again then ([`Buds::noise_shown`])
        }
        if due(&mut self.eq_read_back, now) {
            self.ask((3, VIVO, EQ_READ, Vec::new()));
        }
        if self.poll.is_some_and(|t| t <= now) {
            self.poll = Some(now + POLL);
            if self.queue.is_empty() {
                self.ask_reads();
            }
        }
        self.send_due(now, sent);
    }

    /// A request went unanswered
    fn missed(&mut self, command: u16, now: Instant, status: &mut BudsStatus) {
        tracing::info!("vivo: no answer to {command:04X}");
        match command {
            HANDSHAKE => {
                self.handshakes += 1;
                if self.handshakes < HANDSHAKE_TRIES {
                    self.ask((4, GAIA, HANDSHAKE, Vec::new()));
                } else {
                    tracing::info!("vivo: the earbuds did not answer the handshake here");
                    self.queue.clear();
                    self.silent = !self.heard;
                }
            }
            MODEL_READ => {
                self.model_misses += 1;
                if self.model_misses < MISSES {
                    self.queue.push_front((3, VIVO, MODEL_READ, Vec::new()));
                } else {
                    tracing::info!("vivo: model not read, no noise control");
                }
            }
            // The other version, once, before noise control is given up
            NOISE_READ if status.noise_modes.is_empty() => {
                self.noise_misses += 1;
                if self.noise_misses == 1 {
                    self.noise_version = 4;
                    self.queue.push_front(self.noise_read());
                } else {
                    tracing::info!("vivo: the noise mode does not read, no noise control");
                    self.noise = false;
                }
            }
            BATTERY_READ if status.left.is_none() && status.right.is_none() => {
                self.battery_misses += 1;
                if self.battery_misses >= MISSES {
                    self.batteries = false;
                }
            }
            // Many firmwares never answer a write: read back all the same
            NOISE_WRITE => self.read_back = read_backs(now),
            EQ_WRITE => self.eq_read_back = read_backs(now),
            _ => {}
        }
    }

    fn received(&mut self, data: &[u8], now: Instant, status: &mut BudsStatus, sent: &mut Vec<Vec<u8>>) {
        for p in self.packets.feed(data) {
            self.heard = true;
            if p.vendor == VIVO && p.command == TIME_ASKED {
                sent.push(time_answer());
                continue;
            }
            let answered = self.waiting.as_ref().is_some_and(|w| w.vendor == p.vendor && w.command == p.command);
            if answered {
                self.waiting = None;
                self.next_send = now + REQUEST_GAP;
            }
            self.packet(p, answered, now, status);
        }
        self.send_due(now, sent);
    }

    /// A packet from the earbuds: the answer to the request in flight, or a
    /// report of theirs (a change made on them shows the same way)
    fn packet(&mut self, p: Packet, answered: bool, now: Instant, status: &mut BudsStatus) {
        match (p.vendor, p.command & !ANSWER) {
            (GAIA, HANDSHAKE) if answered && !self.open => {
                self.open = true;
                self.ask((3, VIVO, MODEL_READ, Vec::new()));
                self.ask((4, VIVO, BATTERY_READ, Vec::new()));
                self.ask((3, VIVO, EQ_READ, Vec::new()));
                self.poll = Some(now + POLL);
            }
            (VIVO, MODEL_READ) if answered => match read_model(&p.payload) {
                Some(model) if noise_known(&model) => {
                    tracing::info!("vivo: model {model}, noise control");
                    self.noise = true;
                    self.queue.push_front(self.noise_read());
                }
                Some(model) => tracing::info!("vivo: model {model}, its noise payload is not known: no noise control"),
                None => tracing::info!("vivo: model not read, no noise control"),
            },
            (VIVO, NOISE_READ) if self.noise => self.noise_shown(&p.payload, status),
            (VIVO, NOISE_WRITE) if answered => match p.payload.first() {
                Some(0) | None => self.read_back = read_backs(now),
                Some(s) => {
                    tracing::info!("vivo: noise mode refused (status {s})");
                    self.wanted = None;
                }
            },
            (VIVO, BATTERY_READ) => {
                if read_batteries(&p.payload, status) {
                    self.battery_misses = 0;
                }
            }
            (VIVO, EQ_READ) => match read_preset(&p.payload) {
                Some(preset) if self.presets || answered => {
                    if !self.presets {
                        tracing::info!("vivo: equalizer presets");
                    }
                    self.presets = true;
                    if status.eq.as_ref().is_none_or(|e| e.preset != preset) {
                        tracing::info!("vivo: equalizer preset {preset:?}");
                    }
                    status.eq = Some(eq_status(preset));
                }
                _ => {}
            },
            (VIVO, EQ_WRITE) if answered => match p.payload.first() {
                Some(0) | None => self.eq_read_back = read_backs(now),
                Some(s) => tracing::info!("vivo: equalizer preset refused (status {s})"),
            },
            _ => {}
        }
    }

    /// A noise read's answer or report: the mode shown, the payload kept
    /// for the next write, and the mode asked for written again while the
    /// last read-back still shows another one
    fn noise_shown(&mut self, payload: &[u8], status: &mut BudsStatus) {
        let [0, data @ ..] = payload else { return };
        let Some(&byte) = data.first() else { return };
        self.noise_misses = 0;
        self.noise_payload = data.to_vec();
        if status.noise_modes.is_empty() {
            status.noise_modes = vec![NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation];
        }
        let mode = noise_mode(byte);
        if status.noise != mode {
            tracing::info!("vivo: noise mode {mode:?}");
        }
        status.noise = mode;
        match self.wanted {
            Some((want, _)) if mode == Some(want) => self.wanted = None,
            Some((want, writes)) if self.read_back.is_empty() && self.waiting.is_none() => {
                if writes < NOISE_WRITES {
                    tracing::info!("vivo: {want:?} not in force yet, asking again");
                    self.write_noise(want, writes + 1);
                } else {
                    tracing::info!("vivo: the earbuds did not take {want:?}");
                    self.wanted = None;
                }
            }
            _ => {}
        }
    }

    fn write_noise(&mut self, mode: NoiseMode, writes: u8) {
        let (Some(byte), false) = (noise_byte(mode), self.noise_payload.is_empty()) else { return };
        let mut payload = self.noise_payload.clone();
        payload[0] = byte;
        self.queue.retain(|r| r.2 != NOISE_WRITE);
        self.queue.push_back((self.noise_version, VIVO, NOISE_WRITE, payload));
        self.wanted = Some((mode, writes));
        self.read_back.clear();
    }

    fn set_noise(&mut self, mode: NoiseMode, now: Instant, status: &BudsStatus, sent: &mut Vec<Vec<u8>>) {
        if !self.noise || !status.noise_modes.contains(&mode) {
            return;
        }
        self.write_noise(mode, 1);
        self.send_due(now, sent);
    }

    fn set_eq_preset(&mut self, preset: usize, now: Instant, sent: &mut Vec<Vec<u8>>) {
        let Some(id) = u8::try_from(preset).ok().filter(|&id| usize::from(id) < PRESETS.len()) else { return };
        if !self.presets {
            return;
        }
        self.queue.retain(|r| r.2 != EQ_WRITE);
        self.queue.push_back((3, VIVO, EQ_WRITE, vec![id]));
        self.send_due(now, sent);
    }

    /// Another app's traffic: the earbuds' answers and reports show the mode,
    /// the batteries and the preset. Nothing is sent.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, status: &mut BudsStatus) {
        if !from_earbuds {
            return;
        }
        for p in self.buds_packets.feed(data) {
            match (p.vendor, p.command) {
                (VIVO, c) if c == NOISE_READ | ANSWER => {
                    if let [0, byte, ..] = p.payload[..]
                        && let Some(mode) = noise_mode(byte)
                    {
                        if status.noise != Some(mode) {
                            tracing::info!("vivo: another app reads noise mode {mode:?}");
                        }
                        status.noise = Some(mode);
                    }
                }
                (VIVO, c) if c == BATTERY_READ | ANSWER => {
                    read_batteries(&p.payload, status);
                }
                (VIVO, c) if c == EQ_READ | ANSWER => {
                    if let Some(preset) = read_preset(&p.payload) {
                        status.eq = Some(eq_status(preset));
                    }
                }
                _ => {}
            }
        }
    }
}

/// The read-backs of a write taken at `now`
fn read_backs(now: Instant) -> Vec<Instant> {
    READ_BACKS.iter().map(|&d| now + d).collect()
}

/// Takes the read-backs due; whether one was
fn due(read_backs: &mut Vec<Instant>, now: Instant) -> bool {
    let before = read_backs.len();
    read_backs.retain(|&t| t > now);
    read_backs.len() < before
}

fn send_all(sent: Vec<Vec<u8>>, out: &mut Out) {
    for frame in sent {
        out.send(frame);
    }
}

impl Protocol for Buds {
    fn name(&self) -> &'static str {
        "vivo"
    }

    fn start(&mut self, _out: &mut Out) {
        Buds::start(self, Instant::now());
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let mut sent = Vec::new();
        Buds::received(self, data, Instant::now(), &mut out.status, &mut sent);
        send_all(sent, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let mut sent = Vec::new();
        Buds::set_noise(self, mode, Instant::now(), &out.status, &mut sent);
        send_all(sent, out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let mut sent = Vec::new();
        Buds::set_eq_preset(self, preset, Instant::now(), &mut sent);
        send_all(sent, out);
    }

    fn deadline(&self) -> Option<Instant> {
        Buds::deadline(self)
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        let mut sent = Vec::new();
        Buds::timer(self, now, &mut out.status, &mut sent);
        send_all(sent, out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        Buds::observe(self, data, from_earbuds, &mut out.status);
    }

    /// The handshake went unanswered, and nothing else of vivo's came
    fn wrong_place(&self) -> bool {
        self.silent
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bt_host::LeAddr;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn packets_as_vivo_tws_sends_them() {
        assert_eq!(packet(4, GAIA, HANDSHAKE, &[]), hex("FF040000000A0300"));
        assert_eq!(packet(3, VIVO, GAME_WRITE, &[1]), hex("FF030001001B015101"));
        assert_eq!(packet(3, VIVO, GAME_READ, &[]), hex("FF030000001B0251"));
    }

    #[test]
    fn packets_are_cut_from_the_stream() {
        let mut p = Packets::default();
        // Split across two reads, with noise before it
        assert!(p.feed(&hex("0102FF030002001B82")).is_empty());
        let got = p.feed(&hex("510001FF040000000A8300"));
        assert_eq!(
            got,
            vec![
                Packet { vendor: VIVO, command: 0x8251, payload: vec![0, 1] },
                Packet { vendor: GAIA, command: 0x8300, payload: vec![] },
            ]
        );
    }

    #[test]
    fn a_stray_ff_does_not_hide_a_packet() {
        let mut p = Packets::default();
        // Flags no packet has, then a vendor none of these
        let got = p.feed(&hex("FF30FF03FF0201AA0000FF030002001B82510001"));
        assert_eq!(got, vec![Packet { vendor: VIVO, command: 0x8251, payload: vec![0, 1] }]);
        assert!(p.buf.is_empty());
    }

    #[test]
    fn long_lengths_and_checksums() {
        let mut p = Packets::default();
        // Flags 03: a 2-byte length and a checksum byte after the payload
        let got = p.feed(&hex("FF0303000200 1B8251 0000 AB".replace(' ', "").as_str()));
        assert_eq!(got, vec![Packet { vendor: VIVO, command: 0x8251, payload: vec![0, 0] }]);
        assert!(p.buf.is_empty());
    }

    #[test]
    fn the_time_answer_is_a_vivo_packet() {
        let a = time_answer();
        assert_eq!(&a[..8], &hex("FF030007001B0509")[..]);
        assert_eq!(a.len(), 15);
    }

    /// What earbuds answer, by command and payload sent (None: no answer)
    type Earbuds<'a> = dyn Fn(u16, &[u8]) -> Option<Vec<u8>> + 'a;

    /// A TWS 4 reporting `model`: ANC with adaptive level, standard
    /// transparency; 83 / 82 / 95 %; preset Super Bass
    fn tws4(model: &'static str) -> impl Fn(u16, &[u8]) -> Option<Vec<u8>> {
        move |command, _| match command {
            HANDSHAKE => Some(vec![0, 3, 3, 1]),
            MODEL_READ => {
                let mut p = vec![0, model.len() as u8];
                p.extend(model.as_bytes());
                p.extend([7]);
                p.extend(b"QCC3081");
                Some(p)
            }
            NOISE_READ => Some(vec![0, NC, 3, 1]),
            BATTERY_READ => Some(vec![0, 0x53, 0x52, 0x5F, 0]),
            EQ_READ => Some(vec![0, 2]),
            NOISE_WRITE | EQ_WRITE => Some(vec![0]),
            _ => None,
        }
    }

    /// The vendor, command and payload of a frame sent
    fn request(frame: &[u8]) -> (u16, u16, Vec<u8>) {
        let p = Packets::default().feed(frame).remove(0);
        (p.vendor, p.command, p.payload)
    }

    /// Runs until nothing more is asked, each request answered as
    /// `earbuds` says. The frames sent.
    fn run(b: &mut Buds, s: &mut BudsStatus, t: &mut Instant, earbuds: &Earbuds<'_>) -> Vec<Vec<u8>> {
        let mut frames = Vec::new();
        for _ in 0..48 {
            let mut sent = Vec::new();
            *t = (*t + REQUEST_GAP).max(b.next_send);
            b.timer(*t, s, &mut sent);
            let Some(frame) = sent.last().cloned() else { break };
            frames.extend(sent);
            let (vendor, command, payload) = request(&frame);
            match earbuds(command, &payload) {
                Some(answer) => {
                    let mut more = Vec::new();
                    b.received(&packet(3, vendor, command | ANSWER, &answer), *t, s, &mut more);
                    frames.extend(more);
                }
                None => *t += ANSWER_TIMEOUT,
            }
        }
        frames
    }

    fn commands(frames: &[Vec<u8>]) -> Vec<u16> {
        frames.iter().map(|f| request(f).1).collect()
    }

    fn started(earbuds: &Earbuds<'_>) -> (Buds, BudsStatus, Instant) {
        let mut b = Buds::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        b.start(t);
        run(&mut b, &mut s, &mut t, earbuds);
        (b, s, t)
    }

    #[test]
    fn control_frames_as_the_earbuds_expect_them() {
        assert_eq!(packet(4, VIVO, BATTERY_READ, &[]), hex("FF040000001B0207"));
        assert_eq!(packet(3, VIVO, NOISE_READ, &[]), hex("FF030000001B0230"));
        assert_eq!(packet(4, VIVO, NOISE_READ, &[0]), hex("FF040001001B023000"));
        assert_eq!(packet(3, VIVO, MODEL_READ, &[]), hex("FF030000001B021B"));
        assert_eq!(packet(3, VIVO, EQ_READ, &[]), hex("FF030000001B0218"));
        assert_eq!(packet(3, VIVO, EQ_WRITE, &[2]), hex("FF030001001B011802"));
        assert_eq!(packet(3, VIVO, NOISE_WRITE, &[OFF, 3, 1]), hex("FF030003001B0130010301"));
    }

    #[test]
    fn reads_of_batteries_model_and_preset() {
        let mut s = BudsStatus::default();
        let got = Packets::default().feed(&hex("FF030005001B82070053525F00"));
        assert!(read_batteries(&got[0].payload, &mut s));
        assert_eq!(s.left, Some(BudBattery { percent: 83, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 82, charging: false }));
        assert_eq!(s.case, Some(BudBattery { percent: 95, charging: false }));
        // The case not known; the right bud and the case charging
        assert!(read_batteries(&hex("00645FFF06"), &mut s));
        assert_eq!(s.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 95, charging: true }));
        assert_eq!(s.case, None);
        // Without the charging bits; refused, short
        assert!(read_batteries(&[0, 10, 20, 30], &mut s));
        assert_eq!(s.right, Some(BudBattery { percent: 20, charging: false }));
        assert!(!read_batteries(&[1, 10, 20, 30, 0], &mut s));
        assert!(!read_batteries(&[0, 10, 20], &mut s));
        // The model's project code, the chip's after it
        let mut model = vec![0, 8];
        model.extend(b"DPD2327A\x07QCC3081");
        assert_eq!(read_model(&model).as_deref(), Some("DPD2327A"));
        assert!(noise_known("DPD2327A") && noise_known("DPD2523A") && noise_known("DPD2431A"));
        assert!(!noise_known("DPD2543A") && !noise_known("DPD2430") && !noise_known(""));
        for bad in [&b"\x00\x08DPD"[..], b"\x01\x03ABC", b"\x00\x00", b"\x00\x03A\xFFB", b"\x00"] {
            assert_eq!(read_model(bad), None, "{bad:02X?}");
        }
        // Presets: an id past the four, a bare ack
        assert_eq!(read_preset(&[0, 2]), Some(Some(2)));
        assert_eq!(read_preset(&[0, 0x0B]), Some(None));
        assert_eq!(read_preset(&[0]), None);
        assert_eq!(read_preset(&[1, 2]), None);
    }

    #[test]
    fn a_run_reads_then_offers_noise_control_on_a_known_model() {
        let earbuds = tws4("DPD2327A");
        let mut b = Buds::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        b.start(t);
        let frames = run(&mut b, &mut s, &mut t, &earbuds);
        assert_eq!(commands(&frames), [HANDSHAKE, MODEL_READ, NOISE_READ, BATTERY_READ, EQ_READ]);
        assert_eq!(frames[0], hex("FF040000000A0300"));
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation]);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        assert_eq!(s.left, Some(BudBattery { percent: 83, charging: false }));
        assert_eq!(s.eq.as_ref().unwrap().presets, ["Standard", "Clear Vocals", "Super Bass", "Bright Treble"]);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(2));
        // Off: the payload read, its mode byte only changed
        let mut sent = Vec::new();
        b.set_noise(NoiseMode::Off, t, &s, &mut sent);
        assert_eq!(sent, [hex("FF030003001B0130010301")]);
        // Taken, shown once read back
        b.received(&packet(3, VIVO, NOISE_WRITE | ANSWER, &[0, OFF, 3, 1]), t, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        t += READ_BACKS[0];
        let off = |command: u16, p: &[u8]| match command {
            NOISE_READ => Some(vec![0, OFF, 3, 1]),
            other => earbuds(other, p),
        };
        assert_eq!(commands(&run(&mut b, &mut s, &mut t, &off)), [NOISE_READ]);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        t += READ_BACKS[1];
        run(&mut b, &mut s, &mut t, &off);
        assert!(b.wanted.is_none());
        // A preset: its id, read back
        let mut sent = Vec::new();
        b.set_eq_preset(1, t, &mut sent);
        assert_eq!(sent, [hex("FF030001001B011801")]);
        // Not one of the four: nothing
        let mut sent = Vec::new();
        b.set_eq_preset(4, t, &mut sent);
        b.set_noise(NoiseMode::Adaptive, t, &s, &mut sent);
        assert!(sent.is_empty());
    }

    #[test]
    fn the_payload_is_sent_back_as_long_as_it_came() {
        // Air3 Pro: no level choice, other bytes after the mode
        for (answer, off) in [
            (vec![0, TRANSPARENCY, 4, 0], hex("FF030003001B0130010400")),
            (vec![0, NC, 3, 1, 9, 9, 9, 9], hex("FF030007001B013001030109090909")),
        ] {
            let earbuds = |command: u16, p: &[u8]| match command {
                NOISE_READ => Some(answer.clone()),
                other => tws4("DPD2431A")(other, p),
            };
            let (mut b, s, t) = started(&earbuds);
            let mut sent = Vec::new();
            b.set_noise(NoiseMode::Off, t, &s, &mut sent);
            assert_eq!(sent, [off]);
        }
    }

    #[test]
    fn no_noise_control_on_a_model_whose_payload_is_not_known() {
        // A project code not listed (as a model newer than these), none
        // read, a model read not answered
        let unread = |command: u16, p: &[u8]| (command != MODEL_READ).then(|| tws4("X")(command, p)).flatten();
        for earbuds in [&tws4("DPD2601A") as &Earbuds<'_>, &tws4("1"), &unread] {
            let mut b = Buds::new();
            let mut s = BudsStatus::default();
            let mut t = Instant::now();
            b.start(t);
            let frames = run(&mut b, &mut s, &mut t, earbuds);
            assert!(!commands(&frames).contains(&NOISE_READ));
            assert!(s.noise_modes.is_empty() && s.noise.is_none());
            assert!(s.left.is_some() && s.eq.is_some());
            let mut sent = Vec::new();
            b.set_noise(NoiseMode::Off, t, &s, &mut sent);
            assert!(sent.is_empty());
            // Their own report of the mode shows nothing either
            b.received(&packet(3, VIVO, NOISE_READ | ANSWER, &[0, OFF, 3, 1]), t, &mut s, &mut sent);
            assert!(s.noise.is_none() && sent.is_empty());
        }
        // Read twice, then given up
        let mut b = Buds::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        b.start(t);
        let frames = run(&mut b, &mut s, &mut t, &unread);
        assert_eq!(commands(&frames).iter().filter(|&&c| c == MODEL_READ).count(), 2);
    }

    #[test]
    fn the_longer_noise_read_when_the_short_one_goes_unanswered() {
        let earbuds = |command: u16, p: &[u8]| match command {
            NOISE_READ if p.is_empty() => None,
            other => tws4("DPD2523A")(other, p),
        };
        let mut b = Buds::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        b.start(t);
        let frames = run(&mut b, &mut s, &mut t, &earbuds);
        let reads: Vec<&Vec<u8>> = frames.iter().filter(|f| request(f).1 == NOISE_READ).collect();
        assert_eq!(reads, [&hex("FF030000001B0230"), &hex("FF040001001B023000")]);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        // Written in the version read
        let mut sent = Vec::new();
        b.set_noise(NoiseMode::Transparency, t, &s, &mut sent);
        assert_eq!(sent, [hex("FF040003001B0130020301")]);
        // Neither answered: no noise control, the rest goes on
        let never = |command: u16, p: &[u8]| (command != NOISE_READ).then(|| tws4("DPD2523A")(command, p)).flatten();
        let (_, s, _) = started(&never);
        assert!(s.noise_modes.is_empty());
        assert!(s.left.is_some());
    }

    #[test]
    fn a_mode_dropped_while_switching_is_asked_for_again_a_few_times() {
        // The earbuds take each write and stay in noise cancellation
        let earbuds = tws4("DPD2327A");
        let (mut b, mut s, mut t) = started(&earbuds);
        let mut sent = Vec::new();
        b.set_noise(NoiseMode::Transparency, t, &s, &mut sent);
        let mut writes = sent.len();
        // Each write goes unanswered here: read back all the same, then
        // written again while the mode read back is another
        for _ in 0..10 {
            t += READ_BACKS[1];
            writes += commands(&run(&mut b, &mut s, &mut t, &earbuds)).iter().filter(|&&c| c == NOISE_WRITE).count();
        }
        assert_eq!(writes, usize::from(NOISE_WRITES));
        assert!(b.wanted.is_none());
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
        // Refused: no read-back, not asked again
        let refuses = |command: u16, p: &[u8]| match command {
            NOISE_WRITE => Some(vec![1]),
            other => earbuds(other, p),
        };
        let mut sent = Vec::new();
        b.set_noise(NoiseMode::Off, t, &s, &mut sent);
        let (vendor, command, _) = request(&sent[0]);
        b.received(&packet(3, vendor, command | ANSWER, &[1]), t, &mut s, &mut sent);
        assert!(b.wanted.is_none() && b.read_back.is_empty());
        t += POLL;
        assert!(!commands(&run(&mut b, &mut s, &mut t, &refuses)).contains(&NOISE_WRITE));
        // Never answered: read back all the same
        let mut sent = Vec::new();
        b.set_noise(NoiseMode::Off, t, &s, &mut sent);
        t += ANSWER_TIMEOUT;
        b.timer(t, &mut s, &mut sent);
        assert_eq!(b.read_back.len(), 2);
    }

    #[test]
    fn the_time_request_is_answered_and_silence_is_the_wrong_place() {
        let mut b = Buds::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        b.start(t);
        b.timer(t, &mut s, &mut sent);
        b.received(&packet(3, VIVO, TIME_ASKED, &[]), t, &mut s, &mut sent);
        assert_eq!(sent.len(), 2);
        assert_eq!(&sent[1][..8], &hex("FF030007001B0509")[..]);
        // Nothing answers the handshake: twice, then the next place
        let mut b = Buds::new();
        let mut t = Instant::now();
        b.start(t);
        let frames = run(&mut b, &mut s, &mut t, &|_, _| None);
        assert_eq!(commands(&frames), [HANDSHAKE, HANDSHAKE]);
        assert!(Protocol::wrong_place(&b));
        // Something of vivo's came: not the wrong place
        let mut b = Buds::new();
        b.start(t);
        b.received(&packet(3, VIVO, TIME_ASKED, &[]), t, &mut s, &mut Vec::new());
        run(&mut b, &mut s, &mut t, &|_, _| None);
        assert!(!Protocol::wrong_place(&b));
    }

    #[test]
    fn only_reads_and_the_two_settings_ever_go_out() {
        for earbuds in [&tws4("DPD2327A") as &Earbuds<'_>, &tws4("DPD2601A")] {
            let (mut b, mut s, mut t) = started(earbuds);
            let mut frames = Vec::new();
            b.received(&packet(3, VIVO, TIME_ASKED, &[]), t, &mut s, &mut frames);
            for mode in [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation, NoiseMode::Adaptive] {
                b.set_noise(mode, t, &s, &mut frames);
                t += READ_BACKS[1];
                frames.extend(run(&mut b, &mut s, &mut t, earbuds));
            }
            for preset in 0..16 {
                b.set_eq_preset(preset, t, &mut frames);
                t += READ_BACKS[1];
                frames.extend(run(&mut b, &mut s, &mut t, earbuds));
            }
            t += POLL;
            frames.extend(run(&mut b, &mut s, &mut t, earbuds));
            for f in &frames {
                let (vendor, command, payload) = request(f);
                match (vendor, command) {
                    (GAIA, HANDSHAKE) | (VIVO, TIME) => {}
                    (VIVO, MODEL_READ | NOISE_READ | BATTERY_READ | EQ_READ) => {}
                    (VIVO, NOISE_WRITE) => assert!(payload[0] <= TRANSPARENCY && payload.len() == 3),
                    (VIVO, EQ_WRITE) => assert!(payload.len() == 1 && usize::from(payload[0]) < PRESETS.len()),
                    // Never game mode, the codec, multipoint, the find tone,
                    // gestures or anything else
                    other => panic!("{other:04X?} sent"),
                }
            }
        }
    }

    #[test]
    fn another_apps_traffic_shows_the_earbuds_answers_only() {
        let mut b = Buds::new();
        let mut s = BudsStatus::default();
        // The app's own requests show nothing
        b.observe(&packet(3, VIVO, NOISE_WRITE, &[OFF, 3, 1]), false, &mut s);
        b.observe(&packet(3, VIVO, NOISE_READ | ANSWER, &[0, OFF, 3, 1]), false, &mut s);
        assert_eq!(s, BudsStatus::default());
        // The earbuds' answers and reports do, in pieces too
        let buds = [
            packet(3, VIVO, NOISE_READ | ANSWER, &[0, TRANSPARENCY, 3, 1]),
            packet(3, VIVO, BATTERY_READ | ANSWER, &[0, 50, 60, 0xFF, 0]),
            packet(3, VIVO, EQ_READ | ANSWER, &[0, 1]),
            packet(3, VIVO, 0x8224, b"{}"),
        ]
        .concat();
        for piece in buds.chunks(3) {
            b.observe(piece, true, &mut s);
        }
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        assert_eq!(s.left, Some(BudBattery { percent: 50, charging: false }));
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(1));
        assert!(s.noise_modes.is_empty());
        // An ack shows nothing; nothing is ever sent
        b.observe(&packet(3, VIVO, NOISE_WRITE | ANSWER, &[0, OFF, 3, 1]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        let mut out = Out::default();
        Protocol::observe(&mut b, &packet(3, VIVO, TIME_ASKED, &[]), true, &mut out);
        assert!(out.take_sent().is_empty());
        // Any bytes: never a panic
        let mut x: u32 = 0x9E37_79B9;
        for _ in 0..20_000 {
            let mut data = Vec::new();
            for _ in 0..(x % 40) {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                data.push(if x.is_multiple_of(5) { START } else { x as u8 });
            }
            b.observe(&data, true, &mut s);
            b.received(&data, Instant::now(), &mut BudsStatus::default(), &mut Vec::new());
        }
        // The watcher marks it read only
        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        let s = w.feed(&packet(3, VIVO, NOISE_READ | ANSWER, &[0, OFF, 3, 1]), true).unwrap();
        assert_eq!(s.noise, Some(NoiseMode::Off));
        assert!(s.read_only && s.noise_modes.is_empty());
    }

    #[test]
    fn truncated_and_malformed_answers_change_nothing() {
        let (mut b, mut s, t) = started(&tws4("DPD2327A"));
        let before = s.clone();
        for payload in [&[][..], &[0], &[1, OFF, 3, 1], &[0x0E]] {
            b.received(&packet(3, VIVO, NOISE_READ | ANSWER, payload), t, &mut s, &mut Vec::new());
            b.received(&packet(3, VIVO, BATTERY_READ | ANSWER, payload), t, &mut s, &mut Vec::new());
            b.received(&packet(3, VIVO, EQ_READ | ANSWER, payload), t, &mut s, &mut Vec::new());
        }
        // A frame cut short waits for its rest
        let whole = packet(3, VIVO, NOISE_READ | ANSWER, &[0, OFF, 3, 1]);
        b.received(&whole[..6], t, &mut s, &mut Vec::new());
        assert_eq!(s, before);
        b.received(&whole[6..], t, &mut s, &mut Vec::new());
        assert_eq!(s.noise, Some(NoiseMode::Off));
        // An unknown mode byte: none shown, still offered
        b.received(&packet(3, VIVO, NOISE_READ | ANSWER, &[0, 4, 3, 1]), t, &mut s, &mut Vec::new());
        assert_eq!(s.noise, None);
        assert_eq!(s.noise_modes.len(), 3);
    }

    #[test]
    fn their_adverts_by_address_or_resolved_identity() {
        let addr = [0x20, 0xA3, 0x66, 0x00, 0x00, 0x0F];
        let at = |a: [u8; 6]| LeAddr { addr: a, addr_type: LeAddr::PUBLIC };
        let public = LeScanResult { addr: at(addr), ..LeScanResult::default() };
        assert!(is_theirs(&public, addr));
        let rpa = LeAddr { addr: [0x4A, 1, 2, 3, 4, 5], addr_type: LeAddr::RANDOM };
        let resolved = LeScanResult { addr: rpa, identity: Some(at(addr)), ..LeScanResult::default() };
        assert!(is_theirs(&resolved, addr));
        let other = LeScanResult { addr: at([1, 2, 3, 4, 5, 6]), ..LeScanResult::default() };
        assert!(!is_theirs(&other, addr));
    }
}

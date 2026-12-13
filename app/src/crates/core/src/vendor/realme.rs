//! realme earbuds' noise control and each bud's battery, over the control
//! service their app uses. The protocol is the one OPPO's earbuds speak
//! ([`super::oppo`] frames and cuts its packets).
//!
//! The earbuds' capabilities say whether they have noise control and a
//! battery read. With noise control, Off, Transparency and Noise
//! Cancellation are offered once the mode reads back, and Adaptive only
//! while the earbuds report it in force (not every model has it). A mode the
//! earbuds say they lack is dropped. A write's answer means "taken", not
//! "done", so the mode shown is always the one read back. No notice of a
//! change made on the earbuds is asked for, so the mode and batteries are
//! read again now and then.
//!
//! Multipoint (the earbuds' dual connection) is offered when their feature
//! read lists it, and like the noise mode is shown as read back after a
//! write.
//!
//! The equalizer's presets (read with 0x010F, written with 0x0406) are
//! offered when the capabilities list them, once the product id is read and
//! is not one of the two models whose presets have other ids. realme's four
//! presets: 0 Nature Balance, 1 Bass Boost, 2 Clear Vocals, 3 Clear Bass. A
//! higher id is a preset the user made, shown as none. Such presets are not
//! offered: writing one replaces or renumbers the presets the user kept. A
//! write is read back; the earbuds also report a new preset themselves
//! (0x0504), which is shown at once.
//!
//! While another app controls the earbuds, its noise, battery and feature
//! reads are watched: the earbuds' answers show the mode, the batteries and
//! multipoint. The preset shows from the answers to its preset reads and
//! from the earbuds' reports, once its capabilities and product reads found
//! realme's presets. A write's answer shows nothing ("taken" only), nor does an
//! answer to a request not seen.
//!
//! Not tried with real earbuds yet.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use ipc::{BudBattery, BudsStatus, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};
use super::oppo::{
    ANSWER, Answer, CAPABILITIES_READ, DUAL_CONNECTION, FEATURE_WRITE, FEATURES_READ, OWN_SERVICE, PRODUCT_READ,
    Packets, capability, feature, packet,
};

/// realme's company id as a 16-bit service; lists it, the Buds Air8 among
/// them
pub const SERVICE: &str = "000008a4-0000-1000-8000-00805f9b34fb";

/// OPPO's two services, then the serial port one most realme models use
const PLACES: [Place; 3] = [
    Place::Service(OWN_SERVICE),
    Place::Service("00001107-d102-11e1-9b23-00025b00a5a5"),
    Place::Service("00001101-0000-1000-8000-00805f9b34fb"),
];

pub const CONTROL: Control = Control { places: |_, _| PLACES.to_vec(), protocol: |_| Box::new(Realme::new()) };

const BATTERY_READ: u16 = 0x0106;
const NOISE_READ: u16 = 0x010C;
const NOISE_WRITE: u16 = 0x0404;
/// What the noise read and write start with
const NOISE_KIND: [u8; 2] = [1, 1];
/// The features read asking for dual connection only: count, id
const MULTIPOINT_READ: [u8; 2] = [1, DUAL_CONNECTION];
/// The earbuds asking for the time (not answered: its layout is not known)
const TIME_REQUEST: u16 = 0x0500;
/// The equalizer preset: read, written, and reported by the earbuds when it
/// changes
const EQ_READ: u16 = 0x010F;
const EQ_WRITE: u16 = 0x0406;
const EQ_REPORT: u16 = 0x0504;
/// realme's presets by id, as realme's app names them
const EQ_PRESETS: [&str; 4] = ["Nature Balance", "Bass Boost", "Clear Vocals", "Clear Bass"];
/// Products whose presets have other ids (Buds T110, Buds T01)
const OTHER_PRESETS: [u32; 2] = [0x062812, 0x064412];

// Bits of the capabilities read
const CAN_READ_BATTERY: usize = 1;
const HAS_NOISE_CONTROL: usize = 8;
const HAS_EQ_PRESETS: usize = 10;

// The earbuds' noise modes
const OFF: u8 = 0x01;
const TRANSPARENCY: u8 = 0x02;
const LIGHT: u8 = 0x04;
const DEEP: u8 = 0x08;
const MEDIUM: u8 = 0x10;
const SMART: u8 = 0x20;

// Write answers
const NO_SUCH_MODE: u8 = 0x01;
/// A feature write refused for now
const NOT_NOW: u8 = 0x02;
const NOT_WORN: u8 = 0x0E;

/// From the channel's open to the first request
const OPEN_SETTLE: Duration = Duration::from_millis(300);
/// Between requests
const REQUEST_GAP: Duration = Duration::from_millis(200);
/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_millis(3500);
/// From a write taken to its read-back
const READ_BACK: Duration = Duration::from_secs(1);
/// Between reads of the mode and batteries
const POLL: Duration = Duration::from_secs(20);
/// Another app's reads kept for their answers (more: the oldest goes)
const MAX_ASKED: usize = 16;

/// The mode a value of the earbuds stands for; any level of noise
/// cancellation counts as Noise Cancellation
fn mode_of(value: u8) -> Option<NoiseMode> {
    match value {
        OFF => Some(NoiseMode::Off),
        TRANSPARENCY => Some(NoiseMode::Transparency),
        LIGHT | DEEP | MEDIUM => Some(NoiseMode::NoiseCancellation),
        SMART => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

/// The value written for a mode: the strongest noise cancellation
fn value_of(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Off => OFF,
        NoiseMode::Transparency => TRANSPARENCY,
        NoiseMode::NoiseCancellation => DEEP,
        NoiseMode::Adaptive => SMART,
    }
}

/// The mode in a noise read's answer: a status of 0, the mode last
fn read_mode(payload: &[u8]) -> Option<NoiseMode> {
    match payload {
        [0, .., value] if payload.len() <= 4 => mode_of(*value),
        _ => None,
    }
}

/// Multipoint from a features read's answer; None: not listed, or a value
/// other than off or on
fn read_multipoint(payload: &[u8]) -> Option<bool> {
    match feature(payload, DUAL_CONNECTION)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// One bud's or the case's battery; 0: not known (the case, while the buds
/// are out of it)
fn battery(raw: u8) -> Option<BudBattery> {
    (raw & 0x7F != 0).then_some(BudBattery { percent: (raw & 0x7F).min(100), charging: raw & 0x80 != 0 })
}

/// Left, right and case from a battery read's answer
fn read_batteries(payload: &[u8], status: &mut BudsStatus) -> bool {
    let [0, count, parts @ ..] = payload else { return false };
    let (mut left, mut right, mut case) = (None, None, None);
    for &[part, raw] in parts.as_chunks::<2>().0.iter().take(usize::from(*count)) {
        match part {
            1 => left = battery(raw),
            2 => right = battery(raw),
            3 => case = battery(raw),
            _ => {}
        }
    }
    (status.left, status.right, status.case) = (left, right, case);
    true
}

/// The product id in a product read's answer
fn read_product(payload: &[u8]) -> Option<u32> {
    match payload {
        &[0, low, middle, high] => Some(u32::from_le_bytes([low, middle, high, 0])),
        _ => None,
    }
}

/// Whether realme's four presets are those of `product`
fn presets_known(product: u32) -> bool {
    !OTHER_PRESETS.contains(&product)
}

/// The preset in force from a read's answer (status 0, the id). An id past
/// the four presets is the user's own preset: shown as none.
fn read_preset(payload: &[u8]) -> Option<Option<u32>> {
    match payload {
        &[0, id] => Some(preset_of(id)),
        _ => None,
    }
}

fn preset_of(id: u8) -> Option<u32> {
    (usize::from(id) < EQ_PRESETS.len()).then_some(u32::from(id))
}

/// The equalizer with `preset` in force: presets only, the user's own
/// preset is not offered (writing one replaces the presets the user kept)
fn eq_status(preset: Option<u32>) -> EqStatus {
    EqStatus { presets: EQ_PRESETS.map(str::to_owned).to_vec(), preset, ..EqStatus::default() }
}

/// A request waiting for its answer
struct Waiting {
    command: u16,
    sequence: u8,
    until: Instant,
}

/// A read another app sent the earbuds, its answer not seen yet
struct Asked {
    command: u16,
    sequence: u8,
    payload: Vec<u8>,
}

struct Realme {
    packets: Packets,
    /// Another app's channel, each way: to the earbuds, from them
    app_packets: Packets,
    buds_packets: Packets,
    /// Another app's reads waiting for their answers
    asked: VecDeque<Asked>,
    sequence: u8,
    /// Requests not sent yet: command and payload
    queue: VecDeque<(u16, Vec<u8>)>,
    waiting: Option<Waiting>,
    /// No request before this
    next_send: Instant,
    capabilities_tries: u8,
    noise: bool,
    batteries: bool,
    /// The earbuds listed dual connection in their features
    multipoint: bool,
    /// The mode of the write waiting for its answer
    writing: Option<NoiseMode>,
    /// Multipoint as the write waiting for its answer asks for it
    writing_multipoint: Option<bool>,
    read_back: Option<Instant>,
    multipoint_read_back: Option<Instant>,
    poll: Option<Instant>,
    /// The capabilities read went unanswered: nothing more is asked
    given_up: bool,
    /// The capabilities list the presets
    eq_capable: bool,
    /// The presets are offered: listed, and the product's ids are realme's
    eq: bool,
    /// The preset of the write waiting for its answer
    writing_eq: Option<u8>,
    eq_read_back: Option<Instant>,
    /// What another app's reads found: the presets listed, the product
    app_eq_capable: bool,
    app_product: Option<u32>,
}

impl Realme {
    fn new() -> Realme {
        Realme {
            packets: Packets::default(),
            app_packets: Packets::default(),
            buds_packets: Packets::default(),
            asked: VecDeque::new(),
            sequence: 0,
            queue: VecDeque::new(),
            waiting: None,
            next_send: Instant::now(),
            capabilities_tries: 0,
            noise: false,
            batteries: false,
            multipoint: false,
            writing: None,
            writing_multipoint: None,
            read_back: None,
            multipoint_read_back: None,
            poll: None,
            given_up: false,
            eq_capable: false,
            eq: false,
            writing_eq: None,
            eq_read_back: None,
            app_eq_capable: false,
            app_product: None,
        }
    }

    fn ask(&mut self, command: u16, payload: &[u8]) {
        if !self.queue.iter().any(|(c, p)| *c == command && p == payload) {
            self.queue.push_back((command, payload.to_vec()));
        }
    }

    fn start(&mut self, now: Instant) {
        self.next_send = now + OPEN_SETTLE;
        self.ask(CAPABILITIES_READ, &[]);
        self.ask(PRODUCT_READ, &[]);
    }

    /// The reads of a poll or a read-back
    fn ask_reads(&mut self) {
        if self.noise {
            self.ask(NOISE_READ, &NOISE_KIND);
        }
        if self.batteries {
            self.ask(BATTERY_READ, &[]);
        }
        if self.multipoint {
            self.ask(FEATURES_READ, &MULTIPOINT_READ);
        }
        if self.eq {
            self.ask(EQ_READ, &[]);
        }
    }

    /// The next request, when one is due
    fn send_due(&mut self, now: Instant, sent: &mut Vec<Vec<u8>>) {
        if self.waiting.is_some() || now < self.next_send {
            return;
        }
        let Some((command, payload)) = self.queue.pop_front() else { return };
        self.sequence = self.sequence.wrapping_add(1);
        if command == NOISE_WRITE {
            self.writing = payload.get(2).copied().and_then(mode_of);
        }
        if command == FEATURE_WRITE {
            self.writing_multipoint = payload.get(1).map(|&v| v == 1);
        }
        if command == EQ_WRITE {
            self.writing_eq = payload.first().copied();
        }
        sent.push(packet(command, self.sequence, &payload));
        self.waiting = Some(Waiting { command, sequence: self.sequence, until: now + ANSWER_TIMEOUT });
    }

    fn deadline(&self) -> Option<Instant> {
        let send = match &self.waiting {
            Some(w) => Some(w.until),
            None => (!self.queue.is_empty()).then_some(self.next_send),
        };
        [send, self.read_back, self.multipoint_read_back, self.eq_read_back, self.poll].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, status: &mut BudsStatus, sent: &mut Vec<Vec<u8>>) {
        if let Some(w) = self.waiting.take_if(|w| w.until <= now) {
            tracing::info!("realme: no answer to {:04X}", w.command);
            self.next_send = now;
            if w.command == NOISE_WRITE {
                self.writing = None;
            }
            if w.command == FEATURE_WRITE {
                self.writing_multipoint = None;
            }
            if w.command == EQ_WRITE {
                self.writing_eq = None;
            }
            if w.command == CAPABILITIES_READ {
                self.capabilities_tries += 1;
                if self.capabilities_tries < 2 {
                    self.queue.push_front((CAPABILITIES_READ, Vec::new()));
                } else {
                    tracing::info!("realme: no answer from the earbuds, no noise control");
                    self.queue.clear();
                    self.given_up = true;
                }
            }
            if w.command == NOISE_READ && status.noise_modes.is_empty() {
                tracing::info!("realme: the noise mode does not read, no noise control");
                self.noise = false;
            }
        }
        if self.read_back.is_some_and(|t| t <= now) {
            self.read_back = None;
            self.ask(NOISE_READ, &NOISE_KIND);
        }
        if self.multipoint_read_back.is_some_and(|t| t <= now) {
            self.multipoint_read_back = None;
            self.ask(FEATURES_READ, &MULTIPOINT_READ);
        }
        if self.eq_read_back.is_some_and(|t| t <= now) {
            self.eq_read_back = None;
            self.ask(EQ_READ, &[]);
        }
        if self.poll.is_some_and(|t| t <= now) {
            self.poll = Some(now + POLL);
            if self.queue.is_empty() {
                self.ask_reads();
            }
        }
        self.send_due(now, sent);
    }

    fn received(&mut self, data: &[u8], now: Instant, status: &mut BudsStatus, sent: &mut Vec<Vec<u8>>) {
        for answer in self.packets.feed(data) {
            self.answer(answer, now, status);
        }
        self.send_due(now, sent);
    }

    fn answer(&mut self, answer: Answer, now: Instant, status: &mut BudsStatus) {
        if answer.command == TIME_REQUEST {
            tracing::info!("realme: the earbuds ask for the time, not answered");
            return;
        }
        if answer.command == EQ_REPORT {
            if self.eq
                && let &[id] = &answer.payload[..]
            {
                self.eq_shown(preset_of(id), status);
            }
            return;
        }
        let matches = self
            .waiting
            .as_ref()
            .is_some_and(|w| answer.command == w.command | ANSWER && answer.sequence == w.sequence);
        if !matches {
            return;
        }
        let command = answer.command & !ANSWER;
        self.waiting = None;
        self.next_send = now + REQUEST_GAP;
        let payload = answer.payload;
        match command {
            CAPABILITIES_READ if payload.first() == Some(&0) => {
                self.noise = capability(&payload, HAS_NOISE_CONTROL);
                self.batteries = capability(&payload, CAN_READ_BATTERY);
                self.eq_capable = capability(&payload, HAS_EQ_PRESETS);
                tracing::info!("realme: noise control {}, battery read {}", self.noise, self.batteries);
                self.ask_reads();
                // Last: whether the earbuds have dual connection at all
                self.ask(FEATURES_READ, &MULTIPOINT_READ);
                if self.noise || self.batteries {
                    self.poll = Some(now + POLL);
                }
            }
            CAPABILITIES_READ => {
                tracing::info!("realme: capabilities not read ({:02X?})", payload.first());
                self.queue.clear();
                self.given_up = true;
            }
            PRODUCT_READ => {
                if let Some(product) = read_product(&payload) {
                    tracing::info!("realme: product {product:06X}");
                    // The capabilities come first
                    if self.eq_capable && presets_known(product) {
                        self.eq = true;
                        self.ask(EQ_READ, &[]);
                        if self.poll.is_none() {
                            self.poll = Some(now + POLL);
                        }
                    }
                }
            }
            EQ_READ => match read_preset(&payload) {
                Some(preset) => self.eq_shown(preset, status),
                None => tracing::info!("realme: equalizer preset not read ({payload:02X?})"),
            },
            EQ_WRITE => self.eq_written(&payload, now),
            NOISE_READ => self.noise_read(&payload, status),
            NOISE_WRITE => self.noise_written(&payload, now, status),
            FEATURES_READ => self.multipoint_read(&payload, now, status),
            FEATURE_WRITE => self.multipoint_written(&payload, now, status),
            BATTERY_READ if !read_batteries(&payload, status) => {
                tracing::debug!("realme: battery read {payload:02X?}");
            }
            _ => {}
        }
    }

    fn noise_read(&mut self, payload: &[u8], status: &mut BudsStatus) {
        let Some(mode) = read_mode(payload) else {
            tracing::info!("realme: noise mode not read ({payload:02X?})");
            return;
        };
        if status.noise_modes.is_empty() {
            status.noise_modes = vec![NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation];
        }
        if mode == NoiseMode::Adaptive && !status.noise_modes.contains(&mode) {
            status.noise_modes.push(mode);
        }
        if status.noise != Some(mode) {
            tracing::info!("realme: noise mode {mode:?}");
        }
        status.noise = Some(mode);
    }

    fn noise_written(&mut self, payload: &[u8], now: Instant, status: &mut BudsStatus) {
        let Some(mode) = self.writing.take() else { return };
        match payload.first() {
            Some(0) => {
                tracing::info!("realme: {mode:?} taken, read back");
                self.read_back = Some(now + READ_BACK);
            }
            Some(&NO_SUCH_MODE) => {
                tracing::info!("realme: the earbuds have no {mode:?}");
                status.noise_modes.retain(|&m| m != mode);
            }
            Some(&NOT_WORN) => tracing::info!("realme: {mode:?} refused, the earbuds are not worn"),
            other => tracing::info!("realme: {mode:?} refused ({other:02X?})"),
        }
    }

    fn eq_shown(&mut self, preset: Option<u32>, status: &mut BudsStatus) {
        if status.eq.as_ref().is_none_or(|e| e.preset != preset) {
            tracing::info!("realme: equalizer preset {preset:?}");
        }
        status.eq = Some(eq_status(preset));
    }

    fn eq_written(&mut self, payload: &[u8], now: Instant) {
        let Some(id) = self.writing_eq.take() else { return };
        match payload.first() {
            Some(0) => {
                tracing::info!("realme: equalizer preset {id} taken, read back");
                self.eq_read_back = Some(now + READ_BACK);
            }
            Some(&NOT_WORN) => tracing::info!("realme: equalizer preset {id} refused, the earbuds are not worn"),
            other => tracing::info!("realme: equalizer preset {id} refused ({other:02X?})"),
        }
    }

    fn multipoint_read(&mut self, payload: &[u8], now: Instant, status: &mut BudsStatus) {
        if payload.first() != Some(&0) {
            tracing::info!("realme: features not read ({:02X?})", payload.first());
            return;
        }
        let on = read_multipoint(payload);
        if on != status.multipoint {
            tracing::info!("realme: multipoint {on:?}");
        }
        self.multipoint = on.is_some();
        status.multipoint = on;
        if self.multipoint && self.poll.is_none() {
            self.poll = Some(now + POLL);
        }
    }

    fn multipoint_written(&mut self, payload: &[u8], now: Instant, status: &mut BudsStatus) {
        let Some(on) = self.writing_multipoint.take() else { return };
        match payload.first() {
            Some(0) => {
                tracing::info!("realme: multipoint {on} taken, read back");
                self.multipoint_read_back = Some(now + READ_BACK);
            }
            Some(&NO_SUCH_MODE) => {
                tracing::info!("realme: the earbuds have no multipoint");
                self.multipoint = false;
                status.multipoint = None;
            }
            Some(&NOT_NOW) => tracing::info!("realme: multipoint {on} refused for now"),
            other => tracing::info!("realme: multipoint {on} refused ({other:02X?})"),
        }
    }

    /// Another app's traffic: its reads are kept, and the earbuds' answers
    /// to them read. Nothing else is placed.
    fn observe(&mut self, data: &[u8], from_earbuds: bool, status: &mut BudsStatus) {
        if !from_earbuds {
            for request in self.app_packets.feed(data) {
                if matches!(
                    request.command,
                    NOISE_READ | BATTERY_READ | FEATURES_READ | CAPABILITIES_READ | PRODUCT_READ | EQ_READ
                ) {
                    if self.asked.len() == MAX_ASKED {
                        self.asked.pop_front();
                    }
                    let Answer { command, sequence, payload } = request;
                    self.asked.push_back(Asked { command, sequence, payload });
                }
            }
            return;
        }
        for answer in self.buds_packets.feed(data) {
            // The earbuds report a new preset
            if answer.command == EQ_REPORT
                && self.app_eq()
                && let &[id] = &answer.payload[..]
            {
                status.eq = Some(eq_status(preset_of(id)));
                continue;
            }
            // Notifications and the earbuds' own requests are not placed
            if answer.command & ANSWER == 0 {
                continue;
            }
            let command = answer.command & !ANSWER;
            // The read of the same sequence, else the oldest of that command
            let Some(i) = self
                .asked
                .iter()
                .position(|a| a.command == command && a.sequence == answer.sequence)
                .or_else(|| self.asked.iter().position(|a| a.command == command))
            else {
                continue;
            };
            let Some(asked) = self.asked.remove(i) else { continue };
            match command {
                NOISE_READ if asked.payload == NOISE_KIND => {
                    if let Some(mode) = read_mode(&answer.payload) {
                        if status.noise != Some(mode) {
                            tracing::info!("realme: another app reads noise mode {mode:?}");
                        }
                        status.noise = Some(mode);
                    }
                }
                BATTERY_READ => {
                    read_batteries(&answer.payload, status);
                }
                FEATURES_READ => {
                    if let Some(on) = read_multipoint(&answer.payload) {
                        if status.multipoint != Some(on) {
                            tracing::info!("realme: another app reads multipoint {on}");
                        }
                        status.multipoint = Some(on);
                    }
                }
                CAPABILITIES_READ if answer.payload.first() == Some(&0) => {
                    self.app_eq_capable = capability(&answer.payload, HAS_EQ_PRESETS);
                }
                PRODUCT_READ => self.app_product = read_product(&answer.payload),
                EQ_READ if self.app_eq() => {
                    if let Some(preset) = read_preset(&answer.payload) {
                        status.eq = Some(eq_status(preset));
                    }
                }
                _ => {}
            }
        }
    }

    /// Another app's reads found the presets listed and realme's ids
    fn app_eq(&self) -> bool {
        self.app_eq_capable && self.app_product.is_some_and(presets_known)
    }

    fn set_eq_preset(&mut self, preset: usize, now: Instant, sent: &mut Vec<Vec<u8>>) {
        let Some(id) = u8::try_from(preset).ok().filter(|&id| usize::from(id) < EQ_PRESETS.len()) else { return };
        if !self.eq || self.given_up {
            return;
        }
        self.queue.retain(|(c, _)| *c != EQ_WRITE);
        self.queue.push_back((EQ_WRITE, vec![id]));
        self.send_due(now, sent);
    }

    fn set_noise(&mut self, mode: NoiseMode, now: Instant, status: &BudsStatus, sent: &mut Vec<Vec<u8>>) {
        if !status.noise_modes.contains(&mode) || self.given_up {
            return;
        }
        self.queue.retain(|(c, _)| *c != NOISE_WRITE);
        self.queue.push_back((NOISE_WRITE, [&NOISE_KIND[..], &[value_of(mode)]].concat()));
        self.send_due(now, sent);
    }

    fn set_multipoint(&mut self, on: bool, now: Instant, sent: &mut Vec<Vec<u8>>) {
        if !self.multipoint || self.given_up {
            return;
        }
        self.queue.retain(|(c, _)| *c != FEATURE_WRITE);
        self.queue.push_back((FEATURE_WRITE, vec![DUAL_CONNECTION, u8::from(on)]));
        self.send_due(now, sent);
    }
}

/// Sends what a step asked for
fn send_all(sent: Vec<Vec<u8>>, out: &mut Out) {
    for frame in sent {
        out.send(frame);
    }
}

impl Protocol for Realme {
    fn name(&self) -> &'static str {
        "realme"
    }

    fn start(&mut self, _out: &mut Out) {
        Realme::start(self, Instant::now());
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let mut sent = Vec::new();
        Realme::received(self, data, Instant::now(), &mut out.status, &mut sent);
        send_all(sent, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::set_noise(self, mode, Instant::now(), &out.status, &mut sent);
        send_all(sent, out);
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::set_multipoint(self, on, Instant::now(), &mut sent);
        send_all(sent, out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::set_eq_preset(self, preset, Instant::now(), &mut sent);
        send_all(sent, out);
    }

    fn deadline(&self) -> Option<Instant> {
        Realme::deadline(self)
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        let mut sent = Vec::new();
        Realme::timer(self, now, &mut out.status, &mut sent);
        send_all(sent, out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        Realme::observe(self, data, from_earbuds, &mut out.status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        let s: String = s.split_whitespace().collect();
        (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
    }

    /// An answer from the earbuds
    fn answer(command: u16, sequence: u8, payload: &[u8]) -> Vec<u8> {
        packet(command | ANSWER, sequence, payload)
    }

    /// Capabilities with noise control and the battery read
    const CAPS: [u8; 3] = [0, 0x02, 0x01];

    /// A run up to the mode read: the protocol, its status, the time
    fn running(mode: u8) -> (Realme, BudsStatus, Instant) {
        running_with(mode, &[0, 1, DUAL_CONNECTION, 1])
    }

    /// A run up to the features read, answered with `features`
    fn running_with(mode: u8, features: &[u8]) -> (Realme, BudsStatus, Instant) {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        r.timer(r.deadline().unwrap(), &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 07 00 00 00 01 01 00 00")]);
        sent.clear();
        let t = t + Duration::from_secs(1);
        r.received(&answer(CAPABILITIES_READ, 1, &CAPS), t, &mut s, &mut sent);
        assert!(sent.is_empty(), "the gap between requests");
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 07 00 00 03 01 02 00 00")]);
        sent.clear();
        r.received(&answer(PRODUCT_READ, 2, &[0, 0x12, 0x3C, 0x06]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 3, &[1, 1])]);
        sent.clear();
        r.received(&answer(NOISE_READ, 3, &[0, 1, 1, mode]), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 07 00 00 06 01 04 00 00")]);
        sent.clear();
        r.received(&answer(BATTERY_READ, 4, &hex("00 03 01 64 02 E4 03 00")), t, &mut s, &mut sent);
        r.timer(t + REQUEST_GAP, &mut s, &mut sent);
        assert_eq!(sent, [hex("AA 09 00 00 0D 01 05 02 00 01 11")]);
        r.received(&answer(FEATURES_READ, 5, features), t, &mut s, &mut sent);
        (r, s, t)
    }

    #[test]
    fn frames_as_the_earbuds_expect_them() {
        assert_eq!(
            packet(NOISE_WRITE, 6, &[1, 1, value_of(NoiseMode::Off)]),
            hex("AA 0A 00 00 04 04 06 03 00 01 01 01")
        );
        assert_eq!(packet(BATTERY_READ, 4, &[]), hex("AA 07 00 00 06 01 04 00 00"));
    }

    #[test]
    fn modes_and_batteries_read() {
        assert_eq!(read_mode(&[0, 1, 1, DEEP]), Some(NoiseMode::NoiseCancellation));
        assert_eq!(read_mode(&[0, MEDIUM]), Some(NoiseMode::NoiseCancellation));
        assert_eq!(read_mode(&[0, 1, 1, SMART]), Some(NoiseMode::Adaptive));
        assert_eq!(read_mode(&[1]), None);
        assert_eq!(read_mode(&[0, 1, 1, 0x40]), None);
        let mut s = BudsStatus::default();
        assert!(read_batteries(&hex("00 03 01 64 02 E4 03 00"), &mut s));
        assert_eq!(s.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(s.right, Some(BudBattery { percent: 100, charging: true }));
        assert_eq!(s.case, None);
        assert!(!read_batteries(&[1], &mut s));
    }

    #[test]
    fn a_run_offers_modes_and_confirms_a_write_by_reading_back() {
        let (mut r, mut s, t) = running(OFF);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation]);
        assert_eq!(s.right, Some(BudBattery { percent: 100, charging: true }));

        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        assert_eq!(sent, [packet(NOISE_WRITE, 6, &[1, 1, DEEP])]);
        sent.clear();
        r.received(&answer(NOISE_WRITE, 6, &[0]), t, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::Off), "taken is not done");
        let at = r.deadline().unwrap();
        assert_eq!(at, t + READ_BACK);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 7, &[1, 1])]);
        sent.clear();
        r.received(&answer(NOISE_READ, 7, &[0, 1, 1, DEEP]), at, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn a_mode_the_earbuds_lack_is_dropped() {
        let (mut r, mut s, t) = running(TRANSPARENCY);
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::NoiseCancellation, t, &s, &mut sent);
        assert_eq!(sent.len(), 1);
        r.received(&answer(NOISE_WRITE, 6, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
        assert_eq!(s.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        // Not worn: refused this time, the mode stays offered
        let t = t + Duration::from_secs(1);
        r.set_noise(NoiseMode::Off, t, &s, &mut sent);
        assert_eq!(sent.len(), 2);
        r.received(&answer(NOISE_WRITE, 7, &[NOT_WORN]), t, &mut s, &mut sent);
        assert!(s.noise_modes.contains(&NoiseMode::Off));
        assert_eq!(r.read_back, None);
    }

    #[test]
    fn adaptive_is_offered_once_seen_and_a_poll_reads_a_button_change() {
        let (mut r, mut s, t) = running(SMART);
        assert!(s.noise_modes.contains(&NoiseMode::Adaptive));
        let mut sent = Vec::new();
        let at = r.deadline().unwrap();
        assert_eq!(at, t + POLL);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(NOISE_READ, 6, &[1, 1])]);
        r.received(&answer(NOISE_READ, 6, &[0, 1, 1, TRANSPARENCY]), at, &mut s, &mut sent);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        let t = Instant::now();
        r.start(t);
        r.timer(t + OPEN_SETTLE, &mut s, &mut sent);
        let stream = [answer(0x0204, 0, &[5, 1]), answer(CAPABILITIES_READ, 1, &CAPS)].concat();
        r.received(&stream[..4], t, &mut s, &mut sent);
        assert!(r.waiting.is_some());
        r.received(&stream[4..], t, &mut s, &mut sent);
        assert!(r.waiting.is_none());
        assert!(r.noise && r.batteries);
    }

    /// Bytes of another app's channel, each way, fed in turns of `piece`
    /// bytes so that the two directions interleave
    fn watch(r: &mut Realme, s: &mut BudsStatus, app: &[u8], buds: &[u8], piece: usize) {
        let (mut a, mut b) = (app.chunks(piece), buds.chunks(piece));
        loop {
            let (x, y) = (a.next(), b.next());
            if x.is_none() && y.is_none() {
                return;
            }
            if let Some(x) = x {
                r.observe(x, false, s);
            }
            if let Some(y) = y {
                r.observe(y, true, s);
            }
        }
    }

    #[test]
    fn another_apps_reads_show_the_mode_and_batteries() {
        let app = [hex("AA 09 00 00 0C 01 03 02 00 01 01"), hex("AA 07 00 00 06 01 04 00 00")].concat();
        let buds = [answer(NOISE_READ, 3, &[0, 1, 1, DEEP]), answer(BATTERY_READ, 4, &hex("00 03 01 64 02 64 03 00"))]
            .concat();
        for piece in [1, 3, 7, 64] {
            let mut r = Realme::new();
            let mut s = BudsStatus::default();
            watch(&mut r, &mut s, &app, &buds, piece);
            assert_eq!(s.noise, Some(NoiseMode::NoiseCancellation), "pieces of {piece}");
            assert_eq!(s.left, Some(BudBattery { percent: 100, charging: false }));
            assert_eq!(s.case, None);
            assert!(s.noise_modes.is_empty());
        }
        // Nothing is sent while watching
        let mut out = Out::default();
        let mut r = Realme::new();
        Protocol::observe(&mut r, &app, false, &mut out);
        Protocol::observe(&mut r, &buds, true, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn a_write_shows_only_once_read_back() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&packet(NOISE_READ, 1, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, OFF]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        r.observe(&hex("AA 0A 00 00 04 04 06 03 00 01 01 02"), false, &mut s);
        r.observe(&answer(NOISE_WRITE, 6, &[0]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Off), "taken is not done");
        // A notification is not placed
        r.observe(&answer(0x0204, 0, &[5, 1]), true, &mut s);
        r.observe(&packet(0x0204, 0, &[1, TRANSPARENCY]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Off));
        // The app's read-back, the sequence left at 0
        r.observe(&packet(NOISE_READ, 0, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 0, &[0, 1, 1, TRANSPARENCY]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Transparency));
        // A change made on the earbuds, seen by the app's next read
        r.observe(&packet(NOISE_READ, 0, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 0, &[0, 1, 1, SMART]), true, &mut s);
        assert_eq!(s.noise, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn an_answer_to_no_read_seen_shows_nothing() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, DEEP]), true, &mut s);
        r.observe(&answer(BATTERY_READ, 2, &hex("00 03 01 64 02 64 03 00")), true, &mut s);
        assert_eq!(s, BudsStatus::default());
        // A noise read of another kind: its answer is not the mode
        r.observe(&packet(NOISE_READ, 3, &[2, 1]), false, &mut s);
        r.observe(&answer(NOISE_READ, 3, &[0, 2, 1, DEEP]), true, &mut s);
        assert_eq!(s.noise, None);
        // Refused: nothing either
        r.observe(&packet(NOISE_READ, 4, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 4, &[1]), true, &mut s);
        assert_eq!(s, BudsStatus::default());
        // The answer from the wrong side is not one
        r.observe(&packet(NOISE_READ, 5, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 5, &[0, 1, 1, DEEP]), false, &mut s);
        assert_eq!(s.noise, None);
    }

    #[test]
    fn garbage_changes_nothing() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&packet(NOISE_READ, 1, &NOISE_KIND), false, &mut s);
        r.observe(&answer(NOISE_READ, 1, &[0, 1, 1, TRANSPARENCY]), true, &mut s);
        let before = s.clone();
        r.observe(&packet(NOISE_READ, 2, &NOISE_KIND), false, &mut s);
        for data in [
            &b"AT+BRSF=1023\r\n"[..],
            &[0xAA, 0x05, 0x00, 0x00, 0x0C, 0x81, 0x02],
            &[0xAA, 0xFF, 0xFF, 0xFF, 0xFF],
            &[0xAA, 0x0A, 0x00, 0x00, 0x0C, 0x81, 0x02, 0x09, 0x00, 0x00],
            &[0x01, 0x02, 0x03],
        ] {
            r.observe(data, true, &mut s);
        }
        assert_eq!(s, before);

        // Any bytes, many of them frame starts: never a panic, never a list
        let mut x: u32 = 0x1234_5678;
        for _ in 0..20_000 {
            let mut data = Vec::new();
            for _ in 0..(x % 40) {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                data.push(if x.is_multiple_of(7) { 0xAA } else { x as u8 });
            }
            r.observe(&data, x.is_multiple_of(2), &mut s);
        }
        assert!(s.noise_modes.is_empty());
        assert!(r.asked.len() <= MAX_ASKED);
    }

    #[test]
    fn the_watcher_shows_the_mode_read_only() {
        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        assert_eq!(w.feed(&packet(NOISE_READ, 1, &NOISE_KIND), false), None);
        let s = w.feed(&answer(NOISE_READ, 1, &[0, 1, 1, OFF]), true).unwrap();
        assert_eq!(s.noise, Some(NoiseMode::Off));
        assert!(s.read_only);
        assert!(s.noise_modes.is_empty());
    }

    #[test]
    fn multipoint_frames_and_reads() {
        assert_eq!(packet(FEATURE_WRITE, 0x0B, &[DUAL_CONNECTION, 1]), hex("AA 09 00 00 03 04 0B 02 00 11 01"));
        assert_eq!(packet(FEATURE_WRITE, 0x0C, &[DUAL_CONNECTION, 0]), hex("AA 09 00 00 03 04 0C 02 00 11 00"));
        let features = hex("00 08 05 00 04 00 0B 01 11 01 18 01 06 00 1B 00 1D 01");
        assert_eq!(read_multipoint(&features), Some(true));
        assert_eq!(read_multipoint(&[0, 1, DUAL_CONNECTION, 0]), Some(false));
        assert_eq!(read_multipoint(&[0, 1, 0x18, 1]), None);
        assert_eq!(read_multipoint(&[0, 1, DUAL_CONNECTION, 7]), None);
        assert_eq!(read_multipoint(&[1]), None);
    }

    #[test]
    fn multipoint_is_offered_and_shown_once_read_back() {
        let (mut r, mut s, t) = running(OFF);
        assert_eq!(s.multipoint, Some(true));
        assert_eq!(s.noise, Some(NoiseMode::Off), "noise control as before");
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        Realme::set_multipoint(&mut r, false, t, &mut sent);
        assert_eq!(sent, [packet(FEATURE_WRITE, 6, &[DUAL_CONNECTION, 0])]);
        sent.clear();
        r.received(&answer(FEATURE_WRITE, 6, &[0]), t, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(true), "taken is not done");
        let at = r.deadline().unwrap();
        assert_eq!(at, t + READ_BACK);
        r.timer(at, &mut s, &mut sent);
        assert_eq!(sent, [packet(FEATURES_READ, 7, &MULTIPOINT_READ)]);
        sent.clear();
        r.received(&answer(FEATURES_READ, 7, &[0, 1, DUAL_CONNECTION, 0]), at, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(false));

        // Taken without effect: the read-back shows the old value
        let t = at + Duration::from_secs(1);
        Realme::set_multipoint(&mut r, true, t, &mut sent);
        r.received(&answer(FEATURE_WRITE, 8, &[0]), t, &mut s, &mut sent);
        r.timer(t + READ_BACK, &mut s, &mut sent);
        r.received(&answer(FEATURES_READ, 9, &[0, 1, DUAL_CONNECTION, 0]), t + READ_BACK, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(false));
        assert_eq!(sent.len(), 2);
    }

    #[test]
    fn a_refused_multipoint_write() {
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        let t = t + Duration::from_secs(1);
        // Refused for now: no read-back, still offered
        Realme::set_multipoint(&mut r, false, t, &mut sent);
        r.received(&answer(FEATURE_WRITE, 6, &[NOT_NOW]), t, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(true));
        assert_eq!(r.multipoint_read_back, None);
        // The earbuds lack the feature after all: no longer offered
        let t = t + Duration::from_secs(1);
        Realme::set_multipoint(&mut r, false, t, &mut sent);
        r.received(&answer(FEATURE_WRITE, 7, &[NO_SUCH_MODE]), t, &mut s, &mut sent);
        assert_eq!(s.multipoint, None);
        Realme::set_multipoint(&mut r, true, t + Duration::from_secs(1), &mut sent);
        assert_eq!(sent.len(), 2, "nothing more is written");
    }

    #[test]
    fn earbuds_without_dual_connection_offer_no_multipoint() {
        for features in [&[0, 0][..], &[0, 1, 0x18, 1], &[1]] {
            let (mut r, mut s, t) = running_with(OFF, features);
            assert_eq!(s.multipoint, None);
            let mut sent = Vec::new();
            Realme::set_multipoint(&mut r, true, t + Duration::from_secs(1), &mut sent);
            assert!(sent.is_empty());
            // The poll reads noise and batteries only
            let at = r.deadline().unwrap();
            r.timer(at, &mut s, &mut sent);
            r.received(&answer(NOISE_READ, 6, &[0, 1, 1, OFF]), at, &mut s, &mut sent);
            r.timer(at + REQUEST_GAP, &mut s, &mut sent);
            r.received(&answer(BATTERY_READ, 7, &hex("00 03 01 64 02 64 03 00")), at, &mut s, &mut sent);
            r.timer(at + REQUEST_GAP * 2, &mut s, &mut sent);
            assert_eq!(sent, [packet(NOISE_READ, 6, &NOISE_KIND), packet(BATTERY_READ, 7, &[])]);
        }
    }

    #[test]
    fn a_poll_reads_multipoint_changed_elsewhere() {
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        let at = r.deadline().unwrap();
        assert_eq!(at, t + POLL);
        r.timer(at, &mut s, &mut sent);
        r.received(&answer(NOISE_READ, 6, &[0, 1, 1, OFF]), at, &mut s, &mut sent);
        r.timer(at + REQUEST_GAP, &mut s, &mut sent);
        r.received(&answer(BATTERY_READ, 7, &hex("00 03 01 64 02 64 03 00")), at, &mut s, &mut sent);
        r.timer(at + REQUEST_GAP * 2, &mut s, &mut sent);
        assert_eq!(sent.last(), Some(&packet(FEATURES_READ, 8, &MULTIPOINT_READ)));
        r.received(&answer(FEATURES_READ, 8, &[0, 1, DUAL_CONNECTION, 0]), at, &mut s, &mut sent);
        assert_eq!(s.multipoint, Some(false));
    }

    #[test]
    fn another_apps_feature_read_shows_multipoint() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        r.observe(&hex("AA 0B 00 00 0D 01 07 04 00 03 11 18 06"), false, &mut s);
        r.observe(&answer(FEATURES_READ, 7, &[0, 3, DUAL_CONNECTION, 1, 0x18, 0, 6, 0]), true, &mut s);
        assert_eq!(s.multipoint, Some(true));
        // Its write's answer is "taken" only
        r.observe(&hex("AA 09 00 00 03 04 0C 02 00 11 00"), false, &mut s);
        r.observe(&answer(FEATURE_WRITE, 0x0C, &[0]), true, &mut s);
        assert_eq!(s.multipoint, Some(true));
        // An answer to no read seen shows nothing
        r.observe(&answer(FEATURES_READ, 9, &[0, 1, DUAL_CONNECTION, 0]), true, &mut s);
        assert_eq!(s.multipoint, Some(true));
        // Its read-back does
        r.observe(&packet(FEATURES_READ, 0, &MULTIPOINT_READ), false, &mut s);
        r.observe(&answer(FEATURES_READ, 0, &[0, 1, DUAL_CONNECTION, 0]), true, &mut s);
        assert_eq!(s.multipoint, Some(false));
        assert!(s.noise_modes.is_empty() && s.noise.is_none());

        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        w.feed(&packet(FEATURES_READ, 1, &MULTIPOINT_READ), false);
        let s = w.feed(&answer(FEATURES_READ, 1, &[0, 1, DUAL_CONNECTION, 1]), true).unwrap();
        assert_eq!(s.multipoint, Some(true));
        assert!(s.read_only);
    }

    #[test]
    fn silent_earbuds_get_no_noise_control() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut sent = Vec::new();
        r.start(Instant::now());
        while let Some(at) = r.deadline() {
            r.timer(at, &mut s, &mut sent);
        }
        assert_eq!(sent.len(), 2, "the capabilities read, once more");
        assert!(r.given_up);
        assert!(s.noise_modes.is_empty());
        r.set_noise(NoiseMode::Off, Instant::now(), &s, &mut sent);
        assert_eq!(sent.len(), 2);
    }

    /// The command and sequence of a frame sent
    fn sent_request(frame: &[u8]) -> (u16, u8) {
        (u16::from_le_bytes([frame[4], frame[5]]), frame[6])
    }

    /// Runs the earbuds until nothing more is asked: each request sent is
    /// answered with what `earbuds` gives for its command (None: no
    /// answer). The commands sent, in order.
    fn run(r: &mut Realme, s: &mut BudsStatus, t: &mut Instant, earbuds: impl Fn(u16) -> Option<Vec<u8>>) -> Vec<u16> {
        let mut commands = Vec::new();
        for _ in 0..32 {
            let mut sent = Vec::new();
            *t = (*t + REQUEST_GAP).max(r.next_send);
            r.timer(*t, s, &mut sent);
            let Some(frame) = sent.pop() else { break };
            let (command, sequence) = sent_request(&frame);
            commands.push(command);
            match earbuds(command) {
                Some(payload) => r.received(&answer(command, sequence, &payload), *t, s, &mut sent),
                None => *t += ANSWER_TIMEOUT,
            }
        }
        commands
    }

    /// Earbuds with the presets (capability bit 10), product `product`,
    /// preset `preset` in force; no noise control or battery read
    fn presets_buds(product: [u8; 3], preset: u8) -> impl Fn(u16) -> Option<Vec<u8>> {
        move |command| match command {
            CAPABILITIES_READ => Some(vec![0, 0x00, 0x04]),
            PRODUCT_READ => Some(vec![0, product[0], product[1], product[2]]),
            FEATURES_READ => Some(vec![0, 0]),
            EQ_READ => Some(vec![0, preset]),
            EQ_WRITE => Some(vec![0]),
            _ => None,
        }
    }

    /// The Buds T310's product id, low byte first
    const T310: [u8; 3] = [0x12, 0x3C, 0x06];

    #[test]
    fn preset_frames() {
        assert_eq!(packet(EQ_READ, 7, &[]), hex("AA 07 00 00 0F 01 07 00 00"));
        assert_eq!(packet(EQ_WRITE, 7, &[1]), hex("AA 08 00 00 06 04 07 01 00 01"));
        assert_eq!(packet(EQ_WRITE, 7, &[3]), hex("AA 08 00 00 06 04 07 01 00 03"));
        assert_eq!(read_product(&[0, 0x12, 0x3C, 0x06]), Some(0x063C12));
        assert_eq!(read_preset(&[0, 4]), Some(None));
        assert_eq!(read_preset(&[0, 2]), Some(Some(2)));
        assert_eq!(read_preset(&[1, 2]), None);
    }

    #[test]
    fn presets_offered_written_and_reported() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        let commands = run(&mut r, &mut s, &mut t, presets_buds(T310, 1));
        assert_eq!(commands, [CAPABILITIES_READ, PRODUCT_READ, FEATURES_READ, EQ_READ]);
        let eq = s.eq.clone().unwrap();
        assert_eq!(eq.presets, ["Nature Balance", "Bass Boost", "Clear Vocals", "Clear Bass"]);
        assert_eq!(eq.preset, Some(1));
        assert!(eq.bands.is_empty());
        assert!(s.noise_modes.is_empty());
        // Clear Bass: written, shown once read back
        let mut sent = Vec::new();
        t += REQUEST_GAP;
        r.set_eq_preset(3, t, &mut sent);
        assert_eq!(sent.len(), 1);
        let (command, sequence) = sent_request(&sent[0]);
        assert_eq!(sent[0], packet(EQ_WRITE, sequence, &[3]));
        r.received(&answer(command, sequence, &[0]), t, &mut s, &mut sent);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(1));
        t += READ_BACK;
        assert_eq!(run(&mut r, &mut s, &mut t, presets_buds(T310, 3)), [EQ_READ]);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(3));
        // Changed elsewhere: the earbuds report it
        let mut sent = Vec::new();
        r.received(&packet(EQ_REPORT, 0, &[2]), t, &mut s, &mut sent);
        assert!(sent.is_empty());
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(2));
        // A preset of the user's own: none shown, and never written
        r.received(&packet(EQ_REPORT, 0, &[4]), t, &mut s, &mut sent);
        assert_eq!(s.eq.as_ref().unwrap().preset, None);
        r.set_eq_preset(4, t, &mut sent);
        assert!(sent.is_empty());
        // The poll reads it again
        t += POLL;
        assert!(run(&mut r, &mut s, &mut t, presets_buds(T310, 0)).contains(&EQ_READ));
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn a_refused_preset_is_not_read_back() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        let mut t = Instant::now();
        r.start(t);
        run(&mut r, &mut s, &mut t, presets_buds(T310, 0));
        let mut sent = Vec::new();
        t += REQUEST_GAP;
        r.set_eq_preset(1, t, &mut sent);
        let (command, sequence) = sent_request(&sent[0]);
        r.received(&answer(command, sequence, &[NOT_WORN]), t, &mut s, &mut sent);
        assert_eq!(r.eq_read_back, None);
        assert_eq!(s.eq.unwrap().preset, Some(0));
    }

    #[test]
    fn no_presets_on_other_models_or_without_the_capability() {
        // The Buds T110 and T01 have presets of other ids
        for product in [[0x12, 0x28, 0x06], [0x12, 0x44, 0x06]] {
            let mut r = Realme::new();
            let mut s = BudsStatus::default();
            let mut t = Instant::now();
            r.start(t);
            let commands = run(&mut r, &mut s, &mut t, presets_buds(product, 0));
            assert!(!commands.contains(&EQ_READ));
            assert_eq!(s.eq, None);
            let mut sent = Vec::new();
            r.set_eq_preset(1, t, &mut sent);
            r.received(&packet(EQ_REPORT, 0, &[1]), t, &mut s, &mut sent);
            assert!(sent.is_empty());
            assert_eq!(s.eq, None);
        }
        // Not in the capabilities
        let (mut r, mut s, t) = running(OFF);
        let mut sent = Vec::new();
        r.set_eq_preset(1, t, &mut sent);
        r.received(&packet(EQ_REPORT, 0, &[1]), t, &mut s, &mut sent);
        assert!(sent.is_empty());
        assert_eq!(s.eq, None);
    }

    #[test]
    fn another_apps_preset_reads_and_reports() {
        let mut r = Realme::new();
        let mut s = BudsStatus::default();
        // A preset read before the capabilities and product: nothing
        watch(&mut r, &mut s, &packet(EQ_READ, 1, &[]), &answer(EQ_READ, 1, &[0, 1]), 3);
        assert_eq!(s.eq, None);
        let app = [packet(CAPABILITIES_READ, 2, &[]), packet(PRODUCT_READ, 3, &[]), packet(EQ_READ, 4, &[])].concat();
        let buds = [
            answer(CAPABILITIES_READ, 2, &[0, 0x00, 0x04]),
            answer(PRODUCT_READ, 3, &[0, 0x12, 0x3C, 0x06]),
            answer(EQ_READ, 4, &[0, 2]),
        ]
        .concat();
        watch(&mut r, &mut s, &app, &buds, 5);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(2));
        // A report from the earbuds; the app's write and its answer tell nothing
        watch(&mut r, &mut s, &[], &packet(EQ_REPORT, 0, &[3]), 4);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(3));
        watch(&mut r, &mut s, &packet(EQ_WRITE, 5, &[1]), &answer(EQ_WRITE, 5, &[0]), 4);
        assert_eq!(s.eq.as_ref().unwrap().preset, Some(3));
        let mut out = Out::default();
        Protocol::observe(&mut r, &[], true, &mut out);
        assert!(out.take_sent().is_empty());
    }
}

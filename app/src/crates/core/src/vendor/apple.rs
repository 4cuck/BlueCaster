//! AirPods: the battery of each bud and of the case, noise control and where
//! the buds are, over the earbuds' own control protocol on classic L2CAP
//! (issue #595). Windows' own Bluetooth never sees earbuds connected to
//! BlueCaster's adapter, so apps that read them there cannot.
//!
//! Written from a fact sheet on the AirPods control protocol
//! (docs/clean-room.md, "Exception: headphone control messages").
//!
//! One L2CAP packet is one message: a 4-byte header (kind, 0, service 4,
//! 0), and for a command its opcode (2 bytes, little endian) and payload.
//! The host connects (kind 0), tells what it can (0x004D) and asks for
//! notifications (0x000F); the earbuds then report the battery (0x0004),
//! where the buds are (0x0006) and settings (0x0009) when they change.
//! Much of it is known from a few models only, so what does not parse is
//! skipped and counted, never fatal.
//!
//! Beats headphones and earbuds speak the same protocol but report no model
//! number of Apple's: the product id of their Device ID record tells the
//! model instead ([`Modes::by_product`]), and so which listening modes it
//! has. A Beats model not in that table is treated as an unknown model.

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use bt_host::{BtHost, L2capCloseReason, L2capError, L2capEvent};
use ipc::{BudBattery, BudsStatus, EarState, NoiseMode};

use super::control::{Earbuds, next_noise_mode, toggled_noise_mode};
use crate::service::ServiceEvent;

/// The control protocol's PSM
pub const PSM: u16 = 0x1001;
/// Apple's company id, the vendor of AirPods' and Beats' Device ID record
pub const COMPANY: u16 = 0x004C;

const KIND_CONNECT: u8 = 0x00;
const KIND_CONNECTED: u8 = 0x01;
const KIND_COMMAND: u8 = 0x04;
const SERVICE: u8 = 0x04;

const OP_BATTERY: u16 = 0x0004;
const OP_EAR: u16 = 0x0006;
const OP_SETTING: u16 = 0x0009;
const OP_NOTIFY: u16 = 0x000F;
const OP_DEVICE_INFO: u16 = 0x001D;
const OP_HOST_FEATURES: u16 = 0x004D;

/// Setting 0x0D: the listening mode (1 off, 2 noise cancellation,
/// 3 transparency, 4 adaptive)
const SETTING_LISTENING_MODE: u8 = 0x0D;

/// Connect: version 1.2, no features
const CONNECT: [u8; 16] = [KIND_CONNECT, 0, SERVICE, 0, 0x01, 0x00, 0x02, 0x00, 0, 0, 0, 0, 0, 0, 0, 0];
/// What the host can do: the value a computer of the earbuds' own vendor
/// sends (unknown bits; without it Adaptive may be refused)
const HOST_FEATURES: [u8; 8] = [0xFF, 0, 0, 0, 0, 0, 0, 0];
/// Every notification
const NOTIFY_ALL: [u8; 4] = [0xFF; 4];

// Battery components and states
const PART_SINGLE: u8 = 0x01;
const PART_RIGHT: u8 = 0x02;
const PART_LEFT: u8 = 0x04;
const PART_CASE: u8 = 0x08;
const POWER_CHARGING: u8 = 0x01;
const POWER_ABSENT: u8 = 0x04;

/// From the stream's start to opening the channel: earbuds may give up the
/// audio set-up when it opens during it (not confirmed)
const OPEN_DELAY: Duration = Duration::from_secs(2);
/// How long the connect answer is waited for before the rest is sent
/// anyway (not every host waits for it)
const CONNECT_WAIT: Duration = Duration::from_millis(500);
/// Between a failed open or a closed channel and the next open
const RETRY_GAP: Duration = Duration::from_secs(5);
/// Opens tried per stream (the earbuds' own open is taken at any time)
const MAX_OPENS: u32 = 3;
/// How long the earbuds have to confirm a listening mode
const ECHO_TIMEOUT: Duration = Duration::from_secs(3);
/// From asking for notifications to offering every listening mode, when no
/// device info tells the model
const INFO_WAIT: Duration = Duration::from_secs(3);

fn command(opcode: u16, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![KIND_COMMAND, 0, SERVICE, 0];
    p.extend(opcode.to_le_bytes());
    p.extend(payload);
    p
}

fn noise_setting(mode: NoiseMode) -> Vec<u8> {
    command(OP_SETTING, &[SETTING_LISTENING_MODE, noise_value(mode), 0, 0, 0])
}

fn noise_value(mode: NoiseMode) -> u8 {
    match mode {
        NoiseMode::Off => 0x01,
        NoiseMode::NoiseCancellation => 0x02,
        NoiseMode::Transparency => 0x03,
        NoiseMode::Adaptive => 0x04,
    }
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0x01 => Some(NoiseMode::Off),
        0x02 => Some(NoiseMode::NoiseCancellation),
        0x03 => Some(NoiseMode::Transparency),
        0x04 => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

fn ear_state(value: u8) -> Option<EarState> {
    match value {
        0x00 => Some(EarState::InEar),
        0x01 => Some(EarState::OutOfEar),
        // 3: seen as a closed case, not confirmed
        0x02 | 0x03 => Some(EarState::InCase),
        _ => None,
    }
}

/// One battery entry: component, level, state
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Cell {
    part: u8,
    level: u8,
    state: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Packet {
    Connected {
        status: u16,
        minor: u16,
    },
    Battery(Vec<Cell>),
    /// The bud that holds the link first
    Ear(Vec<EarState>),
    Setting {
        id: u8,
        value: u8,
    },
    /// Its model number (the name before it is the user's: not kept)
    DeviceInfo {
        model: Option<String>,
    },
    Other(u16),
}

fn u16_at(p: &[u8], i: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*p.get(i)?, *p.get(i + 1)?]))
}

fn parse(p: &[u8]) -> Option<Packet> {
    let [kind, _, service, _, rest @ ..] = p else { return None };
    if *service != SERVICE {
        return None;
    }
    match *kind {
        KIND_CONNECTED => Some(Packet::Connected { status: u16_at(rest, 0)?, minor: u16_at(rest, 4).unwrap_or(0) }),
        KIND_COMMAND => {
            let opcode = u16_at(rest, 0)?;
            let payload = &rest[2..];
            Some(match opcode {
                OP_BATTERY => Packet::Battery(battery_cells(payload)),
                OP_EAR => Packet::Ear(payload.iter().take(2).filter_map(|&v| ear_state(v)).collect()),
                OP_SETTING => Packet::Setting { id: *payload.first()?, value: *payload.get(1)? },
                OP_DEVICE_INFO => Packet::DeviceInfo { model: model_number(payload) },
                other => Packet::Other(other),
            })
        }
        _ => None,
    }
}

/// A count, then that many entries of 5 bytes (component, 1, level, state,
/// 1); an entry cut short ends the list
fn battery_cells(payload: &[u8]) -> Vec<Cell> {
    let Some((&count, entries)) = payload.split_first() else { return Vec::new() };
    entries
        .as_chunks::<5>()
        .0
        .iter()
        .take(usize::from(count))
        .map(|e| Cell { part: e[0], level: e[2], state: e[3] })
        .collect()
}

/// After 5 bytes of unknown meaning, NUL-terminated strings: the name, then
/// the model number
fn model_number(payload: &[u8]) -> Option<String> {
    let strings = payload.get(5..)?;
    let model = strings.split(|&b| b == 0).nth(1)?;
    let model = std::str::from_utf8(model).ok()?.trim();
    // A model number is short and plain (A2084); anything else is not one
    (!model.is_empty() && model.len() <= 16 && model.bytes().all(|b| b.is_ascii_alphanumeric()))
        .then(|| model.to_owned())
}

/// The listening modes a model offers, as far as it is known
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Modes {
    /// The device info not come yet: none offered, so that a model without
    /// noise control never shows it for a moment
    Waiting,
    /// No noise control (a model without it, or no answer to a mode asked
    /// for): none offered unless the earbuds report a mode
    None,
    /// A model not in the table: every mode offered, and the earbuds'
    /// answers take out what they refuse
    Probe,
    /// Off and noise cancellation only
    OffAnc,
    /// Off, noise cancellation, transparency
    Basic,
    /// And Adaptive
    WithAdaptive,
}

impl Modes {
    /// By the model number of the device info (Apple's "Identify your
    /// AirPods" page). Never by the name: the user chooses it.
    fn by_model(model: &str) -> Option<Modes> {
        match model {
            // AirPods 1, 2, 3 and 4 without noise cancellation
            "A1523" | "A1722" | "A2031" | "A2032" | "A2564" | "A2565" | "A3050" | "A3053" | "A3054" => {
                Some(Modes::None)
            }
            // AirPods Pro (1st generation), AirPods Max (Lightning, USB-C)
            "A2083" | "A2084" | "A2096" | "A3184" => Some(Modes::Basic),
            // AirPods Pro 2 (Lightning, USB-C), AirPods Pro 3, AirPods 4
            // with noise cancellation, AirPods 5, AirPods Max 2
            "A2698" | "A2699" | "A2931" | "A3047" | "A3048" | "A3049" | "A3063" | "A3064" | "A3065" | "A3055"
            | "A3056" | "A3057" | "A3531" | "A3532" | "A3533" | "A3454" => Some(Modes::WithAdaptive),
            _ => None,
        }
    }

    /// By the product id of the Device ID record (vendor Apple), for Beats
    /// models, which report no model number of Apple's. None: not a Beats
    /// model in the table (AirPods go by their model number).
    fn by_product(product: u16) -> Option<Modes> {
        match product {
            // Powerbeats3, BeatsX, Solo3, Powerbeats Pro, Powerbeats4, Flex,
            // Solo 4, Solo Buds
            0x2003 | 0x2005 | 0x2006 | 0x200B | 0x200D | 0x2010 | 0x2025 | 0x2026 => Some(Modes::None),
            // Studio3: noise cancellation on or off
            0x2009 => Some(Modes::OffAnc),
            // Solo Pro, Studio Buds, Fit Pro, Studio Buds +, Studio Pro,
            // Powerbeats Pro 2, Powerbeats Fit
            0x200C | 0x2011 | 0x2012 | 0x2016 | 0x2017 | 0x201D | 0x202F => Some(Modes::Basic),
            _ => None,
        }
    }

    fn list(self) -> Vec<NoiseMode> {
        match self {
            Modes::Waiting | Modes::None => Vec::new(),
            Modes::OffAnc => vec![NoiseMode::Off, NoiseMode::NoiseCancellation],
            Modes::Basic => vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency],
            Modes::WithAdaptive | Modes::Probe => {
                vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive]
            }
        }
    }
}

/// What the earbuds told, and what of it the app shows
struct Buds {
    status: BudsStatus,
    modes: Modes,
    /// Asked for, and another mode came back: not offered again until the
    /// earbuds report it
    refused: Vec<NoiseMode>,
    /// A listening mode asked for, until the earbuds confirm one
    asked: Option<(NoiseMode, Instant)>,
    /// Until when the device info is waited for; then a model not told is
    /// probed
    info_until: Option<Instant>,
    /// The modes came from the product id ([`Modes::by_product`]): neither
    /// the device info nor a mode the earbuds report changes them
    by_product: bool,
    /// For the log, which counts what came
    counts: Counts,
}

#[derive(Debug, Default)]
struct Counts {
    packets: u32,
    battery: u32,
    ear: u32,
    modes: u32,
    other: u32,
    unparsed: u32,
}

impl Buds {
    #[cfg(test)]
    fn new() -> Buds {
        Buds::for_product(None)
    }

    /// `product`: the product id of the Device ID record (vendor Apple)
    fn for_product(product: Option<u16>) -> Buds {
        let known = product.and_then(Modes::by_product);
        let mut buds = Buds {
            status: BudsStatus::default(),
            modes: known.unwrap_or(Modes::Waiting),
            refused: Vec::new(),
            asked: None,
            info_until: None,
            by_product: known.is_some(),
            counts: Counts::default(),
        };
        buds.update_modes();
        buds
    }

    fn update_modes(&mut self) {
        let mut list = self.modes.list();
        list.retain(|m| !self.refused.contains(m));
        self.status.noise_modes = list;
    }

    fn on_packet(&mut self, data: &[u8]) {
        self.counts.packets += 1;
        let Some(packet) = parse(data) else {
            self.counts.unparsed += 1;
            return;
        };
        match packet {
            Packet::Connected { status, minor } => {
                tracing::info!("AirPods: connected (status {status}, version 1.{minor})");
            }
            Packet::Battery(cells) => {
                self.counts.battery += 1;
                self.on_battery(&cells);
            }
            Packet::Ear(states) => {
                self.counts.ear += 1;
                self.status.ear = states;
            }
            Packet::Setting { id: SETTING_LISTENING_MODE, value } => {
                self.counts.modes += 1;
                match noise_mode(value) {
                    Some(mode) => self.on_mode(mode),
                    None => tracing::info!("AirPods: listening mode {value} not known"),
                }
            }
            Packet::Setting { .. } => self.counts.other += 1,
            Packet::DeviceInfo { .. } if self.by_product => {
                tracing::info!("AirPods: device info (the model told by its Device ID)");
            }
            Packet::DeviceInfo { model } => {
                let known = model.as_deref().and_then(Modes::by_model);
                tracing::info!(
                    "AirPods: model {} ({})",
                    model.as_deref().unwrap_or("not given"),
                    if known.is_some() { "known" } else { "not known, its modes as they answer" }
                );
                // A mode already reported outweighs a table that says none
                match known {
                    Some(m) if !(m == Modes::None && self.status.noise.is_some()) => self.modes = m,
                    Some(_) => {}
                    None if self.modes == Modes::Waiting => self.modes = Modes::Probe,
                    None => {}
                }
                self.update_modes();
            }
            Packet::Other(_) => self.counts.other += 1,
        }
    }

    fn on_battery(&mut self, cells: &[Cell]) {
        let mut single = None;
        for c in cells {
            let power = (c.state != POWER_ABSENT && c.level <= 100)
                .then_some(BudBattery { percent: c.level, charging: c.state == POWER_CHARGING });
            match c.part {
                PART_LEFT => self.status.left = power,
                PART_RIGHT => self.status.right = power,
                PART_CASE => self.status.case = power,
                PART_SINGLE => single = power,
                _ => {}
            }
        }
        // One battery (headphones): shown as both sides
        if let Some(s) = single {
            self.status.left = Some(s);
            self.status.right = Some(s);
        }
    }

    fn on_mode(&mut self, mode: NoiseMode) {
        if let Some((asked, _)) = self.asked.take()
            && asked != mode
        {
            tracing::info!("AirPods: asked for {asked:?}, they keep {mode:?}");
            self.refused.push(asked);
        }
        if self.by_product {
            // The model's modes stay as the table says; a mode outside them
            // is not shown
            self.refused.retain(|m| *m != mode);
            self.update_modes();
            self.status.noise = self.modes.list().contains(&mode).then_some(mode);
            return;
        }
        // A mode reported: they have noise control, whatever the model said
        match self.modes {
            Modes::None => self.modes = Modes::Basic,
            Modes::Waiting => self.modes = Modes::Probe,
            _ => {}
        }
        if mode == NoiseMode::Adaptive && self.modes == Modes::Basic {
            self.modes = Modes::WithAdaptive;
        }
        self.refused.retain(|m| *m != mode);
        self.update_modes();
        self.status.noise = Some(mode);
    }

    /// The next deadline: of the device info or of a mode asked for
    fn deadline(&self) -> Option<Instant> {
        let info = self.info_until.filter(|_| self.modes == Modes::Waiting);
        [info, self.asked.map(|(_, t)| t)].into_iter().flatten().min()
    }

    /// Deadlines passed: no device info, so every mode is offered; no answer
    /// to a mode asked for from earbuds of a model not in the table that
    /// never reported one, so they have no noise control and the choice
    /// goes. True when what the app shows changed.
    fn check_deadlines(&mut self, now: Instant) -> bool {
        let mut changed = false;
        if self.modes == Modes::Waiting
            && let Some(until) = self.info_until
            && now >= until
        {
            tracing::info!("AirPods: no device info, every listening mode offered");
            self.modes = Modes::Probe;
            self.update_modes();
            changed = true;
        }
        changed | self.check_asked(now)
    }

    fn check_asked(&mut self, now: Instant) -> bool {
        let Some((mode, until)) = self.asked else { return false };
        if now < until {
            return false;
        }
        tracing::info!("AirPods: no answer to {mode:?}");
        self.asked = None;
        if self.modes == Modes::Probe && self.status.noise.is_none() {
            self.modes = Modes::None;
            self.update_modes();
            return true;
        }
        false
    }
}

enum Msg {
    Channel(u32, L2capEvent),
    Noise(NoiseMode),
    Stop,
}

/// The control channel's thread while a stream to AirPods runs. Dropping
/// it ends the thread, which closes the channel.
pub struct Session {
    tx: Sender<Msg>,
    status: Arc<std::sync::Mutex<Option<BudsStatus>>>,
}

impl Session {
    /// Starts the thread for `device`, the device being streamed to. What
    /// it learns goes to `events` as [`ServiceEvent::Buds`].
    /// `product`: the product id of its Device ID record (vendor Apple), if
    /// any; it tells Beats models apart.
    pub fn start(
        host: Arc<BtHost>,
        device: [u8; 6],
        product: Option<u16>,
        events: Sender<ServiceEvent>,
    ) -> Option<Session> {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(std::sync::Mutex::new(None));
        let buds = Buds::for_product(product);
        if buds.by_product {
            tracing::info!(
                "AirPods: Beats product 0x{:04X} by its Device ID, listening modes {:?}",
                product.unwrap_or_default(),
                buds.status.noise_modes
            );
        }
        let thread_tx = tx.clone();
        let thread_status = status.clone();
        let spawned = std::thread::Builder::new().name("airpods".into()).spawn(move || {
            run(&host, device, buds, &events, &rx, &thread_tx, &thread_status);
        });
        match spawned {
            Ok(_) => Some(Session { tx, status }),
            Err(e) => {
                tracing::warn!("AirPods: no thread for the control channel ({e})");
                None
            }
        }
    }
}

impl Earbuds for Session {
    fn set_noise(&self, mode: NoiseMode) -> bool {
        let offered = self
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|s| s.noise_modes.contains(&mode));
        offered && self.tx.send(Msg::Noise(mode)).is_ok()
    }

    fn toggle_noise(&self, mode: NoiseMode) -> Option<NoiseMode> {
        let next = {
            let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            let s = status.as_ref()?;
            toggled_noise_mode(&s.noise_modes, s.noise, mode)?
        };
        self.tx.send(Msg::Noise(next)).ok()?;
        Some(next)
    }

    fn cycle_noise(&self) -> Option<NoiseMode> {
        let next = {
            let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            let s = status.as_ref()?;
            next_noise_mode(&s.noise_modes, s.noise)?
        };
        self.tx.send(Msg::Noise(next)).ok()?;
        Some(next)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
    }
}

fn run(
    host: &BtHost,
    device: [u8; 6],
    mut buds: Buds,
    events: &Sender<ServiceEvent>,
    rx: &Receiver<Msg>,
    tx: &Sender<Msg>,
    shared: &std::sync::Mutex<Option<BudsStatus>>,
) {
    let sink = |tx: &Sender<Msg>| -> bt_host::L2capSink {
        let tx = tx.clone();
        Box::new(move |id, e| tx.send(Msg::Channel(id, e)).is_ok())
    };
    // Earbuds that open the channel themselves get it at any time
    let accept_tx = tx.clone();
    let listener = host
        .l2cap_listen(device, PSM, Box::new(move || Some(sink(&accept_tx))))
        .inspect_err(|e| tracing::info!("AirPods: their own open is not taken ({e:?})"))
        .ok();

    let mut channel: Option<u32> = None;
    // Connected, the rest not sent yet: until when the answer is waited for
    let mut connecting: Option<Instant> = None;
    let mut opens = 0u32;
    let mut next_open = Some(Instant::now() + OPEN_DELAY);
    let mut sent: Option<BudsStatus> = None;
    let publish = |buds: &Buds, sent: &mut Option<BudsStatus>, open: bool| {
        let now = open.then(|| buds.status.clone());
        if *sent != now {
            *shared.lock().unwrap_or_else(|e| e.into_inner()) = now.clone();
            let _ = events.send(ServiceEvent::Buds(now.clone()));
            *sent = now;
        }
    };

    loop {
        let now = Instant::now();
        if buds.check_deadlines(now) && channel.is_some() {
            publish(&buds, &mut sent, true);
        }
        if channel.is_none()
            && let Some(at) = next_open
            && now >= at
        {
            opens += 1;
            next_open = None;
            match host.l2cap_open(device, PSM, sink(tx)) {
                Ok(o) => {
                    tracing::info!("AirPods: control channel open");
                    channel = Some(o.id);
                    connecting = start(host, o.id);
                }
                Err(L2capError::NotConnected) => {
                    tracing::info!("AirPods: no connection for the control channel");
                    break;
                }
                Err(e) => {
                    tracing::info!("AirPods: control channel not opened ({e:?}, try {opens} of {MAX_OPENS})");
                    if opens < MAX_OPENS {
                        next_open = Some(Instant::now() + RETRY_GAP);
                    }
                }
            }
        }
        if let Some(until) = connecting
            && Instant::now() >= until
            && let Some(id) = channel
        {
            connecting = None;
            register(host, id, !buds.by_product);
            buds.info_until = Some(Instant::now() + INFO_WAIT);
        }
        let wake = [connecting, next_open.filter(|_| channel.is_none()), buds.deadline()].into_iter().flatten().min();
        let wait = wake.map_or(Duration::from_secs(3600), |t| t.saturating_duration_since(Instant::now()));
        let msg = match rx.recv_timeout(wait) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match msg {
            Msg::Stop => break,
            Msg::Noise(mode) => match channel {
                Some(id) if host.l2cap_send(id, noise_setting(mode)).wait().is_ok() => {
                    tracing::info!("AirPods: asking for {mode:?}");
                    buds.asked = Some((mode, Instant::now() + ECHO_TIMEOUT));
                }
                _ => tracing::info!("AirPods: {mode:?} not sent, no control channel"),
            },
            Msg::Channel(id, L2capEvent::Opened(_)) => {
                if channel.is_none() {
                    tracing::info!("AirPods: they opened the control channel");
                    channel = Some(id);
                    connecting = start(host, id);
                } else {
                    let _ = host.l2cap_close(id).wait();
                }
            }
            Msg::Channel(id, L2capEvent::Data(data)) if channel == Some(id) => {
                let was_connecting = connecting.is_some();
                buds.on_packet(&data);
                // The connect answer came: the rest at once
                if was_connecting && matches!(parse(&data), Some(Packet::Connected { .. })) {
                    connecting = None;
                    register(host, id, !buds.by_product);
                    buds.info_until = Some(Instant::now() + INFO_WAIT);
                }
                publish(&buds, &mut sent, true);
            }
            Msg::Channel(id, L2capEvent::Closed(reason)) if channel == Some(id) => {
                channel = None;
                connecting = None;
                buds.asked = None;
                publish(&buds, &mut sent, false);
                tracing::info!("AirPods: control channel closed ({reason:?}), {:?}", buds.counts);
                if reason != L2capCloseReason::Remote {
                    break;
                }
                if opens < MAX_OPENS {
                    next_open = Some(Instant::now() + RETRY_GAP);
                }
            }
            // Of a channel closed already
            Msg::Channel(..) => {}
        }
    }
    if let Some(id) = channel {
        let _ = host.l2cap_close(id).wait();
    }
    if let Some(l) = listener {
        let _ = host.l2cap_unlisten(l).wait();
    }
    publish(&buds, &mut sent, false);
    tracing::info!("AirPods: control ended, {:?}", buds.counts);
}

/// Sends the connect; returns until when its answer is waited for
fn start(host: &BtHost, id: u32) -> Option<Instant> {
    if host.l2cap_send(id, CONNECT.to_vec()).wait().is_err() {
        tracing::info!("AirPods: connect not sent");
        return None;
    }
    Some(Instant::now() + CONNECT_WAIT)
}

/// What the host can do (`features`: not to Beats models, which have no
/// mode it unlocks), then the notifications
fn register(host: &BtHost, id: u32, features: bool) {
    let features = features.then(|| host.l2cap_send(id, command(OP_HOST_FEATURES, &HOST_FEATURES)).wait().is_ok());
    let notify = host.l2cap_send(id, command(OP_NOTIFY, &NOTIFY_ALL)).wait();
    tracing::info!(
        "AirPods: notifications asked for (sent: features {}, notifications {})",
        features.map_or("not asked", |f| if f { "true" } else { "false" }),
        notify.is_ok()
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_adaptive_key_turns_adaptive_on_and_off() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let modes = [Off, Anc, Transparency, Adaptive];
        assert_eq!(toggled_noise_mode(&modes, Some(Anc), Adaptive), Some(Adaptive));
        assert_eq!(toggled_noise_mode(&modes, Some(Adaptive), Adaptive), Some(Off));
        // Off refused by these earbuds: the key keeps its mode
        assert_eq!(toggled_noise_mode(&[Anc, Transparency, Adaptive], Some(Adaptive), Adaptive), Some(Adaptive));
    }

    #[test]
    fn the_next_mode_key_goes_round_the_modes_offered() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let modes = [Off, Anc, Transparency, Adaptive];
        assert_eq!(next_noise_mode(&modes, Some(Anc)), Some(Transparency));
        assert_eq!(next_noise_mode(&modes, Some(Adaptive)), Some(Off));
        // Off refused by these earbuds: the first one offered
        assert_eq!(next_noise_mode(&[Anc, Transparency], Some(Off)), Some(Anc));
    }

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn packets_sent() {
        assert_eq!(CONNECT.to_vec(), hex("00 00 04 00 01 00 02 00 00 00 00 00 00 00 00 00"));
        assert_eq!(command(OP_HOST_FEATURES, &HOST_FEATURES), hex("04 00 04 00 4D 00 FF 00 00 00 00 00 00 00"));
        assert_eq!(command(OP_NOTIFY, &NOTIFY_ALL), hex("04 00 04 00 0F 00 FF FF FF FF"));
        assert_eq!(noise_setting(NoiseMode::Transparency), hex("04 00 04 00 09 00 0D 03 00 00 00"));
        assert_eq!(noise_setting(NoiseMode::Adaptive), hex("04 00 04 00 09 00 0D 04 00 00 00"));
    }

    #[test]
    fn connect_answer() {
        let p = parse(&hex("01 00 04 00 00 00 01 00 02 00 05 00 49 4E 05 00 A5 4F")).unwrap();
        assert_eq!(p, Packet::Connected { status: 0, minor: 2 });
        // Shorter than known: still an answer
        assert_eq!(parse(&hex("01 00 04 00 00 00")), Some(Packet::Connected { status: 0, minor: 0 }));
    }

    #[test]
    fn battery_in_either_order() {
        let mut b = Buds::new();
        b.on_packet(&hex("04 00 04 00 04 00 03 02 01 50 02 01 04 01 4B 01 01 08 01 1E 02 01"));
        assert_eq!(b.status.right, Some(BudBattery { percent: 80, charging: false }));
        assert_eq!(b.status.left, Some(BudBattery { percent: 75, charging: true }));
        assert_eq!(b.status.case, Some(BudBattery { percent: 30, charging: false }));
        assert_eq!(ipc::buds_level(&b.status), Some(75));
        // Left first, the case gone
        b.on_packet(&hex("04 00 04 00 04 00 03 04 01 64 02 01 02 01 63 02 01 08 01 00 04 01"));
        assert_eq!(b.status.left.unwrap().percent, 100);
        assert_eq!(b.status.right.unwrap().percent, 99);
        assert_eq!(b.status.case, None);
        assert_eq!(ipc::buds_level(&b.status), Some(99));
    }

    #[test]
    fn battery_tolerates_odd_packets() {
        let mut b = Buds::new();
        // The count says 3, two entries came; a level above 100 is no level
        b.on_packet(&hex("04 00 04 00 04 00 03 02 01 C8 02 01 04 01 32 02 01 08 01"));
        assert_eq!(b.status.right, None);
        assert_eq!(b.status.left.unwrap().percent, 50);
        assert_eq!(b.status.case, None);
        // One battery: both sides
        b.on_packet(&hex("04 00 04 00 04 00 01 01 01 2A 02 01"));
        assert_eq!(ipc::buds_level(&b.status), Some(42));
        assert_eq!(battery_cells(&[]), Vec::new());
    }

    #[test]
    fn ear_states() {
        let mut b = Buds::new();
        b.on_packet(&hex("04 00 04 00 06 00 00 01"));
        assert_eq!(b.status.ear, vec![EarState::InEar, EarState::OutOfEar]);
        b.on_packet(&hex("04 00 04 00 06 00 02 03"));
        assert_eq!(b.status.ear, vec![EarState::InCase, EarState::InCase]);
    }

    fn info(model: &str) -> Vec<u8> {
        [&hex("04 00 04 00 1D 00 01 B2 00 08 00")[..], b"My buds\0", model.as_bytes(), b"\0Apple Inc.\0"].concat()
    }

    #[test]
    fn modes_by_model() {
        assert_eq!(parse(&info("A2084")), Some(Packet::DeviceInfo { model: Some("A2084".into()) }));
        let mut b = Buds::new();
        b.on_packet(&info("A2084"));
        assert_eq!(b.status.noise_modes.len(), 3);
        // AirPods 4 with noise cancellation (#595)
        let mut b = Buds::new();
        b.on_packet(&info("A3056"));
        assert_eq!(b.status.noise_modes.len(), 4);
        // AirPods 4 without it
        let mut b = Buds::new();
        b.on_packet(&info("A3050"));
        assert!(b.status.noise_modes.is_empty());
        // A model without noise control does not hide a mode already reported
        let mut b = Buds::new();
        b.on_packet(&hex("04 00 04 00 09 00 0D 02 00 00 00"));
        b.on_packet(&info("A3050"));
        assert_eq!(b.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(!b.status.noise_modes.is_empty());
        // No model in it
        assert_eq!(model_number(&hex("01 02")), None);
    }

    #[test]
    fn a_model_not_known_is_probed() {
        // Every mode offered until the earbuds answer
        let mut b = Buds::new();
        b.on_packet(&info("A9999"));
        assert_eq!(b.status.noise_modes.len(), 4);
        // Off refused (another mode came back): not offered again
        b.asked = Some((NoiseMode::Off, Instant::now() + ECHO_TIMEOUT));
        b.on_packet(&hex("04 00 04 00 09 00 0D 03 00 00 00"));
        assert_eq!(b.status.noise, Some(NoiseMode::Transparency));
        assert!(!b.status.noise_modes.contains(&NoiseMode::Off));
        assert_eq!(b.status.noise_modes.len(), 3);
        // Reported later (a stem press): offered again
        b.on_packet(&hex("04 00 04 00 09 00 0D 01 00 00 00"));
        assert!(b.status.noise_modes.contains(&NoiseMode::Off));
        // A timeout does not hide the modes of earbuds that reported one
        b.asked = Some((NoiseMode::Adaptive, Instant::now()));
        assert!(!b.check_asked(Instant::now()));
        assert_eq!(b.status.noise_modes.len(), 4);
    }

    #[test]
    fn no_answer_hides_noise_control() {
        // Nothing offered while the device info may come
        let mut b = Buds::new();
        assert!(b.status.noise_modes.is_empty());
        let now = Instant::now();
        b.info_until = Some(now + INFO_WAIT);
        assert_eq!(b.deadline(), Some(now + INFO_WAIT));
        assert!(!b.check_deadlines(now));
        // It never came: every mode offered
        assert!(b.check_deadlines(now + INFO_WAIT));
        assert_eq!(b.status.noise_modes.len(), 4);
        assert_eq!(b.deadline(), None);
        b.asked = Some((NoiseMode::NoiseCancellation, now + ECHO_TIMEOUT));
        assert!(!b.check_asked(now));
        assert!(b.check_asked(now + ECHO_TIMEOUT));
        assert!(b.status.noise_modes.is_empty());
        // A mode reported after all: shown again
        b.on_packet(&hex("04 00 04 00 09 00 0D 02 00 00 00"));
        assert_eq!(b.status.noise_modes.len(), 3);
        b.on_packet(&hex("04 00 04 00 09 00 0D 04 00 00 00"));
        assert_eq!(b.status.noise, Some(NoiseMode::Adaptive));
        assert!(b.status.noise_modes.contains(&NoiseMode::Adaptive));
        // An unknown value changes nothing
        b.on_packet(&hex("04 00 04 00 09 00 0D 09 00 00 00"));
        assert_eq!(b.status.noise, Some(NoiseMode::Adaptive));
    }

    #[test]
    fn adaptive_refused_is_not_offered_again() {
        let mut b = Buds::new();
        b.on_packet(&info("A3048"));
        assert!(b.status.noise_modes.contains(&NoiseMode::Adaptive));
        b.asked = Some((NoiseMode::Adaptive, Instant::now() + ECHO_TIMEOUT));
        b.on_packet(&hex("04 00 04 00 09 00 0D 02 00 00 00"));
        assert_eq!(b.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(!b.status.noise_modes.contains(&NoiseMode::Adaptive));
        assert!(b.asked.is_none());
    }

    #[test]
    fn junk_is_counted_not_fatal() {
        let mut b = Buds::new();
        for p in
            [hex(""), hex("04 00"), hex("04 00 05 00 04 00 01"), hex("09 00 04 00 01 00"), hex("04 00 04 00 09 00")]
        {
            b.on_packet(&p);
        }
        assert_eq!(b.counts.unparsed, 5);
        b.on_packet(&hex("04 00 04 00 2B 00 01 02"));
        assert_eq!(b.counts.other, 1);
    }

    #[test]
    fn beats_modes_by_product_id() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        // Studio Buds +, Fit Pro, Studio Pro, Powerbeats Fit: offered at once,
        // no device info waited for
        for pid in [0x2016, 0x2012, 0x2017, 0x202F, 0x200C, 0x2011, 0x201D] {
            let b = Buds::for_product(Some(pid));
            assert_eq!(b.status.noise_modes, [Off, Anc, Transparency], "{pid:#06X}");
            assert_eq!(b.deadline(), None);
        }
        // Studio3: noise cancellation on or off
        assert_eq!(Buds::for_product(Some(0x2009)).status.noise_modes, [Off, Anc]);
        // No noise control: Solo3, Solo 4, Solo Buds, Powerbeats Pro, Flex ...
        for pid in [0x2003, 0x2005, 0x2006, 0x200B, 0x200D, 0x2010, 0x2025, 0x2026] {
            assert!(Buds::for_product(Some(pid)).status.noise_modes.is_empty(), "{pid:#06X}");
        }
        // Not in the table (Beats 360, any AirPods): as before, the device
        // info is waited for
        for pid in [None, Some(0x2038), Some(0x2014), Some(0x201B)] {
            let b = Buds::for_product(pid);
            assert_eq!(b.modes, Modes::Waiting);
            assert!(!b.by_product);
        }
    }

    #[test]
    fn beats_without_noise_control_never_offer_it() {
        let mut b = Buds::for_product(Some(0x2025));
        // A mode reported anyway, a device info of an unknown model: nothing
        b.on_packet(&hex("04 00 04 00 09 00 0D 01 00 00 00"));
        b.on_packet(&info("B1234"));
        assert!(b.status.noise_modes.is_empty());
        assert_eq!(b.status.noise, None);
        // The device info of a known AirPods model does not change it either
        b.on_packet(&info("A3048"));
        assert!(b.status.noise_modes.is_empty());
        let now = Instant::now();
        assert!(!b.check_deadlines(now + INFO_WAIT));
        assert!(b.status.noise_modes.is_empty());
    }

    #[test]
    fn beats_with_noise_control_echo_their_modes() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let mut b = Buds::for_product(Some(0x2016));
        b.on_packet(&info("B9999"));
        assert_eq!(b.status.noise_modes, [Off, Anc, Transparency]);
        // The echo of each mode written
        for (frame, mode) in [
            ("04 00 04 00 09 00 0D 01 00 00 00", Off),
            ("04 00 04 00 09 00 0D 02 00 00 00", Anc),
            ("04 00 04 00 09 00 0D 03 00 00 00", Transparency),
        ] {
            assert_eq!(noise_setting(mode), hex(frame));
            b.asked = Some((mode, Instant::now() + ECHO_TIMEOUT));
            b.on_packet(&hex(frame));
            assert_eq!(b.status.noise, Some(mode));
            assert!(b.asked.is_none());
        }
        // Adaptive reported: not one of the model's, not shown nor offered
        b.on_packet(&hex("04 00 04 00 09 00 0D 04 00 00 00"));
        assert_eq!(b.status.noise, None);
        assert_eq!(b.status.noise_modes, [Off, Anc, Transparency]);
        // Studio3 refusing Off: not offered again until reported
        let mut b = Buds::for_product(Some(0x2009));
        b.asked = Some((Off, Instant::now() + ECHO_TIMEOUT));
        b.on_packet(&hex("04 00 04 00 09 00 0D 02 00 00 00"));
        assert_eq!(b.status.noise_modes, [Anc]);
        b.on_packet(&hex("04 00 04 00 09 00 0D 01 00 00 00"));
        assert_eq!(b.status.noise_modes, [Off, Anc]);
        // No answer to a mode: the table's modes stay
        b.asked = Some((Anc, Instant::now()));
        assert!(!b.check_asked(Instant::now()));
        assert_eq!(b.status.noise_modes, [Off, Anc]);
    }

    #[test]
    fn beats_battery_of_headphones_and_earbuds() {
        // Headphones (Solo 4): one battery, shown for both sides
        let mut b = Buds::for_product(Some(0x2025));
        b.on_packet(&hex("04 00 04 00 04 00 01 01 01 37 01 01"));
        assert_eq!(b.status.left, Some(BudBattery { percent: 55, charging: true }));
        assert_eq!(b.status.right, b.status.left);
        assert_eq!(b.status.case, None);
        assert_eq!(ipc::buds_level(&b.status), Some(55));
        // Earbuds (Solo Buds): each bud, the case without a battery of its own
        let mut b = Buds::for_product(Some(0x2026));
        b.on_packet(&hex("04 00 04 00 04 00 03 04 01 5A 02 01 02 01 50 02 01 08 01 00 04 01"));
        assert_eq!(b.status.left.unwrap().percent, 90);
        assert_eq!(b.status.right.unwrap().percent, 80);
        assert_eq!(b.status.case, None);
    }

    #[test]
    fn airpods_unchanged_without_a_beats_product() {
        // The device info still decides for AirPods, with or without their
        // product id
        for pid in [None, Some(0x2024)] {
            let mut b = Buds::for_product(pid);
            b.on_packet(&info("A3048"));
            assert_eq!(b.status.noise_modes.len(), 4);
            let mut b = Buds::for_product(pid);
            b.on_packet(&info("A3050"));
            assert!(b.status.noise_modes.is_empty());
            // A reported mode widens a model without noise control, as before
            b.on_packet(&hex("04 00 04 00 09 00 0D 02 00 00 00"));
            assert_eq!(b.status.noise_modes.len(), 3);
        }
    }

    #[test]
    fn only_known_safe_opcodes_are_sent() {
        // Opcodes never sent: routing, rename, keys and the like
        const NEVER: [u16; 5] = [0x0010, 0x0014, 0x0017, 0x001A, 0x0030];
        let mut sent = vec![command(OP_HOST_FEATURES, &HOST_FEATURES), command(OP_NOTIFY, &NOTIFY_ALL)];
        sent.extend(
            [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive]
                .map(noise_setting),
        );
        for p in &sent {
            let opcode = u16_at(p, 4).unwrap();
            assert!(!NEVER.contains(&opcode), "{opcode:#06X}");
            assert!([OP_HOST_FEATURES, OP_NOTIFY, OP_SETTING].contains(&opcode));
            // The only setting written is the listening mode
            if opcode == OP_SETTING {
                assert_eq!(p[6], SETTING_LISTENING_MODE);
            }
        }
        assert_eq!(CONNECT[0], KIND_CONNECT);
    }
}

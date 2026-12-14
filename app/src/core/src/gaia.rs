//! Developer > Tools > GAIA: the equalizer and noise control of headphones
//! with a Qualcomm chip, over their GAIA service (vendor 0x001D: music
//! processing, feature 5; audio curation, feature 8). Classic headphones
//! take it over RFCOMM (frames with a header), LE Audio ones over GATT (the
//! bare PDUs, a command characteristic written, a response one notifying).
//!
//! One session thread runs while the tool is shown: the UI asks
//! (gaia.watch) every few seconds, and a session not asked about for
//! [`WATCH_LIFE`] ends. It talks to the headphones the stream plays to and
//! publishes what they report (Snapshot::gaia). Nothing is saved: the
//! headphones keep what is set.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bt_host::{BtHost, LeDeviceId, RfcommEvent};
use ipc::{ErrorInfo, Event, GaiaBand, GaiaPreset, GaiaState};

use crate::state::{CoreState, bad_request, err};

const VENDOR: u16 = 0x001D;
/// The basic feature: its commands 1 and 2 read the feature list
const BASIC: u8 = 0;
const FEATURES_FIRST: u8 = 1;
const FEATURES_NEXT: u8 = 2;
const MUSIC: u8 = 5;
const CURATION: u8 = 8;

// Music processing
const GET_PRESETS: u8 = 1;
const GET_PRESET: u8 = 2;
const SET_PRESET: u8 = 3;
const GET_BANDS: u8 = 4;
const GET_CONFIG: u8 = 5;
const SET_CONFIG: u8 = 6;
/// The preset id of the user bands
const USER_SET: u8 = 0x3F;

// Audio curation
const ANC_STATE_GET: u8 = 0;
const ANC_STATE_SET: u8 = 1;
const MODES: u8 = 2;
const MODE_GET: u8 = 3;
const MODE_SET: u8 = 4;

const COMMAND: u8 = 0;
const NOTICE: u8 = 1;
const ANSWER: u8 = 2;
const ERROR: u8 = 3;

/// How long an answer is waited for
const ANSWER_WAIT: Duration = Duration::from_millis(1500);
/// A session not asked about (gaia.watch) for this long ends
const WATCH_LIFE: Duration = Duration::from_secs(6);
/// How often the state is read again
const POLL: Duration = Duration::from_secs(2);
/// Calibration: how long written gains may take to show in what is read
/// (Xiaomi Buds 5 still answer the old gains right after a write)
const SETTLE: Duration = Duration::from_millis(1500);
/// Calibration: between two reads while waiting for the gains to settle
const SETTLE_STEP: Duration = Duration::from_millis(150);
/// After a failed open, before the next try
const RETRY: Duration = Duration::from_secs(5);
/// The user bands' range, tenths of a dB
const GAIN_MIN: i16 = -120;
const GAIN_MAX: i16 = 120;

/// The client id the tool's claim on the headphones' control channel goes
/// by (the IPC connections count up from 1)
const CLAIM: u64 = u64::MAX - 7;

/// Classic: GAIA's own service, then the serial port service
const RFCOMM_SERVICES: [&str; 2] = ["00001107-d102-11e1-9b23-00025b00a5a5", "1101"];
/// LE: the GAIA service, its command and response characteristics
const GATT_SERVICE: &str = "00001100-d102-11e1-9b23-00025b00a5a5";
const GATT_COMMAND: &str = "00001101-d102-11e1-9b23-00025b00a5a5";
const GATT_RESPONSE: &str = "00001102-d102-11e1-9b23-00025b00a5a5";

/// The built-in presets' names (Qualcomm's GAIA client); others show as
/// "Preset N"
const PRESET_NAMES: [(u8, &str); 10] = [
    (0x00, "Off"),
    (0x01, "Rock"),
    (0x02, "Pop"),
    (0x03, "Classical"),
    (0x04, "Techno"),
    (0x05, "R&B"),
    (0x06, "Ambient"),
    (0x07, "Metal"),
    (0x08, "Funk"),
    (0x09, "Speech"),
];

/// The fixed user presets: dB at [`USER_FREQS`], spread over the
/// headphones' own bands
const USER_FREQS: [f32; 10] = [50., 100., 250., 500., 1000., 2000., 4000., 8000., 12000., 16000.];
const USER_PRESETS: [(&str, [f32; 10]); 7] = [
    ("Balance", [0., 0., 0., 0., 0., 0., 0., 0., 0., 0.]),
    ("Pop", [0., -1., 0., 1., 4., 3., 1., 0., -1., 1.]),
    ("Rock", [4., 3., 3., 1., 0., -1., 0., 1., 2., 4.]),
    ("Vocal", [-2., -3., -3., 0., 1., 4., 3., 2., -2., -2.]),
    ("Live", [5., 5., 6., 0., -1., 0., 3., 4., 6., 5.]),
    ("Classical", [4., 4., 3., 2., -1., -2., 0., 1., 3., 4.]),
    ("Bass", [3., 3., 3., 0., 0., 0., 0., 0., 0., 0.]),
];

enum Cmd {
    Preset(u8),
    Gains(Vec<i16>),
    AncMode(Option<u8>),
    Anc(bool),
}

struct Handle {
    tx: Sender<Cmd>,
    last: Arc<Mutex<Instant>>,
    ready: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
}

static TOOL: Mutex<Option<Handle>> = Mutex::new(None);

fn tool() -> std::sync::MutexGuard<'static, Option<Handle>> {
    TOOL.lock().unwrap_or_else(|e| e.into_inner())
}

/// gaia.watch: starts the session, or keeps it
pub fn watch(state: &Arc<CoreState>) -> Result<(), ErrorInfo> {
    if !state.service.settings().gaia() {
        return Err(err("gaia.not_ready", "ipc.error.gaia_not_ready"));
    }
    let mut g = tool();
    if let Some(h) = g.as_ref().filter(|h| h.running.load(Ordering::Acquire)) {
        *h.last.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    let h = Handle {
        tx,
        last: Arc::new(Mutex::new(Instant::now())),
        ready: Arc::new(AtomicBool::new(false)),
        running: Arc::new(AtomicBool::new(true)),
    };
    let (state, last, ready, running) = (state.clone(), h.last.clone(), h.ready.clone(), h.running.clone());
    std::thread::Builder::new()
        .name("gaia".into())
        .spawn(move || {
            run(&state, &rx, &last, &ready);
            running.store(false, Ordering::Release);
            state.publish(Event::Gaia(None));
        })
        .map_err(|_| err("gaia.not_ready", "ipc.error.gaia_not_ready"))?;
    *g = Some(h);
    Ok(())
}

fn send(cmd: Cmd) -> Result<(), ErrorInfo> {
    let g = tool();
    let h = g
        .as_ref()
        .filter(|h| h.running.load(Ordering::Acquire) && h.ready.load(Ordering::Acquire))
        .ok_or_else(|| err("gaia.not_ready", "ipc.error.gaia_not_ready"))?;
    h.tx.send(cmd).map_err(|_| err("gaia.not_ready", "ipc.error.gaia_not_ready"))
}

fn eq_allowed(state: &CoreState) -> Result<(), ErrorInfo> {
    if state.service.settings().gaia.eq_source == "bluecaster" {
        return Err(err("gaia.eq_source", "ipc.error.gaia_eq_source"));
    }
    Ok(())
}

fn anc_allowed(state: &CoreState) -> Result<(), ErrorInfo> {
    if state.service.settings().gaia.anc_source == "bluecaster" {
        return Err(err("gaia.anc_source", "ipc.error.gaia_anc_source"));
    }
    Ok(())
}

pub fn set_preset(state: &CoreState, preset: u8) -> Result<(), ErrorInfo> {
    eq_allowed(state)?;
    let offered = state.snapshot().1.gaia.is_some_and(|g| g.presets.iter().any(|p| p.id == preset));
    if !offered {
        return Err(bad_request("gaia.bad_request", "gaia.set_preset", format!("preset {preset} not offered")));
    }
    send(Cmd::Preset(preset))
}

pub fn set_gains(state: &CoreState, gains: Vec<i16>) -> Result<(), ErrorInfo> {
    eq_allowed(state)?;
    send(Cmd::Gains(gains))
}

pub fn set_user_preset(state: &CoreState, index: u8) -> Result<(), ErrorInfo> {
    eq_allowed(state)?;
    let (_, db) =
        USER_PRESETS.get(usize::from(index)).ok_or_else(|| err("gaia.not_ready", "ipc.error.gaia_not_ready"))?;
    let bands = state.snapshot().1.gaia.map(|g| g.bands).unwrap_or_default();
    if bands.is_empty() {
        return Err(err("gaia.not_ready", "ipc.error.gaia_not_ready"));
    }
    send(Cmd::Gains(bands.iter().map(|b| preset_gain(db, b.hz)).collect()))
}

pub fn set_anc_mode(state: &CoreState, mode: Option<u8>) -> Result<(), ErrorInfo> {
    anc_allowed(state)?;
    send(Cmd::AncMode(mode))
}

pub fn set_anc(state: &CoreState, on: bool) -> Result<(), ErrorInfo> {
    anc_allowed(state)?;
    send(Cmd::Anc(on))
}

/// A user preset's gain at `hz` (tenths of a dB): its points joined on a
/// log frequency axis, the end points beyond them
fn preset_gain(db: &[f32; 10], hz: u32) -> i16 {
    let f = (hz.max(1) as f32).ln();
    let xs: Vec<f32> = USER_FREQS.iter().map(|x| x.ln()).collect();
    let v = if f <= xs[0] {
        db[0]
    } else if f >= xs[9] {
        db[9]
    } else {
        let i = xs.windows(2).position(|w| f >= w[0] && f <= w[1]).unwrap_or(0);
        let t = (f - xs[i]) / (xs[i + 1] - xs[i]);
        db[i] + (db[i + 1] - db[i]) * t
    };
    (v * 10.).round() as i16
}

// ---- Packets ----

#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    feature: u8,
    kind: u8,
    command: u8,
    payload: Vec<u8>,
}

fn word(feature: u8, kind: u8, command: u8) -> u16 {
    (u16::from(feature & 0x7F) << 9) | (u16::from(kind & 0x03) << 7) | u16::from(command & 0x7F)
}

fn pdu(feature: u8, command: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = VENDOR.to_be_bytes().to_vec();
    p.extend(word(feature, COMMAND, command).to_be_bytes());
    p.extend(payload);
    p
}

fn parse_pdu(p: &[u8]) -> Option<Packet> {
    if p.len() < 4 || u16::from_be_bytes([p[0], p[1]]) != VENDOR {
        return None;
    }
    let w = u16::from_be_bytes([p[2], p[3]]);
    Some(Packet {
        feature: (w >> 9) as u8,
        kind: ((w >> 7) & 0x03) as u8,
        command: (w & 0x7F) as u8,
        payload: p[4..].to_vec(),
    })
}

/// An RFCOMM frame around a PDU (version 3, no checksum)
fn frame(pdu: &[u8]) -> Vec<u8> {
    let n = pdu.len().saturating_sub(4);
    let mut f = if n > 0xFF {
        let mut h = vec![0xFF, 3, 0x02];
        h.extend((n as u16).to_be_bytes());
        h
    } else {
        vec![0xFF, 3, 0x00, n as u8]
    };
    f.extend(pdu);
    f
}

/// The PDUs of the whole frames at the start of `buf` (consumed); bytes
/// before a frame's 0xFF are dropped
fn take_frames(buf: &mut Vec<u8>) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let Some(start) = buf.iter().position(|&b| b == 0xFF) else {
            buf.clear();
            return out;
        };
        buf.drain(..start);
        if buf.len() < 4 {
            return out;
        }
        let flags = buf[2];
        if !matches!(buf[1], 3 | 4) || flags & !0x03 != 0 {
            buf.remove(0);
            continue;
        }
        let head = if flags & 0x02 != 0 { 5 } else { 4 };
        if buf.len() < head {
            return out;
        }
        let n = if head == 5 { usize::from(u16::from_be_bytes([buf[3], buf[4]])) } else { usize::from(buf[3]) };
        let total = head + 4 + n + usize::from(flags & 0x01);
        if buf.len() < total {
            if buf.len() > 4096 {
                buf.clear();
            }
            return out;
        }
        out.push(buf[head..head + 4 + n].to_vec());
        buf.drain(..total);
    }
}

// ---- Links ----

trait Link: Send {
    fn send(&mut self, pdu: &[u8]) -> bool;
    /// The next packet; None: none by `until`; Err: the link went
    fn recv(&mut self, until: Instant) -> Result<Option<Packet>, ()>;
    fn close(&mut self);
}

struct RfcommLink {
    state: Arc<CoreState>,
    host: Arc<BtHost>,
    id: u32,
    addr: [u8; 6],
    rx: Receiver<Option<Vec<u8>>>,
    buf: Vec<u8>,
    queue: VecDeque<Packet>,
    /// BlueCaster's own control stepped aside: it watches the traffic
    claimed: bool,
}

impl Link for RfcommLink {
    fn send(&mut self, pdu: &[u8]) -> bool {
        let f = frame(pdu);
        if self.claimed {
            self.state.service.external_data(self.addr, &f, false);
        }
        self.host.rfcomm_send(self.id, f).wait().is_ok()
    }

    fn recv(&mut self, until: Instant) -> Result<Option<Packet>, ()> {
        loop {
            if let Some(p) = self.queue.pop_front() {
                return Ok(Some(p));
            }
            let left = until.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(Some(data)) => {
                    if self.claimed {
                        self.state.service.external_data(self.addr, &data, true);
                    }
                    self.buf.extend_from_slice(&data);
                    let frames = take_frames(&mut self.buf);
                    self.queue.extend(frames.iter().filter_map(|f| parse_pdu(f)));
                }
                Ok(None) | Err(RecvTimeoutError::Disconnected) => return Err(()),
                Err(RecvTimeoutError::Timeout) => return Ok(None),
            }
        }
    }

    fn close(&mut self) {
        let _ = self.host.rfcomm_close(self.id).wait();
    }
}

struct GattLink {
    host: Arc<BtHost>,
    device: LeDeviceId,
    command: u16,
    rx: Receiver<Vec<u8>>,
    /// Keeps apps' gatt.open off the service while the tool uses it
    _claim: crate::gatt::Claim,
}

impl Link for GattLink {
    fn send(&mut self, pdu: &[u8]) -> bool {
        self.host.le_write(self.device, self.command, pdu.to_vec()).is_ok()
    }

    fn recv(&mut self, until: Instant) -> Result<Option<Packet>, ()> {
        loop {
            let left = until.saturating_duration_since(Instant::now());
            match self.rx.recv_timeout(left) {
                Ok(v) => {
                    if let Some(p) = parse_pdu(&v) {
                        return Ok(Some(p));
                    }
                }
                Err(RecvTimeoutError::Timeout) => return Ok(None),
                Err(RecvTimeoutError::Disconnected) => return Err(()),
            }
        }
    }

    fn close(&mut self) {}
}

// ---- The session ----

/// The headphones the stream plays to: address, name, over LE Audio, and
/// the profile that plays to them
#[derive(Debug, Clone, PartialEq, Eq)]
struct Target {
    addr: [u8; 6],
    name: String,
    le: bool,
    profile: String,
}

fn target(state: &CoreState) -> Option<Target> {
    let snap = state.snapshot().1;
    if !matches!(snap.stream.state, ipc::StreamState::Streaming | ipc::StreamState::Connecting) {
        return None;
    }
    let name = snap.stream.profile.as_deref()?;
    let p = snap.profiles.iter().find(|p| p.name == name)?;
    let addr = bt_host::parse_addr(&p.device_address)?;
    let le = p.le_audio || snap.stream.info.as_ref().is_some_and(|i| i.le.is_some());
    Some(Target {
        addr,
        name: if p.device_name.is_empty() { p.name.clone() } else { p.device_name.clone() },
        le,
        profile: p.name.clone(),
    })
}

/// How the headphones count the gains of their user bands; found out by
/// [`Session::calibrate`] before the first gains are written
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scale {
    /// Not known yet: what is read shows as 1/60 dB
    Unknown,
    /// Written and read in 1/60 dB (Qualcomm's own)
    Sixtieths,
    /// Written in 0.5 dB steps, read as a curve of their own plus 30 x
    /// written, in 1/60 dB (seen on Xiaomi Buds 5)
    HalfDb,
    /// Neither: no gains are written
    Odd,
}

/// The raw value calibration writes to the first band: 0.1 dB in 1/60 dB,
/// 3 dB in 0.5 dB steps; harmless either way
const PROBE_RAW: i16 = 6;

struct Session {
    state: Arc<CoreState>,
    link: Box<dyn Link>,
    gs: GaiaState,
    published: Option<GaiaState>,
    scale: Scale,
    /// [`Scale::HalfDb`]: their own curve (1/60 dB per band), read with
    /// every gain written as 0
    curve: Vec<i16>,
    /// Calibrations whose probe write never showed in what was read
    blank_calibrations: u8,
    lost: bool,
    claimed: Option<[u8; 6]>,
}

fn open_rfcomm(state: &Arc<CoreState>, host: &Arc<BtHost>, t: &Target, claim: bool) -> Result<Session, &'static str> {
    if claim {
        state.service.external_channel(CLAIM, t.addr);
    }
    let mut taken = false;
    for service in RFCOMM_SERVICES {
        let Some(uuid) = bt_host::parse_uuid(service) else { continue };
        let (tx, rx) = mpsc::channel();
        let sink = Box::new(move |_: u32, ev: RfcommEvent| -> bool {
            match ev {
                RfcommEvent::Data(d) => tx.send(Some(d)).is_ok(),
                RfcommEvent::Closed(_) => {
                    let _ = tx.send(None);
                    true
                }
            }
        });
        let opened = match host.rfcomm_open(t.addr, uuid, sink) {
            Ok(o) => o,
            Err(bt_host::RfcommError::ServiceNotFound) => continue,
            Err(e) => {
                tracing::info!("GAIA: RFCOMM {service} not opened: {e:?}");
                taken = true;
                continue;
            }
        };
        let link = RfcommLink {
            state: state.clone(),
            host: host.clone(),
            id: opened.id,
            addr: t.addr,
            rx,
            buf: Vec::new(),
            queue: VecDeque::new(),
            claimed: claim,
        };
        let mut s = Session::new(state, Box::new(link), t);
        if s.probe() {
            tracing::info!("GAIA: over RFCOMM {service}");
            s.claimed = claim.then_some(t.addr);
            return Ok(s);
        }
        s.link.close();
    }
    if claim {
        state.service.external_client_gone(CLAIM);
    }
    Err(if taken { "taken" } else { "unsupported" })
}

fn open_gatt(state: &Arc<CoreState>, host: &Arc<BtHost>, t: &Target) -> Result<Session, &'static str> {
    let service = bt_host::parse_uuid(GATT_SERVICE).ok_or("unsupported")?;
    let (command, response) = (bt_host::parse_uuid(GATT_COMMAND), bt_host::parse_uuid(GATT_RESPONSE));
    // Earbuds over LE Audio are two devices: the streamed address and the
    // other members of its coordinated set, never another device
    let set: Vec<[u8; 6]> = host
        .le_known_sets()
        .into_iter()
        .find(|(_, members)| members.contains(&t.addr))
        .map_or_else(|| vec![t.addr], |(_, members)| members);
    let mut devices: Vec<_> =
        host.le_devices().into_iter().filter(|d| d.connected && set.contains(&d.addr.addr)).collect();
    devices.sort_by_key(|d| d.addr.addr != t.addr);
    let mut taken = false;
    for d in devices {
        let services = host.le_services(d.id);
        let Some(s) = services.iter().find(|s| s.uuid16 == 0 && s.uuid128 == service) else { continue };
        let handle = |u: Option<[u8; 16]>| s.chars.iter().find(|c| Some(c.uuid128) == u).map(|c| c.value_handle);
        let (Some(cmd), Some(resp)) = (handle(command), handle(response)) else { continue };
        // An app's GATT session on the service gets its answers too
        let Some(claim) = crate::gatt::claim(d.id, service) else {
            tracing::info!("GAIA: an app has the GATT service open");
            taken = true;
            continue;
        };
        let Ok(rx) = host.le_watch_any(d.id, resp) else { continue };
        let link = GattLink { host: host.clone(), device: d.id, command: cmd, rx, _claim: claim };
        let mut s = Session::new(state, Box::new(link), t);
        if s.probe() {
            tracing::info!("GAIA: over GATT");
            return Ok(s);
        }
    }
    Err(if taken { "taken_app" } else { "unsupported" })
}

impl Session {
    fn new(state: &Arc<CoreState>, link: Box<dyn Link>, t: &Target) -> Session {
        let gs = GaiaState {
            status: "connecting".into(),
            device: t.name.clone(),
            le: t.le,
            step: 1,
            user_presets: USER_PRESETS.iter().map(|(n, _)| (*n).into()).collect(),
            ..GaiaState::default()
        };
        Session {
            state: state.clone(),
            link,
            gs,
            published: None,
            scale: Scale::Unknown,
            curve: Vec::new(),
            blank_calibrations: 0,
            lost: false,
            claimed: None,
        }
    }

    /// Sends a command and waits for its answer; notices that come in the
    /// meantime are taken. None: no answer (or the link went).
    fn request(&mut self, feature: u8, command: u8, payload: &[u8]) -> Option<Result<Vec<u8>, u8>> {
        if self.lost || !self.link.send(&pdu(feature, command, payload)) {
            self.lost = true;
            return None;
        }
        let until = Instant::now() + ANSWER_WAIT;
        loop {
            match self.link.recv(until) {
                Ok(Some(p)) if p.feature == feature && p.command == command && p.kind == ANSWER => {
                    if self.gs.status != "ready" {
                        tracing::debug!("GAIA: feature {feature} command {command}: {:02X?}", p.payload);
                    }
                    return Some(Ok(p.payload));
                }
                Ok(Some(p)) if p.feature == feature && p.command == command && p.kind == ERROR => {
                    return Some(Err(p.payload.first().copied().unwrap_or(0)));
                }
                Ok(Some(p)) => self.notice(&p),
                Ok(None) => return None,
                Err(()) => {
                    self.lost = true;
                    return None;
                }
            }
        }
    }

    /// A read: its answer goes into the state
    fn read(&mut self, feature: u8, command: u8, payload: &[u8]) -> bool {
        match self.request(feature, command, payload) {
            Some(Ok(p)) => {
                self.take(feature, command, &p);
                true
            }
            _ => false,
        }
    }

    fn notice(&mut self, p: &Packet) {
        if p.kind == NOTICE || p.kind == ANSWER {
            self.take(p.feature, p.command, &p.payload);
        }
    }

    fn take(&mut self, feature: u8, command: u8, p: &[u8]) {
        match (feature, command) {
            (MUSIC, GET_PRESETS) if !p.is_empty() => {
                let ids: Vec<u8> =
                    if p.len() >= 2 && usize::from(p[0]) == p.len() - 1 { p[1..].to_vec() } else { p.to_vec() };
                // Preset ids are 0..=0x3F, each once
                let mut seen = ids.clone();
                seen.sort_unstable();
                seen.dedup();
                if ids.iter().any(|&id| id > USER_SET) || seen.len() != ids.len() {
                    return;
                }
                self.gs.presets = ids
                    .into_iter()
                    .filter(|&id| id != USER_SET)
                    .map(|id| GaiaPreset { id, name: preset_name(id) })
                    .collect();
                self.gs.eq = true;
            }
            (MUSIC, GET_PRESET | SET_PRESET) if p.len() == 1 && p[0] <= USER_SET => self.gs.preset = Some(p[0]),
            (MUSIC, GET_CONFIG) => self.take_config(p),
            (CURATION, MODES) if p.len() == 1 && (1..=32).contains(&p[0]) => {
                self.gs.anc_modes = p[0];
                self.gs.anc = true;
            }
            // The mode first; some headphones add 4 bytes of their own
            (CURATION, MODE_GET) if !p.is_empty() => self.gs.anc_mode = Some(p[0]),
            (CURATION, ANC_STATE_GET) if p.len() == 2 && p[0] == 1 && p[1] <= 1 => {
                self.gs.anc_on = Some(p[1] != 0);
            }
            _ => {}
        }
    }

    /// The user bands: first and last band, then 7 bytes a band (frequency,
    /// Q, filter, gain in 1/60 dB)
    fn take_config(&mut self, p: &[u8]) {
        parse_bands(p, self.scale, &self.curve, &mut self.gs);
    }

    /// The first reads; false: no GAIA answers here
    /// The headphones' feature list (basic feature, command 1, then 2 while
    /// more follow); None: not read, or not in the form Qualcomm's chips
    /// answer it
    fn features(&mut self) -> Option<Vec<u8>> {
        let mut all = Vec::new();
        let mut command = FEATURES_FIRST;
        for _ in 0..8 {
            let Some(Ok(p)) = self.request(BASIC, command, &[]) else {
                tracing::info!("GAIA: the feature list was not read");
                return None;
            };
            let Some((more, page)) = feature_page(&p) else {
                tracing::info!("GAIA: the feature list is not in Qualcomm's form: {p:02X?}");
                return None;
            };
            all.extend(page);
            if !more {
                return Some(all);
            }
            command = FEATURES_NEXT;
        }
        None
    }

    /// The first reads; false: these headphones do not take GAIA as
    /// Qualcomm's chips do (no feature list, or answers of another shape)
    fn probe(&mut self) -> bool {
        let Some(features) = self.features() else { return false };
        tracing::info!("GAIA: features {features:02X?}");
        if features.contains(&MUSIC) && !self.probe_music() {
            tracing::info!("GAIA: the equalizer's answers are not in the expected form: not used");
            self.gs.eq = false;
            self.gs.presets.clear();
            self.gs.preset = None;
            self.gs.bands.clear();
        }
        if features.contains(&CURATION) && !self.probe_curation() {
            tracing::info!("GAIA: noise control's answers are not in the expected form: not used");
            self.gs.anc = false;
            self.gs.anc_modes = 0;
            self.gs.anc_mode = None;
            self.gs.anc_on = None;
        }
        self.gs.eq || self.gs.anc
    }

    fn probe_music(&mut self) -> bool {
        if !self.read(MUSIC, GET_PRESETS, &[]) || !self.gs.eq {
            return false;
        }
        self.read(MUSIC, GET_PRESET, &[]);
        if self.gs.preset.is_none() {
            return false;
        }
        let n = match self.request(MUSIC, GET_BANDS, &[]) {
            Some(Ok(p)) => match *p.as_slice() {
                [n] if (1..=20).contains(&n) => n,
                [a, b] if b >= a && b - a < 20 => b - a + 1,
                _ => return false,
            },
            // No user bands: presets only
            _ => return true,
        };
        self.read(MUSIC, GET_CONFIG, &[0, n - 1]);
        self.gs.bands.len() == usize::from(n)
    }

    fn probe_curation(&mut self) -> bool {
        if !self.read(CURATION, MODES, &[]) || !self.gs.anc {
            return false;
        }
        self.read(CURATION, MODE_GET, &[]);
        self.read(CURATION, ANC_STATE_GET, &[1]);
        self.gs.anc_mode.is_some_and(|m| m <= self.gs.anc_modes)
    }

    fn poll(&mut self) {
        if self.gs.eq {
            self.read(MUSIC, GET_PRESET, &[]);
            if !self.gs.bands.is_empty() {
                let last = (self.gs.bands.len() - 1) as u8;
                self.read(MUSIC, GET_CONFIG, &[0, last]);
            }
        }
        if self.gs.anc {
            self.read(CURATION, MODE_GET, &[]);
            self.read(CURATION, ANC_STATE_GET, &[1]);
        }
    }

    /// A gain in tenths of a dB as written: 1/60 dB, or 0.5 dB steps
    fn encode(&self, tenths: i16) -> i16 {
        let t = tenths.clamp(GAIN_MIN, GAIN_MAX);
        if self.scale == Scale::HalfDb { (f32::from(t) / 5.).round() as i16 } else { t * 6 }
    }

    /// The raw gains (1/60 dB) the headphones report for their user bands
    fn raw_gains(&mut self) -> Option<Vec<i16>> {
        let last = u8::try_from(self.gs.bands.len().checked_sub(1)?).ok()?;
        let Some(Ok(p)) = self.request(MUSIC, GET_CONFIG, &[0, last]) else { return None };
        let rows = band_rows(&p)?;
        (rows.len() == self.gs.bands.len()).then(|| rows.into_iter().map(|(_, raw)| raw).collect())
    }

    /// The raw gains once they differ from `before` and two reads in a row
    /// agree; what is read at [`SETTLE`] when they never differ (bands
    /// already at 0 before the first write: [`SETTLE`] in full)
    fn settled_gains(&mut self, before: &[i16]) -> Option<Vec<i16>> {
        let until = Instant::now() + SETTLE;
        let mut last = self.raw_gains()?;
        while last == before && Instant::now() < until {
            self.listen(SETTLE_STEP);
            last = self.raw_gains()?;
        }
        while Instant::now() < until {
            self.listen(SETTLE_STEP);
            let now = self.raw_gains()?;
            if now == last {
                break;
            }
            last = now;
        }
        Some(last)
    }

    /// Reads the raw gains again until they are `want`, for up to
    /// [`SETTLE`]
    fn await_gains(&mut self, want: &[i16]) {
        let until = Instant::now() + SETTLE;
        while self.raw_gains().is_some_and(|g| g != want) && Instant::now() < until {
            self.listen(SETTLE_STEP);
        }
    }

    /// Waits, taking in what the headphones send meanwhile
    fn listen(&mut self, d: Duration) {
        let until = Instant::now() + d;
        while !self.lost {
            match self.link.recv(until) {
                Ok(Some(p)) => self.notice(&p),
                Ok(None) => return,
                Err(()) => self.lost = true,
            }
        }
    }

    /// Finds out how the headphones count gains, before the first ones
    /// are written: every band set to 0 (their own curve, if any, is what
    /// is read then), then the first band to [`PROBE_RAW`]. A step of
    /// [`PROBE_RAW`] read back is 1/60 dB; one of 30 x [`PROBE_RAW`] is
    /// 0.5 dB steps.
    fn calibrate(&mut self) {
        let Some(before) = self.raw_gains() else { return };
        let n = self.gs.bands.len();
        for i in 0..n {
            self.request(MUSIC, SET_CONFIG, &[i as u8, i as u8, 0, 0]);
        }
        let Some(zero) = self.settled_gains(&before) else { return };
        self.request(MUSIC, SET_CONFIG, &[0, 0, 0, PROBE_RAW as u8]);
        let Some(probed) = self.settled_gains(&zero) else { return };
        let step = i32::from(probed[0]) - i32::from(zero[0]);
        tracing::debug!("GAIA: calibration read {before:?}, all 0 {zero:?}, first band probed {probed:?}");
        if step == 0 && self.blank_calibrations == 0 {
            // The write did not show (yet): no verdict, tried once more
            // with the next gains, then counted as Odd
            self.blank_calibrations += 1;
            tracing::info!("GAIA: user band gains unchanged by the calibration write");
            return;
        }
        self.scale = if step == i32::from(PROBE_RAW) {
            Scale::Sixtieths
        } else if step == 30 * i32::from(PROBE_RAW) {
            self.curve = zero;
            self.gs.step = 5;
            Scale::HalfDb
        } else {
            Scale::Odd
        };
        tracing::info!("GAIA: user band gains counted as {:?} (a step of {step})", self.scale);
        if self.scale == Scale::Odd {
            self.gs.bands.clear();
        }
    }

    fn command(&mut self, cmd: Cmd) {
        match cmd {
            Cmd::Preset(id) => {
                self.request(MUSIC, SET_PRESET, &[id]);
                self.read(MUSIC, GET_PRESET, &[]);
            }
            Cmd::Gains(gains) => {
                if gains.len() != self.gs.bands.len() {
                    return;
                }
                if self.gs.preset != Some(USER_SET) {
                    self.request(MUSIC, SET_PRESET, &[USER_SET]);
                    self.read(MUSIC, GET_PRESET, &[]);
                }
                if self.scale == Scale::Unknown {
                    self.calibrate();
                    if !self.gs.bands.is_empty() {
                        let last = (self.gs.bands.len() - 1) as u8;
                        self.read(MUSIC, GET_CONFIG, &[0, last]);
                    }
                }
                if !matches!(self.scale, Scale::Sixtieths | Scale::HalfDb) || gains.len() != self.gs.bands.len() {
                    return;
                }
                for (i, g) in gains.iter().enumerate() {
                    if *g == self.gs.bands[i].gain {
                        continue;
                    }
                    let mut payload = vec![i as u8, i as u8];
                    payload.extend(self.encode(*g).to_be_bytes());
                    self.request(MUSIC, SET_CONFIG, &payload);
                }
                // Some headphones answer the old gains for a while; what
                // is shown is compared with the next gains
                let want: Vec<i16> = gains
                    .iter()
                    .enumerate()
                    .map(|(i, g)| match self.scale {
                        Scale::HalfDb => self.curve.get(i).copied().unwrap_or(0) + 30 * self.encode(*g),
                        _ => self.encode(*g),
                    })
                    .collect();
                self.await_gains(&want);
                let last = (self.gs.bands.len() - 1) as u8;
                self.read(MUSIC, GET_CONFIG, &[0, last]);
            }
            Cmd::AncMode(mode) => {
                self.gs.anc_choice = mode;
                if let Some(m) = mode.filter(|&m| m >= 1 && m <= self.gs.anc_modes) {
                    self.request(CURATION, MODE_SET, &[m]);
                }
                self.read(CURATION, MODE_GET, &[]);
            }
            Cmd::Anc(on) => {
                self.request(CURATION, ANC_STATE_SET, &[1, u8::from(on)]);
                self.read(CURATION, ANC_STATE_GET, &[1]);
            }
        }
    }

    /// The equalizer source: "bluecaster" sets the headphones' own to Off,
    /// "headphones" turns BlueCaster's off in the profile playing to them
    fn keep_eq_source(&mut self, profile: &str) {
        let source = self.state.service.settings().gaia.eq_source;
        let off = self.gs.presets.iter().any(|p| p.id == 0);
        if source == "bluecaster" && off && self.gs.preset.is_some_and(|p| p != 0) {
            tracing::info!("GAIA: BlueCaster's equalizer chosen: the headphones' set to Off");
            self.request(MUSIC, SET_PRESET, &[0]);
            self.read(MUSIC, GET_PRESET, &[]);
        }
        if source == "headphones" && self.gs.eq {
            self.state.media_eq_off(profile);
        }
    }

    fn publish(&mut self) {
        if self.published.as_ref() != Some(&self.gs) {
            self.published = Some(self.gs.clone());
            self.state.publish(Event::Gaia(Some(self.gs.clone())));
        }
    }

    fn end(mut self) {
        self.link.close();
        if self.claimed.is_some() {
            self.state.service.external_client_gone(CLAIM);
        }
    }
}

/// The user bands: first and last band, then 7 bytes a band (frequency,
/// Q, filter, gain in 1/60 dB) -> (frequency, raw gain) a band; None when
/// the answer has another shape
fn band_rows(p: &[u8]) -> Option<Vec<(u32, i16)>> {
    let [first, last, ref rest @ ..] = *p else { return None };
    if last < first || first != 0 {
        return None;
    }
    let n = usize::from(last - first) + 1;
    // Some headphones put their pre-gain (2 bytes) before the bands
    let rest = if rest.len() == 7 * n + 2 { &rest[2..] } else { rest };
    if rest.len() < 7 * n {
        return None;
    }
    // Frequencies that are no equalizer's (none, or not rising): an
    // answer of another shape, not shown as bands
    let freqs: Vec<u16> = rest.chunks(7).take(n).map(|r| u16::from_be_bytes([r[0], r[1]])).collect();
    if freqs.iter().any(|&f| f < 10) || freqs.windows(2).any(|w| w[1] <= w[0]) {
        tracing::info!("GAIA: band frequencies {freqs:?} make no equalizer: bands not shown");
        return None;
    }
    Some(
        rest.chunks(7)
            .take(n)
            .map(|r| (u32::from(u16::from_be_bytes([r[0], r[1]])), i16::from_be_bytes([r[5], r[6]])))
            .collect(),
    )
}

/// The user bands into the state, their gains in tenths of a dB
fn parse_bands(p: &[u8], scale: Scale, curve: &[i16], gs: &mut GaiaState) {
    let Some(rows) = band_rows(p) else { return };
    if scale == Scale::Odd {
        return;
    }
    let half_db = scale == Scale::HalfDb && curve.len() == rows.len();
    gs.bands = rows
        .iter()
        .enumerate()
        .map(|(i, &(hz, raw))| {
            let own = if half_db { f32::from(curve[i]) } else { 0. };
            GaiaBand { hz, gain: ((f32::from(raw) - own) / 6.).round() as i16 }
        })
        .collect();
    gs.eq = true;
}

/// A page of the feature list: whether more follow, and the features in it;
/// None when it is not one: a byte for "more", then (feature, version) pairs
fn feature_page(payload: &[u8]) -> Option<(bool, Vec<u8>)> {
    let (&more, pairs) = payload.split_first()?;
    if more > 1 || pairs.is_empty() || pairs.len() % 2 != 0 {
        return None;
    }
    Some((more == 1, pairs.chunks(2).map(|p| p[0]).collect()))
}

fn preset_name(id: u8) -> String {
    PRESET_NAMES.iter().find(|(i, _)| *i == id).map_or_else(|| format!("Preset {id}"), |(_, n)| (*n).into())
}

fn publish_status(state: &CoreState, last: &mut Option<GaiaState>, status: &str, t: Option<&Target>) {
    let gs = GaiaState {
        status: status.into(),
        device: t.map(|t| t.name.clone()).unwrap_or_default(),
        le: t.is_some_and(|t| t.le),
        user_presets: USER_PRESETS.iter().map(|(n, _)| (*n).into()).collect(),
        ..GaiaState::default()
    };
    if last.as_ref() != Some(&gs) {
        *last = Some(gs.clone());
        state.publish(Event::Gaia(Some(gs)));
    }
}

fn expired(state: &CoreState, last: &Mutex<Instant>) -> bool {
    last.lock().unwrap_or_else(|e| e.into_inner()).elapsed() > WATCH_LIFE || !state.service.settings().gaia()
}

/// Commands that come while there is no session: dropped (gaia.set_*
/// answer gaia.not_ready then anyway)
fn idle(rx: &Receiver<Cmd>, wait: Duration) {
    let until = Instant::now() + wait;
    while let Ok(_cmd) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {}
}

fn run(state: &Arc<CoreState>, rx: &Receiver<Cmd>, last: &Mutex<Instant>, ready: &AtomicBool) {
    let mut shown: Option<GaiaState> = None;
    // The headphones found without GAIA: not tried again while they stream
    let mut unsupported: Option<Target> = None;
    while !expired(state, last) {
        let Some(t) = target(state) else {
            publish_status(state, &mut shown, "no_device", None);
            idle(rx, Duration::from_secs(1));
            continue;
        };
        if unsupported.as_ref() == Some(&t) {
            publish_status(state, &mut shown, "unsupported", Some(&t));
            idle(rx, Duration::from_secs(1));
            continue;
        }
        let Some(host) = state.service.host() else {
            publish_status(state, &mut shown, "no_device", None);
            idle(rx, Duration::from_secs(1));
            continue;
        };
        publish_status(state, &mut shown, "connecting", Some(&t));
        let claim = !t.le && state.service.settings().gaia.anc_source != "bluecaster";
        let opened = if t.le { open_gatt(state, &host, &t) } else { open_rfcomm(state, &host, &t, claim) };
        let mut s = match opened {
            Ok(s) => s,
            Err(why) => {
                tracing::info!("GAIA: {why}");
                if why == "unsupported" {
                    unsupported = Some(t.clone());
                }
                publish_status(state, &mut shown, why, Some(&t));
                idle(rx, RETRY);
                continue;
            }
        };
        s.keep_eq_source(&t.profile);
        s.gs.status = "ready".into();
        s.publish();
        ready.store(true, Ordering::Release);
        let mut next_poll = Instant::now() + POLL;
        loop {
            match rx.recv_timeout(next_poll.saturating_duration_since(Instant::now())) {
                Ok(cmd) => s.command(cmd),
                Err(RecvTimeoutError::Timeout) => {
                    s.poll();
                    s.keep_eq_source(&t.profile);
                    next_poll = Instant::now() + POLL;
                }
                Err(RecvTimeoutError::Disconnected) => break,
            }
            s.publish();
            if s.lost || expired(state, last) || target(state).as_ref() != Some(&t) {
                break;
            }
        }
        ready.store(false, Ordering::Release);
        let lost = s.lost;
        s.end();
        shown = None;
        if lost {
            publish_status(state, &mut shown, "lost", Some(&t));
            idle(rx, Duration::from_secs(1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_and_pdus_round_trip() {
        let p = pdu(MUSIC, GET_CONFIG, &[0, 9]);
        assert_eq!(p, [0x00, 0x1D, 0x0A, 0x05, 0, 9]);
        let mut buf = vec![0x12];
        buf.extend(frame(&p));
        buf.extend(&frame(&p)[..5]);
        let got = take_frames(&mut buf);
        assert_eq!(got, vec![p.clone()]);
        assert_eq!(buf.len(), 5);
        buf.extend(&frame(&p)[5..]);
        assert_eq!(take_frames(&mut buf), vec![p]);
        let answer = parse_pdu(&[0x00, 0x1D, 0x0B, 0x05, 1]).unwrap();
        assert_eq!((answer.feature, answer.kind, answer.command), (MUSIC, ANSWER, GET_CONFIG));
    }

    #[test]
    fn user_presets_follow_the_bands() {
        let rock = &USER_PRESETS[2].1;
        assert_eq!(preset_gain(rock, 50), 40);
        assert_eq!(preset_gain(rock, 20), 40);
        assert_eq!(preset_gain(rock, 20000), 40);
        // Between 1 kHz (0 dB) and 2 kHz (-1 dB): halfway on a log axis
        assert_eq!(preset_gain(rock, 1414), -5);
    }

    #[test]
    fn bands_with_or_without_pre_gain() {
        let band = |hz: u16, gain: i16| {
            let mut r = hz.to_be_bytes().to_vec();
            r.extend([0x10, 0x00, 0x0D]);
            r.extend(gain.to_be_bytes());
            r
        };
        let mut plain = vec![0, 1];
        plain.extend(band(100, 60));
        plain.extend(band(1000, -30));
        let mut pre = vec![0, 1, 0xFF, 0xA0];
        pre.extend(&plain[2..]);
        for p in [plain, pre] {
            let mut gs = GaiaState::default();
            parse_bands(&p, Scale::Unknown, &[], &mut gs);
            let got: Vec<(u32, i16)> = gs.bands.iter().map(|b| (b.hz, b.gain)).collect();
            assert_eq!(got, [(100, 10), (1000, -5)]);
        }
        // Not an equalizer's frequencies: no bands
        let mut odd = vec![0, 1];
        odd.extend(band(240, 0));
        odd.extend(band(0, 0));
        let mut gs = GaiaState::default();
        parse_bands(&odd, Scale::Unknown, &[], &mut gs);
        assert!(gs.bands.is_empty() && !gs.eq);
    }

    /// Headphones that take user band gains in 1/60 dB, or in 0.5 dB steps
    /// over a curve of their own (read = curve + 30 x written)
    struct FakeEq {
        hz: Vec<u16>,
        raw: Arc<Mutex<Vec<i16>>>,
        curve: Option<Vec<i16>>,
        queue: VecDeque<Packet>,
        /// Reads after a write that still answer the gains from before it
        lag: usize,
        stale: usize,
        shown: Vec<i16>,
    }

    impl Link for FakeEq {
        fn send(&mut self, pdu: &[u8]) -> bool {
            let p = parse_pdu(pdu).unwrap();
            let mut raw = self.raw.lock().unwrap();
            let payload = match (p.feature, p.command) {
                (MUSIC, SET_CONFIG) => {
                    let (i, w) = (usize::from(p.payload[0]), i16::from_be_bytes([p.payload[2], p.payload[3]]));
                    raw[i] = match &self.curve {
                        Some(c) => c[i] + 30 * w,
                        None => w,
                    };
                    self.stale = self.lag;
                    Vec::new()
                }
                (MUSIC, GET_CONFIG) => {
                    if self.stale > 0 {
                        self.stale -= 1;
                    } else {
                        self.shown = raw.clone();
                    }
                    let mut a = vec![0, (raw.len() - 1) as u8];
                    for (hz, g) in self.hz.iter().zip(self.shown.iter()) {
                        a.extend(hz.to_be_bytes());
                        a.extend([0x10, 0x00, 0x0D]);
                        a.extend(g.to_be_bytes());
                    }
                    a
                }
                (MUSIC, SET_PRESET | GET_PRESET) => vec![USER_SET],
                _ => Vec::new(),
            };
            self.queue.push_back(Packet { feature: p.feature, kind: ANSWER, command: p.command, payload });
            true
        }

        fn recv(&mut self, _: Instant) -> Result<Option<Packet>, ()> {
            Ok(self.queue.pop_front())
        }

        fn close(&mut self) {}
    }

    fn eq_session(curve: Option<Vec<i16>>, start: Vec<i16>) -> (Session, Arc<Mutex<Vec<i16>>>) {
        eq_session_lagging(curve, start, 0)
    }

    fn eq_session_lagging(curve: Option<Vec<i16>>, start: Vec<i16>, lag: usize) -> (Session, Arc<Mutex<Vec<i16>>>) {
        let dir = std::env::temp_dir().join(format!("bluecaster-gaia-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let (tx, _rx) = std::sync::mpsc::channel();
        let options = bluecaster_core::ServiceOptions {
            config_dir: dir,
            hci_tcp: None,
            capture: bt_host::HciCapture::new(),
            afh: None,
            usb: Default::default(),
        };
        let service = Arc::new(bluecaster_core::Service::new(options, tx));
        let state = CoreState::new(service, Box::new(|_| {}), Box::new(|| {}), Box::new(|_| {}));
        let raw = Arc::new(Mutex::new(start));
        let shown = raw.lock().unwrap().clone();
        let link =
            FakeEq { hz: vec![100, 1000], raw: raw.clone(), curve, queue: VecDeque::new(), lag, stale: 0, shown };
        let t = Target { addr: [1; 6], name: "Buds".into(), le: true, profile: "Buds".into() };
        let mut s = Session::new(&state, Box::new(link), &t);
        assert!(s.read(MUSIC, GET_CONFIG, &[0, 1]));
        (s, raw)
    }

    #[test]
    fn gains_are_written_in_the_scale_the_headphones_answer_in() {
        // 1/60 dB: written as read
        let (mut s, raw) = eq_session(None, vec![60, 0]);
        s.command(Cmd::Gains(vec![30, -20]));
        assert_eq!(s.scale, Scale::Sixtieths);
        assert_eq!(*raw.lock().unwrap(), [180, -120]);
        assert_eq!(s.gs.bands.iter().map(|b| b.gain).collect::<Vec<_>>(), [30, -20]);
        assert_eq!(s.gs.step, 1);

        // 0.5 dB steps over a curve, the bands changed before: the curve
        // is read with every gain at 0, not taken from the first read
        let curve = vec![120, -45];
        let (mut s, raw) = eq_session(Some(curve.clone()), vec![120 + 90, -45]);
        s.command(Cmd::Gains(vec![30, -20]));
        assert_eq!(s.scale, Scale::HalfDb);
        assert_eq!(*raw.lock().unwrap(), [120 + 30 * 6, -45 - 30 * 4]);
        assert_eq!(s.gs.bands.iter().map(|b| b.gain).collect::<Vec<_>>(), [30, -20]);
        assert_eq!(s.gs.step, 5);
    }

    #[test]
    fn calibration_waits_for_written_gains_to_show() {
        // Xiaomi Buds 5: right after a write, the old gains are read
        let curve = vec![120, -45];
        let (mut s, raw) = eq_session_lagging(Some(curve), vec![120 + 90, -45], 2);
        s.command(Cmd::Gains(vec![30, -20]));
        assert_eq!(s.scale, Scale::HalfDb);
        assert_eq!(*raw.lock().unwrap(), [120 + 30 * 6, -45 - 30 * 4]);
        assert_eq!(s.gs.bands.len(), 2);
    }

    #[test]
    fn lagging_reads_do_not_hide_a_written_gain() {
        let (mut s, raw) = eq_session_lagging(Some(vec![120, -45]), vec![120 + 90, -45], 2);
        s.command(Cmd::Gains(vec![30, -20]));
        assert_eq!(s.gs.bands.iter().map(|b| b.gain).collect::<Vec<_>>(), [30, -20]);
        s.command(Cmd::Gains(vec![30, 0]));
        assert_eq!(*raw.lock().unwrap(), [120 + 30 * 6, -45]);
    }

    #[test]
    fn writes_that_never_show_end_calibration_on_the_second_try() {
        let (mut s, _) = eq_session_lagging(Some(vec![120, -45]), vec![120 + 90, -45], usize::MAX);
        s.command(Cmd::Gains(vec![30, -20]));
        assert_eq!(s.scale, Scale::Unknown);
        s.command(Cmd::Gains(vec![30, -20]));
        assert_eq!(s.scale, Scale::Odd);
        assert!(s.gs.bands.is_empty());
    }

    #[test]
    fn feature_list_in_qualcomms_form_only() {
        assert_eq!(feature_page(&[0, 5, 1, 8, 1]), Some((false, vec![5, 8])));
        assert_eq!(feature_page(&[1, 0, 1]), Some((true, vec![0])));
        assert_eq!(feature_page(&[0, 5]), None);
        assert_eq!(feature_page(&[3, 0xA4, 4, 0]), None);
        assert_eq!(feature_page(&[0]), None);
    }

    #[test]
    fn preset_names_are_english_without_codes() {
        assert_eq!(preset_name(3), "Classical");
        assert_eq!(preset_name(12), "Preset 12");
    }
}

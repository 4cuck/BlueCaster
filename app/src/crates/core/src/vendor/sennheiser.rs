//! Sennheiser headphones (Momentum 4, the ACCENTUM family): noise control
//! and the battery over Sennheiser's own control service.
//!
//! The headphones speak Qualcomm's GAIA protocol: a packet is `FF |
//! version (03; 01 and 04 also read) | flags | payload length | vendor
//! (2 bytes) | command (2 bytes) | payload`, big endian. Flag bit 0 adds a
//! trailing XOR of all bytes before it, flag bit 1 a second length byte;
//! the packets sent use neither. Every command is under Sennheiser's vendor
//! id, 0x0495. The command word holds a feature (7 bits), a type (2 bits:
//! command, notification, answer, error) and the command within the feature
//! (7 bits).
//!
//! Noise cancellation is a switch of its own (feature 13), and so is
//! transparency (feature 12, on Momentum 4 and the ACCENTUM models). Momentum 4 adds
//! adaptive noise cancellation as one of the modes in a list of (mode,
//! state) pairs (feature 13, mode 3). All three are read at the start; what
//! answers is what is offered, whatever the model: noise cancellation's
//! switch brings Off and Noise cancellation, the transparency switch
//! Transparency, an adaptive pair Adaptive. Without the noise cancellation
//! switch nothing is offered, and Off alone is not offered. A model known
//! to lack noise cancellation ([`NO_ANC`]: HDR 275) answers its switch all
//! the same: for it the switch is ignored (never offered, shown or
//! written), and Off and Transparency are transparency's switch alone. A
//! switch that answers with a value other than
//! on or off is there, its mode not known. A mode whose write is refused
//! twice is no longer offered. Answers that come late, and notifications,
//! are taken whenever they come; while nothing at all is shown, the reads
//! are sent again after growing pauses (about 40 seconds in all), and then
//! the channel is given up.
//!
//! Transparency is heard only with noise cancellation on, and turning noise
//! cancellation on ends it: noise cancellation's switch off is Off whatever
//! transparency's switch says, both on are Transparency, and Transparency
//! is written as noise cancellation on, then transparency on (again when it
//! read on while noise cancellation was off). Off is noise cancellation off
//! alone, so transparency keeps its level. The model string the headphones
//! report takes away what a family lacks: Off on the ACCENTUM Plus and
//! MOMENTUM Sport, Adaptive (whose pair the earbuds report all the same) on
//! the ACCENTUM Wireless, the earbuds and the Sport. Only Sennheiser's own
//! service is opened, never Apple's, which these frames would turn the
//! headphones off on.
//!
//! The Momentum 4 is written to in the order of Sennheiser's app, and only
//! what changes something, as every write the headphones take plays a
//! tone: noise cancellation on before the adaptive pair, the fixed pair
//! before noise cancellation on. A write of the pair, even of its value in
//! force, ends transparency there, so noise cancellation goes from
//! transparency by that write. The MOMENTUM True Wireless 4 reports a
//! change of transparency as noise control's level alone (above 0: on), not
//! by transparency's switch; that level is taken as transparency's state
//! on these earbuds only. Other models keep the writes above.
//!
//! Notifications are asked for the battery, noise cancellation and
//! transparency, so a change made on the headphones shows. After a write
//! the switches are read back; a mode is shown once the headphones report
//! it. Headphones report the battery as one level, shown for both sides;
//! earbuds report the left bud, the right bud and the case, a level of 0
//! or above 100 meaning that part does not report.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode comes from the switches the headphones report. It is shown only
//! once every switch it depends on is known (transparency's, read or
//! lacking; adaptive's, while noise cancellation is on).
//!
//! The equalizer: the custom bands of the second generation of
//! Sennheiser's equalizer, which a model has from a firmware version on;
//! the firmware and model are read at the start, then the bands' count and
//! range and their gains (and notifications of them turned on). The count
//! is the headphones' own (five on most models, eight on the Momentum 5).
//! Older firmware, and a model not recognised on older firmware than every
//! known model's second generation, get no equalizer. Sennheiser's presets
//! are curves its app writes as the five gains: offered for a model
//! recognised with five bands, the one in force found by its curve.
//! "Neutral" is the headphones' own tuning, a sound mode of its own; the
//! bands are heard only in the user equalizer's sound mode, so a write of
//! the bands turns that mode on after them. A write is shown once the gains
//! (and the sound mode) are read back or notified. A refused band write
//! stops the offer.
//!
//! Multipoint is a switch of Qualcomm's own (its vendor id 0x001D, feature
//! 7), offered only when the headphones list that feature; its state is
//! read as the number of connections the headphones allow (one: off, two:
//! on) and notified once asked for. A write is shown once the headphones
//! report the new state, read back once like a mode; a refused write stops
//! the offer. Turning multipoint off drops one of the two devices
//! connected, which may be this PC. Nothing else is ever sent under
//! Qualcomm's vendor id: the feature list read, the notification request
//! and the switch.
//!
//! Sennheiser's older headphones speak other protocols, on other services:
//! they are not controlled. Not tried with real headphones yet: used only
//! in developer mode ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, BudsStatus, EqBand, EqStatus, NoiseMode};

use super::Place;
use super::control::{Control, Out, Protocol};

/// Sennheiser's control service
pub const SERVICE: &str = "a2129ff3-081b-4c45-8afe-469d9c4842ec";

/// What the stream's noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    vec![Place::Service(SERVICE)]
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(Gaia::new())
}

const START: u8 = 0xFF;
const VERSION: u8 = 0x03;
/// Versions read
const VERSIONS: [u8; 3] = [0x01, 0x03, 0x04];
const VENDOR: u16 = 0x0495;
const FLAG_CHECKSUM: u8 = 0x01;
const FLAG_LONG: u8 = 0x02;

// The type in a command word
const NOTIFICATION: u8 = 1;
const ANSWER: u8 = 2;
const ERROR: u8 = 3;

// Commands (type 0)
const REGISTER: u16 = 0x0007;
const BATTERY_GET: u16 = 0x0603;
const HEARING_SET: u16 = 0x1804;
const HEARING_GET: u16 = 0x1805;
const PAIRS_SET: u16 = 0x1A00;
const PAIRS_GET: u16 = 0x1A01;
const ANC_SET: u16 = 0x1A04;
const ANC_GET: u16 = 0x1A05;
/// Noise cancellation's level, only notified: on the MOMENTUM True
/// Wireless 4, transparency's
const LEVEL_GET: u16 = 0x1A03;
const FIRMWARE_GET: u16 = 0x1201;
const MODEL_GET: u16 = 0x1206;
const SOUND_MODE_SET: u16 = 0x0803;
const SOUND_MODE_GET: u16 = 0x0804;
const EQ_CONFIG_GET: u16 = 0x1000;
const EQ_BAND_SET: u16 = 0x1001;
/// Its notification (0x1082) carries all the gains
const EQ_GAINS_NOTIFIED: u16 = 0x1002;
const EQ_GAINS_GET: u16 = 0x1003;
/// The connections the headphones allow at once: one with multipoint off,
/// two with it on
const CONNECTIONS_GET: u16 = 0x1409;

/// Qualcomm's vendor id, for multipoint alone
const QUALCOMM: u16 = 0x001D;
/// Under it: the features the headphones have, as (feature, version)
/// pairs after a byte saying whether more follow
const Q_FEATURES_GET: u16 = 0x0001;
/// Notifications of a feature, under Qualcomm's vendor id
const Q_REGISTER: u16 = 0x0007;
/// Qualcomm's feature that holds the multipoint switch
const Q_MULTIPOINT_FEATURE: u8 = 7;
/// The switch: one byte, 0 off, 1 on; notified as its notification
const MULTIPOINT_SET: u16 = 0x0E00;

/// Features whose notifications are asked for once the equalizer is
/// offered: generic audio (the sound mode), user equalizer
const EQ_NOTIFY: [u8; 2] = [4, 8];
/// Sound modes: the headphones' own tuning ("Neutral"), the user equalizer
const NEUTRAL: u16 = 0;
const USER_EQ: u16 = 1;

/// Features whose notifications are asked for: battery, transparency,
/// noise cancellation
const NOTIFY: [u8; 3] = [3, 12, 13];
/// The mode of adaptive noise cancellation in the pairs
const ADAPTIVE: u8 = 3;

/// How long the reads are waited for
const PROBE_WAIT: Duration = Duration::from_secs(3);
/// How long a write waits for its confirmation, and then the read-back
const CONFIRM_WAIT: Duration = Duration::from_secs(2);
/// When the first reads show nothing at all (no noise control, battery or
/// equalizer): the pauses before they are sent again, as headphones may
/// take a while to settle once connected (about 40 seconds in all). Then
/// the channel is given up.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// Bytes kept while no packet fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

/// A packet under Sennheiser's vendor id (tests)
#[cfg(test)]
fn packet(command: u16, payload: &[u8]) -> Vec<u8> {
    packet_of(VENDOR, command, payload)
}

fn packet_of(vendor: u16, command: u16, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(vendor.to_be_bytes());
    p.extend(command.to_be_bytes());
    p.extend(payload);
    p
}

/// XOR of all bytes
fn xor(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0, |x, b| x ^ b)
}

/// A packet read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Packet {
    vendor: u16,
    word: u16,
    payload: Vec<u8>,
}

impl Packet {
    fn kind(&self) -> u8 {
        ((self.word >> 7) & 0x03) as u8
    }

    /// The command it answers or notifies of (its type cleared)
    fn command(&self) -> u16 {
        self.word & !0x0180
    }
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
            if b.len() < 4 {
                break;
            }
            let flags = b[2];
            // A stray FF: no packet starts there
            if !VERSIONS.contains(&b[1]) || flags & !(FLAG_CHECKSUM | FLAG_LONG) != 0 {
                self.buf.remove(0);
                continue;
            }
            let long = flags & FLAG_LONG != 0;
            let head = if long { 5 } else { 4 };
            if b.len() < head {
                break;
            }
            let len = if long { usize::from(u16::from_be_bytes([b[3], b[4]])) } else { usize::from(b[3]) };
            let checksum = usize::from(flags & FLAG_CHECKSUM != 0);
            let total = head + 4 + len + checksum;
            if total > MAX_BUFFER {
                self.buf.remove(0);
                continue;
            }
            if b.len() < total {
                break;
            }
            if checksum == 1 && xor(&b[..total]) != 0 {
                self.buf.remove(0);
                continue;
            }
            out.push(Packet {
                vendor: u16::from_be_bytes([b[head], b[head + 1]]),
                word: u16::from_be_bytes([b[head + 2], b[head + 3]]),
                payload: b[head + 4..total - checksum].to_vec(),
            });
            self.buf.drain(..total);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// What a read gave
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Waiting,
    On(bool),
    /// Answered with a value other than on or off: the switch is there, its
    /// state not known
    Unknown(u8),
    /// An error: the headphones lack it
    Lacks,
}

impl Read {
    fn on(self) -> Option<bool> {
        match self {
            Read::On(on) => Some(on),
            _ => None,
        }
    }

    /// The switch answered: it is there, whatever its state
    fn there(self) -> bool {
        matches!(self, Read::On(_) | Read::Unknown(_))
    }

    /// A switch's answer: its value, or the value not known (logged)
    fn of(payload: &[u8], what: &str) -> Option<Read> {
        let &value = payload.first()?;
        Some(match switch(payload) {
            Some(on) => Read::On(on),
            None => {
                tracing::info!("Sennheiser: {what} switch reports value {value}");
                Read::Unknown(value)
            }
        })
    }
}

/// What a model's noise control lacks, from the prefix of the model string
/// the headphones report (a product string, not the name the user gives)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NoiseFamily {
    /// Momentum 4: everything, written in the order of Sennheiser's app
    Momentum4,
    /// ACCENTUM Plus: no Off
    AccentumPlus,
    /// ACCENTUM Wireless: no adaptive noise cancellation
    AccentumWireless,
    /// MOMENTUM True Wireless 4: no adaptive noise cancellation;
    /// transparency's changes reported as its level
    Mtw4,
    /// The other true wireless earbuds: no adaptive noise cancellation
    Earbuds,
    /// MOMENTUM Sport: neither Off nor adaptive
    Sport,
}

impl NoiseFamily {
    /// None: another model, or one not known: nothing taken away
    fn of(name: &str) -> Option<NoiseFamily> {
        let has = |prefixes: &[&str]| prefixes.iter().any(|p| name.starts_with(p));
        if has(&["M4AEBT"]) {
            Some(NoiseFamily::Momentum4)
        } else if has(&["ACPAEBT", "ACP1", "APHRODITE"]) {
            Some(NoiseFamily::AccentumPlus)
        } else if has(&["ACAEBT", "AC1", "VENUS"]) {
            Some(NoiseFamily::AccentumWireless)
        } else if has(&["MTW4"]) {
            Some(NoiseFamily::Mtw4)
        } else if has(&["ATW1", "MTW3"]) {
            Some(NoiseFamily::Earbuds)
        } else if has(&["MSPORT1", "Magnum"]) {
            Some(NoiseFamily::Sport)
        } else {
            None
        }
    }

    fn has_off(self) -> bool {
        !matches!(self, NoiseFamily::AccentumPlus | NoiseFamily::Sport)
    }

    fn has_adaptive(self) -> bool {
        matches!(self, NoiseFamily::Momentum4 | NoiseFamily::AccentumPlus)
    }
}

/// Model strings (letters and digits, upper case) of headphones that
/// answer the noise cancellation switch without having noise cancellation
const NO_ANC: &[&str] = &["HDR275"];

/// A model string with its letters and digits only, upper case
fn normalized(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_uppercase()
}

/// Whether a model string names a model known to lack noise cancellation
fn lacks_anc(name: &str) -> bool {
    let n = normalized(name);
    NO_ANC.iter().any(|m| n.contains(m))
}

/// A model whose equalizer is known, from its model string
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Model {
    Momentum4,
    /// Eight bands, no preset curves
    Momentum5,
    /// ACCENTUM Wireless and ACCENTUM Plus
    Accentum,
    AccentumTw,
    Mtw3,
    Mtw4,
    MomentumSport,
}

/// The gains of a preset's curve, tenths of a dB, low band first
type Curve = [i16; 5];

const MOMENTUM_4_PRESETS: &[(&str, Curve)] = &[
    ("Rock", [0, 20, 25, 15, -20]),
    ("Pop", [0, -25, 0, 25, 0]),
    ("Dance", [35, 20, -15, 15, 30]),
    ("Hip-Hop", [30, 15, -15, 0, -15]),
    ("Classical", [-20, -15, 0, 35, 40]),
    ("Movie", [0, 0, 20, 20, -20]),
    ("Jazz", [-32, 0, 22, 22, 0]),
];
const ACCENTUM_PRESETS: &[(&str, Curve)] = &[
    ("Rock", [0, 0, 30, 30, -10]),
    ("Pop", [0, -50, 0, 50, 0]),
    ("Dance", [20, -30, -30, 10, 10]),
    ("Hip-Hop", [30, -10, -40, 20, 0]),
    ("Classical", [0, 0, 0, 10, 20]),
    ("Movie", [0, 0, 20, 20, -10]),
    ("Jazz", [-30, 0, 20, 20, 0]),
];
const TRUE_WIRELESS_PRESETS: &[(&str, Curve)] = &[
    ("Rock", [-25, 5, 25, -5, -35]),
    ("Pop", [0, -25, 0, 25, -10]),
    ("Dance", [30, -10, -20, 0, 10]),
    ("Hip-Hop", [25, 15, -15, -15, -15]),
    ("Classical", [-35, -15, 0, 15, 5]),
    ("Movie", [-30, -10, 0, 10, -40]),
    ("Jazz", [-40, 0, 10, 30, -10]),
];
/// Momentum Sport's own preset, before the true wireless ones
const NATURAL: (&str, Curve) = ("Natural", [-20, 10, 0, 7, 0]);

impl Model {
    /// The model a model string names; None: not one recognised. The
    /// headphones' product codes first (as [`NoiseFamily::of`]), then the
    /// models' names, matched loosely, true wireless models first.
    fn of(name: &str) -> Option<Model> {
        let has = |prefixes: &[&str]| prefixes.iter().any(|p| name.starts_with(p));
        if has(&["M4AEBT"]) {
            return Some(Model::Momentum4);
        } else if has(&["M5AEBT"]) {
            return Some(Model::Momentum5);
        } else if has(&["ACPAEBT", "ACP1", "APHRODITE", "ACAEBT", "AC1", "VENUS"]) {
            return Some(Model::Accentum);
        } else if has(&["ATW1"]) {
            return Some(Model::AccentumTw);
        } else if has(&["MTW4"]) {
            return Some(Model::Mtw4);
        } else if has(&["MTW3"]) {
            return Some(Model::Mtw3);
        } else if has(&["MSPORT1", "Magnum"]) {
            return Some(Model::MomentumSport);
        }
        let n = normalized(name);
        let tw = n.contains("TRUEWIRELESS") || n.contains("MTW");
        if n.contains("MOMENTUM") && n.contains("SPORT") {
            Some(Model::MomentumSport)
        } else if n.contains("ACCENTUM") {
            Some(if tw { Model::AccentumTw } else { Model::Accentum })
        } else if tw && n.ends_with('4') {
            Some(Model::Mtw4)
        } else if tw && n.ends_with('3') {
            Some(Model::Mtw3)
        } else if n.contains("MOMENTUM4") {
            Some(Model::Momentum4)
        } else {
            None
        }
    }

    /// The firmware from which the model has the second generation
    /// equalizer; None: never
    fn eq_since(self) -> Option<Firmware> {
        match self {
            Model::Momentum4 => Some([3, 18, 0]),
            Model::Momentum5 => Some([0, 0, 0]),
            Model::Accentum | Model::MomentumSport => Some([3, 16, 4]),
            Model::AccentumTw => Some([5, 0, 26]),
            Model::Mtw4 => Some([5, 0, 0]),
            Model::Mtw3 => None,
        }
    }

    /// Sennheiser's app's presets, in its order
    fn presets(self) -> Vec<(&'static str, Curve)> {
        match self {
            Model::Momentum4 => MOMENTUM_4_PRESETS.to_vec(),
            Model::Momentum5 => Vec::new(),
            Model::Accentum => ACCENTUM_PRESETS.to_vec(),
            Model::AccentumTw | Model::Mtw3 | Model::Mtw4 => TRUE_WIRELESS_PRESETS.to_vec(),
            Model::MomentumSport => [NATURAL].into_iter().chain(TRUE_WIRELESS_PRESETS.iter().copied()).collect(),
        }
    }

    /// The bands' frequencies as Sennheiser's app labels them (the
    /// Momentum 5: as the headphones report them); empty: not known
    fn band_hz(self) -> &'static [u32] {
        match self {
            Model::Momentum4 => &[63, 250, 1000, 4000, 8000],
            Model::Momentum5 => &[90, 325, 1500, 2500, 4500, 8000, 13000, 16000],
            Model::Accentum => &[50, 250, 800, 3000, 8000],
            _ => &[],
        }
    }
}

/// Major, minor, patch
type Firmware = [u16; 3];

/// The second generation equalizer: from the firmware a model has it on;
/// a model not recognised, from the latest such firmware of the models
/// with a firmware 3 (a probe that the headphones must answer too)
fn has_eq(firmware: Firmware, model: Option<Model>) -> bool {
    match model {
        Some(m) => m.eq_since().is_some_and(|since| firmware >= since),
        None => firmware >= [3, 18, 0],
    }
}

/// Bands the equalizer may have
const MAX_BANDS: u8 = 16;

/// The equalizer's bands and range: (bands, min, max), the range in tenths
/// of a dB. The count is the headphones' own.
fn eq_config(payload: &[u8]) -> Option<(usize, i16, i16)> {
    let &[bands, min, max, ..] = payload else { return None };
    let (min, max) = (i16::from(min as i8), i16::from(max as i8));
    ((1..=MAX_BANDS).contains(&bands) && payload.len() == 5 && min < 0 && max > 0).then_some((
        usize::from(bands),
        min,
        max,
    ))
}

/// A preset offered
#[derive(Debug, Clone, Copy, PartialEq)]
enum Preset {
    /// The headphones' own tuning: a sound mode
    Neutral,
    Curve(&'static str, Curve),
}

/// What is known of the equalizer
#[derive(Default)]
struct Equalizer {
    firmware: Option<Firmware>,
    /// None while not read; Some(None): a model not recognised
    model: Option<Option<Model>>,
    /// (bands, min, max)
    config: Option<(usize, i16, i16)>,
    gains: Vec<i16>,
    sound_mode: Option<u16>,
    /// The sound mode write was refused: not written again
    mode_refused: bool,
    /// A band write was refused: no longer offered
    refused: bool,
}

impl Equalizer {
    fn model(&self) -> Option<Model> {
        self.model.flatten()
    }

    fn presets(&self) -> Vec<Preset> {
        let Some(m) = self.model() else { return Vec::new() };
        let Some((bands, min, max)) = self.config else { return Vec::new() };
        let neutral = self.sound_mode.is_some() && !self.mode_refused;
        // The curves are of five bands
        let curves =
            m.presets().into_iter().filter(|(_, c)| c.len() == bands && c.iter().all(|g| (min..=max).contains(g)));
        neutral.then_some(Preset::Neutral).into_iter().chain(curves.map(|(n, c)| Preset::Curve(n, c))).collect()
    }

    /// The equalizer shown; None: not offered, or not read yet
    fn status(&self) -> Option<EqStatus> {
        let (bands, min, max) = self.config?;
        if self.refused || !self.firmware.is_some_and(|f| has_eq(f, self.model())) || self.gains.len() != bands {
            return None;
        }
        let hz = self.model().map(Model::band_hz).filter(|hz| hz.len() == bands).unwrap_or_default();
        let presets = self.presets();
        let preset = presets.iter().position(|p| match p {
            Preset::Neutral => self.sound_mode == Some(NEUTRAL),
            Preset::Curve(_, c) => self.sound_mode != Some(NEUTRAL) && self.gains == c,
        });
        Some(EqStatus {
            presets: presets
                .iter()
                .map(|p| match p {
                    Preset::Neutral => "Neutral".to_string(),
                    Preset::Curve(n, _) => n.to_string(),
                })
                .collect(),
            preset: preset.map(|i| i as u32),
            bands: (0..bands).map(|i| EqBand { hz: hz.get(i).copied().unwrap_or(0), min, max, step: 1 }).collect(),
            gains: self.gains.clone(),
        })
    }
}

/// An equalizer write that waits for its confirmation
#[derive(Debug, Clone)]
struct EqAsked {
    gains: Vec<i16>,
    sound_mode: Option<u16>,
    until: Instant,
    read_back: bool,
}

/// A switch's value: one byte, 0 off, 1 on
fn switch(payload: &[u8]) -> Option<bool> {
    match payload.first()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

/// Adaptive noise cancellation in (mode, state) pairs; None: no such pair
fn adaptive(payload: &[u8]) -> Option<bool> {
    payload.as_chunks::<2>().0.iter().find(|p| p[0] == ADAPTIVE).map(|p| p[1] != 0)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    Probe(Instant),
    Ready,
}

/// Asking again while the first reads showed nothing
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retry {
    /// A pause, then the reads again
    Pause(Instant),
    /// The reads are out: their answers are waited for
    Wait(Instant),
}

/// A write that waits for its confirmation
#[derive(Debug, Clone, Copy)]
struct Asked<T = NoiseMode> {
    mode: T,
    until: Instant,
    read_back: bool,
}

/// A battery level of the battery's answer; None: that part does not
/// report (earbuds send 0 or a value above 100 then)
fn level(l: u8, zero_reports: bool) -> Option<BudBattery> {
    ((zero_reports || l > 0) && l <= 100).then_some(BudBattery { percent: l, charging: false })
}

/// What is known of the multipoint switch
#[derive(Default)]
struct Multipoint {
    /// The headphones list Qualcomm's feature that holds the switch; None
    /// while not read
    feature: Option<bool>,
    /// On or off, as the headphones report it
    on: Option<bool>,
    /// Its notifications were asked for
    registered: bool,
    /// A write was refused: no longer offered
    refused: bool,
    asked: Option<Asked<bool>>,
}

impl Multipoint {
    /// What is shown: None while not offered or not known
    fn shown(&self) -> Option<bool> {
        if self.feature == Some(true) && !self.refused { self.on } else { None }
    }

    /// Takes what a packet of the headphones reports of multipoint. False:
    /// not one of its packets (a refused write included).
    fn learn(&mut self, p: &Packet) -> bool {
        match (p.vendor, p.command(), p.kind()) {
            (QUALCOMM, Q_FEATURES_GET, ANSWER) => {
                // A byte saying whether more follow, then (feature, version)
                let pairs = p.payload.get(1..).unwrap_or_default().as_chunks::<2>().0;
                self.feature = Some(pairs.iter().any(|f| f[0] == Q_MULTIPOINT_FEATURE));
            }
            (QUALCOMM, Q_FEATURES_GET, ERROR) => self.feature = Some(false),
            (QUALCOMM, MULTIPOINT_SET, NOTIFICATION) => {
                if let Some(on) = switch(&p.payload).filter(|_| p.payload.len() == 1) {
                    self.on = Some(on);
                }
            }
            // The write's empty answer, and the notification request's
            // answers: the notification or the read-back tells
            (QUALCOMM, MULTIPOINT_SET, ANSWER) | (QUALCOMM, Q_REGISTER, ANSWER | ERROR) => {}
            (VENDOR, CONNECTIONS_GET, ANSWER) => match p.payload[..] {
                [1] => self.on = Some(false),
                [2] => self.on = Some(true),
                _ => {}
            },
            (VENDOR, CONNECTIONS_GET, ERROR) => {}
            _ => return false,
        }
        if let Some(a) = self.asked
            && self.on == Some(a.mode)
        {
            self.asked = None;
        }
        true
    }
}

struct Gaia {
    packets: Packets,
    /// Another app's traffic from the headphones ([`Protocol::observe`]);
    /// the app's requests prove nothing
    watched: Packets,
    stage: Stage,
    anc: Read,
    hearing: Read,
    adaptive: Read,
    asked: Option<Asked>,
    /// Modes refused twice: no longer offered
    refused: Vec<NoiseMode>,
    /// Modes refused once
    refused_once: Vec<NoiseMode>,
    /// While nothing is shown after the first reads: asking again
    /// ([`SETTLE_AGAIN`])
    retry: Option<Retry>,
    rounds: u8,
    /// Nothing shown through every pause: the session closes the channel
    wrong_place: bool,
    /// What the model string says the noise control lacks
    family: Option<NoiseFamily>,
    /// The model string names a model without noise cancellation
    /// ([`NO_ANC`]): its switch is ignored
    no_anc: bool,
    eq: Equalizer,
    /// The equalizer's reads: sent once the firmware is known
    eq_probed: bool,
    eq_asked: Option<EqAsked>,
    multipoint: Multipoint,
    status: BudsStatus,
    /// The packets sent, for the tests
    #[cfg(test)]
    sent: Vec<Vec<u8>>,
}

impl Gaia {
    fn new() -> Gaia {
        Gaia {
            packets: Packets::default(),
            watched: Packets::default(),
            stage: Stage::Ready,
            anc: Read::Waiting,
            hearing: Read::Waiting,
            adaptive: Read::Waiting,
            asked: None,
            refused: Vec::new(),
            refused_once: Vec::new(),
            retry: None,
            rounds: 0,
            wrong_place: false,
            family: None,
            no_anc: false,
            eq: Equalizer::default(),
            eq_probed: false,
            eq_asked: None,
            multipoint: Multipoint::default(),
            status: BudsStatus::default(),
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    fn send(&mut self, out: &mut Out, command: u16, payload: &[u8]) {
        self.send_to(out, VENDOR, command, payload);
    }

    fn send_to(&mut self, out: &mut Out, vendor: u16, command: u16, payload: &[u8]) {
        let p = packet_of(vendor, command, payload);
        #[cfg(test)]
        self.sent.push(p.clone());
        out.send(p);
    }

    /// The reads of what the headphones offer (and the battery's)
    fn read_all(&mut self, out: &mut Out) {
        for c in [ANC_GET, HEARING_GET, PAIRS_GET] {
            self.send(out, c, &[]);
        }
    }

    fn modes(&self) -> Vec<NoiseMode> {
        if !self.anc.there() {
            return Vec::new();
        }
        let family = self.family;
        let cancels = !self.no_anc;
        let mut modes = vec![NoiseMode::Off];
        if cancels {
            modes.push(NoiseMode::NoiseCancellation);
        }
        if self.hearing.there() {
            modes.push(NoiseMode::Transparency);
        }
        // Earbuds report the pairs too, with an adaptive pair they lack
        if cancels && matches!(self.adaptive, Read::On(_)) && family.is_none_or(NoiseFamily::has_adaptive) {
            modes.push(NoiseMode::Adaptive);
        }
        if !family.is_none_or(NoiseFamily::has_off) {
            modes.retain(|&m| m != NoiseMode::Off);
        }
        modes.retain(|m| !self.refused.contains(m));
        if modes == [NoiseMode::Off] {
            return Vec::new();
        }
        modes
    }

    /// The mode the switches make; None: unknown. Noise cancellation off
    /// is Off whatever transparency's switch says (transparency is heard
    /// only with noise cancellation on); on, transparency's switch on is
    /// Transparency.
    fn mode(&self) -> Option<NoiseMode> {
        if self.no_anc {
            return match self.hearing {
                Read::On(true) => Some(NoiseMode::Transparency),
                Read::Unknown(_) => None,
                _ => Some(NoiseMode::Off),
            };
        }
        if !self.anc.on()? {
            return Some(NoiseMode::Off);
        }
        match self.hearing {
            Read::On(true) => Some(NoiseMode::Transparency),
            Read::Unknown(_) => None,
            _ if self.adaptive.on() == Some(true) && self.family.is_none_or(NoiseFamily::has_adaptive) => {
                Some(NoiseMode::Adaptive)
            }
            _ => Some(NoiseMode::NoiseCancellation),
        }
    }

    fn update(&mut self) {
        if self.stage != Stage::Ready {
            return;
        }
        self.status.noise_modes = self.modes();
        self.status.noise = if self.status.noise_modes.is_empty() { None } else { self.mode() };
        if let Some(a) = self.asked
            && self.status.noise == Some(a.mode)
        {
            self.asked = None;
        }
    }

    /// The writes for `mode` on models without an order of their own.
    /// Transparency is heard only with noise cancellation on, and turning
    /// that on ends transparency: noise cancellation first, then
    /// transparency (again, if it read on while noise cancellation was off).
    /// Off is noise cancellation off alone: transparency's switch keeps its
    /// level for later.
    fn writes(&self, mode: NoiseMode) -> Vec<(u16, Vec<u8>)> {
        let offered = |m| self.status.noise_modes.contains(&m);
        let anc = mode != NoiseMode::Off;
        let hearing = mode == NoiseMode::Transparency;
        let adaptive = mode == NoiseMode::Adaptive;
        let mut writes: Vec<(u16, Vec<u8>)> = Vec::new();
        if offered(NoiseMode::Transparency) && anc && !hearing && self.hearing.on() != Some(false) {
            writes.push((HEARING_SET, vec![0]));
        }
        if self.anc.on() != Some(anc) {
            writes.push((ANC_SET, vec![u8::from(anc)]));
        }
        let pairs = matches!(self.adaptive, Read::On(_)) && self.family.is_none_or(NoiseFamily::has_adaptive);
        if anc && !hearing && pairs && self.adaptive.on() != Some(adaptive) {
            writes.push((PAIRS_SET, vec![ADAPTIVE, u8::from(adaptive)]));
        }
        if hearing && (self.hearing.on() != Some(true) || self.anc.on() != Some(true)) {
            writes.push((HEARING_SET, vec![1]));
        }
        writes
    }

    /// The writes for `mode` on a model without noise cancellation: its
    /// noise cancellation switch is never written, transparency's alone
    /// makes Off and Transparency
    fn no_anc_writes(&self, mode: NoiseMode) -> Vec<(u16, Vec<u8>)> {
        let hearing = mode == NoiseMode::Transparency;
        if self.hearing.on() == Some(hearing) {
            return Vec::new();
        }
        vec![(HEARING_SET, vec![u8::from(hearing)])]
    }

    /// Momentum 4's writes for `mode`, in the order of Sennheiser's app;
    /// those that change nothing are left out (each write the headphones
    /// take plays a tone). Turning noise cancellation on ends transparency,
    /// and so does a write of the adaptive pair: noise cancellation goes
    /// from transparency by that write, not by transparency's switch.
    fn momentum_4_writes(&self, mode: NoiseMode) -> Vec<(u16, Vec<u8>)> {
        let anc_on = self.anc.on() == Some(true);
        // Transparency may be in force
        let hearing = anc_on && !matches!(self.hearing, Read::On(false) | Read::Lacks);
        let anc = (!anc_on).then(|| (ANC_SET, vec![1]));
        let mut writes: Vec<(u16, Vec<u8>)> = Vec::new();
        match mode {
            NoiseMode::Off => {
                if self.anc.on() != Some(false) {
                    writes.push((ANC_SET, vec![0]));
                }
            }
            NoiseMode::NoiseCancellation | NoiseMode::Adaptive => {
                let adaptive = mode == NoiseMode::Adaptive;
                let pairs = matches!(self.adaptive, Read::On(_));
                let pair = (pairs && (self.adaptive.on() != Some(adaptive) || hearing))
                    .then(|| (PAIRS_SET, vec![ADAPTIVE, u8::from(adaptive)]));
                // No pairs to end transparency by: its switch
                let hearing_off = (!pairs && hearing).then(|| (HEARING_SET, vec![0]));
                if adaptive {
                    writes.extend(anc);
                    writes.extend(pair);
                } else {
                    writes.extend(pair);
                    writes.extend(anc);
                }
                writes.extend(hearing_off);
            }
            NoiseMode::Transparency => {
                writes.extend(anc);
                if !anc_on || self.hearing.on() != Some(true) {
                    writes.push((HEARING_SET, vec![1]));
                }
            }
        }
        writes
    }

    /// The mode another app's traffic shows: None until the switches it
    /// depends on are known
    fn watched_mode(&self) -> Option<NoiseMode> {
        if self.no_anc {
            return match self.hearing {
                Read::On(on) => Some(if on { NoiseMode::Transparency } else { NoiseMode::Off }),
                Read::Lacks => Some(NoiseMode::Off),
                Read::Waiting | Read::Unknown(_) => None,
            };
        }
        // As [`Gaia::mode`]: noise cancellation off is Off
        if !self.anc.on()? {
            return Some(NoiseMode::Off);
        }
        let hearing = match self.hearing {
            Read::On(on) => on,
            Read::Lacks => false,
            Read::Waiting | Read::Unknown(_) => return None,
        };
        if hearing {
            return Some(NoiseMode::Transparency);
        }
        match self.adaptive {
            Read::On(true) if self.family.is_none_or(NoiseFamily::has_adaptive) => Some(NoiseMode::Adaptive),
            Read::On(_) | Read::Lacks => Some(NoiseMode::NoiseCancellation),
            Read::Waiting | Read::Unknown(_) => None,
        }
    }

    fn on_packet(&mut self, p: Packet, out: &mut Out) {
        if self.multipoint.learn(&p) {
            let mp = &mut self.multipoint;
            if mp.feature == Some(true) && !mp.registered {
                mp.registered = true;
                self.send_to(out, QUALCOMM, Q_REGISTER, &[Q_MULTIPOINT_FEATURE]);
            }
            self.status.multipoint = self.multipoint.shown();
            return;
        }
        if (p.vendor, p.command(), p.kind()) == (QUALCOMM, MULTIPOINT_SET, ERROR) {
            let code = p.payload.first().copied().unwrap_or(0);
            tracing::info!("Sennheiser: multipoint write refused (error {code}), no longer offered");
            self.multipoint.refused = true;
            self.multipoint.asked = None;
            self.status.multipoint = None;
            return;
        }
        if p.vendor != VENDOR {
            return;
        }
        if self.on_eq_packet(&p) {
            self.eq_start(out, false);
            // The model string may take modes away
            self.update();
            return;
        }
        if !self.learn(&p)
            && matches!((p.command(), p.kind()), (ANC_SET | HEARING_SET | PAIRS_SET, ERROR))
            && let Some(a) = self.asked.take()
        {
            let code = p.payload.first().copied().unwrap_or(0);
            // A refusal may be of the moment: a mode is no longer offered
            // only once refused a second time
            if self.refused_once.contains(&a.mode) {
                tracing::info!("Sennheiser: {:?} refused again (error {code}), no longer offered", a.mode);
                self.refused.push(a.mode);
            } else {
                tracing::info!("Sennheiser: {:?} refused (error {code})", a.mode);
                self.refused_once.push(a.mode);
            }
        }
        if let Stage::Probe(_) = self.stage
            && [self.anc, self.hearing, self.adaptive].iter().all(|r| *r != Read::Waiting)
        {
            self.decide();
        }
        self.update();
    }

    /// Takes what a packet of the headphones reports: the battery, a
    /// switch, or a read's error. False: nothing of that.
    fn learn(&mut self, p: &Packet) -> bool {
        match (p.command(), p.kind()) {
            (BATTERY_GET, ANSWER | NOTIFICATION) => match p.payload[..] {
                // Headphones: one level
                [l] => {
                    self.status.left = level(l, true);
                    self.status.right = level(l, true);
                }
                // Earbuds: left, right, and the case where it reports
                [left, right, ref case @ ..] if case.len() <= 1 => {
                    self.status.left = level(left, false);
                    self.status.right = level(right, false);
                    self.status.case = case.first().and_then(|&c| level(c, false));
                }
                _ => {}
            },
            (ANC_GET, ANSWER | NOTIFICATION) => {
                if let Some(r) = Read::of(&p.payload, "noise cancellation") {
                    self.anc = r;
                }
            }
            (HEARING_GET, ANSWER | NOTIFICATION) => {
                if let Some(r) = Read::of(&p.payload, "transparency") {
                    self.hearing = r;
                }
            }
            // MOMENTUM True Wireless 4 reports a change of transparency as
            // its level alone (above 0: on), not by its switch
            (LEVEL_GET, NOTIFICATION) if self.family == Some(NoiseFamily::Mtw4) => {
                if let Some(&level) = p.payload.first() {
                    self.hearing = Read::On(level > 0);
                }
            }
            (PAIRS_GET, ANSWER | NOTIFICATION) => {
                // Pairs without adaptive (all zeros on models without it)
                self.adaptive = adaptive(&p.payload).map_or(Read::Lacks, Read::On);
            }
            (c @ (ANC_GET | HEARING_GET | PAIRS_GET), ERROR) => {
                let r = match c {
                    ANC_GET => &mut self.anc,
                    HEARING_GET => &mut self.hearing,
                    _ => &mut self.adaptive,
                };
                if *r == Read::Waiting {
                    *r = Read::Lacks;
                }
            }
            _ => return false,
        }
        true
    }

    fn decide(&mut self) {
        self.stage = Stage::Ready;
        self.update();
        tracing::info!("Sennheiser: noise control offers {:?}", self.status.noise_modes);
    }

    /// Nothing shown: no noise control, no battery, no equalizer
    fn idle(&self) -> bool {
        self.status.noise_modes.is_empty() && self.status.left.is_none() && self.status.eq.is_none()
    }

    /// The reads' answers were waited for: while nothing is shown, a pause
    /// before they are sent again, or once the pauses ran out, the channel
    /// is given up. Late answers are still taken meanwhile.
    fn settle(&mut self, now: Instant) {
        self.retry = None;
        if !self.idle() {
            return;
        }
        match SETTLE_AGAIN.get(usize::from(self.rounds)) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("Sennheiser: nothing answered yet, asking again in {} s", pause.as_secs());
                self.retry = Some(Retry::Pause(now + pause));
            }
            None => {
                tracing::info!("Sennheiser: nothing answered, no noise control here");
                self.wrong_place = true;
            }
        }
    }

    /// The first reads again (reads only, never a write)
    fn read_again(&mut self, now: Instant, out: &mut Out) {
        self.send(out, BATTERY_GET, &[]);
        self.read_all(out);
        if self.eq.firmware.is_none() {
            self.send(out, FIRMWARE_GET, &[]);
            self.send(out, MODEL_GET, &[]);
        }
        self.retry = Some(Retry::Wait(now + PROBE_WAIT));
    }

    /// Takes what a packet of the headphones reports of the equalizer, the
    /// firmware or the model. False: none of that.
    fn learn_eq(&mut self, p: &Packet) -> bool {
        let eq = &mut self.eq;
        match (p.command(), p.kind()) {
            (FIRMWARE_GET, ANSWER) => {
                if let [a, b, c, d, e, f] = p.payload[..] {
                    let v = [u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]), u16::from_be_bytes([e, f])];
                    eq.firmware = Some(v);
                }
            }
            (MODEL_GET, ANSWER) => {
                let name = p.payload.split(|&b| b == 0).next().unwrap_or_default();
                let name = std::str::from_utf8(name).ok();
                eq.model = Some(name.and_then(Model::of));
                self.family = name.and_then(NoiseFamily::of);
                self.no_anc = name.is_some_and(lacks_anc);
                if self.no_anc {
                    tracing::info!("Sennheiser: a model without noise cancellation");
                }
                if let Some(f) = self.family {
                    tracing::info!("Sennheiser: noise control of {f:?}");
                }
            }
            (MODEL_GET, ERROR) => {
                eq.model.get_or_insert(None);
            }
            (EQ_CONFIG_GET, ANSWER) => {
                if let Some(c) = eq_config(&p.payload) {
                    eq.config = Some(c);
                }
            }
            (EQ_GAINS_GET, ANSWER) | (EQ_GAINS_NOTIFIED, NOTIFICATION) => {
                eq.gains = p.payload.iter().map(|&g| i16::from(g as i8)).collect();
            }
            (SOUND_MODE_GET, ANSWER | NOTIFICATION) => {
                if let [a, b] = p.payload[..] {
                    eq.sound_mode = Some(u16::from_be_bytes([a, b]));
                }
            }
            _ => return false,
        }
        self.status.eq = self.eq.status();
        true
    }

    /// The equalizer's packets, refusals of its writes included. False:
    /// not one of them.
    fn on_eq_packet(&mut self, p: &Packet) -> bool {
        if self.learn_eq(p) {
            if let Some(a) = &self.eq_asked
                && self.eq.gains == a.gains
                && (a.sound_mode.is_none() || self.eq.sound_mode == a.sound_mode)
            {
                self.eq_asked = None;
            }
            return true;
        }
        match (p.command(), p.kind()) {
            (EQ_BAND_SET, ERROR) => {
                let code = p.payload.first().copied().unwrap_or(0);
                tracing::info!("Sennheiser: equalizer band write refused (error {code})");
                self.eq.refused = true;
                self.eq_asked = None;
            }
            (SOUND_MODE_SET, ERROR) => {
                let code = p.payload.first().copied().unwrap_or(0);
                tracing::info!("Sennheiser: sound mode write refused (error {code})");
                self.eq.mode_refused = true;
                if let Some(a) = &mut self.eq_asked {
                    a.sound_mode = None;
                }
            }
            // A write's empty answer: the read-back or notification tells
            (EQ_BAND_SET | SOUND_MODE_SET, ANSWER) => {}
            _ => return false,
        }
        self.status.eq = self.eq.status();
        true
    }

    /// Once the firmware (and the model, unless `timed_out`) are known:
    /// the equalizer's notifications and reads, for firmware that has it
    fn eq_start(&mut self, out: &mut Out, timed_out: bool) {
        let Some(firmware) = self.eq.firmware else { return };
        if self.eq_probed || (self.eq.model.is_none() && !timed_out) {
            return;
        }
        self.eq_probed = true;
        let model = self.eq.model();
        if !has_eq(firmware, model) {
            tracing::info!("Sennheiser: no equalizer on this firmware ({model:?})");
            return;
        }
        tracing::info!("Sennheiser: reading the equalizer ({model:?})");
        for feature in EQ_NOTIFY {
            self.send(out, REGISTER, &[feature]);
        }
        self.send(out, EQ_CONFIG_GET, &[]);
        self.eq_read(out);
    }

    fn eq_read(&mut self, out: &mut Out) {
        self.send(out, EQ_GAINS_GET, &[0]);
        self.send(out, SOUND_MODE_GET, &[]);
    }

    /// Writes the bands that differ from `gains`, then the user equalizer's
    /// sound mode (the bands are heard only in it; Sennheiser's app turns
    /// it on after the bands too)
    fn write_eq(&mut self, gains: &[i16], out: &mut Out) {
        let changed: Vec<(u8, i16)> = (0u8..)
            .zip(gains)
            .filter(|&(i, g)| self.eq.gains.get(usize::from(i)) != Some(g))
            .map(|(i, &g)| (i, g))
            .collect();
        for (band, gain) in changed {
            self.send(out, EQ_BAND_SET, &[band, gain as i8 as u8]);
        }
        let mode = self.eq.sound_mode.filter(|_| !self.eq.mode_refused).map(|_| USER_EQ);
        if mode.is_some() && self.eq.sound_mode != mode {
            self.send(out, SOUND_MODE_SET, &USER_EQ.to_be_bytes());
        }
        self.eq_read(out);
        self.eq_asked = Some(EqAsked {
            gains: gains.to_vec(),
            sound_mode: mode,
            until: Instant::now() + CONFIRM_WAIT,
            read_back: false,
        });
    }
}

impl Protocol for Gaia {
    fn name(&self) -> &'static str {
        "Sennheiser"
    }

    fn start(&mut self, out: &mut Out) {
        for feature in NOTIFY {
            self.send(out, REGISTER, &[feature]);
        }
        self.send(out, BATTERY_GET, &[]);
        self.read_all(out);
        // For the equalizer
        self.send(out, FIRMWARE_GET, &[]);
        self.send(out, MODEL_GET, &[]);
        // For multipoint
        self.send_to(out, QUALCOMM, Q_FEATURES_GET, &[]);
        self.send(out, CONNECTIONS_GET, &[]);
        self.stage = Stage::Probe(Instant::now() + PROBE_WAIT);
        out.status = self.status.clone();
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for p in self.packets.feed(data) {
            self.on_packet(p, out);
        }
        out.status = self.status.clone();
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !self.status.noise_modes.contains(&mode) {
            return;
        }
        let writes = match self.family {
            _ if self.no_anc => self.no_anc_writes(mode),
            Some(NoiseFamily::Momentum4) => self.momentum_4_writes(mode),
            _ => self.writes(mode),
        };
        for (command, payload) in writes {
            self.send(out, command, &payload);
        }
        self.read_all(out);
        self.asked = Some(Asked { mode, until: Instant::now() + CONFIRM_WAIT, read_back: false });
        out.status = self.status.clone();
    }

    fn deadline(&self) -> Option<Instant> {
        let stage = match self.stage {
            Stage::Probe(t) => Some(t),
            Stage::Ready => None,
        };
        let retry = self.retry.map(|r| match r {
            Retry::Pause(t) | Retry::Wait(t) => t,
        });
        [
            stage,
            retry,
            self.asked.map(|a| a.until),
            self.eq_asked.as_ref().map(|a| a.until),
            self.multipoint.asked.map(|a| a.until),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Nothing answered the reads through every pause
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Stage::Probe(t) = self.stage
            && now >= t
        {
            self.decide();
            self.eq_start(out, true);
            self.settle(now);
        }
        match self.retry {
            Some(Retry::Pause(t)) if now >= t => {
                if self.idle() {
                    self.read_again(now, out);
                } else {
                    self.retry = None;
                }
            }
            Some(Retry::Wait(t)) if now >= t => {
                self.eq_start(out, true);
                self.settle(now);
            }
            _ => {}
        }
        if let Some(a) = self.asked
            && now >= a.until
        {
            if a.read_back {
                tracing::info!("Sennheiser: {:?} not confirmed", a.mode);
                self.asked = None;
            } else {
                self.read_all(out);
                self.asked = Some(Asked { until: now + CONFIRM_WAIT, read_back: true, ..a });
            }
        }
        if let Some(a) = self.eq_asked.take_if(|a| now >= a.until) {
            if a.read_back {
                tracing::info!("Sennheiser: equalizer write not confirmed");
            } else {
                self.eq_read(out);
                self.eq_asked = Some(EqAsked { until: now + CONFIRM_WAIT, read_back: true, ..a });
            }
        }
        if let Some(a) = self.multipoint.asked.take_if(|a| now >= a.until) {
            if a.read_back {
                tracing::info!("Sennheiser: multipoint write not confirmed");
            } else {
                self.send(out, CONNECTIONS_GET, &[]);
                self.multipoint.asked = Some(Asked { until: now + CONFIRM_WAIT, read_back: true, ..a });
            }
        }
        out.status = self.status.clone();
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        let Some(now_on) = self.multipoint.shown() else { return };
        if now_on != on {
            self.send_to(out, QUALCOMM, MULTIPOINT_SET, &[u8::from(on)]);
            self.multipoint.asked = Some(Asked { mode: on, until: Instant::now() + CONFIRM_WAIT, read_back: false });
        }
        out.status = self.status.clone();
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if self.status.eq.is_none() {
            return;
        }
        match self.eq.presets().get(preset).copied() {
            Some(Preset::Neutral) => {
                self.send(out, SOUND_MODE_SET, &NEUTRAL.to_be_bytes());
                self.eq_read(out);
                self.eq_asked = Some(EqAsked {
                    gains: self.eq.gains.clone(),
                    sound_mode: Some(NEUTRAL),
                    until: Instant::now() + CONFIRM_WAIT,
                    read_back: false,
                });
            }
            Some(Preset::Curve(_, curve)) => self.write_eq(&curve, out),
            None => return,
        }
        out.status = self.status.clone();
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        if self.status.eq.as_ref().is_none_or(|e| e.gains.len() != gains.len()) {
            return;
        }
        self.write_eq(gains, out);
        out.status = self.status.clone();
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for p in self.watched.feed(data) {
            if self.multipoint.learn(&p) {
                self.status.multipoint = self.multipoint.shown();
            } else if p.vendor == VENDOR && !self.learn_eq(&p) {
                self.learn(&p);
            }
        }
        self.status.noise = self.watched_mode();
        out.status = self.status.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    fn started() -> (Gaia, Out) {
        let mut g = Gaia::new();
        let mut out = Out::default();
        g.start(&mut out);
        (g, out)
    }

    #[test]
    fn packets_sent() {
        assert_eq!(packet(BATTERY_GET, &[]), hex("FF 03 00 00 04 95 06 03"));
        assert_eq!(packet(REGISTER, &[13]), hex("FF 03 00 01 04 95 00 07 0D"));
        assert_eq!(packet(ANC_SET, &[1]), hex("FF 03 00 01 04 95 1A 04 01"));
        assert_eq!(packet(ANC_SET, &[0]), hex("FF 03 00 01 04 95 1A 04 00"));
        assert_eq!(packet(ANC_GET, &[]), hex("FF 03 00 00 04 95 1A 05"));
        assert_eq!(packet(HEARING_SET, &[1]), hex("FF 03 00 01 04 95 18 04 01"));
        assert_eq!(packet(PAIRS_GET, &[]), hex("FF 03 00 00 04 95 1A 01"));
        assert_eq!(packet(PAIRS_SET, &[ADAPTIVE, 0]), hex("FF 03 00 02 04 95 1A 00 03 00"));
        let (g, _) = started();
        assert_eq!(
            g.sent,
            [
                hex("FF 03 00 01 04 95 00 07 03"),
                hex("FF 03 00 01 04 95 00 07 0C"),
                hex("FF 03 00 01 04 95 00 07 0D"),
                hex("FF 03 00 00 04 95 06 03"),
                hex("FF 03 00 00 04 95 1A 05"),
                hex("FF 03 00 00 04 95 18 05"),
                hex("FF 03 00 00 04 95 1A 01"),
                hex("FF 03 00 00 04 95 12 01"),
                hex("FF 03 00 00 04 95 12 06"),
                hex("FF 03 00 00 00 1D 00 01"),
                hex("FF 03 00 00 04 95 14 09"),
            ]
        );
    }

    #[test]
    fn packets_in_pieces_together_and_with_a_checksum() {
        let mut p = Packets::default();
        assert!(p.feed(&hex("00 FF 03 00 01 04")).is_empty());
        let got = p.feed(&hex("95 07 03 2A FF 03 00 00 04 95 1B 04"));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Packet { vendor: VENDOR, word: 0x0703, payload: vec![0x2A] });
        assert_eq!(got[1].command(), ANC_SET);
        assert_eq!(got[1].kind(), ANSWER);
        // Flag bit 0: a trailing XOR
        let mut with = hex("FF 03 01 01 04 95 1B 05 01");
        with.push(xor(&with));
        assert_eq!(p.feed(&with)[0].payload, [1]);
        with.pop();
        with.push(0);
        assert!(p.feed(&with).is_empty());
    }

    #[test]
    fn momentum_4_style_answers() {
        let (mut g, mut out) = started();
        // Battery 42 %, noise cancellation on, no transparency switch, the
        // pairs with adaptive on
        g.received(&hex("FF 03 00 01 04 95 07 03 2A"), &mut out);
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 85 05"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        g.received(&hex("FF 03 00 06 04 95 1B 01 01 02 02 00 03 01"), &mut out);
        assert_eq!(out.status.left.map(|b| b.percent), Some(42));
        assert_eq!(out.status.right.map(|b| b.percent), Some(42));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Adaptive]);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        // Noise cancellation: adaptive off only
        g.sent.clear();
        g.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 02 04 95 1A 00 03 00"));
        assert_eq!(g.sent.len(), 4);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        g.received(&hex("FF 03 00 00 04 95 1B 00 FF 03 00 06 04 95 1B 01 01 02 02 00 03 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(g.asked.is_none());
        // Off on the headphones: a notification
        g.received(&hex("FF 03 00 01 04 95 1A 85 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    /// Noise cancellation on, transparency off, pairs without adaptive
    const ANC_ON_HEARING_OFF: &str =
        "FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00 FF 03 00 02 04 95 1B 01 00 00";

    #[test]
    fn a_model_without_noise_cancellation() {
        let all = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        let (mut g, mut out) = started();
        g.received(&hex(ANC_ON_HEARING_OFF), &mut out);
        assert_eq!(out.status.noise_modes, all);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The switch answers on, but the HDR 275 has no noise cancellation
        g.received(&model("HDR 275"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Its switch is never written
        g.sent.clear();
        g.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 01 04 95 18 04 01"));
        assert!(!g.sent.iter().any(|p| p[6..8] == ANC_SET.to_be_bytes()));
        g.received(&hex("FF 03 00 01 04 95 19 05 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));

        // The model known before the switches
        let (mut g, mut out) = started();
        g.received(&model("HDR 275"), &mut out);
        g.received(&hex(ANC_ON_HEARING_OFF), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));

        // Without transparency only Off would be left: nothing is offered
        let (mut g, mut out) = started();
        g.received(&model("HDR 275"), &mut out);
        // Transparency's and the pairs' reads fail
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 85 05 FF 03 00 01 04 95 1B 81 05"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn other_models_keep_noise_cancellation() {
        let all = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];
        // Recognised, not recognised, and a model read that fails
        for answer in [model("ACCENTUM Plus"), model("HDB 630"), hex("FF 03 00 01 04 95 13 86 05")] {
            let (mut g, mut out) = started();
            g.received(&hex(ANC_ON_HEARING_OFF), &mut out);
            g.received(&answer, &mut out);
            assert_eq!(out.status.noise_modes, all);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        }
    }

    #[test]
    fn a_watched_model_without_noise_cancellation() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        watch(&mut g, &mut out, &[(true, ANC_ON_HEARING_OFF)]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        g.observe(&model("HDR 275"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn accentum_style_answers() {
        let (mut g, mut out) = started();
        // Pairs all zeros: no adaptive
        g.received(
            &hex("FF 03 00 01 04 95 1B 05 00 FF 03 00 01 04 95 19 05 00 FF 03 00 02 04 95 1B 01 00 00"),
            &mut out,
        );
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        g.sent.clear();
        // Was: transparency on alone. Now noise cancellation on first
        // (transparency is heard only with it), then transparency
        g.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(g.sent[..2], [hex("FF 03 00 01 04 95 1A 04 01"), hex("FF 03 00 01 04 95 18 04 01")]);
        assert_eq!(g.sent.len(), 5);
        // Noise cancellation on alone is not Transparency yet
        g.received(&hex("FF 03 00 00 04 95 1B 04 FF 03 00 01 04 95 1A 85 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(g.asked.is_some());
        // Answer, then the transparency notification
        g.received(&hex("FF 03 00 00 04 95 19 04 FF 03 00 01 04 95 18 85 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(g.asked.is_none());
        // To noise cancellation: transparency off, noise cancellation on
        // already
        g.sent.clear();
        g.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 01 04 95 18 04 00"));
        assert_eq!(g.sent.len(), 4);
        // Off: noise cancellation off alone, transparency's switch kept
        g.received(&hex("FF 03 00 01 04 95 18 85 00"), &mut out);
        g.sent.clear();
        g.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 01 04 95 1A 04 00"));
        assert_eq!(g.sent.len(), 4);
        // Noise cancellation off with transparency's switch on: Off
        g.received(&hex("FF 03 00 01 04 95 1A 85 00 FF 03 00 01 04 95 18 85 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn the_model_string_takes_modes_away() {
        // Momentum 4: nothing taken away
        let (mut g, mut out) = started();
        let m4 = "FF 03 00 0D 04 95 13 06 4D 34 41 45 42 54 20 42 6C 61 63 6B 00";
        g.received(&hex(m4), &mut out);
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00"), &mut out);
        g.received(&hex("FF 03 00 06 04 95 1B 01 01 01 02 00 03 01"), &mut out);
        assert_eq!(out.status.noise_modes.len(), 4);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        // Earbuds: their constant adaptive pair is no mode
        for (name, modes) in [
            ("MTW4", vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]),
            ("ACPAEBT", vec![NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive]),
            ("MSPORT1", vec![NoiseMode::NoiseCancellation, NoiseMode::Transparency]),
            ("ACAEBT", vec![NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]),
        ] {
            let (mut g, mut out) = started();
            let mut p = hex("FF 03 00 00 04 95 13 06");
            p.extend(name.as_bytes());
            p.push(0);
            p[3] = (p.len() - 8) as u8;
            g.received(&p, &mut out);
            g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00"), &mut out);
            g.received(&hex("FF 03 00 06 04 95 1B 01 01 00 02 00 03 01"), &mut out);
            assert_eq!(out.status.noise_modes, modes, "{name}");
            let want =
                if modes.contains(&NoiseMode::Adaptive) { NoiseMode::Adaptive } else { NoiseMode::NoiseCancellation };
            assert_eq!(out.status.noise, Some(want), "{name}");
        }
        // Was: Momentum 4 not a family of its own
        assert_eq!(NoiseFamily::of("M4AEBT Black"), Some(NoiseFamily::Momentum4));
        assert_eq!(NoiseFamily::of("MTW4"), Some(NoiseFamily::Mtw4));
        assert_eq!(NoiseFamily::of("MTW3"), Some(NoiseFamily::Earbuds));
        assert_eq!(NoiseFamily::of("M5AEBT"), None);
        assert_eq!(NoiseFamily::of("ACP1"), Some(NoiseFamily::AccentumPlus));
        assert_eq!(NoiseFamily::of("AC1"), Some(NoiseFamily::AccentumWireless));
    }

    #[test]
    fn a_refused_write_is_no_longer_offered() {
        // Was: no longer offered after one refusal. Now after the second.
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00 FF 03 00 01 04 95 1B 81 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        g.set_noise(NoiseMode::Transparency, &mut out);
        g.received(&hex("FF 03 00 01 04 95 19 84 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert!(g.asked.is_none());
        let n = g.sent.len();
        g.set_noise(NoiseMode::Transparency, &mut out);
        assert!(g.sent.len() > n);
        g.received(&hex("FF 03 00 01 04 95 19 84 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert!(g.asked.is_none());
    }

    #[test]
    fn a_switch_value_not_known_keeps_the_modes() {
        let (mut g, mut out) = started();
        // Noise cancellation answers 2, transparency is lacking
        g.received(
            &hex("FF 03 00 01 04 95 1B 05 02 FF 03 00 01 04 95 19 85 05 FF 03 00 02 04 95 1B 01 00 00"),
            &mut out,
        );
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert_eq!(out.status.noise, None);
        g.received(&hex("FF 03 00 01 04 95 1A 85 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Transparency's switch with a value not known: offered, mode unset
        // while noise cancellation is on
        let (mut g, mut out) = started();
        g.received(
            &hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 07 FF 03 00 02 04 95 1B 01 00 00"),
            &mut out,
        );
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn nothing_answers_then_the_channel_is_given_up() {
        let (mut g, mut out) = started();
        let mut t = Instant::now() + PROBE_WAIT;
        g.timer(t, &mut out);
        for pause in SETTLE_AGAIN {
            assert_eq!(g.deadline(), Some(t + pause));
            assert!(!g.wrong_place());
            g.sent.clear();
            t += pause;
            g.timer(t, &mut out);
            // The reads again, never a write or a registration
            assert_eq!(
                g.sent,
                [
                    hex("FF 03 00 00 04 95 06 03"),
                    hex("FF 03 00 00 04 95 1A 05"),
                    hex("FF 03 00 00 04 95 18 05"),
                    hex("FF 03 00 00 04 95 1A 01"),
                    hex("FF 03 00 00 04 95 12 01"),
                    hex("FF 03 00 00 04 95 12 06"),
                ]
            );
            t += PROBE_WAIT;
            g.timer(t, &mut out);
        }
        assert!(g.wrong_place());
        assert!(g.deadline().is_none());
        // A late answer in a pause: noise control shows, no more reads
        let (mut g, mut out) = started();
        let t = Instant::now() + PROBE_WAIT;
        g.timer(t, &mut out);
        g.received(&hex("FF 03 00 01 04 95 1A 85 01"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        g.sent.clear();
        g.timer(t + SETTLE_AGAIN[0], &mut out);
        assert!(g.sent.is_empty());
        assert!(g.deadline().is_none());
        assert!(!g.wrong_place());
        // A battery alone keeps the channel
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 01 04 95 07 03 2A"), &mut out);
        g.timer(Instant::now() + PROBE_WAIT, &mut out);
        assert!(g.deadline().is_none());
        assert!(!g.wrong_place());
    }

    #[test]
    fn unconfirmed_write_read_back_once() {
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 01 04 95 1B 05 01"), &mut out);
        // The other reads never answer: decided at the timeout
        g.timer(Instant::now() + PROBE_WAIT, &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        g.sent.clear();
        g.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 01 04 95 1A 04 00"));
        let t = Instant::now() + CONFIRM_WAIT;
        g.timer(t, &mut out);
        assert_eq!(g.sent.len(), 7);
        g.timer(t + CONFIRM_WAIT, &mut out);
        assert!(g.asked.is_none());
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn no_answer_no_noise_control() {
        let (mut g, mut out) = started();
        // Another vendor's packet does not count
        g.received(&hex("FF 03 00 01 00 1D 1B 05 01"), &mut out);
        g.timer(Instant::now() + PROBE_WAIT, &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        let n = g.sent.len();
        g.set_noise(NoiseMode::Off, &mut out);
        assert_eq!(g.sent.len(), n);
    }

    const M4_MODEL: &str = "FF 03 00 0D 04 95 13 06 4D 34 41 45 42 54 20 42 6C 61 63 6B 00";
    const ANC_OFF: &str = "FF 03 00 01 04 95 1A 04 00";
    const ANC_ON: &str = "FF 03 00 01 04 95 1A 04 01";
    const TH_ON: &str = "FF 03 00 01 04 95 18 04 01";
    const TH_OFF: &str = "FF 03 00 01 04 95 18 04 00";
    const ADAPTIVE_ON: &str = "FF 03 00 02 04 95 1A 00 03 01";
    const ADAPTIVE_OFF: &str = "FF 03 00 02 04 95 1A 00 03 00";

    /// A Momentum 4 (its model string as captured), noise cancellation
    /// `anc`, transparency `th`, the pairs with adaptive `adaptive`
    fn momentum_4(anc: u8, th: u8, adaptive: u8) -> (Gaia, Out) {
        let (mut g, mut out) = started();
        g.received(&hex(M4_MODEL), &mut out);
        assert_eq!(g.family, Some(NoiseFamily::Momentum4));
        g.received(&packet(0x1B05, &[anc]), &mut out);
        g.received(&packet(0x1905, &[th]), &mut out);
        g.received(&packet(0x1B01, &[1, 1, 2, 0, 3, adaptive]), &mut out);
        assert_eq!(out.status.noise_modes.len(), 4);
        g.sent.clear();
        (g, out)
    }

    /// The writes a mode asks for (the reads after them left out)
    fn writes_for(g: &mut Gaia, out: &mut Out, mode: NoiseMode) -> Vec<Vec<u8>> {
        g.sent.clear();
        g.set_noise(mode, out);
        let reads = [ANC_GET, HEARING_GET, PAIRS_GET].map(|c| packet(c, &[]));
        g.sent.iter().filter(|p| !reads.contains(p)).cloned().collect()
    }

    #[test]
    fn momentum_4_writes_in_its_apps_order() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        // Captured frames
        assert_eq!(packet(ANC_SET, &[0]), hex(ANC_OFF));
        assert_eq!(packet(HEARING_SET, &[1]), hex(TH_ON));
        assert_eq!(packet(HEARING_SET, &[0]), hex(TH_OFF));
        assert_eq!(hex(M4_MODEL), model("M4AEBT Black"));
        // Noise cancellation on, fixed (as captured: wind max, comfort and
        // adaptive off)
        let (mut g, mut out) = momentum_4(1, 0, 0);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(writes_for(&mut g, &mut out, Adaptive), [hex(ADAPTIVE_ON)]);
        assert_eq!(writes_for(&mut g, &mut out, Transparency), [hex(TH_ON)]);
        assert_eq!(writes_for(&mut g, &mut out, Off), [hex(ANC_OFF)]);
        // Already in force: nothing written
        assert!(writes_for(&mut g, &mut out, Anc).is_empty());
        // From Off: the fixed pair first when it differs, then noise
        // cancellation on; adaptive the other way round
        let (mut g, mut out) = momentum_4(0, 0, 1);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(writes_for(&mut g, &mut out, Anc), [hex(ADAPTIVE_OFF), hex(ANC_ON)]);
        assert_eq!(writes_for(&mut g, &mut out, Adaptive), [hex(ANC_ON)]);
        let (mut g, mut out) = momentum_4(0, 0, 0);
        assert_eq!(writes_for(&mut g, &mut out, Adaptive), [hex(ANC_ON), hex(ADAPTIVE_ON)]);
        // Transparency's switch on while noise cancellation is off: Off;
        // transparency written again after noise cancellation on, which
        // ends it
        let (mut g, mut out) = momentum_4(0, 1, 0);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(writes_for(&mut g, &mut out, Transparency), [hex(ANC_ON), hex(TH_ON)]);
        assert_eq!(writes_for(&mut g, &mut out, Anc), [hex(ANC_ON)]);
        // From transparency: the pair ends it, even at its value in force;
        // never transparency's switch, which would drop its level
        let (mut g, mut out) = momentum_4(1, 1, 0);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(writes_for(&mut g, &mut out, Anc), [hex(ADAPTIVE_OFF)]);
        assert_eq!(writes_for(&mut g, &mut out, Adaptive), [hex(ADAPTIVE_ON)]);
        assert_eq!(writes_for(&mut g, &mut out, Off), [hex(ANC_OFF)]);
        // Shown once the headphones report it
        g.received(&hex("FF 03 00 00 04 95 1B 04 FF 03 00 01 04 95 1A 85 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert!(g.asked.is_none());
    }

    #[test]
    fn momentum_4_without_pairs_ends_transparency_by_its_switch() {
        let (mut g, mut out) = started();
        g.received(&hex(M4_MODEL), &mut out);
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 01"), &mut out);
        g.received(&hex("FF 03 00 01 04 95 1B 81 05"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(writes_for(&mut g, &mut out, NoiseMode::NoiseCancellation), [hex(TH_OFF)]);
    }

    #[test]
    fn mtw4_reports_transparency_by_its_level() {
        let (mut g, mut out) = started();
        g.received(&model("MTW4"), &mut out);
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00"), &mut out);
        g.received(&hex("FF 03 00 06 04 95 1B 01 01 00 02 00 03 00"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Transparency on: only the level comes, no switch notification
        g.received(&hex("FF 03 00 01 04 95 1A 83 64"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        g.received(&hex("FF 03 00 01 04 95 1A 83 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        g.received(&hex("FF 03 00 01 04 95 1A 83 32"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Its writes: transparency's switch, noise cancellation's
        assert_eq!(writes_for(&mut g, &mut out, NoiseMode::NoiseCancellation), [hex(TH_OFF)]);
        assert_eq!(writes_for(&mut g, &mut out, NoiseMode::Off), [hex(ANC_OFF)]);
        // On a Momentum 4 the level is noise cancellation's: no
        // transparency
        let (mut g, mut out) = momentum_4(1, 0, 0);
        g.received(&hex("FF 03 00 01 04 95 1A 83 64"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Nor on other earbuds, or a model not known
        for name in ["MTW3", "ATW1", "HDB 630"] {
            let (mut g, mut out) = started();
            g.received(&model(name), &mut out);
            g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00"), &mut out);
            g.received(&hex("FF 03 00 06 04 95 1B 01 01 00 02 00 03 00"), &mut out);
            g.received(&hex("FF 03 00 01 04 95 1A 83 64"), &mut out);
            assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation), "{name}");
        }
        // Watched: the same
        let mut g = Gaia::new();
        let mut out = Out::default();
        g.observe(&model("MTW4"), true, &mut out);
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00")]);
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1A 83 64")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn transparency_written_again_after_noise_cancellation_on() {
        // A model with no order of its own: transparency's switch read on
        // while noise cancellation is off
        let (mut g, mut out) = started();
        g.received(
            &hex("FF 03 00 01 04 95 1B 05 00 FF 03 00 01 04 95 19 05 01 FF 03 00 02 04 95 1B 01 00 00"),
            &mut out,
        );
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Was: noise cancellation on alone, which ends transparency
        assert_eq!(writes_for(&mut g, &mut out, NoiseMode::Transparency), [hex(ANC_ON), hex(TH_ON)]);
    }

    /// Feeds another app's traffic: requests and the headphones' packets
    fn watch(g: &mut Gaia, out: &mut Out, steps: &[(bool, &str)]) {
        for &(from_earbuds, bytes) in steps {
            g.observe(&hex(bytes), from_earbuds, out);
        }
    }

    #[test]
    fn watched_in_pieces_and_interleaved() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        watch(
            &mut g,
            &mut out,
            &[
                (false, "FF 03 00 00 04"),
                (true, "FF 03 00 01 04 95 07"),
                (false, "95 1A 05 FF 03 00 00 04 95 18 05"),
                (true, "03 2A FF 03 00 01 04 95 1B 05 01 FF 03"),
                (false, "FF 03 00 00 04 95 1A 01"),
                (true, "00 01 04 95 19 85 05"),
            ],
        );
        assert_eq!(out.status.left.map(|b| b.percent), Some(42));
        // Noise cancellation on, no transparency switch, adaptive unknown
        assert_eq!(out.status.noise, None);
        watch(&mut g, &mut out, &[(true, "FF 03 00 06 04 95 1B 01 01 02 02 00 03 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert!(out.status.noise_modes.is_empty());
        assert!(g.sent.is_empty());
        // The app turns noise cancellation off: shown once the headphones
        // report it, not on their empty answer
        watch(&mut g, &mut out, &[(false, "FF 03 00 01 04 95 1A 04 00"), (true, "FF 03 00 00 04 95 1B 04")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1A 85 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn watched_transparency_by_notification() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        // Was: Off needed transparency's switch known, transparency on
        // with noise cancellation off was Transparency and both on no
        // mode. Now noise cancellation off is Off at once
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Transparency switched on with noise cancellation off: still Off
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 18 85 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Both on: Transparency
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1A 85 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Noise cancellation on and transparency off: unknown until the
        // pairs tell whether adaptive is on
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 18 85 00")]);
        assert_eq!(out.status.noise, None);
        watch(&mut g, &mut out, &[(true, "FF 03 00 02 04 95 1B 01 00 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn watched_garbage_changes_nothing() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 00 FF 03 00 01 04 95 19 05 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Another vendor, an unknown command, a bad checksum
        let mut bad = hex("FF 03 01 01 04 95 1B 05 01");
        bad.push(0);
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 00 1D 1B 05 01 12 34 FF 03 00 01 04 95 09 00 05")]);
        g.observe(&bad, true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // A value not known (was: passed over): the mode is not known
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 07")]);
        assert_eq!(out.status.noise, None);
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // The app's bytes never count
        watch(&mut g, &mut out, &[(false, "FF 03 00 01 04 95 1B 05 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.left, None);
    }

    /// The model string's answer
    fn model(name: &str) -> Vec<u8> {
        packet(0x1306, &[name.as_bytes(), &[0]].concat())
    }

    /// Started, the firmware and model answered and the equalizer read:
    /// gains -3, -1, +2.5, +2, 0 dB, the user equalizer's sound mode
    fn with_eq(firmware: &str, name: &str) -> (Gaia, Out) {
        let (mut g, mut out) = started();
        g.received(&hex(firmware), &mut out);
        g.received(&model(name), &mut out);
        g.received(&hex("FF 03 00 05 04 95 11 00 05 C4 3C 00 00"), &mut out);
        g.received(&hex("FF 03 00 05 04 95 11 03 E2 F6 19 14 00"), &mut out);
        g.received(&hex("FF 03 00 02 04 95 09 04 00 01"), &mut out);
        (g, out)
    }

    const FW_3_37_3: &str = "FF 03 00 06 04 95 13 01 00 03 00 25 00 03";

    #[test]
    fn models_and_firmware() {
        assert_eq!(Model::of("MOMENTUM 4"), Some(Model::Momentum4));
        assert_eq!(Model::of("Momentum 4 Wireless"), Some(Model::Momentum4));
        assert_eq!(Model::of("ACCENTUM Wireless"), Some(Model::Accentum));
        assert_eq!(Model::of("ACCENTUM Plus"), Some(Model::Accentum));
        assert_eq!(Model::of("ACCENTUM True Wireless"), Some(Model::AccentumTw));
        assert_eq!(Model::of("MOMENTUM True Wireless 4"), Some(Model::Mtw4));
        assert_eq!(Model::of("MTW3"), Some(Model::Mtw3));
        assert_eq!(Model::of("MOMENTUM Sport"), Some(Model::MomentumSport));
        assert_eq!(Model::of("HDB 630"), None);
        assert!(has_eq([3, 18, 0], Some(Model::Momentum4)));
        assert!(!has_eq([3, 17, 9], Some(Model::Momentum4)));
        assert!(has_eq([3, 16, 4], Some(Model::Accentum)));
        assert!(!has_eq([5, 0, 25], Some(Model::AccentumTw)));
        assert!(!has_eq([9, 0, 0], Some(Model::Mtw3)));
        assert!(has_eq([3, 18, 0], None));
        assert!(!has_eq([3, 16, 4], None));
        assert_eq!(Model::MomentumSport.presets()[0], NATURAL);
        assert_eq!(Model::MomentumSport.presets()[1..], *TRUE_WIRELESS_PRESETS);
    }

    #[test]
    fn equalizer_read_on_momentum_4() {
        let (mut g, mut out) = started();
        g.sent.clear();
        g.received(&hex(FW_3_37_3), &mut out);
        // The model first
        assert!(g.sent.is_empty());
        g.received(&model("MOMENTUM 4"), &mut out);
        assert_eq!(
            g.sent,
            [
                hex("FF 03 00 01 04 95 00 07 04"),
                hex("FF 03 00 01 04 95 00 07 08"),
                hex("FF 03 00 00 04 95 10 00"),
                hex("FF 03 00 01 04 95 10 03 00"),
                hex("FF 03 00 00 04 95 08 04"),
            ]
        );
        assert_eq!(out.status.eq, None);
        g.received(&hex("FF 03 00 05 04 95 11 00 05 C4 3C 00 00"), &mut out);
        g.received(&hex("FF 03 00 05 04 95 11 03 E2 F6 19 14 00"), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.gains, [-30, -10, 25, 20, 0]);
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [63, 250, 1000, 4000, 8000]);
        assert_eq!(eq.bands[0], EqBand { hz: 63, min: -60, max: 60, step: 1 });
        // The sound mode not known yet: no Neutral
        assert_eq!(eq.presets, ["Rock", "Pop", "Dance", "Hip-Hop", "Classical", "Movie", "Jazz"]);
        assert_eq!(eq.preset, None);
        g.received(&hex("FF 03 00 02 04 95 09 04 00 01"), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets[0], "Neutral");
        assert_eq!(eq.presets.len(), 8);
        assert_eq!(eq.preset, None);
        // Jazz's curve
        g.received(&hex("FF 03 00 05 04 95 10 82 E0 00 16 16 00"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(7));
        // Neutral: the sound mode, whatever the bands
        g.received(&hex("FF 03 00 02 04 95 08 84 00 00"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
    }

    #[test]
    fn accentum_presets_and_labels() {
        let (_, out) = with_eq("FF 03 00 06 04 95 13 01 00 03 00 22 00 00", "ACCENTUM Plus");
        let eq = out.status.eq.unwrap();
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [50, 250, 800, 3000, 8000]);
        assert_eq!(eq.presets.len(), 8);
    }

    #[test]
    fn equalizer_written() {
        let (mut g, mut out) = with_eq(FW_3_37_3, "MOMENTUM 4");
        // Band 4 to +1 dB: one frame, the sound mode already the user one
        g.sent.clear();
        g.set_eq_gains(&[-30, -10, 25, 20, 10], &mut out);
        assert_eq!(
            g.sent,
            [hex("FF 03 00 02 04 95 10 01 04 0A"), hex("FF 03 00 01 04 95 10 03 00"), hex("FF 03 00 00 04 95 08 04")]
        );
        g.received(&hex("FF 03 00 00 04 95 11 01"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-30, -10, 25, 20, 0]);
        g.received(&hex("FF 03 00 05 04 95 10 82 E2 F6 19 14 0A"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-30, -10, 25, 20, 10]);
        assert!(g.eq_asked.is_none());
        // Neutral
        g.sent.clear();
        g.set_eq_preset(0, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 02 04 95 08 03 00 00"));
        g.received(&hex("FF 03 00 00 04 95 09 03 FF 03 00 02 04 95 09 04 00 00"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        assert!(g.eq_asked.is_none());
        // Rock: the bands that differ, then the user equalizer's sound mode
        g.sent.clear();
        g.set_eq_preset(1, &mut out);
        assert_eq!(
            g.sent[..5],
            [
                hex("FF 03 00 02 04 95 10 01 00 00"),
                hex("FF 03 00 02 04 95 10 01 01 14"),
                hex("FF 03 00 02 04 95 10 01 03 0F"),
                hex("FF 03 00 02 04 95 10 01 04 EC"),
                hex("FF 03 00 02 04 95 08 03 00 01"),
            ]
        );
        // The bands alone do not confirm it
        g.received(&hex("FF 03 00 05 04 95 10 82 00 14 19 0F EC"), &mut out);
        assert!(g.eq_asked.is_some());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(0));
        g.received(&hex("FF 03 00 02 04 95 08 84 00 01"), &mut out);
        assert!(g.eq_asked.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        // Not an offered preset; gains of another length
        let n = g.sent.len();
        g.set_eq_preset(8, &mut out);
        g.set_eq_gains(&[0, 0, 0], &mut out);
        assert_eq!(g.sent.len(), n);
    }

    #[test]
    fn equalizer_written_from_flat() {
        let (mut g, mut out) = started();
        g.received(&hex(FW_3_37_3), &mut out);
        g.received(&model("MOMENTUM 4"), &mut out);
        g.received(&hex("FF 03 00 05 04 95 11 00 05 C4 3C 00 00 FF 03 00 05 04 95 11 03 00 00 00 00 00"), &mut out);
        g.received(&hex("FF 03 00 02 04 95 09 04 00 01"), &mut out);
        g.sent.clear();
        g.set_eq_gains(&[-30, -10, 25, 20, 0], &mut out);
        assert_eq!(
            g.sent[..4],
            [
                hex("FF 03 00 02 04 95 10 01 00 E2"),
                hex("FF 03 00 02 04 95 10 01 01 F6"),
                hex("FF 03 00 02 04 95 10 01 02 19"),
                hex("FF 03 00 02 04 95 10 01 03 14"),
            ]
        );
        assert_eq!(g.sent.len(), 6);
        g.received(&hex("FF 03 00 05 04 95 11 03 E2 F6 19 14 00"), &mut out);
        assert!(g.eq_asked.is_none());
    }

    #[test]
    fn unconfirmed_equalizer_write_read_back_once() {
        let (mut g, mut out) = with_eq(FW_3_37_3, "MOMENTUM 4");
        g.sent.clear();
        g.set_eq_gains(&[0, -10, 25, 20, 0], &mut out);
        assert_eq!(g.sent.len(), 3);
        let t = Instant::now() + CONFIRM_WAIT;
        g.timer(t, &mut out);
        assert_eq!(g.sent[3..], [hex("FF 03 00 01 04 95 10 03 00"), hex("FF 03 00 00 04 95 08 04")]);
        g.timer(t + CONFIRM_WAIT, &mut out);
        assert!(g.eq_asked.is_none());
        assert_eq!(g.sent.len(), 5);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-30, -10, 25, 20, 0]);
    }

    #[test]
    fn refused_equalizer_writes() {
        // A sound mode write refused: Neutral no longer offered
        let (mut g, mut out) = with_eq(FW_3_37_3, "MOMENTUM 4");
        g.set_eq_preset(0, &mut out);
        g.received(&hex("FF 03 00 01 04 95 09 83 05"), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.presets[0], "Rock");
        // A band write refused: no equalizer any more
        g.set_eq_gains(&[0, 0, 0, 0, 0], &mut out);
        g.received(&hex("FF 03 00 01 04 95 11 81 05"), &mut out);
        assert_eq!(out.status.eq, None);
        assert!(g.eq_asked.is_none());
        g.received(&hex("FF 03 00 05 04 95 11 03 E2 F6 19 14 00"), &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn no_equalizer_on_older_firmware() {
        let (mut g, mut out) = started();
        g.sent.clear();
        // Momentum 4 firmware 3.17.0
        g.received(&hex("FF 03 00 06 04 95 13 01 00 03 00 11 00 00"), &mut out);
        g.received(&model("MOMENTUM 4"), &mut out);
        assert!(g.sent.is_empty());
        // Answers of another generation's commands show nothing
        g.received(&hex("FF 03 00 05 04 95 11 00 05 C4 3C 00 00 FF 03 00 05 04 95 11 03 E2 F6 19 14 00"), &mut out);
        assert_eq!(out.status.eq, None);
        g.set_eq_gains(&[0, 0, 0, 0, 0], &mut out);
        assert!(g.sent.is_empty());
    }

    #[test]
    fn a_model_not_recognised() {
        // Custom bands without presets or frequencies
        let (_, out) = with_eq(FW_3_37_3, "HDB 630");
        let eq = out.status.eq.unwrap();
        assert!(eq.presets.is_empty());
        assert!(eq.bands.iter().all(|b| b.hz == 0));
        // The model never answers: read at the timeout
        let (mut g, mut out) = started();
        g.received(&hex(FW_3_37_3), &mut out);
        g.sent.clear();
        g.timer(Instant::now() + PROBE_WAIT, &mut out);
        assert_eq!(g.sent.len(), 5);
        // Configs of another shape: no equalizer
        for config in ["FF 03 00 04 04 95 11 00 03 C4 3C 00", "FF 03 00 05 04 95 11 00 00 C4 3C 00 00"] {
            let (mut g, mut out) = started();
            g.received(&hex(FW_3_37_3), &mut out);
            g.timer(Instant::now() + PROBE_WAIT, &mut out);
            g.received(&hex(config), &mut out);
            g.received(&hex("FF 03 00 03 04 95 11 03 00 00 00"), &mut out);
            assert_eq!(out.status.eq, None, "{config}");
        }
    }

    #[test]
    fn watched_equalizer() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        let name = model("MOMENTUM 4");
        watch(&mut g, &mut out, &[(false, "FF 03 00 00 04 95 12 01"), (true, FW_3_37_3)]);
        g.observe(&name, true, &mut out);
        watch(
            &mut g,
            &mut out,
            &[(true, "FF 03 00 05 04 95 11 00 05 C4 3C 00 00 FF 03 00 05"), (true, "04 95 11 03 E2 F6 19 14 00")],
        );
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-30, -10, 25, 20, 0]);
        // The app's write proves nothing; the notification does
        watch(&mut g, &mut out, &[(false, "FF 03 00 02 04 95 10 01 04 0A")]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-30, -10, 25, 20, 0]);
        watch(&mut g, &mut out, &[(true, "FF 03 00 05 04 95 10 82 E2 F6 19 14 0A")]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-30, -10, 25, 20, 10]);
        assert!(g.sent.is_empty());
    }

    #[test]
    fn model_strings_the_headphones_report() {
        assert_eq!(Model::of("M4AEBT Black"), Some(Model::Momentum4));
        assert_eq!(Model::of("M5AEBT Denim"), Some(Model::Momentum5));
        assert_eq!(Model::of("ACAEBT"), Some(Model::Accentum));
        assert_eq!(Model::of("ACPAEBT"), Some(Model::Accentum));
        assert_eq!(Model::of("ATW1"), Some(Model::AccentumTw));
        assert_eq!(Model::of("MTW4"), Some(Model::Mtw4));
        assert_eq!(Model::of("MTW3"), Some(Model::Mtw3));
        assert_eq!(Model::of("MSPORT1"), Some(Model::MomentumSport));
        // The Momentum 4's model string, as the headphones send it: its
        // presets and labels
        let (_, out) = with_eq(FW_3_37_3, "M4AEBT Black");
        let eq = out.status.eq.unwrap();
        assert_eq!(eq.presets.len(), 8);
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [63, 250, 1000, 4000, 8000]);
        assert_eq!(packet(MODEL_GET, &[]), hex("FF 03 00 00 04 95 12 06"));
        assert_eq!(model("M4AEBT Black"), hex("FF 03 00 0D 04 95 13 06 4D 34 41 45 42 54 20 42 6C 61 63 6B 00"));
    }

    /// Firmware 6.21.5
    const FW_6_21_5: &str = "FF 03 00 06 04 95 13 01 00 06 00 15 00 05";

    #[test]
    fn eight_bands_on_momentum_5() {
        let (mut g, mut out) = started();
        g.received(&hex(FW_6_21_5), &mut out);
        g.received(&model("M5AEBT Denim"), &mut out);
        g.received(&hex("FF 03 00 05 04 95 11 00 08 C4 3C 00 00"), &mut out);
        assert_eq!(out.status.eq, None);
        g.received(&hex("FF 03 00 08 04 95 11 03 00 0A 00 00 00 00 F6 00"), &mut out);
        g.received(&hex("FF 03 00 02 04 95 09 04 00 01"), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.bands.len(), 8);
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), [90, 325, 1500, 2500, 4500, 8000, 13000, 16000]);
        assert_eq!(eq.gains, [0, 10, 0, 0, 0, 0, -10, 0]);
        // No preset curves of eight bands: Neutral alone
        assert_eq!(eq.presets, ["Neutral"]);
        // A band written, confirmed by the notification of all eight
        g.sent.clear();
        g.set_eq_gains(&[0, 10, 0, 0, 0, 0, -10, 30], &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 02 04 95 10 01 07 1E"));
        g.received(&hex("FF 03 00 00 04 95 11 01 FF 03 00 08 04 95 10 82 00 0A 00 00 00 00 F6 1E"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains[7], 30);
        assert!(g.eq_asked.is_none());
        // Five gains for eight bands: nothing
        let n = g.sent.len();
        g.set_eq_gains(&[0; 5], &mut out);
        assert_eq!(g.sent.len(), n);
        // Eight bands of a model not known: no frequencies, no curves
        let (mut g, mut out) = started();
        g.received(&hex(FW_6_21_5), &mut out);
        g.received(&model("XYZ"), &mut out);
        g.received(
            &hex("FF 03 00 05 04 95 11 00 08 C4 3C 00 00 FF 03 00 08 04 95 11 03 00 00 00 00 00 00 00 00"),
            &mut out,
        );
        let eq = out.status.eq.unwrap();
        assert!(eq.bands.iter().all(|b| b.hz == 0) && eq.presets.is_empty());
        // A gains answer of another count: not shown
        let (mut g, mut out) = started();
        g.received(&hex(FW_6_21_5), &mut out);
        g.received(&model("M5AEBT Denim"), &mut out);
        g.received(&hex("FF 03 00 05 04 95 11 00 08 C4 3C 00 00 FF 03 00 05 04 95 11 03 00 00 00 00 00"), &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn battery_of_headphones_and_earbuds() {
        let parts = |out: &Out| [out.status.left, out.status.right, out.status.case].map(|b| b.map(|b| b.percent));
        // Headphones: one level for both sides
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 01 04 95 07 03 2A"), &mut out);
        assert_eq!(parts(&out), [Some(42), Some(42), None]);
        g.received(&hex("FF 03 00 01 04 95 06 83 FF"), &mut out);
        assert_eq!(parts(&out), [None, None, None]);
        // Earbuds: left, right, case
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 03 04 95 07 03 50 4B 64"), &mut out);
        assert_eq!(parts(&out), [Some(80), Some(75), Some(100)]);
        // A notification: a bud or the case not reporting (0 or FF)
        g.received(&hex("FF 03 00 03 04 95 06 83 00 4B FF"), &mut out);
        assert_eq!(parts(&out), [None, Some(75), None]);
        // Without the case's byte
        g.received(&hex("FF 03 00 02 04 95 07 03 46 47"), &mut out);
        assert_eq!(parts(&out), [Some(70), Some(71), None]);
        // Malformed: empty, too long, cut short; nothing changes
        for bad in ["FF 03 00 00 04 95 07 03", "FF 03 00 04 04 95 07 03 01 02 03 04", "FF 03 00 03 04 95 07 03 10"] {
            g.received(&hex(bad), &mut out);
            assert_eq!(parts(&out), [Some(70), Some(71), None], "{bad}");
        }
        // An error to the read: nothing
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 01 04 95 07 83 01"), &mut out);
        assert_eq!(parts(&out), [None, None, None]);
    }

    /// The Momentum 5's answer to Qualcomm's feature list: features 0D,
    /// 0C, 06, 04, 07 and 00
    const FEATURES_WITH_MULTIPOINT: &str = "FF 03 00 0D 00 1D 01 01 00 0D 01 0C 01 06 02 04 02 07 01 00 05";

    #[test]
    fn multipoint_switch() {
        let (mut g, mut out) = started();
        g.sent.clear();
        g.received(&hex(FEATURES_WITH_MULTIPOINT), &mut out);
        // Its notifications asked for under Qualcomm's vendor id
        assert_eq!(g.sent, [hex("FF 03 00 01 00 1D 00 07 07")]);
        assert_eq!(out.status.multipoint, None);
        g.received(&hex("FF 03 00 00 00 1D 01 07"), &mut out);
        // Two connections allowed: on
        g.received(&hex("FF 03 00 01 04 95 15 09 02"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // Off: the write, then the notification shows it
        g.sent.clear();
        g.set_multipoint(false, &mut out);
        assert_eq!(g.sent, [hex("FF 03 00 01 00 1D 0E 00 00")]);
        g.received(&hex("FF 03 00 00 00 1D 0F 00"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(g.multipoint.asked.is_some());
        g.received(&hex("FF 03 00 01 00 1D 0E 80 00"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(g.multipoint.asked.is_none());
        // Off again: nothing to send
        g.sent.clear();
        g.set_multipoint(false, &mut out);
        assert!(g.sent.is_empty());
        // On, not confirmed: the connections read back once, then given up
        g.set_multipoint(true, &mut out);
        assert_eq!(g.sent, [hex("FF 03 00 01 00 1D 0E 00 01")]);
        let t = Instant::now() + CONFIRM_WAIT;
        g.timer(t, &mut out);
        assert_eq!(g.sent[1..], [hex("FF 03 00 00 04 95 14 09")]);
        g.received(&hex("FF 03 00 01 04 95 15 09 02"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(g.multipoint.asked.is_none());
        // The headphones' own change, notified
        g.received(&hex("FF 03 00 01 00 1D 0E 80 00"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        // A notification of another size or value changes nothing
        g.received(&hex("FF 03 00 02 00 1D 0E 80 01 01 FF 03 00 01 00 1D 0E 80 05"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
    }

    #[test]
    fn multipoint_refused_or_not_offered() {
        // Refused: no longer offered
        let (mut g, mut out) = started();
        g.received(&hex(FEATURES_WITH_MULTIPOINT), &mut out);
        g.received(&hex("FF 03 00 01 04 95 15 09 01"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        g.set_multipoint(true, &mut out);
        g.received(&hex("FF 03 00 01 00 1D 0F 80 01"), &mut out);
        assert_eq!(out.status.multipoint, None);
        g.received(&hex("FF 03 00 01 04 95 15 09 02"), &mut out);
        assert_eq!(out.status.multipoint, None);
        g.sent.clear();
        g.set_multipoint(true, &mut out);
        assert!(g.sent.is_empty());
        // Without Qualcomm's feature 7 (as a Momentum 4 may answer), with the
        // feature list refused, cut short or never answered: not offered,
        // and nothing more sent under Qualcomm's vendor id
        for features in [
            Some("FF 03 00 05 00 1D 01 01 00 0D 01 0C 01"),
            Some("FF 03 00 01 00 1D 01 81 01"),
            Some("FF 03 00 00 00 1D 01 01"),
            Some("FF 03 00 02 00 1D 01 01 00 07"),
            None,
        ] {
            let (mut g, mut out) = started();
            g.sent.clear();
            if let Some(f) = features {
                g.received(&hex(f), &mut out);
            }
            g.received(&hex("FF 03 00 01 04 95 15 09 02"), &mut out);
            g.timer(Instant::now() + PROBE_WAIT, &mut out);
            assert_eq!(out.status.multipoint, None, "{features:?}");
            g.set_multipoint(false, &mut out);
            assert!(!g.sent.iter().any(|p| p[4..6] == QUALCOMM.to_be_bytes()), "{features:?}");
        }
        // The connections read refused or of another value: not known
        let (mut g, mut out) = started();
        g.received(&hex(FEATURES_WITH_MULTIPOINT), &mut out);
        g.received(&hex("FF 03 00 01 04 95 15 89 01 FF 03 00 01 04 95 15 09 03"), &mut out);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn watched_multipoint() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        watch(&mut g, &mut out, &[(false, "FF 03 00 00 00 1D 00 01"), (true, FEATURES_WITH_MULTIPOINT)]);
        watch(&mut g, &mut out, &[(false, "FF 03 00 00 04 95 14 09"), (true, "FF 03 00 01 04 95 15 09 02")]);
        assert_eq!(out.status.multipoint, Some(true));
        // The app's write proves nothing; the notification does
        watch(&mut g, &mut out, &[(false, "FF 03 00 01 00 1D 0E 00 00")]);
        assert_eq!(out.status.multipoint, Some(true));
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 00 1D 0E 80 00")]);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(g.sent.is_empty());
    }

    /// Commands that turn headphones off, take them offline, restart or
    /// reset them, change or drop their links, update firmware or ring them:
    /// (vendor, command)
    const NEVER_SENT: &[(u16, u16)] = &[
        (VENDOR, 0x0605),
        (VENDOR, 0x0607),
        (VENDOR, 0x0613),
        (VENDOR, 0x0685),
        (VENDOR, 0x060F),
        (VENDOR, 0x0040),
        (VENDOR, 0x0200),
        (VENDOR, 0x0201),
        (VENDOR, 0x0630),
        (VENDOR, 0x0631),
        (VENDOR, 0x0632),
        (VENDOR, 0x0633),
        (VENDOR, 0x0634),
        (VENDOR, 0x1402),
        (VENDOR, 0x1403),
        (VENDOR, 0x1405),
        (VENDOR, 0x1406),
        (VENDOR, 0x140F),
        (VENDOR, 0x1410),
        (VENDOR, 0x0405),
        (VENDOR, 0x0407),
        (VENDOR, 0x2C02),
        (VENDOR, 0x2801),
        (QUALCOMM, 0x000D),
        (QUALCOMM, 0x0009),
        (QUALCOMM, 0x000A),
        (QUALCOMM, 0x0601),
        (QUALCOMM, 0x0803),
        (QUALCOMM, 0x0804),
        (QUALCOMM, 0x0C00),
        (QUALCOMM, 0x0C01),
        (QUALCOMM, 0x0C02),
        (QUALCOMM, 0x0C03),
    ];

    #[test]
    fn never_sends_what_turns_off_resets_or_drops_links() {
        // Every feature offered and used: noise modes, the equalizer's
        // presets and bands, multipoint both ways, the timers' reads
        let (mut g, mut out) = with_eq(FW_3_37_3, "M4AEBT Black");
        g.received(&hex(FEATURES_WITH_MULTIPOINT), &mut out);
        g.received(&hex("FF 03 00 01 04 95 15 09 02"), &mut out);
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00"), &mut out);
        g.received(&hex("FF 03 00 06 04 95 1B 01 01 02 02 00 03 01"), &mut out);
        let mut t = Instant::now();
        for mode in [NoiseMode::Off, NoiseMode::Transparency, NoiseMode::NoiseCancellation, NoiseMode::Adaptive] {
            g.set_noise(mode, &mut out);
            t += CONFIRM_WAIT * 2;
            g.timer(t, &mut out);
        }
        for preset in 0..8 {
            g.set_eq_preset(preset, &mut out);
        }
        g.set_eq_gains(&[60, -60, 0, 10, -10], &mut out);
        g.set_multipoint(false, &mut out);
        g.received(&hex("FF 03 00 01 00 1D 0E 80 00"), &mut out);
        g.set_multipoint(true, &mut out);
        for _ in 0..4 {
            t += CONFIRM_WAIT * 2;
            g.timer(t, &mut out);
        }
        assert!(g.sent.len() > 30);
        let mut words = Vec::new();
        for p in &g.sent {
            let got = Packets::default().feed(p);
            assert_eq!(got.len(), 1, "{p:02X?}");
            let (vendor, word) = (got[0].vendor, got[0].word);
            assert!(!NEVER_SENT.contains(&(vendor, word)), "{vendor:04X}:{word:04X}");
            assert!(vendor == VENDOR || vendor == QUALCOMM);
            words.push((vendor, word, got[0].payload.clone()));
        }
        // Under Qualcomm's vendor id: the feature list, the notification
        // request of multipoint, and its switch alone
        for (vendor, word, payload) in words.iter().filter(|w| w.0 == QUALCOMM) {
            match *word {
                Q_FEATURES_GET => assert!(payload.is_empty()),
                Q_REGISTER => assert_eq!(*payload, [Q_MULTIPOINT_FEATURE]),
                MULTIPOINT_SET => assert!(payload == &[0] || payload == &[1]),
                w => panic!("{vendor:04X}:{w:04X} sent"),
            }
        }
        // Commands only (type 0), never a notification's or an answer's word
        assert!(words.iter().all(|w| (w.1 >> 7) & 0x03 == 0));
    }
}

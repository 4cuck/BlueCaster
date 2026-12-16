//! Galaxy Buds: noise control, the equalizer and each bud's battery, over
//! the earbuds' own control service ([`super::control`]). Samsung's codec lives in the codec
//! crate; nothing here touches it.
//!
//! Buds2 and later list a control service of Samsung's own; the Buds Live and
//! Buds Pro use the common serial port service. A frame is `FD | header
//! (2 bytes, little endian: size in bits 0-9, 0x2000 a fragment) | message id
//! | payload | CRC-16/XMODEM of id and payload (low byte first) | DD`; the
//! size counts the id, the payload and the CRC. The first Galaxy Buds use
//! another framing and are left out, as are fragments.
//!
//! Nothing is sent when the channel opens: the earbuds report their state by
//! themselves. 0x60 carries the batteries, 0x61 the batteries, the listening
//! mode (payload byte 12) and the model number (bytes 14-15, little endian),
//! 0x77 a listening mode changed on the earbuds. The modes offered follow the
//! model number in 0x61, never the earbuds' name:
//!
//! - Buds Live: off and noise cancelling, written with 0x98 (0 off, 1 on);
//! - Buds Pro, Buds2, Buds2 Pro, Buds FE: off, noise cancelling and ambient
//!   sound, written with 0x78 (0 off, 1 noise cancelling, 2 ambient sound);
//! - Buds3, Buds3 Pro, Buds4, Buds4 Pro: also adaptive (3).
//!
//! A model number not known yet, from the Buds Pro on, gets off, noise
//! cancelling and ambient sound: the extended status keeps its first 22
//! bytes the same on all those models. Other models (the first Galaxy Buds,
//! Buds+, Buds Core, Buds3 FE, older numbers not known) get no noise
//! control. A write is confirmed by the earbuds' acknowledgement (0x42: the
//! id and the value now in force), by 0x77 or by 0x61. An acknowledgement
//! with another value leaves the write not confirmed; a refusal (0x51 with
//! a result other than 0) drops the mode asked for only when it comes a
//! second time. A mode value not known leaves the mode in force unset, the
//! modes still offered.
//!
//! The equalizer preset in force is payload byte 9 of 0x61; 0x86 chooses
//! one of the six presets (0 Normal to 5 Treble boost), confirmed like a
//! listening mode. The Buds4 Pro also take a custom table of nine bands
//! (-10 to +10 dB): 0x89 writes it, and it only applies while preset 7 is in
//! force, so 0x86 7 follows it. The earbuds keep that table only until a
//! listening mode change (and not across a restart), so it is written again
//! after each change. Its read-back is not used: it is not reliable, so the
//! gains are known only once written here. Other models get the presets
//! alone; multipoint is not offered (Galaxy Buds have no switch for it).
//!
//! While another app controls the earbuds, its traffic is only watched: the
//! mode and preset shown come from the earbuds' reports (0x61, 0x77, the
//! 0x42 acknowledgement), or from the app's write once the earbuds answer it
//! with success (0x51), the custom gains from the app's table once the
//! earbuds confirm preset 7, and the model from their 0x61.
//!
//! Only the listening mode and the equalizer are ever written. Not tried
//! with real earbuds yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// Samsung's control service of the Buds2 and later
pub const SERVICE: &str = "2e73a4ad-332d-41fc-90e2-16bef06523f2";
/// Listed by the Buds2 and later; its last digits are the model number
pub const MODEL_SERVICES: &str = "d908aab5-7a90-4cbe-8641-86a553db*";
/// The serial port service: the control service of the Buds Live and Pro
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 2] = [Place::Service(SERVICE), Place::Service(SERIAL_PORT)];

/// The noise control of [`super::Vendor::control`]
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(Buds::default())
}

const SOM: u8 = 0xFD;
const EOM: u8 = 0xDD;
const SIZE_MASK: u16 = 0x03FF;
const FRAGMENT: u16 = 0x2000;

const MSG_ACK: u8 = 0x42;
const MSG_RESULT: u8 = 0x51;
const MSG_STATUS: u8 = 0x60;
const MSG_EXTENDED_STATUS: u8 = 0x61;
const MSG_NOISE_CHANGED: u8 = 0x77;
const MSG_NOISE: u8 = 0x78;
const MSG_ANC: u8 = 0x98;
const MSG_EQ: u8 = 0x86;
const MSG_CUSTOM_EQ: u8 = 0x89;

/// The presets of 0x86, by value, as Samsung's app names them
const EQ_PRESETS: [&str; 6] = ["Normal", "Bass boost", "Soft", "Dynamic", "Clear", "Treble boost"];
/// The preset that plays the custom table
const EQ_CUSTOM: u8 = 7;
/// The custom table's bands, low to high, -10 to +10 dB in 1 dB steps
const EQ_HZ: [u32; 9] = [63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const EQ_BANDS: usize = EQ_HZ.len();

/// How long the earbuds have to confirm a listening mode
const CONFIRM_WAIT: Duration = Duration::from_secs(3);

fn crc16(data: &[u8]) -> u16 {
    let mut crc = 0u16;
    for &b in data {
        crc ^= u16::from(b) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 { (crc << 1) ^ 0x1021 } else { crc << 1 };
        }
    }
    crc
}

fn frame(id: u8, payload: &[u8]) -> Vec<u8> {
    let size = (1 + payload.len() + 2) as u16;
    let mut f = vec![SOM];
    f.extend(size.to_le_bytes());
    f.push(id);
    f.extend(payload);
    let crc = crc16(&f[3..]);
    f.extend(crc.to_le_bytes());
    f.push(EOM);
    f
}

/// The write of a listening mode
fn noise_frame(f: Family, mode: NoiseMode) -> Vec<u8> {
    frame(f.message(), &[f.value(mode)])
}

/// The write of the custom table, gains in dB, low band first
fn custom_eq_frame(gains: &[i8; EQ_BANDS]) -> Vec<u8> {
    let mut p = vec![EQ_BANDS as u8];
    p.extend(gains.iter().map(|&g| g as u8));
    frame(MSG_CUSTOM_EQ, &p)
}

/// Models whose custom table was seen to work: the Buds4 Pro
fn has_custom_eq(model: u16) -> bool {
    (0x0167..=0x0169).contains(&model)
}

/// Whole frames from `buf` as (id, payload), the rest kept for more bytes.
/// What does not frame (start, size, end or CRC wrong) is skipped up to the
/// next start byte; fragments are dropped.
fn frames(buf: &mut Vec<u8>) -> Vec<(u8, Vec<u8>)> {
    let mut got = Vec::new();
    loop {
        match buf.iter().position(|&b| b == SOM) {
            Some(i) => drop(buf.drain(..i)),
            None => {
                buf.clear();
                break;
            }
        }
        if buf.len() < 3 {
            break;
        }
        let header = u16::from_le_bytes([buf[1], buf[2]]);
        let size = usize::from(header & SIZE_MASK);
        if size < 3 {
            buf.remove(0);
            continue;
        }
        let total = size + 4;
        if buf.len() < total {
            break;
        }
        let body = &buf[3..3 + size - 2];
        let crc = u16::from_le_bytes([buf[1 + size], buf[2 + size]]);
        if buf[total - 1] != EOM || crc16(body) != crc {
            buf.remove(0);
            continue;
        }
        if header & FRAGMENT == 0 {
            got.push((body[0], body[1..].to_vec()));
        }
        buf.drain(..total);
    }
    got
}

/// Models with noise control, by their noise control
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Family {
    /// Buds Live: noise cancelling on or off
    Live,
    /// Buds Pro: off, noise cancelling, ambient sound
    Pro,
    /// Buds2, Buds2 Pro, Buds FE: as the Pro, and they report charging
    Later,
    /// Buds3, Buds3 Pro, Buds4, Buds4 Pro: adaptive too
    Adaptive,
}

/// Model numbers from the Buds Pro on, whose extended status keeps the same
/// bytes up to [`LATER_LENGTH`]: a number in it not known yet is taken for
/// the common noise control of those models ([`Family::of_later`])
const LATER_MODELS: std::ops::RangeInclusive<u16> = 0x012A..=0x01FF;
/// The payload bytes of an extended status that hold what is read here
const LATER_LENGTH: usize = 22;
/// Known models left out of noise control (first Galaxy Buds, Buds+, Buds
/// Core, Buds3 FE): never taken for the common family
const LEFT_OUT: [std::ops::RangeInclusive<u16>; 5] =
    [0x0101..=0x0101, 0x3800..=0x3800, 0x0102..=0x010A, 0x0142..=0x0143, 0x015B..=0x015C];

impl Family {
    fn of(model: u16) -> Option<Family> {
        match model {
            0x0116..=0x011C => Some(Family::Live),
            0x012A..=0x012D => Some(Family::Pro),
            // Buds2, Buds2 Pro, Buds FE
            0x0139..=0x0141 | 0x3801 | 0x0145..=0x0148 | 0x014A..=0x014B => Some(Family::Later),
            // Buds3, Buds3 Pro, Buds4, Buds4 Pro
            0x014D..=0x014E | 0x0154..=0x0155 | 0x0163..=0x0164 | 0x0167..=0x0169 => Some(Family::Adaptive),
            _ => None,
        }
    }

    /// A model number not known yet, from the Buds Pro on, in an extended
    /// status long enough: off, noise cancelling and ambient sound, which
    /// all those models have (adaptive is not offered; reported, it leaves
    /// the mode unset)
    fn of_later(model: u16, length: usize) -> Option<Family> {
        let known = Family::of(model).is_some() || LEFT_OUT.iter().any(|r| r.contains(&model));
        (!known && LATER_MODELS.contains(&model) && length >= LATER_LENGTH).then_some(Family::Later)
    }

    fn modes(self) -> &'static [NoiseMode] {
        use NoiseMode::*;
        match self {
            Family::Live => &[Off, NoiseCancellation],
            Family::Pro | Family::Later => &[Off, NoiseCancellation, Transparency],
            Family::Adaptive => &[Off, NoiseCancellation, Transparency, Adaptive],
        }
    }

    /// The message that writes the mode
    fn message(self) -> u8 {
        if self == Family::Live { MSG_ANC } else { MSG_NOISE }
    }

    fn value(self, mode: NoiseMode) -> u8 {
        match mode {
            NoiseMode::Off => 0,
            NoiseMode::NoiseCancellation => 1,
            NoiseMode::Transparency => 2,
            NoiseMode::Adaptive => 3,
        }
    }

    fn mode(self, value: u8) -> Option<NoiseMode> {
        let mode = match value {
            0 => NoiseMode::Off,
            1 => NoiseMode::NoiseCancellation,
            2 => NoiseMode::Transparency,
            3 => NoiseMode::Adaptive,
            _ => return None,
        };
        self.modes().contains(&mode).then_some(mode)
    }

    /// Whether the short status carries charging bits
    fn charging_bits(self) -> bool {
        matches!(self, Family::Later | Family::Adaptive)
    }
}

/// A battery percent; 0 and 101 mean unknown or absent
fn battery(percent: u8, charging: bool) -> Option<BudBattery> {
    (1..=100).contains(&percent).then_some(BudBattery { percent, charging })
}

/// A mode asked for and not confirmed yet
#[derive(Debug, Clone, Copy)]
struct Asked {
    mode: NoiseMode,
    until: Instant,
}

/// An equalizer preset asked for and not confirmed yet; for the custom
/// preset, the table written with it
#[derive(Debug, Clone, Copy)]
struct EqAsked {
    preset: u8,
    gains: Option<[i8; EQ_BANDS]>,
    until: Instant,
}

#[derive(Default)]
struct Buds {
    buf: Vec<u8>,
    family: Option<Family>,
    /// The model takes a custom equalizer table
    custom_eq: bool,
    /// The equalizer preset in force (0x86 value)
    eq_preset: Option<u8>,
    /// The custom table the earbuds hold, as written here (or by the
    /// watched app)
    custom: Option<[i8; EQ_BANDS]>,
    eq_asked: Option<EqAsked>,
    /// An unknown model was logged
    unknown_logged: bool,
    /// Modes the earbuds turned down twice: no longer offered
    refused: Vec<NoiseMode>,
    /// Modes the earbuds turned down once
    refused_once: Vec<NoiseMode>,
    /// A listening mode value not of ours was logged
    odd_logged: bool,
    asked: Option<Asked>,
    /// Frames that did not parse as expected
    skipped: u32,
    /// Another app's channel is watched: nothing offered
    watching: bool,
    /// Bytes from the other app to the earbuds, not framed yet
    app_buf: Vec<u8>,
    /// The other app's last listening mode write (message, value), until
    /// the earbuds answer it
    app_wrote: Option<(u8, u8)>,
    /// The other app's last preset write, until the earbuds answer it
    app_eq: Option<u8>,
    /// The other app's last custom table, until the earbuds confirm
    /// preset 7
    app_custom: Option<[i8; EQ_BANDS]>,
}

impl Buds {
    fn offer(&self, out: &mut Out) {
        if self.watching {
            return;
        }
        out.status.noise_modes = match self.family {
            Some(f) => f.modes().iter().copied().filter(|m| !self.refused.contains(m)).collect(),
            None => Vec::new(),
        };
    }

    /// A mode the earbuds report in force
    fn in_force(&mut self, mode: NoiseMode, out: &mut Out) {
        let changed = out.status.noise.is_some_and(|m| m != mode);
        // Reported in force: they have it after all
        self.refused_once.retain(|&m| m != mode);
        if self.refused.contains(&mode) {
            self.refused.retain(|&m| m != mode);
            self.offer(out);
        }
        if self.asked.is_some_and(|a| a.mode == mode) {
            self.asked = None;
        }
        out.status.noise = Some(mode);
        if changed {
            self.resend_custom(out);
        }
    }

    /// The custom table again after a listening mode change, which clears
    /// it on the earbuds; 0x86 7 after it, as for the first write
    fn resend_custom(&mut self, out: &mut Out) {
        if self.watching || self.eq_asked.is_some() || self.eq_preset != Some(EQ_CUSTOM) {
            return;
        }
        if let Some(gains) = self.custom {
            tracing::info!("Samsung: custom equalizer written again after a listening mode change");
            out.send(custom_eq_frame(&gains));
            out.send(frame(MSG_EQ, &[EQ_CUSTOM]));
        }
    }

    /// The equalizer shown with `preset` in force
    fn eq_status(&self, preset: u8) -> EqStatus {
        let band = |hz| EqBand { hz, min: -100, max: 100, step: 10 };
        EqStatus {
            presets: EQ_PRESETS.iter().map(|s| s.to_string()).collect(),
            preset: (usize::from(preset) < EQ_PRESETS.len()).then_some(u32::from(preset)),
            bands: if self.custom_eq { EQ_HZ.into_iter().map(band).collect() } else { Vec::new() },
            gains: match self.custom {
                Some(g) if self.custom_eq => g.iter().map(|&g| i16::from(g) * 10).collect(),
                _ => Vec::new(),
            },
        }
    }

    /// An equalizer preset the earbuds report in force
    fn eq_in_force(&mut self, preset: u8, out: &mut Out) {
        if self.family.is_none() {
            return;
        }
        if let Some(a) = self.eq_asked.filter(|a| a.preset == preset) {
            self.eq_asked = None;
            if a.gains.is_some() {
                self.custom = a.gains;
            }
        }
        self.eq_preset = Some(preset);
        out.status.eq = Some(self.eq_status(preset));
    }

    /// The earbuds confirmed the watched app's preset write: the custom
    /// preset makes the app's table the one in force
    fn app_confirmed(&mut self, preset: u8) {
        if let Some(g) = self.app_custom.take().filter(|_| preset == EQ_CUSTOM) {
            self.custom = Some(g);
        }
    }

    /// The earbuds' answer (0x42 or 0x51) to a preset write
    fn eq_answer(&mut self, id: u8, p: &[u8], out: &mut Out) {
        let Some(&value) = p.get(1) else { return };
        if self.watching {
            match id {
                MSG_ACK => {
                    if self.app_eq.take().is_some() {
                        self.app_confirmed(value);
                    }
                    self.eq_in_force(value, out);
                }
                _ => {
                    if let Some(preset) = self.app_eq.take()
                        && value == 0
                    {
                        self.app_confirmed(preset);
                        self.eq_in_force(preset, out);
                    }
                }
            }
            return;
        }
        match (id, self.eq_asked) {
            (MSG_ACK, asked) => {
                if asked.is_some_and(|a| a.preset != value) {
                    tracing::info!("Samsung: equalizer preset {value} in force, not the one asked for");
                    self.eq_asked = None;
                }
                self.eq_in_force(value, out);
            }
            (_, Some(a)) if value == 0 => self.eq_in_force(a.preset, out),
            (_, Some(a)) => {
                tracing::info!("Samsung: equalizer preset {} refused", a.preset);
                self.eq_asked = None;
            }
            _ => {}
        }
    }

    /// A write refused with `result`: the mode is no longer offered only
    /// once refused a second time (a refusal may be of the moment)
    fn refuse(&mut self, mode: NoiseMode, result: u8, out: &mut Out) {
        if !self.refused_once.contains(&mode) {
            tracing::info!("Samsung: {mode:?} refused (result {result})");
            self.refused_once.push(mode);
            return;
        }
        tracing::info!("Samsung: {mode:?} refused again (result {result}), no longer offered");
        if !self.refused.contains(&mode) {
            self.refused.push(mode);
        }
        self.offer(out);
    }

    fn status(&mut self, p: &[u8], out: &mut Out) {
        // Revision, left, right, coupled, main bud, placement, case, charging
        if p.len() < 7 {
            self.skipped += 1;
            return;
        }
        let charging = match (self.family, p.get(7)) {
            (Some(f), Some(&bits)) if f.charging_bits() => [bits & 0x10 != 0, bits & 0x04 != 0, bits & 0x01 != 0],
            _ => [false; 3],
        };
        out.status.left = battery(p[1], charging[0]);
        out.status.right = battery(p[2], charging[1]);
        out.status.case = battery(p[6], charging[2]);
    }

    fn extended_status(&mut self, p: &[u8], out: &mut Out) {
        if p.len() < 8 {
            self.skipped += 1;
            return;
        }
        // Charging is in the short status only (here it moves per model)
        let charging = |b: Option<BudBattery>| b.is_some_and(|b| b.charging);
        out.status.left = battery(p[2], charging(out.status.left));
        out.status.right = battery(p[3], charging(out.status.right));
        out.status.case = battery(p[7], charging(out.status.case));

        if self.family.is_none() && p.len() >= 18 {
            // The left bud's model number, else the right one's
            let left = u16::from_le_bytes([p[14], p[15]]);
            let right = u16::from_le_bytes([p[16], p[17]]);
            let known = Family::of(left).map(|f| (left, f)).or(Family::of(right).map(|f| (right, f)));
            let later = || {
                let of = |m| Family::of_later(m, p.len()).map(|f| (m, f));
                of(left).or_else(|| of(right))
            };
            match known {
                Some((model, f)) => {
                    self.custom_eq = has_custom_eq(model);
                    tracing::info!(
                        "Samsung: model 0x{model:04X}, {} listening modes, custom equalizer {}",
                        f.modes().len(),
                        if self.custom_eq { "yes" } else { "no" }
                    );
                    self.family = Some(f);
                    self.offer(out);
                }
                None => match later() {
                    Some((model, f)) => {
                        tracing::info!(
                            "Samsung: model 0x{model:04X} not known (revision {}, {} bytes), \
                             taken as a later model: {} listening modes",
                            p[0],
                            p.len(),
                            f.modes().len()
                        );
                        self.family = Some(f);
                        self.offer(out);
                    }
                    None if !self.unknown_logged => {
                        self.unknown_logged = true;
                        tracing::info!(
                            "Samsung: model 0x{left:04X} not known (revision {}, {} bytes), no noise control",
                            p[0],
                            p.len()
                        );
                    }
                    None => {}
                },
            }
        }
        if let Some(f) = self.family
            && let Some(&value) = p.get(12)
        {
            match f.mode(value) {
                Some(mode) => self.in_force(mode, out),
                // The modes stay offered; the one in force is unknown
                None => {
                    if out.status.noise.is_some() || !self.odd_logged {
                        tracing::info!("Samsung: listening mode value {value} is not one of ours");
                        self.odd_logged = true;
                    }
                    out.status.noise = None;
                }
            }
        }
        if let Some(&preset) = p.get(9) {
            self.eq_in_force(preset, out);
        }
    }

    fn message(&mut self, id: u8, p: &[u8], out: &mut Out) {
        match id {
            MSG_STATUS => self.status(p, out),
            MSG_EXTENDED_STATUS => self.extended_status(p, out),
            MSG_NOISE_CHANGED => {
                if let Some(f) = self.family.filter(|&f| f != Family::Live)
                    && let Some(&value) = p.first()
                {
                    match f.mode(value) {
                        Some(mode) => self.in_force(mode, out),
                        None => {
                            tracing::info!("Samsung: listening mode value {value} is not one of ours");
                            out.status.noise = None;
                        }
                    }
                }
            }
            MSG_ACK | MSG_RESULT if p.first() == Some(&MSG_EQ) => self.eq_answer(id, p, out),
            // The value now in force, also when it answers nothing asked
            // (late, or after a write that timed out)
            MSG_ACK => {
                let Some(f) = self.family else { return };
                if p.len() < 2 || p[0] != f.message() {
                    return;
                }
                let mode = f.mode(p[1]);
                if let Some(asked) = self.asked
                    && mode != Some(asked.mode)
                {
                    // Not confirmed: the mode stays offered, the next
                    // report tells what is in force
                    tracing::info!("Samsung: {:?} not confirmed, the earbuds report value {}", asked.mode, p[1]);
                    self.asked = None;
                }
                if let Some(mode) = mode {
                    self.in_force(mode, out);
                }
            }
            MSG_RESULT => {
                let (Some(f), Some(asked)) = (self.family, self.asked) else { return };
                if p.len() < 2 || p[0] != f.message() {
                    return;
                }
                if p[1] == 0 {
                    self.in_force(asked.mode, out);
                } else {
                    self.asked = None;
                    self.refuse(asked.mode, p[1], out);
                }
            }
            _ => {}
        }
    }

    /// A message from the earbuds to another app
    fn watched(&mut self, id: u8, p: &[u8], out: &mut Out) {
        match id {
            MSG_STATUS | MSG_EXTENDED_STATUS | MSG_NOISE_CHANGED => self.message(id, p, out),
            MSG_ACK | MSG_RESULT if p.first() == Some(&MSG_EQ) => self.eq_answer(id, p, out),
            // The value now in force
            MSG_ACK => {
                let Some(f) = self.family else { return };
                if p.len() < 2 || p[0] != f.message() {
                    return;
                }
                self.app_wrote = None;
                if let Some(mode) = f.mode(p[1]) {
                    out.status.noise = Some(mode);
                }
            }
            // Success or not, without the value: the app's write gives it
            MSG_RESULT => {
                let Some(f) = self.family else { return };
                if p.len() < 2 || p[0] != f.message() {
                    return;
                }
                if let Some((_, value)) = self.app_wrote.take().filter(|&(m, _)| m == p[0])
                    && p[1] == 0
                    && let Some(mode) = f.mode(value)
                {
                    out.status.noise = Some(mode);
                }
            }
            _ => {}
        }
    }
}

impl Protocol for Buds {
    fn name(&self) -> &'static str {
        "Samsung"
    }

    /// Nothing to send: the earbuds report their state by themselves
    fn start(&mut self, _out: &mut Out) {}

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.buf.extend_from_slice(data);
        for (id, payload) in frames(&mut self.buf) {
            self.message(id, &payload, out);
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let Some(f) = self.family else { return };
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        out.send(noise_frame(f, mode));
        self.asked = Some(Asked { mode, until: Instant::now() + CONFIRM_WAIT });
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        if self.family.is_none() || preset >= EQ_PRESETS.len() {
            return;
        }
        let preset = preset as u8;
        out.send(frame(MSG_EQ, &[preset]));
        self.eq_asked = Some(EqAsked { preset, gains: None, until: Instant::now() + CONFIRM_WAIT });
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        if self.family.is_none() || !self.custom_eq || gains.len() != EQ_BANDS {
            return;
        }
        let mut table = [0i8; EQ_BANDS];
        for (t, &g) in table.iter_mut().zip(gains) {
            *t = (g / 10).clamp(-10, 10) as i8;
        }
        // The table applies only while preset 7 is in force: the table
        // first, then the preset, which the earbuds confirm
        out.send(custom_eq_frame(&table));
        out.send(frame(MSG_EQ, &[EQ_CUSTOM]));
        self.eq_asked = Some(EqAsked { preset: EQ_CUSTOM, gains: Some(table), until: Instant::now() + CONFIRM_WAIT });
    }

    fn deadline(&self) -> Option<Instant> {
        [self.asked.map(|a| a.until), self.eq_asked.map(|a| a.until)].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, _out: &mut Out) {
        if let Some(a) = self.asked.filter(|a| a.until <= now) {
            tracing::info!("Samsung: {:?} not confirmed ({} frames skipped)", a.mode, self.skipped);
            self.asked = None;
        }
        if let Some(a) = self.eq_asked.filter(|a| a.until <= now) {
            tracing::info!("Samsung: equalizer preset {} not confirmed ({} frames skipped)", a.preset, self.skipped);
            self.eq_asked = None;
        }
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        self.watching = true;
        if from_earbuds {
            self.buf.extend_from_slice(data);
            for (id, payload) in frames(&mut self.buf) {
                self.watched(id, &payload, out);
            }
            return;
        }
        self.app_buf.extend_from_slice(data);
        for (id, payload) in frames(&mut self.app_buf) {
            // A listening mode write: remembered for the earbuds' answer
            if (id == MSG_NOISE || id == MSG_ANC)
                && let [value] = payload[..]
            {
                self.app_wrote = Some((id, value));
            }
            // Equalizer writes: remembered for the earbuds' answer
            if id == MSG_EQ
                && let [value] = payload[..]
            {
                self.app_eq = Some(value);
            }
            if id == MSG_CUSTOM_EQ
                && let [n, ref gains @ ..] = payload[..]
                && usize::from(n) == EQ_BANDS
                && let Ok(gains) = <[u8; EQ_BANDS]>::try_from(gains)
            {
                self.app_custom = Some(gains.map(|g| (g as i8).clamp(-10, 10)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoiseMode::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// An extended status from a Buds2: both at 100 %, case 51 %, noise
    /// cancelling, model 0x013C
    const BUDS2: &str = "FD 28 10 61 0A 03 64 64 01 01 11 33 00 03 3F 22 01 00 3C 01 3C 01 02 00 03 66 00 01 00 10 00 00 00 00 11 02 01 01 00 00 00 BE A3 DD";

    /// An extended status of a model with the mode `mode`
    fn extended(model: u16, mode: u8) -> Vec<u8> {
        extended_eq(model, mode, 0)
    }

    /// An extended status of a model with the mode `mode` and the
    /// equalizer preset `eq`
    fn extended_eq(model: u16, mode: u8, eq: u8) -> Vec<u8> {
        let mut p = vec![0x04, 0, 80, 70, 1, 1, 0x11, 60, 0, eq, 0, 0, mode, 0];
        p.extend(model.to_le_bytes());
        p.extend(model.to_le_bytes());
        p.extend([0; 6]);
        frame(MSG_EXTENDED_STATUS, &p)
    }

    fn buds(bytes: &[u8]) -> (Buds, Out) {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.start(&mut out);
        b.received(bytes, &mut out);
        (b, out)
    }

    #[test]
    fn crc_is_xmodem() {
        assert_eq!(crc16(b"123456789"), 0x31C3);
    }

    #[test]
    fn frames_are_built_as_expected() {
        assert_eq!(frame(MSG_NOISE, &[1]), hex("FD 04 00 78 01 D1 91 DD"));
        assert_eq!(frame(MSG_NOISE, &[0]), hex("FD 04 00 78 00 F0 81 DD"));
        assert_eq!(frame(MSG_NOISE, &[2]), hex("FD 04 00 78 02 B2 A1 DD"));
        assert_eq!(frame(MSG_NOISE, &[3]), hex("FD 04 00 78 03 93 B1 DD"));
        assert_eq!(frame(MSG_ANC, &[1]), hex("FD 04 00 98 01 63 81 DD"));
    }

    #[test]
    fn extended_status_of_buds2() {
        let (b, out) = buds(&hex(BUDS2));
        assert_eq!(b.family, Some(Family::Later));
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert_eq!(out.status.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.status.case, Some(BudBattery { percent: 51, charging: false }));
    }

    #[test]
    fn short_status_gives_batteries() {
        let (_, out) = buds(&hex("FD 0A 00 60 01 5A 55 01 01 11 40 28 CC DD"));
        assert_eq!(out.status.left.map(|b| b.percent), Some(90));
        assert_eq!(out.status.right.map(|b| b.percent), Some(85));
        assert_eq!(out.status.case.map(|b| b.percent), Some(64));
        // No model known: no noise control
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn charging_bits_after_the_model() {
        let (mut b, mut out) = buds(&hex(BUDS2));
        // Case absent (101), left bud charging
        b.received(&frame(MSG_STATUS, &[1, 50, 60, 1, 1, 0x33, 101, 0x10]), &mut out);
        assert_eq!(out.status.left, Some(BudBattery { percent: 50, charging: true }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 60, charging: false }));
        assert_eq!(out.status.case, None);
    }

    #[test]
    fn pieces_and_frames_together() {
        let mut b = Buds::default();
        let mut out = Out::default();
        for byte in hex(BUDS2) {
            b.received(&[byte], &mut out);
        }
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Noise before, a broken frame, then two frames in one piece
        let mut bytes = hex("00 12 FD 04 00 78 01 00 00 DD");
        bytes.extend(frame(MSG_NOISE_CHANGED, &[2]));
        bytes.extend(frame(MSG_STATUS, &[1, 40, 41, 1, 1, 0x11, 42, 0]));
        b.received(&bytes, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.case.map(|b| b.percent), Some(42));
    }

    #[test]
    fn unknown_and_left_out_models_get_nothing() {
        // Buds+ (0x0104), Buds Core (0x0142), Buds3 FE (0x015B), the
        // first Buds, a number before the Buds Pro's, one far past the
        // known ones
        for model in [0x0104, 0x0142, 0x015B, 0x0101, 0x3800, 0x0120, 0x0200] {
            let (b, out) = buds(&extended(model, 1));
            assert_eq!(b.family, None, "{model:04X}");
            assert!(out.status.noise_modes.is_empty());
            assert_eq!(out.status.noise, None);
        }
        let (_, out) = buds(&extended(0x0167, 3));
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency, Adaptive]);
        assert_eq!(out.status.noise, Some(Adaptive));
    }

    #[test]
    fn a_later_model_not_known_gets_the_common_modes() {
        // Was: no noise control for any number not in the table. A gap
        // between known numbers, and numbers after the Buds4 Pro's
        for model in [0x0144, 0x0150, 0x016A, 0x0175] {
            let (b, out) = buds(&extended(model, 2));
            assert_eq!(b.family, Some(Family::Later), "{model:04X}");
            assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
            assert_eq!(out.status.noise, Some(Transparency));
            assert!(!b.custom_eq);
        }
        // Adaptive reported: not one of the modes offered, the mode unset,
        // the modes still offered
        let (mut b, mut out) = buds(&extended(0x0175, 3));
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        b.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [frame(MSG_NOISE, &[0])]);
        // The right bud's number when the left one's is zero
        let mut p = vec![0x04, 0, 80, 70, 1, 1, 0x11, 60, 0, 0, 0, 0, 1, 0, 0, 0];
        p.extend(0x0170u16.to_le_bytes());
        p.extend([0; 6]);
        let (b, out) = buds(&frame(MSG_EXTENDED_STATUS, &p));
        assert_eq!(b.family, Some(Family::Later));
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Too short to hold the bytes up to 21: nothing
        let mut p = vec![0x04, 0, 80, 70, 1, 1, 0x11, 60, 0, 0, 0, 0, 1, 0];
        p.extend(0x0175u16.to_le_bytes());
        p.extend(0x0175u16.to_le_bytes());
        p.extend([0; 2]);
        let (b, out) = buds(&frame(MSG_EXTENDED_STATUS, &p));
        assert_eq!(b.family, None);
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn a_mode_value_not_known_keeps_the_modes() {
        let (mut b, mut out) = buds(&hex(BUDS2));
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Adaptive is no mode of the Buds2: reported, the mode is unset
        b.received(&frame(MSG_NOISE_CHANGED, &[3]), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        b.received(&extended(0x013C, 2), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        b.received(&extended(0x013C, 9), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes.len(), 3);
    }

    #[test]
    fn write_confirmed_by_acknowledgement() {
        let (mut b, mut out) = buds(&hex(BUDS2));
        assert_eq!(noise_frame(Family::Later, Transparency), hex("FD 04 00 78 02 B2 A1 DD"));
        b.set_noise(Transparency, &mut out);
        // Not shown before the earbuds confirm it
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(b.deadline().is_some());
        b.received(&frame(MSG_ACK, &[MSG_NOISE, 2]), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(b.deadline().is_none());
        // The acknowledgement example of an earlier write
        b.set_noise(NoiseCancellation, &mut out);
        b.received(&hex("FD 05 00 42 78 01 1C E2 DD"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
    }

    #[test]
    fn refused_mode_is_dropped() {
        // Was: an acknowledgement with another value, and a single
        // refusal, dropped the mode. Now the first stays offered.
        let (mut b, mut out) = buds(&extended(0x0167, 1));
        b.set_noise(Adaptive, &mut out);
        // Acknowledged with noise cancelling still in force: not confirmed,
        // still offered
        b.received(&frame(MSG_ACK, &[MSG_NOISE, 1]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency, Adaptive]);
        assert!(b.deadline().is_none());
        // A refusal by result code: still offered the first time
        b.set_noise(Off, &mut out);
        b.received(&frame(MSG_RESULT, &[MSG_NOISE, 0x1B]), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency, Adaptive]);
        assert!(b.deadline().is_none());
        // Refused again: dropped
        b.set_noise(Off, &mut out);
        b.received(&frame(MSG_RESULT, &[MSG_NOISE, 0x1B]), &mut out);
        assert_eq!(out.status.noise_modes, vec![NoiseCancellation, Transparency, Adaptive]);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Set on the earbuds after all: offered again
        b.received(&frame(MSG_NOISE_CHANGED, &[0]), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert!(out.status.noise_modes.contains(&Off));
    }

    #[test]
    fn live_writes_its_own_switch() {
        let (mut b, mut out) = buds(&extended(0x0118, 0));
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation]);
        assert_eq!(out.status.noise, Some(Off));
        // Not one of its modes: nothing asked
        b.set_noise(Transparency, &mut out);
        assert!(b.deadline().is_none());
        assert_eq!(noise_frame(Family::Live, NoiseCancellation), hex("FD 04 00 98 01 63 81 DD"));
        b.set_noise(NoiseCancellation, &mut out);
        assert!(b.deadline().is_some());
        b.received(&frame(MSG_ACK, &[MSG_ANC, 1]), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
    }

    #[test]
    fn unconfirmed_write_times_out() {
        let (mut b, mut out) = buds(&hex(BUDS2));
        b.set_noise(Off, &mut out);
        let due = b.deadline().unwrap();
        b.timer(due, &mut out);
        assert!(b.deadline().is_none());
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert_eq!(out.status.noise_modes.len(), 3);
        // A late acknowledgement (was: ignored) carries the value now in
        // force: shown
        b.received(&frame(MSG_ACK, &[MSG_NOISE, 0]), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(out.status.noise_modes.len(), 3);
        // Nothing written again
        assert_eq!(out.take_sent(), [frame(MSG_NOISE, &[0])]);
    }

    /// Bytes fed to a watching protocol, each piece with its direction
    fn watch(b: &mut Buds, out: &mut Out, pieces: &[(&[u8], bool)]) {
        for (data, from_earbuds) in pieces {
            b.observe(data, *from_earbuds, out);
        }
    }

    #[test]
    fn watched_status_in_pieces_and_interleaved() {
        let mut b = Buds::default();
        let mut out = Out::default();
        let status = hex(BUDS2);
        let write = noise_frame(Family::Later, Transparency);
        // The app's write and the earbuds' status cut up and mixed
        let (s1, s2) = status.split_at(7);
        let (w1, w2) = write.split_at(3);
        watch(&mut b, &mut out, &[(s1, true), (w1, false), (s2, true), (w2, false)]);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert_eq!(out.status.left.map(|b| b.percent), Some(100));
        assert_eq!(out.status.case.map(|b| b.percent), Some(51));
        assert!(out.status.noise_modes.is_empty());
        // The write alone shows nothing; the earbuds' acknowledgement does
        assert_eq!(b.app_wrote, Some((MSG_NOISE, 2)));
        let ack = frame(MSG_ACK, &[MSG_NOISE, 2]);
        watch(&mut b, &mut out, &[(&ack[..4], true), (&hex("FD 03"), false), (&ack[4..], true)]);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(b.app_wrote, None);
    }

    #[test]
    fn watched_change_on_the_earbuds() {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.observe(&extended(0x0167, 1), true, &mut out);
        b.observe(&frame(MSG_NOISE_CHANGED, &[3, 0x11]), true, &mut out);
        assert_eq!(out.status.noise, Some(Adaptive));
        assert!(out.status.noise_modes.is_empty());
        // The app's own frames are never read as the earbuds' report
        b.observe(&frame(MSG_NOISE_CHANGED, &[0]), false, &mut out);
        b.observe(&frame(MSG_ACK, &[MSG_NOISE, 0]), false, &mut out);
        assert_eq!(out.status.noise, Some(Adaptive));
    }

    #[test]
    fn watched_result_takes_the_apps_value() {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.observe(&hex(BUDS2), true, &mut out);
        // Refused: nothing changes
        b.observe(&noise_frame(Family::Later, Off), false, &mut out);
        b.observe(&frame(MSG_RESULT, &[MSG_NOISE, 0x1B]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Success
        b.observe(&noise_frame(Family::Later, Transparency), false, &mut out);
        b.observe(&frame(MSG_RESULT, &[MSG_NOISE, 0]), true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        // A success with no write seen gives nothing
        b.observe(&frame(MSG_RESULT, &[MSG_NOISE, 0]), true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
    }

    #[test]
    fn watched_without_the_model_shows_no_mode() {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.observe(&noise_frame(Family::Later, NoiseCancellation), false, &mut out);
        b.observe(&frame(MSG_NOISE_CHANGED, &[1]), true, &mut out);
        b.observe(&hex("FD 05 00 42 78 01 1C E2 DD"), true, &mut out);
        b.observe(&frame(MSG_RESULT, &[MSG_NOISE, 0]), true, &mut out);
        assert_eq!(out.status.noise, None);
        // An unknown model too
        b.observe(&extended(0x0200, 1), true, &mut out);
        assert_eq!(out.status.noise, None);
        // Batteries need no model
        b.observe(&hex("FD 0A 00 60 01 5A 55 01 01 11 40 28 CC DD"), true, &mut out);
        assert_eq!(out.status.left.map(|b| b.percent), Some(90));
    }

    #[test]
    fn watched_garbage_changes_nothing() {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.observe(&hex(BUDS2), true, &mut out);
        let before = out.status.clone();
        let mut junk = hex("FD 04 00 77 02 00 00 DD FD FF 03 61 00 11 01 00 5F 00 00 00 0C 43 DD FD");
        // Another message, well framed
        junk.extend(frame(0x91, &[1, 2]));
        junk.extend(frame(MSG_ACK, &[0x85, 1]));
        b.observe(&junk, true, &mut out);
        b.observe(&junk, false, &mut out);
        for n in 0..=255u8 {
            b.observe(&[n, SOM, n, EOM], n % 2 == 0, &mut out);
        }
        assert_eq!(out.status, before);
    }

    #[test]
    fn watched_live() {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.observe(&extended(0x0118, 0), true, &mut out);
        assert_eq!(out.status.noise, Some(Off));
        b.observe(&noise_frame(Family::Live, NoiseCancellation), false, &mut out);
        b.observe(&frame(MSG_ACK, &[MSG_ANC, 1]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Not a Live's message
        b.observe(&frame(MSG_NOISE_CHANGED, &[0]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
    }

    #[test]
    fn fragments_are_dropped() {
        let mut f = extended(0x013C, 1);
        f[2] |= 0x20;
        let (_, out) = buds(&f);
        assert!(out.status.noise_modes.is_empty());
    }

    const BUDS4_PRO: u16 = 0x0167;
    /// +6 +4 +2 0 0 0 +1 +3 +5 dB, in tenths
    const GAINS: [i16; EQ_BANDS] = [60, 40, 20, 0, 0, 0, 10, 30, 50];

    fn sent(out: &mut Out) -> Vec<Vec<u8>> {
        out.take_sent()
    }

    #[test]
    fn eq_frames_are_built_as_expected() {
        let presets = [
            "FD 04 00 86 00 3E B1 DD",
            "FD 04 00 86 01 1F A1 DD",
            "FD 04 00 86 02 7C 91 DD",
            "FD 04 00 86 03 5D 81 DD",
            "FD 04 00 86 04 BA F1 DD",
            "FD 04 00 86 05 9B E1 DD",
        ];
        for (i, f) in presets.iter().enumerate() {
            assert_eq!(frame(MSG_EQ, &[i as u8]), hex(f));
        }
        assert_eq!(frame(MSG_EQ, &[EQ_CUSTOM]), hex("FD 04 00 86 07 D9 C1 DD"));
        assert_eq!(
            custom_eq_frame(&[6, 4, 2, 0, 0, 0, 1, 3, 5]),
            hex("FD 0D 00 89 09 06 04 02 00 00 00 01 03 05 A3 D1 DD")
        );
        assert_eq!(
            custom_eq_frame(&[-3, -2, 0, 0, 0, 0, 0, 2, 3]),
            hex("FD 0D 00 89 09 FD FE 00 00 00 00 00 02 03 A4 19 DD")
        );
        let mut buf = hex("FD 05 00 42 86 03 90 F2 DD");
        assert_eq!(frames(&mut buf), vec![(MSG_ACK, vec![MSG_EQ, 3])]);
    }

    #[test]
    fn preset_read_from_the_extended_status() {
        // The Buds2 capture: Dynamic, presets only
        let (_, out) = buds(&hex(BUDS2));
        let eq = out.status.eq.unwrap();
        assert_eq!(eq.presets, EQ_PRESETS.map(String::from));
        assert_eq!(eq.preset, Some(3));
        assert!(eq.bands.is_empty() && eq.gains.is_empty());
        // The Buds4 Pro: bands too, gains unknown; preset 7 is the custom one
        let (_, out) = buds(&extended_eq(BUDS4_PRO, 1, EQ_CUSTOM));
        let eq = out.status.eq.unwrap();
        assert_eq!(eq.preset, None);
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), EQ_HZ);
        assert_eq!(eq.bands[0], EqBand { hz: 63, min: -100, max: 100, step: 10 });
        assert!(eq.gains.is_empty());
        // An unknown value: no preset in force
        let (_, out) = buds(&extended_eq(0x013C, 1, 6));
        assert_eq!(out.status.eq.unwrap().preset, None);
        // An unknown model: no equalizer
        let (_, out) = buds(&extended_eq(0x0200, 1, 3));
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn preset_confirmed_by_the_acknowledgement() {
        let (mut b, mut out) = buds(&hex(BUDS2));
        b.set_eq_preset(1, &mut out);
        assert_eq!(sent(&mut out), [hex("FD 04 00 86 01 1F A1 DD")]);
        assert!(b.deadline().is_some());
        // Not shown before the earbuds confirm it
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(3));
        b.received(&frame(MSG_ACK, &[MSG_EQ, 1]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(1));
        assert!(b.deadline().is_none());
        // Out of the list, or the custom preset: not written
        b.set_eq_preset(6, &mut out);
        assert!(sent(&mut out).is_empty());
        // Changed on the phone: a new extended status
        let mut p = hex(BUDS2);
        let n = p.len();
        p[4 + 9] = 4;
        let crc = crc16(&p[3..n - 3]).to_le_bytes();
        p[n - 3..n - 1].copy_from_slice(&crc);
        b.received(&p, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
    }

    #[test]
    fn preset_refused_or_not_confirmed() {
        let (mut b, mut out) = buds(&hex(BUDS2));
        b.set_eq_preset(5, &mut out);
        b.received(&frame(MSG_RESULT, &[MSG_EQ, 9]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(3));
        assert!(b.deadline().is_none());
        // A success answer without the value takes the one asked for
        b.set_eq_preset(2, &mut out);
        b.received(&frame(MSG_RESULT, &[MSG_EQ, 0]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // Another value acknowledged: that one is shown
        b.set_eq_preset(0, &mut out);
        b.received(&frame(MSG_ACK, &[MSG_EQ, 4]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        assert!(b.deadline().is_none());
        // No answer
        b.set_eq_preset(1, &mut out);
        b.timer(Instant::now() + CONFIRM_WAIT * 2, &mut out);
        assert!(b.deadline().is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
    }

    #[test]
    fn custom_table_then_custom_preset() {
        let (mut b, mut out) = buds(&extended_eq(BUDS4_PRO, 1, 0));
        b.set_eq_gains(&GAINS, &mut out);
        assert_eq!(
            sent(&mut out),
            [hex("FD 0D 00 89 09 06 04 02 00 00 00 01 03 05 A3 D1 DD"), hex("FD 04 00 86 07 D9 C1 DD")]
        );
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        // An answer to the table alone confirms nothing
        b.received(&frame(MSG_ACK, &[MSG_CUSTOM_EQ, 0]), &mut out);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        b.received(&frame(MSG_ACK, &[MSG_EQ, EQ_CUSTOM]), &mut out);
        let eq = out.status.eq.as_ref().unwrap();
        assert_eq!(eq.gains, GAINS);
        assert_eq!(eq.preset, None);
        // A preset keeps the table known
        b.set_eq_preset(1, &mut out);
        b.received(&frame(MSG_ACK, &[MSG_EQ, 1]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, GAINS);
    }

    #[test]
    fn custom_table_written_again_after_a_mode_change() {
        let (mut b, mut out) = buds(&extended_eq(BUDS4_PRO, 1, 0));
        b.set_eq_gains(&[-30, -20, 0, 0, 0, 0, 0, 20, 30], &mut out);
        sent(&mut out);
        b.received(&frame(MSG_ACK, &[MSG_EQ, EQ_CUSTOM]), &mut out);
        let again = [hex("FD 0D 00 89 09 FD FE 00 00 00 00 00 02 03 A4 19 DD"), hex("FD 04 00 86 07 D9 C1 DD")];
        // Changed on the earbuds
        b.received(&frame(MSG_NOISE_CHANGED, &[2]), &mut out);
        assert_eq!(sent(&mut out), again);
        // The same mode again: nothing
        b.received(&frame(MSG_NOISE_CHANGED, &[2]), &mut out);
        b.received(&extended_eq(BUDS4_PRO, 2, EQ_CUSTOM), &mut out);
        assert!(sent(&mut out).is_empty());
        // Changed here
        b.set_noise(Adaptive, &mut out);
        assert_eq!(sent(&mut out), [noise_frame(Family::Adaptive, Adaptive)]);
        b.received(&frame(MSG_ACK, &[MSG_NOISE, 3]), &mut out);
        assert_eq!(sent(&mut out), again);
        // With another preset in force: nothing
        b.set_eq_preset(0, &mut out);
        b.received(&frame(MSG_ACK, &[MSG_EQ, 0]), &mut out);
        sent(&mut out);
        b.received(&frame(MSG_NOISE_CHANGED, &[0]), &mut out);
        assert!(sent(&mut out).is_empty());
    }

    #[test]
    fn no_custom_table_on_other_models() {
        let (mut b, mut out) = buds(&extended_eq(0x014D, 1, 0));
        assert!(out.status.eq.as_ref().unwrap().bands.is_empty());
        b.set_eq_gains(&GAINS, &mut out);
        assert!(sent(&mut out).is_empty());
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn watched_equalizer() {
        let mut b = Buds::default();
        let mut out = Out::default();
        b.observe(&extended_eq(BUDS4_PRO, 1, 2), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(2));
        // The app's table and custom preset, confirmed
        b.observe(&custom_eq_frame(&[6, 4, 2, 0, 0, 0, 1, 3, 5]), false, &mut out);
        b.observe(&frame(MSG_EQ, &[EQ_CUSTOM]), false, &mut out);
        assert!(out.status.eq.as_ref().unwrap().gains.is_empty());
        b.observe(&frame(MSG_ACK, &[MSG_EQ, EQ_CUSTOM]), true, &mut out);
        let eq = out.status.eq.as_ref().unwrap();
        assert_eq!((eq.preset, eq.gains.clone()), (None, GAINS.to_vec()));
        // A refused preset, then one answered with success
        b.observe(&frame(MSG_EQ, &[4]), false, &mut out);
        b.observe(&frame(MSG_RESULT, &[MSG_EQ, 1]), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, None);
        b.observe(&frame(MSG_EQ, &[4]), false, &mut out);
        b.observe(&frame(MSG_RESULT, &[MSG_EQ, 0]), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().preset, Some(4));
        // Nothing is written while watching, not even after a mode change
        b.observe(&frame(MSG_ACK, &[MSG_EQ, EQ_CUSTOM]), true, &mut out);
        b.observe(&frame(MSG_NOISE_CHANGED, &[2]), true, &mut out);
        assert!(sent(&mut out).is_empty());
    }
}

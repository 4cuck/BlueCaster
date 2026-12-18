//! Bose headphones and earbuds: noise control, multipoint and the battery
//! over Bose's control protocol on the serial port service.
//!
//! A frame is `function block | function | flags | length | payload`, with
//! no start byte and no checksum; the flags' low four bits are the operator
//! (1 read, 2 write and read back, 3 status, 4 error, 5 start, 6 result,
//! 7 processing). Every write here uses operator 2 or 5: operator 0 needs
//! an authentication BlueCaster does not have, and is never sent.
//!
//! Bose's noise control has three generations, each a function of its own:
//! the noise cancelling level of older headphones (block 1, function 6: off
//! or high, low and wind not offered), the 11 cancelling steps of later
//! ones (block 1, function 5: the most cancelling step as noise
//! cancellation, the most ambient one as transparency), and the audio modes
//! of the newest (block 31, function 3: preset 0, Quiet, as noise
//! cancellation and preset 1, Aware, as transparency; other presets and
//! custom modes are shown as no mode). After the version read the
//! headphones of the oldest generation need first, all three are read, with
//! the audio modes' capabilities (block 31, function 2: how many modes of
//! Bose's own the headphones have) and the product id. The newest
//! generation that answers is the one used, whatever the model; the audio
//! modes only while the capabilities, when they answer, list both Quiet and
//! Aware. The product id is logged as the model's name. A read answered
//! with an error is a generation the headphones lack; none answered: no
//! noise control is offered. A mode whose write is refused
//! twice is no longer offered. When nothing answers the reads in Bose's
//! form, they are sent again after growing pauses (about 40 seconds in
//! all); then the channel is given up. An audio mode's result is taken
//! as the mode only in the shape of its status, one byte; otherwise the
//! read-back tells.
//!
//! Notifications are turned on for the blocks read, so a change made on
//! the headphones shows. A mode is shown once the headphones report it; a
//! write not confirmed in [`CONFIRM_WAIT`] is read back once. The battery
//! is read as one level (headphones, shown for both sides) or one per bud
//! and the case.
//!
//! Multipoint (block 1, function 10) is read after the modes: offered only
//! when the headphones answer that they have it, and shown once they report
//! the new value, read back once like a mode. It is turned off only where
//! the headphones say that it may be. A refused write stops the offer.
//! Turning multipoint off drops the second device connected, which may be
//! this PC.
//!
//! The equalizer (block 1, function 7) is read last: custom bands only
//! (bass, mid, treble; their frequencies are not known), each with the
//! range the headphones report, in whole steps. Bose's presets are kept by
//! Bose's app, not by the headphones, and their values are not known: none
//! is offered. A write sends one frame per band changed; the headphones
//! answer each with all the bands, read back once like a mode. A refused
//! write stops the offer.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode comes from the headphones' statuses, read by the newest
//! generation that reported one. An older generation counts only once the
//! headphones said they lack the newer ones; until then no mode is shown.
//! Multipoint shows from the headphones' statuses of it alone.
//!
//! Not tried with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, BudsStatus, EqBand, EqStatus, NoiseMode};

use super::Place;
use super::control::{Control, Out, Protocol};

/// The serial port service, where the headphones have Bose's protocol
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";

/// What the stream's noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    vec![Place::Service(SERIAL_PORT)]
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(Bmap::new())
}

// Operators
const GET: u8 = 1;
const SETGET: u8 = 2;
const STATUS: u8 = 3;
const ERROR: u8 = 4;
const START: u8 = 5;
const RESULT: u8 = 6;

/// (block, function)
type Function = (u8, u8);
const VERSION: Function = (0, 1);
const PRODUCT: Function = (0, 3);
const CNC: Function = (1, 5);
const ANR: Function = (1, 6);
const MULTIPOINT: Function = (1, 10);
const EQ: Function = (1, 7);
const BATTERY: Function = (2, 2);
const NOTIFICATIONS: Function = (9, 2);
const AUDIO_MODE: Function = (31, 3);
/// The audio modes' capabilities: Bose's own modes, the user's, flags
const AUDIO_CAPS: Function = (31, 2);

/// Notifications of blocks 0, 1, 2, 5, 9 and 31 (bit n: block n)
const NOTIFY_BLOCKS: u32 = 1 << 0 | 1 << 1 | 1 << 2 | 1 << 5 | 1 << 9 | 1 << 31;

/// Audio mode presets
const QUIET: u8 = 0;
const AWARE: u8 = 1;
/// Noise cancelling levels
const ANR_OFF: u8 = 0;
const ANR_HIGH: u8 = 1;
/// The cancelling steps' flag: on
const CNC_ON: u8 = 0x01;
/// Multipoint status bits: on, and the headphones have the setting
const MP_ON: u8 = 0x01;
const MP_HAS: u8 = 0x02;
/// Multipoint status bit: it may be turned off
const MP_OFF_ALLOWED: u8 = 0x04;

/// Bose's product ids and their models' names, for the log
const MODELS: [(u16, &str); 12] = [
    (0x400C, "QuietComfort 35"),
    (0x4020, "QuietComfort 35 II"),
    (0x4024, "Noise Cancelling Headphones 700"),
    (0x4039, "QuietComfort 45"),
    (0x402F, "QuietComfort Earbuds"),
    (0x4064, "QuietComfort Earbuds II"),
    (0x4072, "QuietComfort Ultra Earbuds"),
    (0x4062, "QuietComfort Ultra Earbuds (2nd Gen)"),
    (0x4066, "QuietComfort Ultra Headphones"),
    (0x4082, "QuietComfort Ultra Headphones (2nd Gen)"),
    (0x4075, "QuietComfort Headphones"),
    (0x4068, "Ultra Open Earbuds"),
];

/// The model's name of a product id; None: not one known
fn model(product: u16) -> Option<&'static str> {
    MODELS.iter().find(|m| m.0 == product).map(|m| m.1)
}

/// The product id in its status: the id, then a variant
fn product_id(payload: &[u8]) -> Option<u16> {
    match *payload {
        [hi, lo, _] => Some(u16::from_be_bytes([hi, lo])),
        _ => None,
    }
}

/// The audio modes' capabilities: (Bose's own modes, flags); None: a
/// payload too short
fn audio_caps(payload: &[u8]) -> Option<(u8, u8)> {
    (payload.len() >= 6).then(|| (payload[0], payload[5]))
}

/// How long the version read is waited for before the rest is sent anyway
const HELLO_WAIT: Duration = Duration::from_secs(1);
/// How long the reads of the three generations are waited for
const PROBE_WAIT: Duration = Duration::from_secs(3);
/// How long a write waits for its confirmation, and then the read-back
const CONFIRM_WAIT: Duration = Duration::from_secs(2);
/// When nothing answered the reads in Bose's form: the pauses before they
/// are sent again, as headphones may take a while to settle once connected
/// (about 40 seconds in all). Then the place is given up.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// The reads sent: a frame of one of them is an answer in Bose's form
const READS: [Function; 9] = [VERSION, PRODUCT, BATTERY, AUDIO_CAPS, AUDIO_MODE, CNC, ANR, MULTIPOINT, EQ];
/// Bytes kept while no frame is whole (more: not this protocol)
const MAX_BUFFER: usize = 1024;

fn frame((block, function): Function, operator: u8, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![block, function, operator, payload.len() as u8];
    f.extend(payload);
    f
}

/// A frame read
#[derive(Debug, Clone, PartialEq, Eq)]
struct Frame {
    function: Function,
    operator: u8,
    payload: Vec<u8>,
}

/// Cuts the bytes received into frames: one may come in pieces, one piece
/// may hold several
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Frame> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        while self.buf.len() >= 4 {
            let total = 4 + usize::from(self.buf[3]);
            if self.buf.len() < total {
                break;
            }
            out.push(Frame {
                function: (self.buf[0], self.buf[1]),
                operator: self.buf[2] & 0x0F,
                payload: self.buf[4..total].to_vec(),
            });
            self.buf.drain(..total);
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// A noise control generation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Generation {
    /// Audio mode presets
    Modes,
    /// Cancelling steps, 0 the most cancelling, `max` the most ambient
    Steps { max: u8 },
    /// Noise cancelling level
    Level,
}

impl Generation {
    fn function(self) -> Function {
        match self {
            Generation::Modes => AUDIO_MODE,
            Generation::Steps { .. } => CNC,
            Generation::Level => ANR,
        }
    }

    fn modes(self) -> Vec<NoiseMode> {
        match self {
            Generation::Level => vec![NoiseMode::Off, NoiseMode::NoiseCancellation],
            _ => vec![NoiseMode::NoiseCancellation, NoiseMode::Transparency],
        }
    }

    /// The mode a status of [`Generation::function`] reports; None: one
    /// not offered (a level, a step between, a custom mode)
    fn mode(self, payload: &[u8]) -> Option<NoiseMode> {
        match self {
            Generation::Modes => match *payload.first()? {
                QUIET => Some(NoiseMode::NoiseCancellation),
                AWARE => Some(NoiseMode::Transparency),
                _ => None,
            },
            Generation::Steps { max } => {
                let (&step, &flags) = (payload.get(1)?, payload.get(2)?);
                if flags & CNC_ON == 0 {
                    None
                } else if step == 0 {
                    Some(NoiseMode::NoiseCancellation)
                } else if step == max {
                    Some(NoiseMode::Transparency)
                } else {
                    None
                }
            }
            Generation::Level => match *payload.first()? {
                ANR_OFF => Some(NoiseMode::Off),
                ANR_HIGH => Some(NoiseMode::NoiseCancellation),
                _ => None,
            },
        }
    }

    /// The write that asks for `mode`
    fn write(self, mode: NoiseMode) -> Option<Vec<u8>> {
        match (self, mode) {
            // Without the voice prompt
            (Generation::Modes, NoiseMode::NoiseCancellation) => Some(frame(AUDIO_MODE, START, &[QUIET, 0])),
            (Generation::Modes, NoiseMode::Transparency) => Some(frame(AUDIO_MODE, START, &[AWARE, 0])),
            (Generation::Steps { .. }, NoiseMode::NoiseCancellation) => Some(frame(CNC, SETGET, &[0, CNC_ON])),
            (Generation::Steps { max }, NoiseMode::Transparency) => Some(frame(CNC, SETGET, &[max, CNC_ON])),
            (Generation::Level, NoiseMode::Off) => Some(frame(ANR, SETGET, &[ANR_OFF])),
            (Generation::Level, NoiseMode::NoiseCancellation) => Some(frame(ANR, SETGET, &[ANR_HIGH])),
            _ => None,
        }
    }
}

/// The steps a cancelling steps status gives: the most ambient one
fn steps_max(payload: &[u8]) -> Option<u8> {
    payload.first().filter(|&&count| count >= 2 && payload.len() >= 3).map(|count| count - 1)
}

/// What a generation's read gave
#[derive(Debug, Clone, Default, PartialEq, Eq)]
enum Read {
    #[default]
    Waiting,
    Status(Vec<u8>),
    /// An error: not this generation
    Lacks,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// The version read sent
    Hello(Instant),
    /// The generations' reads sent
    Probe(Instant),
    Ready,
}

/// A write that waits for its confirmation
#[derive(Debug, Clone, Copy)]
struct Asked<T = NoiseMode> {
    mode: T,
    until: Instant,
    read_back: bool,
}

/// The equalizer as a status of it reports it: the band ids, low to high,
/// and the bands. Each band is `min, max, gain, id`, whole steps (shown as
/// 1 dB). None: a payload that is not that.
fn eq_status(payload: &[u8]) -> Option<(Vec<u8>, EqStatus)> {
    let (chunks, rest) = payload.as_chunks::<4>();
    if chunks.is_empty() || !rest.is_empty() {
        return None;
    }
    let mut bands: Vec<[i8; 4]> = chunks.iter().map(|c| c.map(|b| b as i8)).collect();
    // Matched by the id, whatever the order they come in
    bands.sort_by_key(|b| b[3] as u8);
    let plausible = bands.iter().all(|&[min, max, gain, _]| min < max && (min..=max).contains(&gain))
        && bands.windows(2).all(|w| w[0][3] != w[1][3]);
    if !plausible {
        return None;
    }
    let tenths = |v: i8| i16::from(v) * 10;
    let eq = EqStatus {
        presets: Vec::new(),
        preset: None,
        bands: bands
            .iter()
            .map(|&[min, max, ..]| EqBand { hz: 0, min: tenths(min), max: tenths(max), step: 10 })
            .collect(),
        gains: bands.iter().map(|b| tenths(b[2])).collect(),
    };
    Some((bands.iter().map(|b| b[3] as u8).collect(), eq))
}

/// Multipoint as a status of it reports it: None, a payload of another
/// size or headphones without the setting
fn multipoint(payload: &[u8]) -> Option<bool> {
    match *payload {
        [b] if b & MP_HAS != 0 => Some(b & MP_ON != 0),
        _ => None,
    }
}

/// Another app's traffic, watched ([`Protocol::observe`])
#[derive(Default)]
struct Watch {
    /// The headphones' side only: the app's requests prove nothing
    buds: Frames,
    modes: Read,
    steps: Read,
    level: Read,
}

impl Watch {
    fn read_of(&mut self, function: Function) -> Option<&mut Read> {
        match function {
            AUDIO_MODE => Some(&mut self.modes),
            CNC => Some(&mut self.steps),
            ANR => Some(&mut self.level),
            _ => None,
        }
    }

    /// Whether a status of `function` has the size and values its
    /// generation reports (there is no checksum to tell)
    fn plausible(function: Function, payload: &[u8]) -> bool {
        match function {
            AUDIO_MODE => payload.len() == 1,
            CNC => payload.len() == 3 && steps_max(payload).is_some_and(|max| payload[1] <= max),
            ANR => payload.len() == 2,
            _ => false,
        }
    }

    /// The mode in force, by the newest generation reported, an older one
    /// only once the newer ones are known to be lacking
    fn mode(&self) -> Option<NoiseMode> {
        match (&self.modes, &self.steps, &self.level) {
            (Read::Status(p), _, _) => Generation::Modes.mode(p),
            (Read::Lacks, Read::Status(p), _) => Generation::Steps { max: steps_max(p)? }.mode(p),
            (Read::Lacks, Read::Lacks, Read::Status(p)) => Generation::Level.mode(p),
            _ => None,
        }
    }
}

/// Error codes: the block, or the function, does not exist
const NO_BLOCK: u8 = 3;
const NO_FUNCTION: u8 = 4;

struct Bmap {
    frames: Frames,
    watch: Watch,
    stage: Stage,
    modes: Read,
    steps: Read,
    level: Read,
    /// The audio modes' capabilities
    caps: Read,
    generation: Option<Generation>,
    asked: Option<Asked>,
    /// Modes refused twice: no longer offered
    refused: Vec<NoiseMode>,
    /// Modes refused once
    refused_once: Vec<NoiseMode>,
    /// One of the reads was answered in Bose's form
    heard: bool,
    /// Pauses taken while nothing answered ([`SETTLE_AGAIN`])
    rounds: u8,
    /// When the reads are sent again
    again: Option<Instant>,
    /// Nothing answered through every pause: the session closes the channel
    wrong_place: bool,
    /// A multipoint write waiting for its confirmation
    mp_asked: Option<Asked<bool>>,
    /// The headphones refused a multipoint write: no longer offered
    mp_refused: bool,
    /// Multipoint may be turned off, as its status says
    mp_off_allowed: bool,
    /// The equalizer's band ids, in the order of `status.eq`'s bands
    eq_ids: Vec<u8>,
    /// An equalizer write waiting for its confirmation: the gains asked for
    eq_asked: Option<Asked<Vec<i16>>>,
    /// The headphones refused an equalizer write: no longer offered
    eq_refused: bool,
    status: BudsStatus,
    /// The frames sent, for the tests
    #[cfg(test)]
    sent: Vec<Vec<u8>>,
}

impl Bmap {
    fn new() -> Bmap {
        Bmap {
            frames: Frames::default(),
            watch: Watch::default(),
            stage: Stage::Ready,
            modes: Read::Waiting,
            steps: Read::Waiting,
            level: Read::Waiting,
            caps: Read::Waiting,
            generation: None,
            asked: None,
            refused: Vec::new(),
            refused_once: Vec::new(),
            heard: false,
            rounds: 0,
            again: None,
            wrong_place: false,
            mp_asked: None,
            mp_refused: false,
            mp_off_allowed: false,
            eq_ids: Vec::new(),
            eq_asked: None,
            eq_refused: false,
            status: BudsStatus::default(),
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    fn send(&mut self, out: &mut Out, frame: Vec<u8>) {
        #[cfg(test)]
        self.sent.push(frame.clone());
        out.send(frame);
    }

    /// Notifications on, then the battery, the three generations,
    /// multipoint and the equalizer read
    fn probe(&mut self, out: &mut Out) {
        let mut enable = vec![0x01];
        enable.extend(NOTIFY_BLOCKS.to_be_bytes());
        self.send(out, frame(NOTIFICATIONS, SETGET, &enable));
        self.reads(out);
    }

    /// The reads of the probe (sent again while nothing answers)
    fn reads(&mut self, out: &mut Out) {
        for f in [PRODUCT, BATTERY, AUDIO_CAPS, AUDIO_MODE, CNC, ANR, MULTIPOINT, EQ] {
            self.send(out, frame(f, GET, &[]));
        }
        self.stage = Stage::Probe(Instant::now() + PROBE_WAIT);
    }

    /// The probe's wait ended with nothing of Bose's answered: a pause
    /// before the reads are sent again, or once the pauses ran out, the
    /// place is given up
    fn settle(&mut self, now: Instant) {
        match SETTLE_AGAIN.get(usize::from(self.rounds)) {
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("Bose: nothing answered yet, asking again in {} s", pause.as_secs());
                self.again = Some(now + pause);
            }
            None => {
                tracing::info!("Bose: nothing answers in Bose's form, no noise control here");
                self.wrong_place = true;
            }
        }
    }

    /// Chooses the generation: the newest that answered; the audio modes
    /// only while their capabilities, when they answer, list Quiet and Aware
    fn decide(&mut self) {
        self.stage = Stage::Ready;
        let caps = match &self.caps {
            Read::Status(p) => audio_caps(p),
            _ => None,
        };
        if let Some((modes, flags)) = caps {
            tracing::info!("Bose: {modes} audio modes of Bose's own, flags {flags:#04X}");
        }
        let modes_listed = caps.is_none_or(|(modes, _)| modes > AWARE);
        self.generation = if modes_listed && matches!(self.modes, Read::Status(_)) {
            Some(Generation::Modes)
        } else if let Read::Status(p) = &self.steps
            && let Some(max) = steps_max(p)
        {
            Some(Generation::Steps { max })
        } else if matches!(self.level, Read::Status(_)) {
            Some(Generation::Level)
        } else {
            None
        };
        match self.generation {
            Some(g) => tracing::info!("Bose: noise control by {g:?}"),
            None => tracing::info!("Bose: no noise control answered"),
        }
        self.update();
    }

    fn read_of(&mut self, function: Function) -> Option<&mut Read> {
        match function {
            AUDIO_MODE => Some(&mut self.modes),
            CNC => Some(&mut self.steps),
            ANR => Some(&mut self.level),
            _ => None,
        }
    }

    /// The modes offered and the one in force, from what was read
    fn update(&mut self) {
        let Some(g) = self.generation else {
            self.status.noise_modes.clear();
            self.status.noise = None;
            return;
        };
        self.status.noise_modes = g.modes().into_iter().filter(|m| !self.refused.contains(m)).collect();
        let read = match g {
            Generation::Modes => &self.modes,
            Generation::Steps { .. } => &self.steps,
            Generation::Level => &self.level,
        };
        self.status.noise = match read {
            Read::Status(p) => g.mode(p),
            _ => None,
        };
        if let Some(a) = self.asked
            && self.status.noise == Some(a.mode)
        {
            self.asked = None;
        }
    }

    fn on_battery(&mut self, payload: &[u8]) {
        let level = |l: u8| (l <= 100).then_some(BudBattery { percent: l, charging: false });
        if !payload.len().is_multiple_of(4) {
            // Headphones: one level
            let single = payload.first().and_then(|&l| level(l));
            self.status.left = single;
            self.status.right = single;
            return;
        }
        for &[l, _, _, part] in payload.as_chunks::<4>().0 {
            let l = level(l);
            match part {
                0 => {
                    self.status.left = l;
                    self.status.right = l;
                }
                1 => self.status.right = l,
                2 => self.status.left = l,
                3 => self.status.case = l,
                // The buds together
                _ => {}
            }
        }
    }

    /// A status or error of multipoint
    fn on_multipoint(&mut self, f: &Frame) {
        match f.operator {
            STATUS => {
                self.status.multipoint = multipoint(&f.payload).filter(|_| !self.mp_refused);
                self.mp_off_allowed = f.payload.first().is_some_and(|b| b & MP_OFF_ALLOWED != 0);
                if self.mp_asked.is_some_and(|a| self.status.multipoint == Some(a.mode)) {
                    self.mp_asked = None;
                }
            }
            ERROR => {
                let code = f.payload.first().copied().unwrap_or(0);
                if self.mp_asked.take().is_some() {
                    tracing::info!("Bose: multipoint write refused (error {code})");
                    self.mp_refused = true;
                }
                self.status.multipoint = None;
            }
            _ => {}
        }
    }

    /// A status or error of the equalizer
    fn on_eq(&mut self, f: &Frame) {
        match f.operator {
            STATUS | RESULT => {
                let Some((ids, eq)) = eq_status(&f.payload).filter(|_| !self.eq_refused) else { return };
                if self.eq_asked.as_ref().is_some_and(|a| a.mode == eq.gains) {
                    self.eq_asked = None;
                }
                self.eq_ids = ids;
                self.status.eq = Some(eq);
            }
            ERROR => {
                let code = f.payload.first().copied().unwrap_or(0);
                if self.eq_asked.take().is_some() {
                    tracing::info!("Bose: equalizer write refused (error {code})");
                    self.eq_refused = true;
                }
                self.status.eq = None;
            }
            _ => {}
        }
    }

    fn on_frame(&mut self, f: Frame, out: &mut Out) {
        // An answer in Bose's form to one of the reads sent
        if READS.contains(&f.function) && matches!(f.operator, STATUS | ERROR | RESULT) {
            self.heard = true;
            self.again = None;
        }
        if f.function == VERSION && matches!(self.stage, Stage::Hello(_)) {
            self.probe(out);
            return;
        }
        if f.function == MULTIPOINT {
            self.on_multipoint(&f);
            return;
        }
        if f.function == EQ {
            self.on_eq(&f);
            return;
        }
        if f.function == AUDIO_CAPS {
            match f.operator {
                STATUS if audio_caps(&f.payload).is_some() => self.caps = Read::Status(f.payload),
                STATUS | ERROR if self.caps == Read::Waiting => self.caps = Read::Lacks,
                _ => {}
            }
            // Come after the generation was chosen: chosen again
            if self.stage == Stage::Ready && matches!(self.caps, Read::Status(_)) {
                self.decide();
            }
            return;
        }
        match f.operator {
            STATUS if f.function == PRODUCT => match product_id(&f.payload) {
                Some(id) => match model(id) {
                    Some(name) => tracing::info!("Bose: {name} ({id:#06X})"),
                    None => tracing::info!("Bose: product id {id:#06X}, a model not known"),
                },
                None => tracing::info!("Bose: a product id of {} bytes", f.payload.len()),
            },
            STATUS if f.function == BATTERY => self.on_battery(&f.payload),
            // A status: the value in force
            STATUS => {
                if let Some(g) = self.generation.filter(|g| g.function() == f.function)
                    && g.mode(&f.payload).is_none()
                {
                    // The modes stay offered; the one in force is none of them
                    tracing::info!("Bose: noise control reports {:02X?}, no mode of ours", f.payload);
                }
                if let Some(r) = self.read_of(f.function) {
                    *r = Read::Status(f.payload);
                }
            }
            // An audio mode start's result: the mode in force only in the
            // shape of a status (its index alone); else the read-back tells
            RESULT if f.function == AUDIO_MODE && f.payload.len() == 1 => self.modes = Read::Status(f.payload),
            RESULT => tracing::info!("Bose: a result of {} bytes, waiting for the read-back", f.payload.len()),
            ERROR => {
                let code = f.payload.first().copied().unwrap_or(0);
                let ours = self.generation.is_some_and(|g| g.function() == f.function);
                if let Some(a) = self.asked.filter(|_| ours) {
                    // A refusal may be of the moment: no longer offered
                    // only once refused a second time
                    if self.refused_once.contains(&a.mode) {
                        tracing::info!("Bose: {:?} refused again (error {code}), no longer offered", a.mode);
                        self.refused.push(a.mode);
                    } else {
                        tracing::info!("Bose: {:?} refused (error {code})", a.mode);
                        self.refused_once.push(a.mode);
                    }
                    self.asked = None;
                } else if let Some(r) = self.read_of(f.function)
                    && *r == Read::Waiting
                {
                    *r = Read::Lacks;
                }
            }
            _ => {}
        }
        if let Stage::Probe(_) = self.stage
            && [&self.modes, &self.steps, &self.level].iter().all(|r| **r != Read::Waiting)
        {
            self.decide();
        } else if self.stage == Stage::Ready {
            self.update();
        }
    }
}

impl Bmap {
    /// A frame from the headphones to another app
    fn on_watched(&mut self, f: Frame) {
        match f.operator {
            STATUS if f.function == BATTERY => {
                if !f.payload.is_empty() {
                    self.on_battery(&f.payload);
                }
            }
            STATUS if f.function == MULTIPOINT => {
                if let Some(on) = multipoint(&f.payload) {
                    self.status.multipoint = Some(on);
                }
            }
            STATUS if f.function == EQ => {
                if let Some((ids, eq)) = eq_status(&f.payload) {
                    self.eq_ids = ids;
                    self.status.eq = Some(eq);
                }
            }
            STATUS | RESULT if Watch::plausible(f.function, &f.payload) => {
                if let Some(r) = self.watch.read_of(f.function) {
                    *r = Read::Status(f.payload);
                }
            }
            ERROR if f.payload.len() == 1 => {
                let w = &mut self.watch;
                let lacking: Vec<&mut Read> = match (f.function, f.payload[0]) {
                    ((31, _), NO_BLOCK) => vec![&mut w.modes],
                    ((1, _), NO_BLOCK) => vec![&mut w.steps, &mut w.level],
                    (function, NO_FUNCTION) => w.read_of(function).into_iter().collect(),
                    _ => Vec::new(),
                };
                for r in lacking.into_iter().filter(|r| **r == Read::Waiting) {
                    *r = Read::Lacks;
                }
            }
            _ => {}
        }
    }
}

impl Protocol for Bmap {
    fn name(&self) -> &'static str {
        "Bose"
    }

    fn start(&mut self, out: &mut Out) {
        // The oldest headphones answer nothing else before it
        self.send(out, frame(VERSION, GET, &[]));
        self.stage = Stage::Hello(Instant::now() + HELLO_WAIT);
        out.status = self.status.clone();
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for f in self.frames.feed(data) {
            self.on_frame(f, out);
        }
        out.status = self.status.clone();
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let Some(write) = self.generation.and_then(|g| g.write(mode)) else { return };
        if !self.status.noise_modes.contains(&mode) {
            return;
        }
        self.send(out, write);
        self.asked = Some(Asked { mode, until: Instant::now() + CONFIRM_WAIT, read_back: false });
        out.status = self.status.clone();
    }

    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if self.status.multipoint.is_none() || self.mp_refused {
            return;
        }
        if !on && !self.mp_off_allowed {
            tracing::info!("Bose: multipoint may not be turned off on these headphones");
            return;
        }
        self.send(out, frame(MULTIPOINT, SETGET, &[u8::from(on)]));
        self.mp_asked = Some(Asked { mode: on, until: Instant::now() + CONFIRM_WAIT, read_back: false });
        out.status = self.status.clone();
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let Some(eq) = self.status.eq.as_ref().filter(|e| e.gains.len() == gains.len()) else { return };
        if self.eq_refused || self.eq_ids.len() != gains.len() {
            return;
        }
        // One frame per band changed, the value first; whole steps
        let writes: Vec<Vec<u8>> = (gains.iter().zip(&eq.gains).zip(&self.eq_ids))
            .filter(|((new, old), _)| new != old)
            .map(|((&g, _), &id)| frame(EQ, SETGET, &[(g / 10) as i8 as u8, id]))
            .collect();
        if writes.is_empty() {
            return;
        }
        for w in writes {
            self.send(out, w);
        }
        self.eq_asked = Some(Asked { mode: gains.to_vec(), until: Instant::now() + CONFIRM_WAIT, read_back: false });
        out.status = self.status.clone();
    }

    fn deadline(&self) -> Option<Instant> {
        let stage = match self.stage {
            Stage::Hello(t) | Stage::Probe(t) => Some(t),
            Stage::Ready => None,
        };
        [
            stage,
            self.again,
            self.asked.map(|a| a.until),
            self.mp_asked.map(|a| a.until),
            self.eq_asked.as_ref().map(|a| a.until),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Neither the version read nor any other read was answered in Bose's
    /// form, through every pause
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        match self.stage {
            Stage::Hello(t) if now >= t => self.probe(out),
            Stage::Probe(t) if now >= t => {
                self.decide();
                if !self.heard {
                    self.settle(now);
                }
            }
            _ => {}
        }
        if self.again.is_some_and(|t| now >= t) {
            self.again = None;
            // Reads only: the version first, as the oldest headphones need it
            self.send(out, frame(VERSION, GET, &[]));
            self.reads(out);
        }
        if let Some(a) = self.asked
            && now >= a.until
        {
            match self.generation {
                Some(g) if !a.read_back => {
                    self.send(out, frame(g.function(), GET, &[]));
                    self.asked = Some(Asked { until: now + CONFIRM_WAIT, read_back: true, ..a });
                }
                _ => {
                    tracing::info!("Bose: {:?} not confirmed", a.mode);
                    self.asked = None;
                }
            }
        }
        if let Some(a) = self.mp_asked
            && now >= a.until
        {
            if a.read_back {
                tracing::info!("Bose: multipoint write not confirmed");
                self.mp_asked = None;
            } else {
                self.send(out, frame(MULTIPOINT, GET, &[]));
                self.mp_asked = Some(Asked { until: now + CONFIRM_WAIT, read_back: true, ..a });
            }
        }
        if let Some(a) = self.eq_asked.take_if(|a| now >= a.until) {
            if a.read_back {
                tracing::info!("Bose: equalizer write not confirmed");
            } else {
                self.send(out, frame(EQ, GET, &[]));
                self.eq_asked = Some(Asked { until: now + CONFIRM_WAIT, read_back: true, ..a });
            }
        }
        out.status = self.status.clone();
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for f in self.watch.buds.feed(data) {
            self.on_watched(f);
        }
        self.status.noise = self.watch.mode();
        out.status = self.status.clone();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// A protocol past the version read, its probe sent
    fn probed() -> (Bmap, Out) {
        let mut b = Bmap::new();
        let mut out = Out::default();
        b.start(&mut out);
        b.received(&hex("00 01 03 05 31 2E 31 2E 30"), &mut out);
        (b, out)
    }

    #[test]
    fn frames_sent() {
        assert_eq!(frame(VERSION, GET, &[]), hex("00 01 01 00"));
        assert_eq!(frame(BATTERY, GET, &[]), hex("02 02 01 00"));
        assert_eq!(frame(AUDIO_MODE, GET, &[]), hex("1F 03 01 00"));
        assert_eq!(frame(ANR, GET, &[]), hex("01 06 01 00"));
        assert_eq!(frame(CNC, GET, &[]), hex("01 05 01 00"));
        assert_eq!(Generation::Level.write(NoiseMode::NoiseCancellation), Some(hex("01 06 02 01 01")));
        assert_eq!(Generation::Level.write(NoiseMode::Off), Some(hex("01 06 02 01 00")));
        assert_eq!(Generation::Modes.write(NoiseMode::NoiseCancellation), Some(hex("1F 03 05 02 00 00")));
        assert_eq!(Generation::Modes.write(NoiseMode::Transparency), Some(hex("1F 03 05 02 01 00")));
        assert_eq!(Generation::Steps { max: 10 }.write(NoiseMode::NoiseCancellation), Some(hex("01 05 02 02 00 01")));
        assert_eq!(Generation::Steps { max: 10 }.write(NoiseMode::Transparency), Some(hex("01 05 02 02 0A 01")));
        // No off in the newer generations, no adaptive anywhere
        assert_eq!(Generation::Modes.write(NoiseMode::Off), None);
        assert_eq!(Generation::Steps { max: 10 }.write(NoiseMode::Off), None);
        assert_eq!(Generation::Level.write(NoiseMode::Adaptive), None);
    }

    #[test]
    fn start_reads_the_version_then_probes() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        b.start(&mut out);
        assert_eq!(b.sent, [hex("00 01 01 00")]);
        b.received(&hex("00 01 03 05 31 2E 31 2E 30"), &mut out);
        assert_eq!(
            b.sent[1..],
            [
                hex("09 02 02 05 01 80 00 02 27"),
                hex("00 03 01 00"),
                hex("02 02 01 00"),
                hex("1F 02 01 00"),
                hex("1F 03 01 00"),
                hex("01 05 01 00"),
                hex("01 06 01 00"),
                hex("01 0A 01 00"),
                hex("01 07 01 00")
            ]
        );
        // No version answer: the rest goes anyway
        let mut b = Bmap::new();
        b.start(&mut out);
        b.timer(Instant::now() + HELLO_WAIT, &mut out);
        assert_eq!(b.sent.len(), 10);
    }

    #[test]
    fn frames_in_pieces_and_together() {
        let mut f = Frames::default();
        assert!(f.feed(&hex("01 06 03")).is_empty());
        let got = f.feed(&hex("02 01 0B 1F 03 03 01 01"));
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], Frame { function: ANR, operator: STATUS, payload: hex("01 0B") });
        assert_eq!(got[1], Frame { function: AUDIO_MODE, operator: STATUS, payload: hex("01") });
        assert!(f.feed(&hex("01")).is_empty());
        assert_eq!(f.feed(&hex("01 03 00")), [Frame { function: (1, 1), operator: STATUS, payload: vec![] }]);
    }

    #[test]
    fn older_headphones_by_their_level() {
        let (mut b, mut out) = probed();
        // Neither audio modes nor steps, a level of high
        b.received(&hex("1F 03 04 01 03 01 05 04 01 04 01 06 03 02 01 0B"), &mut out);
        assert_eq!(b.generation, Some(Generation::Level));
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Low: a level not offered
        b.received(&hex("01 06 03 02 03 0B"), &mut out);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn steps_headphones() {
        let (mut b, mut out) = probed();
        b.received(&hex("1F 03 04 01 03 01 05 03 03 0B 03 01 01 06 04 01 04"), &mut out);
        assert_eq!(b.generation, Some(Generation::Steps { max: 10 }));
        assert_eq!(out.status.noise_modes, [NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        // Step 3: between
        assert_eq!(out.status.noise, None);
        b.sent.clear();
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(b.sent, [hex("01 05 02 02 00 01")]);
        assert_eq!(out.status.noise, None);
        b.received(&hex("01 05 03 03 0B 00 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(b.asked.is_none());
        b.received(&hex("01 05 03 03 0B 0A 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn audio_modes_come_first() {
        let (mut b, mut out) = probed();
        // Steps answer too (as on headphones with both), audio mode Aware
        b.received(&hex("01 05 03 03 0B 00 03 01 06 04 01 04 1F 03 03 01 01"), &mut out);
        assert_eq!(b.generation, Some(Generation::Modes));
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        b.sent.clear();
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(b.sent, [hex("1F 03 05 02 00 00")]);
        // Not confirmed: read back once, then given up
        let t = Instant::now() + CONFIRM_WAIT;
        b.timer(t, &mut out);
        assert_eq!(b.sent[1], hex("1F 03 01 00"));
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        b.timer(t + CONFIRM_WAIT, &mut out);
        assert!(b.asked.is_none());
        assert_eq!(b.sent.len(), 2);
        // A change on the headphones (a custom mode, then Quiet)
        b.received(&hex("1F 03 03 01 04"), &mut out);
        assert_eq!(out.status.noise, None);
        b.received(&hex("1F 03 03 01 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn a_refused_write_is_no_longer_offered() {
        let (mut b, mut out) = probed();
        b.received(&hex("1F 03 03 01 00 01 05 04 01 03 01 06 04 01 04"), &mut out);
        // Was: no longer offered after one refusal. Now after the second.
        b.set_noise(NoiseMode::Transparency, &mut out);
        b.received(&hex("1F 03 04 01 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        assert!(b.asked.is_none());
        b.set_noise(NoiseMode::Transparency, &mut out);
        b.received(&hex("1F 03 04 01 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::NoiseCancellation]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(b.asked.is_none());
        // Not offered now: nothing sent
        let n = b.sent.len();
        b.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(b.sent.len(), n);
    }

    #[test]
    fn a_start_result_only_in_the_status_shape() {
        let (mut b, mut out) = probed();
        b.received(&hex("1F 03 03 01 01 01 05 04 01 03 01 06 04 01 04"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Was: any result taken as the mode. Another shape: not taken
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        b.received(&hex("1F 03 06 02 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert!(b.asked.is_some());
        b.received(&hex("1F 03 06 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // The index alone: taken
        b.received(&hex("1F 03 06 01 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(b.asked.is_none());
        // A result of another function never sets a mode
        let (mut b, mut out) = probed();
        b.received(&hex("1F 03 04 01 03 01 05 04 01 04 01 06 03 02 01 0B"), &mut out);
        b.received(&hex("01 06 06 01 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn nothing_in_bose_form_gives_the_place_up() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        b.start(&mut out);
        b.timer(Instant::now() + HELLO_WAIT, &mut out);
        let mut t = Instant::now() + HELLO_WAIT + PROBE_WAIT;
        b.timer(t, &mut out);
        for pause in SETTLE_AGAIN {
            assert_eq!(b.deadline(), Some(t + pause));
            assert!(!b.wrong_place());
            b.sent.clear();
            t += pause;
            b.timer(t, &mut out);
            // Reads only: no second notification write
            assert_eq!(b.sent.len(), 9);
            assert!(b.sent.iter().all(|f| f[2] == GET));
            t += PROBE_WAIT;
            b.timer(t, &mut out);
        }
        assert!(b.wrong_place());
        assert_eq!(b.deadline(), None);
        // An error answer is Bose's form: the place is kept
        let mut b = Bmap::new();
        b.start(&mut out);
        b.timer(Instant::now() + HELLO_WAIT, &mut out);
        b.received(&hex("1F 03 04 01 03"), &mut out);
        b.timer(Instant::now() + HELLO_WAIT + PROBE_WAIT, &mut out);
        assert!(!b.wrong_place());
        assert_eq!(b.deadline(), None);
    }

    #[test]
    fn no_answer_no_noise_control() {
        let (mut b, mut out) = probed();
        b.timer(Instant::now() + PROBE_WAIT, &mut out);
        assert_eq!(b.generation, None);
        assert!(out.status.noise_modes.is_empty());
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        b.set_multipoint(true, &mut out);
        assert_eq!(b.sent.len(), 10);
        assert_eq!(b.deadline(), None);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn battery() {
        let (mut b, mut out) = probed();
        // Headphones, one byte
        b.received(&hex("02 02 03 01 50"), &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(80));
        assert_eq!(out.status.right.map(|l| l.percent), Some(80));
        assert_eq!(out.status.case, None);
        // Headphones, one record
        b.received(&hex("02 02 03 04 14 FF FF 00"), &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(20));
        // Earbuds: right, left, case and both
        b.received(&hex("02 02 03 10 3C FF FF 01 3A FF FF 02 50 FF FF 03 3C FF FF 04"), &mut out);
        assert_eq!(out.status.right.map(|l| l.percent), Some(60));
        assert_eq!(out.status.left.map(|l| l.percent), Some(58));
        assert_eq!(out.status.case.map(|l| l.percent), Some(80));
        // Unknown level
        b.received(&hex("02 02 03 04 FF FF FF 03"), &mut out);
        assert_eq!(out.status.case, None);
    }

    #[test]
    fn multipoint_read_and_written() {
        let (mut b, mut out) = probed();
        b.received(&hex("1F 03 03 01 00 01 05 04 01 03 01 06 04 01 04"), &mut out);
        // On, and the headphones have the setting
        b.received(&hex("01 0A 03 01 07"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        b.sent.clear();
        b.set_multipoint(false, &mut out);
        assert_eq!(b.sent, [hex("01 0A 02 01 00")]);
        // Shown only once the headphones answer
        assert_eq!(out.status.multipoint, Some(true));
        b.received(&hex("01 0A 03 01 06"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(b.mp_asked.is_none());
        assert_eq!(b.deadline(), None);
        // On again: no answer, read back once, then given up
        b.set_multipoint(true, &mut out);
        assert_eq!(b.sent[1], hex("01 0A 02 01 01"));
        let t = Instant::now() + CONFIRM_WAIT;
        b.timer(t, &mut out);
        assert_eq!(b.sent[2], hex("01 0A 01 00"));
        b.timer(t + CONFIRM_WAIT, &mut out);
        assert!(b.mp_asked.is_none());
        assert_eq!(b.sent.len(), 3);
        assert_eq!(out.status.multipoint, Some(false));
        // A change made elsewhere (the maker's app on a phone)
        b.received(&hex("01 0A 03 01 07"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // The noise mode is untouched
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn multipoint_not_offered_without_the_setting() {
        let (mut b, mut out) = probed();
        // The setting's bit clear
        b.received(&hex("01 0A 03 01 00"), &mut out);
        assert_eq!(out.status.multipoint, None);
        // A function the headphones lack
        b.received(&hex("01 0A 04 01 04"), &mut out);
        assert_eq!(out.status.multipoint, None);
        let n = b.sent.len();
        b.set_multipoint(true, &mut out);
        assert_eq!(b.sent.len(), n);
    }

    #[test]
    fn a_refused_multipoint_write_is_no_longer_offered() {
        let (mut b, mut out) = probed();
        b.received(&hex("01 0A 03 01 06"), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        b.set_multipoint(true, &mut out);
        b.received(&hex("01 0A 04 01 06"), &mut out);
        assert_eq!(out.status.multipoint, None);
        assert!(b.mp_asked.is_none());
        // A later status does not bring the offer back
        b.received(&hex("01 0A 03 01 06"), &mut out);
        assert_eq!(out.status.multipoint, None);
        let n = b.sent.len();
        b.set_multipoint(true, &mut out);
        assert_eq!(b.sent.len(), n);
    }

    /// Feeds another app's traffic: requests and the headphones' frames
    fn watch(b: &mut Bmap, out: &mut Out, steps: &[(bool, &str)]) {
        for &(from_earbuds, bytes) in steps {
            b.observe(&hex(bytes), from_earbuds, out);
        }
    }

    #[test]
    fn watched_audio_modes_in_pieces_and_interleaved() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        watch(
            &mut b,
            &mut out,
            &[
                (false, "1F 03 01"),
                (true, "02 02 03 10 3C FF FF 01 3C FF"),
                // The app's frame ends in the middle of the headphones' one
                (false, "00 02 02 01 00"),
                (true, "FF 02 50 FF FF 03 3C FF FF 04 1F 03"),
                (true, "03 01 01"),
            ],
        );
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        assert_eq!(out.status.left.map(|l| l.percent), Some(60));
        assert_eq!(out.status.case.map(|l| l.percent), Some(80));
        assert!(out.status.noise_modes.is_empty());
        assert!(b.sent.is_empty());
        // The app asks for Quiet: nothing shown until the headphones report it
        watch(&mut b, &mut out, &[(false, "1F 03 05 02 00 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        watch(&mut b, &mut out, &[(true, "1F 03 06 01 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A change on the headphones: a notification of Aware
        watch(&mut b, &mut out, &[(true, "1F 03 03 01 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn watched_older_generations_need_the_newer_ones_lacking() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        // Steps alone: the headphones may still have audio modes
        watch(&mut b, &mut out, &[(true, "01 05 03 03 0B 00 01")]);
        assert_eq!(out.status.noise, None);
        watch(&mut b, &mut out, &[(true, "1F 03 04 01 03")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        watch(&mut b, &mut out, &[(true, "01 05 03 03 0B 03 01")]);
        assert_eq!(out.status.noise, None);

        // A level: only once neither newer generation exists
        let mut b = Bmap::new();
        watch(&mut b, &mut out, &[(true, "01 06 03 02 01 0B 1F 03 04 01 03")]);
        assert_eq!(out.status.noise, None);
        // A refused write (invalid data) does not tell the steps are lacking
        watch(&mut b, &mut out, &[(true, "01 05 04 01 06")]);
        assert_eq!(out.status.noise, None);
        watch(&mut b, &mut out, &[(true, "01 05 04 01 04")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        watch(&mut b, &mut out, &[(true, "01 06 03 02 00 0B")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
    }

    #[test]
    fn watched_multipoint() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        // The app's write proves nothing
        watch(&mut b, &mut out, &[(false, "01 0A 02 01 00")]);
        assert_eq!(out.status.multipoint, None);
        watch(&mut b, &mut out, &[(true, "01 0A 03"), (true, "01 06")]);
        assert_eq!(out.status.multipoint, Some(false));
        // Wrong size, no setting bit: ignored
        watch(&mut b, &mut out, &[(true, "01 0A 03 02 07 00 01 0A 03 01 01")]);
        assert_eq!(out.status.multipoint, Some(false));
        watch(&mut b, &mut out, &[(true, "01 0A 03 01 07")]);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(b.sent.is_empty());
    }

    fn eq_of(b: &Bmap) -> (Vec<i16>, Vec<EqBand>) {
        let eq = b.status.eq.clone().expect("an equalizer");
        assert!(eq.presets.is_empty());
        assert_eq!(eq.preset, None);
        (eq.gains, eq.bands)
    }

    #[test]
    fn equalizer_read() {
        let (mut b, mut out) = probed();
        assert_eq!(out.status.eq, None);
        // Bass 0, mid -2, treble -6, each -10 to +10
        b.received(&hex("01 07 03 0C F6 0A 00 00 F6 0A FE 01 F6 0A FA 02"), &mut out);
        let (gains, bands) = eq_of(&b);
        assert_eq!(gains, [0, -20, -60]);
        assert_eq!(bands, [EqBand { hz: 0, min: -100, max: 100, step: 10 }; 3]);
        assert_eq!(out.status.eq, b.status.eq);
        // Bands matched by their id, not their place
        b.received(&hex("01 07 03 0C F8 08 01 02 F6 0A 03 00 F6 0A 04 01"), &mut out);
        let (gains, bands) = eq_of(&b);
        assert_eq!(gains, [30, 40, 10]);
        assert_eq!(bands[2], EqBand { hz: 0, min: -80, max: 80, step: 10 });
        // Implausible statuses change nothing: a gain out of range, an id twice
        b.received(&hex("01 07 03 0C F6 0A 0C 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        b.received(&hex("01 07 03 08 F6 0A 00 00 F6 0A 00 00"), &mut out);
        assert_eq!(eq_of(&b).0, [30, 40, 10]);
        // Headphones without it
        let (mut b, mut out) = probed();
        b.received(&hex("01 07 04 01 04"), &mut out);
        assert_eq!(out.status.eq, None);
        let n = b.sent.len();
        b.set_eq_gains(&[0, 0, 0], &mut out);
        assert_eq!(b.sent.len(), n);
    }

    #[test]
    fn equalizer_written() {
        let (mut b, mut out) = probed();
        b.received(&hex("01 07 03 0C F6 0A 02 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        b.sent.clear();
        // Bass +2 to +3: one frame, the value first
        b.set_eq_gains(&[30, 40, 0], &mut out);
        assert_eq!(b.sent, [hex("01 07 02 02 03 00")]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [20, 40, 0]);
        b.received(&hex("01 07 03 0C F6 0A 03 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 40, 0]);
        assert!(b.eq_asked.is_none());
        // Back to +2
        b.set_eq_gains(&[20, 40, 0], &mut out);
        assert_eq!(b.sent[1], hex("01 07 02 02 02 00"));
        b.received(&hex("01 07 03 0C F6 0A 02 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        assert!(b.eq_asked.is_none());
        // Nothing changed: nothing sent
        b.set_eq_gains(&[20, 40, 0], &mut out);
        assert_eq!(b.sent.len(), 2);
        // Flat: the two bands not at 0
        b.sent.clear();
        b.set_eq_gains(&[0, 0, 0], &mut out);
        assert_eq!(b.sent, [hex("01 07 02 02 00 00"), hex("01 07 02 02 00 01")]);
        // The first answer is not the gains asked for: still waiting
        b.received(&hex("01 07 03 0C F6 0A 00 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        assert!(b.eq_asked.is_some());
        b.received(&hex("01 07 03 0C F6 0A 00 00 F6 0A 00 01 F6 0A 00 02"), &mut out);
        assert!(b.eq_asked.is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0, 0, 0]);
        // Negative values; no answer: read back once, then given up
        b.sent.clear();
        b.set_eq_gains(&[0, -20, -60], &mut out);
        assert_eq!(b.sent, [hex("01 07 02 02 FE 01"), hex("01 07 02 02 FA 02")]);
        let t = Instant::now() + CONFIRM_WAIT;
        b.timer(t, &mut out);
        assert_eq!(b.sent[2], hex("01 07 01 00"));
        b.timer(t + CONFIRM_WAIT, &mut out);
        assert!(b.eq_asked.is_none());
        assert_eq!(b.sent.len(), 3);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0, 0, 0]);
        // A change made elsewhere shows
        b.received(&hex("01 07 03 0C F6 0A 01 00 F6 0A 00 01 F6 0A 00 02"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [10, 0, 0]);
    }

    #[test]
    fn a_refused_equalizer_write_is_no_longer_offered() {
        let (mut b, mut out) = probed();
        b.received(&hex("01 07 03 0C F6 0A 00 00 F6 0A 00 01 F6 0A 00 02"), &mut out);
        b.set_eq_gains(&[10, 0, 0], &mut out);
        b.received(&hex("01 07 04 01 06"), &mut out);
        assert_eq!(out.status.eq, None);
        assert!(b.eq_asked.is_none());
        b.received(&hex("01 07 03 0C F6 0A 00 00 F6 0A 00 01 F6 0A 00 02"), &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn watched_equalizer() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        // The app's write proves nothing
        watch(&mut b, &mut out, &[(false, "01 07 02 02 03 00")]);
        assert_eq!(out.status.eq, None);
        watch(&mut b, &mut out, &[(true, "01 07 03 0C F6 0A 03 00"), (true, "F6 0A 04 01 F6 0A 00 02")]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 40, 0]);
        // Garbage of that function: ignored
        watch(&mut b, &mut out, &[(true, "01 07 03 04 0A F6 00 00")]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 40, 0]);
        assert!(b.sent.is_empty());
    }

    #[test]
    fn watched_garbage_changes_nothing() {
        let mut b = Bmap::new();
        let mut out = Out::default();
        watch(&mut b, &mut out, &[(true, "1F 03 03 01 00")]);
        // Unknown functions, statuses of the wrong size, a short error
        watch(&mut b, &mut out, &[(true, "05 01 03 02 AA BB 1F 03 03 02 01 00 01 05 03 03 0B 0C 01 1F 03 04 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The app's bytes never count
        watch(&mut b, &mut out, &[(false, "1F 03 03 01 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // A protocol state not seen: nothing to show
        let mut b = Bmap::new();
        let mut out = Out::default();
        watch(&mut b, &mut out, &[(true, "00 01 03 05 31 2E 31 2E 30"), (true, "FF FF FF")]);
        assert_eq!(out.status, BudsStatus::default());
    }

    #[test]
    fn the_capabilities_choose_the_audio_modes() {
        // QuietComfort Ultra Headphones (2nd Gen): 4 modes of Bose's own
        let (mut b, mut out) = probed();
        b.received(&hex("1F 02 03 07 04 07 00 00 00 7F 02"), &mut out);
        b.received(&hex("1F 03 03 01 00 01 05 04 01 04 01 06 04 01 04"), &mut out);
        assert_eq!(b.generation, Some(Generation::Modes));
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // QuietComfort Headphones: 2 modes of Bose's own
        let (mut b, mut out) = probed();
        b.received(&hex("1F 02 03 06 02 02 00 00 00 09 1F 03 03 01 03 01 05 04 01 04 01 06 04 01 04"), &mut out);
        assert_eq!(b.generation, Some(Generation::Modes));
        assert_eq!(out.status.noise, None);
        // Capabilities without Aware: the steps, though the audio mode answers
        let (mut b, mut out) = probed();
        b.received(&hex("1F 02 03 06 01 00 00 00 00 01"), &mut out);
        b.received(&hex("1F 03 03 01 00 01 05 03 03 0B 00 01 01 06 04 01 04"), &mut out);
        assert_eq!(b.generation, Some(Generation::Steps { max: 10 }));
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The same capabilities after the generation was chosen: chosen again
        let (mut b, mut out) = probed();
        b.received(&hex("1F 03 03 01 00 01 05 03 03 0B 00 01 01 06 04 01 04"), &mut out);
        assert_eq!(b.generation, Some(Generation::Modes));
        b.received(&hex("1F 02 03 06 01 00 00 00 00 01"), &mut out);
        assert_eq!(b.generation, Some(Generation::Steps { max: 10 }));
        // Capabilities refused, cut short, or never answered: as before
        for caps in [Some("1F 02 04 01 04"), Some("1F 02 03 02 04 07"), Some("1F 02 03 00"), None] {
            let (mut b, mut out) = probed();
            if let Some(c) = caps {
                b.received(&hex(c), &mut out);
            }
            b.received(&hex("1F 03 03 01 01 01 05 03 03 0B 00 01 01 06 04 01 04"), &mut out);
            assert_eq!(b.generation, Some(Generation::Modes), "{caps:?}");
            assert_eq!(out.status.noise, Some(NoiseMode::Transparency), "{caps:?}");
        }
        // Capabilities listing the audio modes, which do not answer: the steps
        let (mut b, mut out) = probed();
        b.received(
            &hex("1F 02 03 07 04 07 00 00 00 7F 02 1F 03 04 01 04 01 05 03 03 0B 0A 01 01 06 04 01 04"),
            &mut out,
        );
        assert_eq!(b.generation, Some(Generation::Steps { max: 10 }));
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
    }

    #[test]
    fn product_ids() {
        assert_eq!(frame(PRODUCT, GET, &[]), hex("00 03 01 00"));
        assert_eq!(product_id(&hex("40 82 01")), Some(0x4082));
        assert_eq!(model(0x4082), Some("QuietComfort Ultra Headphones (2nd Gen)"));
        assert_eq!(model(0x4024), Some("Noise Cancelling Headphones 700"));
        assert_eq!(model(0x4066), Some("QuietComfort Ultra Headphones"));
        assert_eq!(model(0x4075), Some("QuietComfort Headphones"));
        assert_eq!(model(0x4020), Some("QuietComfort 35 II"));
        assert_eq!(model(0x1234), None);
        assert_eq!(product_id(&hex("40 82")), None);
        assert_eq!(product_id(&[]), None);
        // Every id once
        let mut ids: Vec<u16> = MODELS.iter().map(|m| m.0).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MODELS.len());
        // Its status changes nothing shown, whatever its shape
        let (mut b, mut out) = probed();
        b.received(&hex("00 03 03 03 40 82 01 00 03 03 01 40 00 03 04 01 04"), &mut out);
        assert_eq!(out.status, BudsStatus::default());
    }

    #[test]
    fn multipoint_turned_off_only_where_allowed() {
        let (mut b, mut out) = probed();
        // On, the setting there, turning it off not allowed
        b.received(&hex("01 0A 03 01 03"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        b.sent.clear();
        b.set_multipoint(false, &mut out);
        assert!(b.sent.is_empty());
        assert!(b.mp_asked.is_none());
        // Off (from elsewhere): may be turned on
        b.received(&hex("01 0A 03 01 02"), &mut out);
        b.set_multipoint(true, &mut out);
        assert_eq!(b.sent, [hex("01 0A 02 01 01")]);
        // Allowed once a status says so
        b.received(&hex("01 0A 03 01 07"), &mut out);
        b.set_multipoint(false, &mut out);
        assert_eq!(b.sent[1], hex("01 0A 02 01 00"));
    }

    #[test]
    fn examples_of_real_headphones() {
        let (mut b, mut out) = probed();
        // QuietComfort Ultra Headphones (2nd Gen): battery 90 %, the
        // equalizer's bass 0, mid -2, treble -6, multipoint on
        b.received(&hex("02 02 03 04 5A FF FF 00"), &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(90));
        assert_eq!(out.status.right.map(|l| l.percent), Some(90));
        b.received(&hex("01 07 03 0C F6 0A 00 00 F6 0A FE 01 F6 0A FA 02"), &mut out);
        let eq = out.status.eq.clone().unwrap();
        assert_eq!(eq.gains, [0, -20, -60]);
        assert_eq!(eq.bands[0], EqBand { hz: 0, min: -100, max: 100, step: 10 });
        b.received(&hex("01 0A 03 01 07"), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // Earbuds: right 70, left 75, case 100
        b.received(&hex("02 02 03 0C 46 FF FF 01 4B FF FF 02 64 FF FF 03"), &mut out);
        assert_eq!(
            [out.status.left, out.status.right, out.status.case].map(|l| l.map(|l| l.percent)),
            [Some(75), Some(70), Some(100)]
        );
        // The bass to +3 on the QuietComfort Headphones
        b.sent.clear();
        b.received(&hex("01 07 03 0C F6 0A 02 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        b.set_eq_gains(&[30, 40, 0], &mut out);
        assert_eq!(b.sent, [hex("01 07 02 02 03 00")]);
        b.received(&hex("01 07 03 0C F6 0A 03 00 F6 0A 04 01 F6 0A 00 02"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [30, 40, 0]);
        assert!(b.eq_asked.is_none());
    }

    /// Never an operator 0 write (it needs authentication), and none of the
    /// functions that power off, reset, change links, update firmware or
    /// switch LE Audio: only the writes of the features offered
    #[test]
    fn writes_are_only_those_of_the_features_offered() {
        let (mut b, mut out) = probed();
        b.received(&hex("1F 02 03 07 04 07 00 00 00 7F 02 1F 03 03 01 00 01 05 04 01 04 01 06 04 01 04"), &mut out);
        b.received(&hex("01 0A 03 01 07 01 07 03 0C F6 0A 00 00 F6 0A FE 01 F6 0A FA 02"), &mut out);
        let mut t = Instant::now();
        for m in [NoiseMode::Transparency, NoiseMode::NoiseCancellation, NoiseMode::Off, NoiseMode::Adaptive] {
            b.set_noise(m, &mut out);
            t += CONFIRM_WAIT * 2;
            b.timer(t, &mut out);
        }
        b.set_multipoint(false, &mut out);
        b.set_multipoint(true, &mut out);
        b.set_eq_gains(&[100, -100, 50], &mut out);
        for _ in 0..3 {
            t += CONFIRM_WAIT * 2;
            b.timer(t, &mut out);
        }
        // The older generations too
        for answers in
            ["1F 03 04 01 03 01 05 03 03 0B 00 01 01 06 04 01 04", "1F 03 04 01 03 01 05 04 01 04 01 06 03 02 01 0B"]
        {
            let (mut o, mut out) = probed();
            o.received(&hex(answers), &mut out);
            for m in [NoiseMode::Transparency, NoiseMode::NoiseCancellation, NoiseMode::Off] {
                o.set_noise(m, &mut out);
            }
            b.sent.extend(o.sent);
        }
        let frames = Frames::default().feed(&b.sent.concat());
        assert_eq!(frames.len(), b.sent.len());
        let allowed: [(Function, u8); 7] = [
            (NOTIFICATIONS, SETGET),
            (AUDIO_MODE, START),
            (CNC, SETGET),
            (ANR, SETGET),
            (MULTIPOINT, SETGET),
            (EQ, SETGET),
            ((0, 0), GET),
        ];
        for f in &frames {
            assert_ne!(f.operator, 0, "{:?}", f.function);
            assert!(
                f.operator == GET || allowed.contains(&(f.function, f.operator)),
                "{:?} operator {}",
                f.function,
                f.operator
            );
            // Power, links, firmware, debug, authentication, LE Audio
            assert!(![3, 4, 7, 8, 12, 13, 18].contains(&f.function.0), "{:?}", f.function);
            assert_ne!(f.function, (1, 37));
            assert_ne!(f.function, (31, 9));
        }
    }
}

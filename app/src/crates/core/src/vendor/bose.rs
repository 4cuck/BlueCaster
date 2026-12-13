//! Bose headphones and earbuds: noise control and the battery over Bose's
//! control protocol on the serial port service.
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
//! headphones of the oldest generation need first, all three are read; the
//! newest generation that answers is the one used, whatever the model. A
//! read answered with an error is a generation the headphones lack; none
//! answered: no noise control is offered. A mode whose write is refused is
//! no longer offered.
//!
//! Notifications are turned on for the blocks read, so a change made on
//! the headphones shows. A mode is shown once the headphones report it; a
//! write not confirmed in [`CONFIRM_WAIT`] is read back once. The battery
//! is read as one level (headphones, shown for both sides) or one per bud
//! and the case.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode comes from the headphones' statuses, read by the newest
//! generation that reported one. An older generation counts only once the
//! headphones said they lack the newer ones; until then no mode is shown.
//!
//! Not tried with real headphones yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, BudsStatus, NoiseMode};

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
const CNC: Function = (1, 5);
const ANR: Function = (1, 6);
const BATTERY: Function = (2, 2);
const NOTIFICATIONS: Function = (9, 2);
const AUDIO_MODE: Function = (31, 3);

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

/// How long the version read is waited for before the rest is sent anyway
const HELLO_WAIT: Duration = Duration::from_secs(1);
/// How long the reads of the three generations are waited for
const PROBE_WAIT: Duration = Duration::from_secs(3);
/// How long a write waits for its confirmation, and then the read-back
const CONFIRM_WAIT: Duration = Duration::from_secs(2);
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
struct Asked {
    mode: NoiseMode,
    until: Instant,
    read_back: bool,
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
    generation: Option<Generation>,
    asked: Option<Asked>,
    refused: Vec<NoiseMode>,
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
            generation: None,
            asked: None,
            refused: Vec::new(),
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

    /// Notifications on, then the battery and the three generations read
    fn probe(&mut self, out: &mut Out) {
        let mut enable = vec![0x01];
        enable.extend(NOTIFY_BLOCKS.to_be_bytes());
        self.send(out, frame(NOTIFICATIONS, SETGET, &enable));
        for f in [BATTERY, AUDIO_MODE, CNC, ANR] {
            self.send(out, frame(f, GET, &[]));
        }
        self.stage = Stage::Probe(Instant::now() + PROBE_WAIT);
    }

    /// Chooses the generation: the newest that answered
    fn decide(&mut self) {
        self.stage = Stage::Ready;
        self.generation = if matches!(self.modes, Read::Status(_)) {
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

    fn on_frame(&mut self, f: Frame, out: &mut Out) {
        if f.function == VERSION && matches!(self.stage, Stage::Hello(_)) {
            self.probe(out);
            return;
        }
        match f.operator {
            STATUS if f.function == BATTERY => self.on_battery(&f.payload),
            // A status, or a write's result: the value in force
            STATUS | RESULT => {
                if let Some(r) = self.read_of(f.function) {
                    *r = Read::Status(f.payload);
                }
            }
            ERROR => {
                let code = f.payload.first().copied().unwrap_or(0);
                let ours = self.generation.is_some_and(|g| g.function() == f.function);
                if let Some(a) = self.asked.filter(|_| ours) {
                    tracing::info!("Bose: {:?} refused (error {code})", a.mode);
                    self.refused.push(a.mode);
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

    fn deadline(&self) -> Option<Instant> {
        let stage = match self.stage {
            Stage::Hello(t) | Stage::Probe(t) => Some(t),
            Stage::Ready => None,
        };
        [stage, self.asked.map(|a| a.until)].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        match self.stage {
            Stage::Hello(t) if now >= t => self.probe(out),
            Stage::Probe(t) if now >= t => self.decide(),
            _ => {}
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
                hex("02 02 01 00"),
                hex("1F 03 01 00"),
                hex("01 05 01 00"),
                hex("01 06 01 00")
            ]
        );
        // No version answer: the rest goes anyway
        let mut b = Bmap::new();
        b.start(&mut out);
        b.timer(Instant::now() + HELLO_WAIT, &mut out);
        assert_eq!(b.sent.len(), 6);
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
    fn no_answer_no_noise_control() {
        let (mut b, mut out) = probed();
        b.timer(Instant::now() + PROBE_WAIT, &mut out);
        assert_eq!(b.generation, None);
        assert!(out.status.noise_modes.is_empty());
        b.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(b.sent.len(), 6);
        assert_eq!(b.deadline(), None);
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
}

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
//! transparency on the ACCENTUM models (feature 12). Momentum 4 adds
//! adaptive noise cancellation as one of the modes in a list of (mode,
//! state) pairs (feature 13, mode 3). All three are read at the start; what
//! answers is what is offered, whatever the model: noise cancellation's
//! switch brings Off and Noise cancellation, the transparency switch
//! Transparency, an adaptive pair Adaptive. Without the noise cancellation
//! switch nothing is offered. A mode whose write is refused is no longer
//! offered.
//!
//! Notifications are asked for the battery, noise cancellation and
//! transparency, so a change made on the headphones shows. After a write
//! the switches are read back; a mode is shown once the headphones report
//! it. The battery is one level, shown for both sides.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode comes from the switches the headphones report. It is shown only
//! once every switch it depends on is known (transparency's, read or
//! lacking; adaptive's, while noise cancellation is on).
//!
//! Sennheiser's older headphones speak other protocols, on other services:
//! they are not controlled. Not tried with real headphones yet: used only
//! in developer mode ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, BudsStatus, NoiseMode};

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

/// Features whose notifications are asked for: battery, transparency,
/// noise cancellation
const NOTIFY: [u8; 3] = [3, 12, 13];
/// The mode of adaptive noise cancellation in the pairs
const ADAPTIVE: u8 = 3;

/// How long the reads are waited for
const PROBE_WAIT: Duration = Duration::from_secs(3);
/// How long a write waits for its confirmation, and then the read-back
const CONFIRM_WAIT: Duration = Duration::from_secs(2);
/// Bytes kept while no packet fits (more: not this protocol)
const MAX_BUFFER: usize = 1024;

fn packet(command: u16, payload: &[u8]) -> Vec<u8> {
    let mut p = vec![START, VERSION, 0x00, payload.len() as u8];
    p.extend(VENDOR.to_be_bytes());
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

/// A write that waits for its confirmation
#[derive(Debug, Clone, Copy)]
struct Asked {
    mode: NoiseMode,
    until: Instant,
    read_back: bool,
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
    refused: Vec<NoiseMode>,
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
            status: BudsStatus::default(),
            #[cfg(test)]
            sent: Vec::new(),
        }
    }

    fn send(&mut self, out: &mut Out, command: u16, payload: &[u8]) {
        let p = packet(command, payload);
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
        if !matches!(self.anc, Read::On(_)) {
            return Vec::new();
        }
        let mut modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation];
        if matches!(self.hearing, Read::On(_)) {
            modes.push(NoiseMode::Transparency);
        }
        if matches!(self.adaptive, Read::On(_)) {
            modes.push(NoiseMode::Adaptive);
        }
        modes.retain(|m| !self.refused.contains(m));
        modes
    }

    /// The mode the switches make; None: unknown, or both noise
    /// cancellation and transparency on
    fn mode(&self) -> Option<NoiseMode> {
        let hearing = self.hearing.on().unwrap_or(false);
        match self.anc.on()? {
            true if hearing => None,
            true if self.adaptive.on() == Some(true) => Some(NoiseMode::Adaptive),
            true => Some(NoiseMode::NoiseCancellation),
            false if hearing => Some(NoiseMode::Transparency),
            false => Some(NoiseMode::Off),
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

    /// The mode another app's traffic shows: None until the switches it
    /// depends on are known
    fn watched_mode(&self) -> Option<NoiseMode> {
        let hearing = match self.hearing {
            Read::On(on) => on,
            Read::Lacks => false,
            Read::Waiting => return None,
        };
        match self.anc.on()? {
            true if hearing => None,
            true => match self.adaptive {
                Read::On(true) => Some(NoiseMode::Adaptive),
                Read::On(false) | Read::Lacks => Some(NoiseMode::NoiseCancellation),
                Read::Waiting => None,
            },
            false if hearing => Some(NoiseMode::Transparency),
            false => Some(NoiseMode::Off),
        }
    }

    fn on_packet(&mut self, p: Packet) {
        if p.vendor != VENDOR {
            return;
        }
        if !self.learn(&p)
            && matches!((p.command(), p.kind()), (ANC_SET | HEARING_SET | PAIRS_SET, ERROR))
            && let Some(a) = self.asked.take()
        {
            let code = p.payload.first().copied().unwrap_or(0);
            tracing::info!("Sennheiser: {:?} refused (error {code})", a.mode);
            self.refused.push(a.mode);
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
            (BATTERY_GET, ANSWER | NOTIFICATION) => {
                let level =
                    p.payload.first().filter(|&&l| l <= 100).map(|&l| BudBattery { percent: l, charging: false });
                self.status.left = level;
                self.status.right = level;
            }
            (ANC_GET, ANSWER | NOTIFICATION) => {
                if let Some(on) = switch(&p.payload) {
                    self.anc = Read::On(on);
                }
            }
            (HEARING_GET, ANSWER | NOTIFICATION) => {
                if let Some(on) = switch(&p.payload) {
                    self.hearing = Read::On(on);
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
        self.stage = Stage::Probe(Instant::now() + PROBE_WAIT);
        out.status = self.status.clone();
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        for p in self.packets.feed(data) {
            self.on_packet(p);
        }
        out.status = self.status.clone();
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !self.status.noise_modes.contains(&mode) {
            return;
        }
        let offered = |m| self.status.noise_modes.contains(&m);
        let anc = matches!(mode, NoiseMode::NoiseCancellation | NoiseMode::Adaptive);
        let hearing = mode == NoiseMode::Transparency;
        let adaptive = mode == NoiseMode::Adaptive;
        let mut writes: Vec<(u16, Vec<u8>)> = Vec::new();
        // Transparency off first, on last: never both on between
        if offered(NoiseMode::Transparency) && !hearing && self.hearing.on() != Some(false) {
            writes.push((HEARING_SET, vec![0]));
        }
        if self.anc.on() != Some(anc) {
            writes.push((ANC_SET, vec![u8::from(anc)]));
        }
        if anc && matches!(self.adaptive, Read::On(_)) && self.adaptive.on() != Some(adaptive) {
            writes.push((PAIRS_SET, vec![ADAPTIVE, u8::from(adaptive)]));
        }
        if hearing && self.hearing.on() != Some(true) {
            writes.push((HEARING_SET, vec![1]));
        }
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
        [stage, self.asked.map(|a| a.until)].into_iter().flatten().min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Stage::Probe(t) = self.stage
            && now >= t
        {
            self.decide();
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
        out.status = self.status.clone();
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            return;
        }
        for p in self.watched.feed(data) {
            if p.vendor == VENDOR {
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
        g.set_noise(NoiseMode::Transparency, &mut out);
        assert_eq!(g.sent[0], hex("FF 03 00 01 04 95 18 04 01"));
        assert_eq!(g.sent.len(), 4);
        // Answer, then the transparency notification
        g.received(&hex("FF 03 00 00 04 95 19 04 FF 03 00 01 04 95 18 85 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // To noise cancellation: transparency off before noise cancellation on
        g.sent.clear();
        g.set_noise(NoiseMode::NoiseCancellation, &mut out);
        assert_eq!(g.sent[..2], [hex("FF 03 00 01 04 95 18 04 00"), hex("FF 03 00 01 04 95 1A 04 01")]);
    }

    #[test]
    fn a_refused_write_is_no_longer_offered() {
        let (mut g, mut out) = started();
        g.received(&hex("FF 03 00 01 04 95 1B 05 01 FF 03 00 01 04 95 19 05 00 FF 03 00 01 04 95 1B 81 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency]);
        g.set_noise(NoiseMode::Transparency, &mut out);
        g.received(&hex("FF 03 00 01 04 95 19 84 05"), &mut out);
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
        assert!(g.asked.is_none());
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
        // The noise cancellation switch alone: transparency's unknown
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 00")]);
        assert_eq!(out.status.noise, None);
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 19 05 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Transparency switched on at the headphones
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 18 85 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Both on: no mode of ours
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1A 85 01")]);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn watched_garbage_changes_nothing() {
        let mut g = Gaia::new();
        let mut out = Out::default();
        watch(&mut g, &mut out, &[(true, "FF 03 00 01 04 95 1B 05 00 FF 03 00 01 04 95 19 05 00")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // Another vendor, a stray value, an unknown command, a bad checksum
        let mut bad = hex("FF 03 01 01 04 95 1B 05 01");
        bad.push(0);
        watch(
            &mut g,
            &mut out,
            &[(true, "FF 03 00 01 00 1D 1B 05 01 FF 03 00 01 04 95 1B 05 07 12 34 FF 03 00 01 04 95 09 00 05")],
        );
        g.observe(&bad, true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        // The app's bytes never count
        watch(&mut g, &mut out, &[(false, "FF 03 00 01 04 95 1B 05 01")]);
        assert_eq!(out.status.noise, Some(NoiseMode::Off));
        assert_eq!(out.status.left, None);
    }
}

//! Baseus earbuds: each bud's battery, the case's, and noise control over
//! their serial port service ([`super::control`]).
//!
//! A request is an opcode and its payload; the earbuds answer and report
//! under the same opcodes. Models send these over one of two routes:
//!
//! - direct: `BA op payload` from the host, `AA op payload` from the earbuds,
//!   with no length and no checksum. Each answer's length is fixed by its
//!   opcode ([`direct_len`]); bytes after one of an unknown length are
//!   dropped.
//! - wrapped: `78 9C | total length (2) | 02 | kind | n | op payload (n) |
//!   CRC (2)`, numbers big endian, kind 01 for a read and 03 for a write
//!   (always 01 from the earbuds), the CRC the CRC-16/MODBUS of every byte
//!   before it. A frame with a wrong CRC is dropped.
//!
//! Which route the earbuds take is told by their answer to the battery read
//! (0x02): sent direct first, then wrapped. A direct answer must be
//! `AA 02 left 00 right 01` with both values up to 100; a wrapped one any
//! frame of theirs with a valid CRC (some models report unasked as soon as
//! the channel opens). Nothing else is sent before that.
//!
//! Then the case's battery (0x27: percent, charging) and the noise control
//! (0x33: mode, noise cancelling level, transparency level, custom) are
//! read, one read at a time. The noise control is offered only once its
//! read answered with a mode known: 00 off, 01 noise cancelling,
//! 02 transparency. A mode is written with 0x34 (mode and its level: the
//! level the earbuds reported, else the one Baseus' app sends) and shown
//! once a read-back gives it; the earbuds sometimes drop a write without an
//! answer, so a read-back that gives another mode sends the write once more.
//! A write's answer other than 01 is a refusal. A bud reporting 0 % is in
//! the case or not known: not shown. The batteries are read again every
//! minute.
//!
//! Only these reads and the noise control write are ever sent: never the
//! firmware update, pairing, reset, codec or multipoint opcodes, nor a
//! request that plays a sound ([`Op`] holds the only opcodes there are).
//! Nothing is written unless the user changes the mode. The identity the
//! earbuds report (it carries an address) is dropped unread, and no payload
//! goes to the log.
//!
//! While another app controls the earbuds, its traffic is only watched: the
//! batteries and the mode shown come from the earbuds' frames alone.
//!
//! Baseus' company id is taken as theirs in a Device ID record, but none was
//! seen yet; earbuds that name no maker and list a serial port on channel 1
//! get a probe ([`super::probe`]): the battery read alone, on each route
//! once. Not tried with real earbuds yet ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// The noise control of [`super::Vendor::control`]
pub const CONTROL: Control = Control { places, protocol };

/// The serial ports a probe may open ([`super::probe::serial_places`]),
/// channel 1 first: Baseus' control channel on every model seen
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    channel_one_first(super::probe::places(host, addr, "Baseus"))
}

fn channel_one_first(mut places: Vec<Place>) -> Vec<Place> {
    places.sort_by_key(|p| !matches!(p, Place::Channel(1)));
    places
}

fn protocol(_: &[Place]) -> Box<dyn Protocol> {
    Box::new(Baseus::default())
}

/// The only opcodes ever sent
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// Each bud's battery
    Battery,
    /// The case's battery
    Case,
    /// The noise control's state
    Noise,
    /// Sets the noise control
    SetNoise,
}

impl Op {
    fn code(self) -> u8 {
        match self {
            Op::Battery => 0x02,
            Op::Case => 0x27,
            Op::Noise => 0x33,
            Op::SetNoise => 0x34,
        }
    }

    fn of(code: u8) -> Option<Op> {
        [Op::Battery, Op::Case, Op::Noise, Op::SetNoise].into_iter().find(|o| o.code() == code)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Route {
    Direct,
    Wrapped,
}

const HOST_LEAD: u8 = 0xBA;
const DEVICE_LEAD: u8 = 0xAA;
const WRAPPED_START: [u8; 2] = [0x78, 0x9C];
const WRAPPED_VERSION: u8 = 0x02;
const KIND_READ: u8 = 0x01;
const KIND_WRITE: u8 = 0x03;
/// The kind of every wrapped frame from the earbuds
const KIND_DEVICE: u8 = 0x01;
/// A wrapped frame's bytes besides `op payload`
const WRAPPED_OVERHEAD: usize = 9;
/// A wrapped frame's length at most (the app asks for an MTU of 251)
const WRAPPED_MAX: usize = 512;
/// Bytes kept while waiting for the rest of a frame, at most
const MAX_HELD: usize = 1024;

/// A write's answer when taken
const TAKEN: u8 = 0x01;
/// A direct write answer that refuses: `34 0C 00`
const REFUSED: u8 = 0x0C;

const MODE_OFF: u8 = 0x00;
const MODE_ANC: u8 = 0x01;
const MODE_TRANSPARENCY: u8 = 0x02;
/// The level sent with Off
const NO_LEVEL: u8 = 0xFF;
/// Noise cancelling's level when the earbuds reported none: the strongest,
/// as Baseus' app sends it
const ANC_LEVEL: u8 = 0x05;
/// Transparency's level when the earbuds reported none: full
const TRANSPARENCY_LEVEL: u8 = 0x01;

const MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

/// How long an answer is waited for
const ANSWER_WAIT: Duration = Duration::from_millis(1500);
/// Sends of a read before it is given up
const MAX_READS: u32 = 2;
/// From a write to its read-back
const READ_BACK: Duration = Duration::from_millis(1200);
/// The pauses before the battery read is tried again on both routes, when
/// nothing answered (not while probing)
const ROUND_PAUSES: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(6)];
/// The batteries are read again so often
const REFRESH: Duration = Duration::from_secs(60);

/// CRC-16/MODBUS: reflected polynomial 0xA001, start 0xFFFF
fn crc16(data: &[u8]) -> u16 {
    data.iter().fold(0xFFFF_u16, |mut crc, &b| {
        crc ^= u16::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 };
        }
        crc
    })
}

/// A request on `route`
fn frame(route: Route, op: Op, payload: &[u8]) -> Vec<u8> {
    match route {
        Route::Direct => {
            let mut f = vec![HOST_LEAD, op.code()];
            f.extend_from_slice(payload);
            f
        }
        Route::Wrapped => {
            let n = 1 + payload.len();
            let total = (WRAPPED_OVERHEAD + n) as u16;
            let kind = if op == Op::SetNoise { KIND_WRITE } else { KIND_READ };
            let mut f = WRAPPED_START.to_vec();
            f.extend_from_slice(&total.to_be_bytes());
            f.extend_from_slice(&[WRAPPED_VERSION, kind, n as u8, op.code()]);
            f.extend_from_slice(payload);
            let crc = crc16(&f);
            f.extend_from_slice(&crc.to_be_bytes());
            f
        }
    }
}

/// What a direct frame's length is
enum Len {
    Is(usize),
    /// Its next byte decides
    NeedMore,
    Unknown,
}

/// The whole length of a direct frame from the earbuds (lead and opcode
/// included), by its opcode; `next`: the byte after the opcode, if here
fn direct_len(op: u8, next: Option<u8>) -> Len {
    match op {
        0x02 | 0x33 => Len::Is(6),
        0x19 => Len::Is(7),
        0x21 => Len::Is(5),
        0x27 => Len::Is(4),
        0x23 | 0x24 | 0x30 | 0x31 | 0x36 | 0x42 | 0x53 | 0x54 => Len::Is(3),
        0x34 => match next {
            Some(REFUSED) => Len::Is(4),
            Some(_) => Len::Is(3),
            None => Len::NeedMore,
        },
        _ => Len::Unknown,
    }
}

/// The direct frames at the start of `data`, back to back: (opcode,
/// payload), and a frame cut short at the end, to be continued. Bytes from
/// the first one that does not start a frame, or a frame of an unknown
/// length, are dropped.
fn direct_frames(data: &[u8]) -> (Vec<(u8, Vec<u8>)>, Vec<u8>) {
    let mut frames = Vec::new();
    let mut i = 0;
    while i < data.len() {
        if data[i] != DEVICE_LEAD {
            break;
        }
        let Some(&op) = data.get(i + 1) else {
            return (frames, data[i..].to_vec());
        };
        let n = match direct_len(op, data.get(i + 2).copied()) {
            Len::Is(n) => n,
            Len::NeedMore => return (frames, data[i..].to_vec()),
            Len::Unknown => break,
        };
        if i + n > data.len() {
            return (frames, data[i..].to_vec());
        }
        frames.push((op, data[i + 2..i + n].to_vec()));
        i += n;
    }
    (frames, Vec::new())
}

/// The wrapped frames from the earbuds in `buf`, taken out: (opcode,
/// payload). A frame whose CRC does not match is passed over byte by byte;
/// a frame cut short stays for the rest.
fn wrapped_frames(buf: &mut Vec<u8>) -> Vec<(u8, Vec<u8>)> {
    let mut frames = Vec::new();
    loop {
        let Some(at) = buf.windows(2).position(|w| w == WRAPPED_START) else {
            // Keep a last 0x78: the start of the next frame, maybe
            let keep = usize::from(buf.last() == Some(&WRAPPED_START[0]));
            buf.drain(..buf.len() - keep);
            break;
        };
        buf.drain(..at);
        if buf.len() < 4 {
            break;
        }
        let total = usize::from(u16::from_be_bytes([buf[2], buf[3]]));
        if !(WRAPPED_OVERHEAD + 1..=WRAPPED_MAX).contains(&total) {
            buf.drain(..1);
            continue;
        }
        if buf.len() < total {
            break;
        }
        let f = &buf[..total];
        if crc16(&f[..total - 2]) != u16::from_be_bytes([f[total - 2], f[total - 1]]) {
            buf.drain(..1);
            continue;
        }
        let n = usize::from(f[6]);
        if f[4] == WRAPPED_VERSION && f[5] == KIND_DEVICE && n >= 1 && n + WRAPPED_OVERHEAD == total {
            frames.push((f[7], f[8..7 + n].to_vec()));
        }
        buf.drain(..total);
    }
    if buf.len() > MAX_HELD {
        buf.clear();
    }
    frames
}

/// A bud's percent: 0 is a bud in the case, or not known
fn bud(percent: u8) -> Option<BudBattery> {
    (1..=100).contains(&percent).then_some(BudBattery { percent, charging: false })
}

/// Each bud's battery from a battery answer's payload: `left 00 right 01`
fn buds(payload: &[u8]) -> Option<(Option<BudBattery>, Option<BudBattery>)> {
    match *payload {
        [l, 0x00, r, 0x01] if l <= 100 && r <= 100 => Some((bud(l), bud(r))),
        _ => None,
    }
}

fn case(payload: &[u8]) -> Option<BudBattery> {
    match *payload {
        [percent, charging, ..] if percent <= 100 && charging <= 1 => {
            Some(BudBattery { percent, charging: charging == 1 })
        }
        _ => None,
    }
}

fn noise_mode(mode: u8) -> Option<NoiseMode> {
    match mode {
        MODE_OFF => Some(NoiseMode::Off),
        MODE_ANC => Some(NoiseMode::NoiseCancellation),
        MODE_TRANSPARENCY => Some(NoiseMode::Transparency),
        _ => None,
    }
}

/// A noise cancelling level the earbuds take: a strength 1 to 5, or a scene
fn anc_level(level: u8) -> bool {
    matches!(level, 0x01..=0x05 | 0x65..=0x68 | 0x6C)
}

/// Where the route is found: the battery read sent on each route in turn
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Finding {
    /// Sent on this route, until the answer is given up
    Sent(Route, Instant),
    /// Nothing answered either: the next round after a pause
    Pause(Instant),
}

/// A noise mode asked for
#[derive(Debug, Clone, Copy)]
struct Asked {
    mode: NoiseMode,
    /// Sent a second time already
    resent: bool,
    /// When its read-back is due; None: sent, or waiting for an earlier read
    check_at: Option<Instant>,
    /// Its read-back was sent: the next noise answer decides
    checking: bool,
}

#[derive(Default)]
struct Baseus {
    /// A wrapped frame cut short, or a direct one
    held: Vec<u8>,
    /// Found by the answer to the battery read
    route: Option<Route>,
    finding: Option<Finding>,
    /// Rounds of the battery read on both routes gone unanswered
    rounds: usize,
    /// The read waiting for its answer, until when, sends of it
    waiting: Option<(Op, Instant, u32)>,
    queued: Vec<Op>,
    /// Reads that never answered: not sent again
    silent: Vec<Op>,
    refresh_at: Option<Instant>,
    /// The noise control's levels the earbuds reported last
    anc: u8,
    transparency: u8,
    asked: Option<Asked>,
    probing: bool,
    wrong_place: bool,
}

impl Baseus {
    fn route(&self) -> Route {
        self.route.unwrap_or(Route::Direct)
    }

    /// Sends the battery read on `route` while the route is not known
    fn find(&mut self, route: Route, now: Instant, out: &mut Out) {
        out.send(frame(route, Op::Battery, &[]));
        self.finding = Some(Finding::Sent(route, now + ANSWER_WAIT));
    }

    fn read(&mut self, op: Op, sends: u32, now: Instant, out: &mut Out) {
        out.send(frame(self.route(), op, &[]));
        self.waiting = Some((op, now + ANSWER_WAIT, sends + 1));
    }

    /// Queues a read unless queued or in flight already
    fn queue(&mut self, op: Op) {
        if self.waiting.map(|w| w.0) != Some(op) && !self.queued.contains(&op) && !self.silent.contains(&op) {
            self.queued.push(op);
        }
    }

    /// Sends the next read queued, one at a time
    fn next(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() || self.route.is_none() || self.queued.is_empty() {
            return;
        }
        let op = self.queued.remove(0);
        if op == Op::Noise
            && let Some(a) = self.asked.as_mut()
            && a.check_at.is_none()
        {
            a.checking = true;
        }
        self.read(op, 0, now, out);
    }

    /// The route answered: the reads follow
    fn found(&mut self, route: Route, now: Instant) {
        tracing::info!(
            "Baseus: the earbuds answer on the {} route",
            if route == Route::Direct { "direct" } else { "wrapped" }
        );
        self.route = Some(route);
        self.finding = None;
        for op in [Op::Battery, Op::Case, Op::Noise] {
            self.queue(op);
        }
        self.refresh_at = Some(now + REFRESH);
    }

    /// What reached the session: frames of the route found, or of either
    /// while it is not known
    fn frames(&mut self, data: &[u8]) -> Vec<(Route, u8, Vec<u8>)> {
        let mut bytes = std::mem::take(&mut self.held);
        bytes.extend_from_slice(data);
        let route = self.route.or(match bytes.first() {
            Some(&b) if b == WRAPPED_START[0] => Some(Route::Wrapped),
            Some(&DEVICE_LEAD) => Some(Route::Direct),
            _ => None,
        });
        match route {
            Some(Route::Wrapped) => {
                let frames = wrapped_frames(&mut bytes);
                self.held = bytes;
                frames.into_iter().map(|(op, p)| (Route::Wrapped, op, p)).collect()
            }
            Some(Route::Direct) => {
                let (frames, rest) = direct_frames(&bytes);
                self.held = rest;
                frames.into_iter().map(|(op, p)| (Route::Direct, op, p)).collect()
            }
            None => Vec::new(),
        }
    }

    /// Batteries and the mode from a frame of the earbuds': the request it
    /// answers; None: a frame not known, or not well formed
    fn take_status(&mut self, op: u8, payload: &[u8], out: &mut Out) -> Option<Op> {
        match Op::of(op)? {
            Op::Battery => {
                let (l, r) = buds(payload)?;
                out.status.left = l;
                out.status.right = r;
                Some(Op::Battery)
            }
            Op::Case => {
                out.status.case = Some(case(payload)?);
                Some(Op::Case)
            }
            Op::Noise => {
                let [mode, anc, transparency, ..] = *payload else { return None };
                out.status.noise = noise_mode(mode);
                if anc_level(anc) {
                    self.anc = anc;
                }
                if matches!(transparency, 0x01 | 0x02) {
                    self.transparency = transparency;
                }
                Some(Op::Noise)
            }
            Op::SetNoise => Some(Op::SetNoise),
        }
    }

    fn take(&mut self, op: u8, payload: &[u8], now: Instant, out: &mut Out) {
        let Some(answered) = self.take_status(op, payload, out) else { return };
        if self.waiting.is_some_and(|w| w.0 == answered) {
            self.waiting = None;
        }
        // Reported unasked: no need to read it (a read-back stays queued)
        if matches!(answered, Op::Battery | Op::Case) {
            self.queued.retain(|&o| o != answered);
        }
        match answered {
            Op::Noise => self.noise_answer(payload[0], now, out),
            Op::SetNoise => self.write_answer(payload),
            _ => {}
        }
    }

    fn noise_answer(&mut self, mode: u8, now: Instant, out: &mut Out) {
        let mode = noise_mode(mode);
        if out.status.noise_modes.is_empty() && mode.is_some() {
            tracing::info!("Baseus: noise control answers ({mode:?})");
            out.status.noise_modes = MODES.to_vec();
        }
        let Some(a) = self.asked else { return };
        if mode == Some(a.mode) {
            self.asked = None;
            return;
        }
        // Reported before the read-back: the read-back decides
        if !a.checking {
            return;
        }
        if a.resent {
            tracing::info!("Baseus: {:?} not confirmed by its read-back", a.mode);
            self.asked = None;
        } else {
            out.send(self.noise_write(a.mode));
            self.asked = Some(Asked { resent: true, check_at: Some(now + READ_BACK), checking: false, ..a });
        }
    }

    fn write_answer(&mut self, payload: &[u8]) {
        if payload.first() == Some(&TAKEN) {
            return;
        }
        if let Some(a) = self.asked.take() {
            tracing::info!("Baseus: {:?} turned down", a.mode);
        }
    }

    fn noise_write(&self, mode: NoiseMode) -> Vec<u8> {
        let payload = match mode {
            NoiseMode::NoiseCancellation => [MODE_ANC, if anc_level(self.anc) { self.anc } else { ANC_LEVEL }],
            NoiseMode::Transparency => [
                MODE_TRANSPARENCY,
                if matches!(self.transparency, 0x01 | 0x02) { self.transparency } else { TRANSPARENCY_LEVEL },
            ],
            _ => [MODE_OFF, NO_LEVEL],
        };
        frame(self.route(), Op::SetNoise, &payload)
    }
}

impl Protocol for Baseus {
    fn name(&self) -> &'static str {
        "Baseus"
    }

    fn start(&mut self, out: &mut Out) {
        self.find(Route::Direct, Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for (route, op, payload) in self.frames(data) {
            if self.route.is_none() {
                // A direct frame tells only as the battery's answer; a
                // wrapped one by its CRC
                let tells = route == Route::Wrapped || (op == Op::Battery.code() && buds(&payload).is_some());
                if !tells {
                    continue;
                }
                self.found(route, now);
            }
            self.take(op, &payload, now, out);
        }
        self.next(now, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.route.is_none() || !out.status.noise_modes.contains(&mode) {
            return;
        }
        out.send(self.noise_write(mode));
        self.asked = Some(Asked { mode, resent: false, check_at: Some(Instant::now() + READ_BACK), checking: false });
    }

    fn deadline(&self) -> Option<Instant> {
        let finding = self.finding.map(|f| match f {
            Finding::Sent(_, at) | Finding::Pause(at) => at,
        });
        [finding, self.waiting.map(|w| w.1), self.asked.and_then(|a| a.check_at), self.refresh_at]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        match self.finding {
            Some(Finding::Sent(Route::Direct, at)) if at <= now => self.find(Route::Wrapped, now, out),
            Some(Finding::Sent(Route::Wrapped, at)) if at <= now => match ROUND_PAUSES.get(self.rounds) {
                Some(&pause) if !self.probing => {
                    self.rounds += 1;
                    tracing::info!(
                        "Baseus: no answer to the battery read yet, reading it again in {} s",
                        pause.as_secs()
                    );
                    self.finding = Some(Finding::Pause(now + pause));
                }
                _ => {
                    tracing::info!("Baseus: no answer to the battery read, no control here");
                    self.finding = None;
                    self.wrong_place = true;
                }
            },
            Some(Finding::Pause(at)) if at <= now => self.find(Route::Direct, now, out),
            _ => {}
        }
        if let Some((op, at, sends)) = self.waiting
            && at <= now
        {
            self.waiting = None;
            if sends < MAX_READS {
                self.read(op, sends, now, out);
            } else {
                tracing::info!("Baseus: no answer to the {op:?} read");
                self.silent.push(op);
                if op == Op::Noise
                    && let Some(a) = self.asked.take()
                {
                    tracing::info!("Baseus: {:?} not confirmed, no read-back answered", a.mode);
                }
            }
        }
        if let Some(a) = self.asked.as_mut()
            && a.check_at.is_some_and(|at| at <= now)
        {
            a.check_at = None;
            self.queue(Op::Noise);
        }
        if self.refresh_at.is_some_and(|at| at <= now) {
            self.refresh_at = Some(now + REFRESH);
            self.queue(Op::Battery);
            self.queue(Op::Case);
        }
        self.next(now, out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        // The app's requests: nothing in them is needed
        if !from_earbuds {
            return;
        }
        for (route, op, payload) in self.frames(data) {
            if self.route.is_none() {
                self.route = Some(route);
            }
            // A write's answer is not taken as done
            let _ = self.take_status(op, &payload, out);
        }
    }

    /// No answer to the battery read on either route
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    /// The battery read alone, once on each route
    fn probe(&mut self) {
        self.probing = true;
    }

    fn identified(&self) -> bool {
        self.route.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoiseMode::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    /// The opcode of a request, either route
    fn op_of(f: &[u8]) -> u8 {
        if f[0] == HOST_LEAD { f[1] } else { f[7] }
    }

    /// A wrapped frame from the earbuds with `inner` (opcode, payload)
    fn wrapped(inner: &[u8]) -> Vec<u8> {
        let mut f = WRAPPED_START.to_vec();
        f.extend_from_slice(&((WRAPPED_OVERHEAD + inner.len()) as u16).to_be_bytes());
        f.extend_from_slice(&[WRAPPED_VERSION, KIND_DEVICE, inner.len() as u8]);
        f.extend_from_slice(inner);
        let crc = crc16(&f);
        f.extend_from_slice(&crc.to_be_bytes());
        f
    }

    /// Runs the timer once at its deadline
    fn tick(b: &mut Baseus, out: &mut Out) -> Instant {
        let due = b.deadline().unwrap();
        b.timer(due, out);
        due
    }

    /// Started and its route found by `answer`, the reads after it sent
    fn found(answer: &[u8]) -> (Baseus, Out) {
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.start(&mut out);
        out.take_sent();
        b.received(answer, &mut out);
        (b, out)
    }

    /// Direct, every read answered: Off, levels 3 and voice
    fn ready_direct() -> (Baseus, Out) {
        let (mut b, mut out) = found(&hex("AA 02 64 00 50 01"));
        assert_eq!(out.take_sent(), [hex("BA 27")]);
        b.received(&hex("AA 27 3C 01"), &mut out);
        assert_eq!(out.take_sent(), [hex("BA 33")]);
        b.received(&hex("AA 33 00 03 02 00"), &mut out);
        assert!(out.take_sent().is_empty());
        (b, out)
    }

    #[test]
    fn crc_of_the_worked_examples() {
        assert_eq!(crc16(&hex("78 9C 00 0A 02 01 01 02")), 0xA852);
        for f in [
            "78 9C 00 0C 02 03 03 34 01 05 3B 03",
            "78 9C 00 0C 02 03 03 34 02 01 08 02",
            "78 9C 00 0C 02 03 03 34 00 FF E8 82",
            "78 9C 00 0A 02 01 01 02 A8 52",
            "78 9C 00 0A 02 01 01 FF 29 93",
            "78 9C 00 0B 02 03 02 24 01 34 02",
            "78 9C 00 0B 02 03 02 24 00 F4 C3",
            "78 9C 00 0A 02 01 01 74 4E D3",
            "78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56",
            "78 9C 00 0C 02 01 03 27 64 00 6D 60",
        ] {
            let f = hex(f);
            let n = f.len();
            assert_eq!(crc16(&f[..n - 2]).to_be_bytes(), [f[n - 2], f[n - 1]], "{f:02X?}");
        }
    }

    #[test]
    fn requests_are_the_apps() {
        assert_eq!(frame(Route::Direct, Op::Battery, &[]), hex("BA 02"));
        assert_eq!(frame(Route::Wrapped, Op::Battery, &[]), hex("78 9C 00 0A 02 01 01 02 A8 52"));
        assert_eq!(frame(Route::Wrapped, Op::SetNoise, &[0x01, 0x05]), hex("78 9C 00 0C 02 03 03 34 01 05 3B 03"));
        assert_eq!(frame(Route::Wrapped, Op::SetNoise, &[0x02, 0x01]), hex("78 9C 00 0C 02 03 03 34 02 01 08 02"));
        assert_eq!(frame(Route::Wrapped, Op::SetNoise, &[0x00, 0xFF]), hex("78 9C 00 0C 02 03 03 34 00 FF E8 82"));
        assert_eq!(frame(Route::Direct, Op::SetNoise, &[0x02, 0x01]), hex("BA 34 02 01"));
        // Reads are of kind 01, with a valid CRC
        let f = frame(Route::Wrapped, Op::Noise, &[]);
        assert_eq!(f[..8], hex("78 9C 00 0A 02 01 01 33"));
        assert_eq!(crc16(&f[..8]).to_be_bytes(), [f[8], f[9]]);
    }

    #[test]
    fn the_worked_device_frames() {
        let mut buf = hex("78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56 78 9C 00 0C 02 01 03 27 64 00 6D 60");
        let frames = wrapped_frames(&mut buf);
        assert_eq!(frames, [(0x02, hex("64 00 64 01")), (0x27, hex("64 00"))]);
        assert!(buf.is_empty());
        let (frames, rest) = direct_frames(&hex("AA 02 64 00 64 01 AA 24 01 AA 23 01"));
        assert_eq!(frames, [(0x02, hex("64 00 64 01")), (0x24, hex("01")), (0x23, hex("01"))]);
        assert!(rest.is_empty());
    }

    #[test]
    fn the_route_by_the_battery_answer_direct() {
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.probe();
        b.start(&mut out);
        assert_eq!(out.take_sent(), [hex("BA 02")]);
        assert!(!b.identified());
        b.received(&hex("AA 02 64 00 50 01"), &mut out);
        assert!(b.identified() && !b.wrong_place());
        assert_eq!(b.route, Some(Route::Direct));
        assert_eq!(out.status.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.status.right, Some(BudBattery { percent: 80, charging: false }));
        // The case next, then the noise control, one at a time
        assert_eq!(out.take_sent(), [hex("BA 27")]);
    }

    #[test]
    fn the_route_by_the_battery_answer_wrapped() {
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.probe();
        b.start(&mut out);
        assert_eq!(out.take_sent(), [hex("BA 02")]);
        // No answer to the direct read: the wrapped one
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("78 9C 00 0A 02 01 01 02 A8 52")]);
        b.received(&hex("78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56"), &mut out);
        assert!(b.identified());
        assert_eq!(b.route, Some(Route::Wrapped));
        assert_eq!(out.status.left.map(|l| l.percent), Some(100));
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0][..8], hex("78 9C 00 0A 02 01 01 27"));
    }

    #[test]
    fn a_report_unasked_tells_the_wrapped_route() {
        // The case's battery, before any answer to the read
        let (b, mut out) = found(&hex("78 9C 00 0C 02 01 03 27 64 00 6D 60"));
        assert_eq!(b.route, Some(Route::Wrapped));
        assert_eq!(out.status.case, Some(BudBattery { percent: 100, charging: false }));
        // The buds' battery is still read
        assert_eq!(op_of(&out.take_sent()[0]), 0x02);
    }

    #[test]
    fn probe_gives_up_after_both_routes() {
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.probe();
        b.start(&mut out);
        tick(&mut b, &mut out);
        tick(&mut b, &mut out);
        assert!(b.wrong_place() && !b.identified());
        assert_eq!(out.take_sent(), [hex("BA 02"), hex("78 9C 00 0A 02 01 01 02 A8 52")]);
        assert!(b.deadline().is_none());
    }

    #[test]
    fn not_probed_tries_again_after_pauses() {
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.start(&mut out);
        let mut sends = out.take_sent().len();
        for _ in 0..(1 + ROUND_PAUSES.len()) * 3 {
            if b.wrong_place() {
                break;
            }
            tick(&mut b, &mut out);
            sends += out.take_sent().len();
        }
        assert!(b.wrong_place());
        // Three rounds of both reads, and nothing else
        assert_eq!(sends, 6);
    }

    #[test]
    fn answers_that_tell_nothing() {
        for answer in [
            // A battery over 100, the side markers wrong, too short
            "AA 02 65 00 64 01",
            "AA 02 64 01 64 00",
            "AA 02 64 00",
            // Another opcode, another lead
            "AA 24 01",
            "BA 02 64 00 64 01",
            // A wrapped frame with a wrong CRC, or cut short
            "78 9C 00 0E 02 01 05 02 64 00 64 01 2C 57",
            "78 9C 00 0E 02 01 05 02 64 00",
            // Other makers' answers
            "FF 03 00 04 00 0A 83 09 00 41 42 43",
            "AA BB CC 00 02 00 05 00 02 02 02 64 DD EE FF",
        ] {
            let (b, mut out) = found(&hex(answer));
            assert!(!b.identified(), "{answer}");
            assert!(out.take_sent().is_empty(), "{answer}");
            assert_eq!(out.status, ipc::BudsStatus::default(), "{answer}");
        }
    }

    #[test]
    fn answers_in_pieces() {
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.start(&mut out);
        b.received(&hex("AA 02 64"), &mut out);
        assert!(!b.identified());
        b.received(&hex("00 64 01"), &mut out);
        assert!(b.identified());
        // Wrapped, in three pieces with noise before it
        let mut b = Baseus::default();
        b.start(&mut out);
        b.received(&hex("78 9C 00"), &mut out);
        b.received(&hex("0E 02 01 05 02 64"), &mut out);
        assert!(!b.identified());
        b.received(&hex("00 64 01 2C 56"), &mut out);
        assert!(b.identified());
    }

    #[test]
    fn noise_control_offered_once_read() {
        let (_, out) = ready_direct();
        assert_eq!(out.status.noise_modes, MODES);
        assert_eq!(out.status.noise, Some(Off));
        assert_eq!(out.status.case, Some(BudBattery { percent: 60, charging: true }));
        // An unknown mode: not offered
        let (mut b, mut out) = found(&hex("AA 02 64 00 50 01"));
        b.received(&hex("AA 27 3C 01"), &mut out);
        b.received(&hex("AA 33 07 03 02 00"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn no_noise_answer_no_noise_control() {
        let (mut b, mut out) = found(&hex("AA 02 64 00 50 01"));
        out.take_sent();
        // No case on these: given up after two sends
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 27")]);
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 33")]);
        tick(&mut b, &mut out);
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 33")]);
        assert!(out.status.noise_modes.is_empty());
        assert!(!b.wrong_place());
        // Set: nothing goes out
        b.set_noise(NoiseCancellation, &mut out);
        // The refresh reads the battery only
        let mut sent = out.take_sent();
        while sent.is_empty() {
            tick(&mut b, &mut out);
            sent = out.take_sent();
        }
        assert_eq!(sent, [hex("BA 02")]);
    }

    #[test]
    fn write_with_the_levels_read_and_confirmed() {
        let (mut b, mut out) = ready_direct();
        b.set_noise(NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 34 01 03")]);
        // Not shown until read back
        assert_eq!(out.status.noise, Some(Off));
        b.received(&hex("AA 34 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 33")]);
        b.received(&hex("AA 33 01 03 02 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(b.asked.is_none());
        // Transparency with the level read (voice); Off with none
        b.set_noise(Transparency, &mut out);
        b.set_noise(Off, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 34 02 02"), hex("BA 34 00 FF")]);
    }

    #[test]
    fn levels_the_app_sends_when_none_was_reported() {
        let (mut b, mut out) = found(&hex("78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56"));
        b.received(&wrapped(&hex("27 64 00")), &mut out);
        b.received(&wrapped(&hex("33 00 FF FF 00")), &mut out);
        out.take_sent();
        assert_eq!(out.status.noise_modes, MODES);
        b.set_noise(NoiseCancellation, &mut out);
        b.set_noise(Transparency, &mut out);
        b.set_noise(Off, &mut out);
        assert_eq!(
            out.take_sent(),
            [
                hex("78 9C 00 0C 02 03 03 34 01 05 3B 03"),
                hex("78 9C 00 0C 02 03 03 34 02 01 08 02"),
                hex("78 9C 00 0C 02 03 03 34 00 FF E8 82")
            ]
        );
    }

    #[test]
    fn a_dropped_write_is_sent_once_more() {
        let (mut b, mut out) = ready_direct();
        b.set_noise(Transparency, &mut out);
        out.take_sent();
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 33")]);
        // Still Off: the write again, then another read-back
        b.received(&hex("AA 33 00 03 02 00"), &mut out);
        assert_eq!(out.take_sent(), [hex("BA 34 02 02")]);
        tick(&mut b, &mut out);
        assert_eq!(out.take_sent(), [hex("BA 33")]);
        b.received(&hex("AA 33 00 03 02 00"), &mut out);
        // Given up: never a third write
        assert!(out.take_sent().is_empty());
        assert!(b.asked.is_none());
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn a_refused_write_is_dropped() {
        let (mut b, mut out) = ready_direct();
        b.set_noise(NoiseCancellation, &mut out);
        out.take_sent();
        b.received(&hex("AA 34 0C 00"), &mut out);
        assert!(b.asked.is_none());
        assert_eq!(out.status.noise, Some(Off));
        // The refresh only, no read-back
        let at = tick(&mut b, &mut out);
        assert!(at >= Instant::now() + REFRESH - Duration::from_secs(5));
    }

    #[test]
    fn unknown_opcodes_and_the_identity_are_dropped_unread() {
        let (mut b, mut out) = ready_direct();
        // The identity (an address inside), then a battery: dropped with it
        b.received(&hex("AA 12 01 02 03 04 05 06 00 01 AA 02 10 00 10 01"), &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(100));
        b.received(&hex("AA 02 10 00 00 01"), &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(16));
        // A bud in the case reports 0: not shown
        assert_eq!(out.status.right, None);
        // Wrapped: the identity is passed over, the rest taken
        let (mut b, mut out) = found(&hex("78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56"));
        let mut data = wrapped(&hex("12 01 02 03 04 05 06 00 01"));
        data.extend(wrapped(&hex("02 20 00 30 01")));
        b.received(&data, &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(32));
        assert_eq!(out.status.right.map(|l| l.percent), Some(48));
    }

    #[test]
    fn the_route_found_decides_how_bytes_are_read() {
        // Direct found: a wrapped frame is not read
        let (mut b, mut out) = ready_direct();
        b.received(&wrapped(&hex("33 02 03 02 00")), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // Wrapped found: a direct frame is not read
        let (mut b, mut out) = found(&hex("78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56"));
        b.received(&wrapped(&hex("33 00 03 02 00")), &mut out);
        b.received(&hex("AA 33 01 03 02 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn garbage_changes_nothing() {
        let (mut b, mut out) = ready_direct();
        let before = out.status.clone();
        for junk in ["", "00", "FF FF FF", "AA", "AA 34", "78 9C FF FF 00", "AA 33"] {
            b.received(&hex(junk), &mut out);
        }
        assert_eq!(out.status, before);
        // A frame held cut short is completed by the rest
        b.received(&hex("01 03 02 00"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Never more than a bound held
        let mut buf = vec![0x78, 0x9C, 0x01, 0xF0];
        buf.extend(vec![0; MAX_HELD]);
        wrapped_frames(&mut buf);
        assert!(buf.len() <= MAX_HELD);
    }

    #[test]
    fn watched_frames_only_from_the_earbuds() {
        let mut b = Baseus::default();
        let mut out = Out::default();
        // The app's write is not taken as done
        b.observe(&hex("78 9C 00 0C 02 03 03 34 01 05 3B 03"), false, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        b.observe(&wrapped(&hex("34 01")), true, &mut out);
        assert_eq!(out.status.noise, None);
        b.observe(&wrapped(&hex("33 02 05 01 00")), true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        b.observe(&wrapped(&hex("02 50 00 40 01")), true, &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(80));
        assert!(out.take_sent().is_empty());
        // Direct
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.observe(&hex("AA 33 01 05 01 00"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Garbage
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.observe(&hex("12 34 AA 33 01"), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
    }

    /// Every frame a whole session sends: route found, every read, writes
    /// of each mode, read-backs, resends and refreshes
    fn everything_sent(route_answer: &[u8], wrap: bool) -> Vec<Vec<u8>> {
        let mut sent = Vec::new();
        let mut b = Baseus::default();
        let mut out = Out::default();
        b.start(&mut out);
        sent.extend(out.take_sent());
        if wrap {
            tick(&mut b, &mut out);
            sent.extend(out.take_sent());
        }
        b.received(route_answer, &mut out);
        let answer = |inner: &str| if wrap { wrapped(&hex(inner)) } else { [hex("AA"), hex(inner)].concat() };
        b.received(&answer("27 64 00"), &mut out);
        b.received(&answer("33 00 03 01 00"), &mut out);
        for mode in [NoiseCancellation, Transparency, Off, Adaptive] {
            b.set_noise(mode, &mut out);
            for _ in 0..4 {
                tick(&mut b, &mut out);
                b.received(&answer("33 00 03 01 00"), &mut out);
            }
        }
        for _ in 0..10 {
            tick(&mut b, &mut out);
        }
        sent.extend(out.take_sent());
        sent
    }

    #[test]
    fn never_a_denied_opcode() {
        let denied: Vec<u8> =
            [0x1A, 0x1B, 0x1C, 0x70, 0x71, 0x72, 0x37, 0x6B, 0x3C, 0x3D, 0x4D, 0x4F, 0x5A, 0x5C, 0x5F]
                .into_iter()
                .chain(0x2A..=0x2F)
                .chain([
                    0x5D, 0x6E, 0x6F, 0xFE, 0x63, 0x8A, 0x75, 0x77, 0x10, 0x24, 0x54, 0x31, 0x43, 0x97, 0x58, 0x01,
                    0xFF,
                ])
                .chain(0x03..=0x17)
                .collect();
        let direct = everything_sent(&hex("AA 02 64 00 64 01"), false);
        let wrapped_sent = everything_sent(&hex("78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56"), true);
        assert!(direct.len() > 5 && wrapped_sent.len() > 5);
        for f in direct.iter().chain(&wrapped_sent) {
            let op = op_of(f);
            assert!([0x02, 0x27, 0x33, 0x34].contains(&op), "{f:02X?}");
            assert!(!denied.contains(&op), "{f:02X?}");
            // Writes are the noise control's only, with a mode known
            if op == 0x34 {
                let mode = if f[0] == HOST_LEAD { f[2] } else { f[8] };
                assert!(mode <= 0x02, "{f:02X?}");
            }
        }
        // The only opcodes there are
        for code in 0..=0xFF_u8 {
            assert_eq!(Op::of(code).is_some(), [0x02, 0x27, 0x33, 0x34].contains(&code));
        }
    }

    #[test]
    fn channel_one_goes_first() {
        let p = channel_one_first(vec![Place::Channel(5), Place::Channel(1), Place::Channel(3)]);
        assert!(matches!(p[..], [Place::Channel(1), Place::Channel(5), Place::Channel(3)]));
    }

    #[test]
    fn other_makers_probes_take_no_baseus_answer() {
        use super::super::{earfun, moondrop, onemore, soundpeats, ugreen};
        for control in [&soundpeats::CONTROL, &earfun::CONTROL, &moondrop::CONTROL, &ugreen::CONTROL, &onemore::CONTROL]
        {
            for answer in ["AA 02 64 00 64 01", "78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56"] {
                let mut p = (control.protocol)(&[Place::Channel(1)]);
                p.probe();
                let mut out = Out::default();
                p.start(&mut out);
                while out.take_sent().is_empty() {
                    let t = p.deadline().unwrap();
                    p.timer(t, &mut out);
                }
                p.received(&hex(answer), &mut out);
                assert!(!p.identified(), "{} took {answer}", p.name());
            }
        }
    }
}

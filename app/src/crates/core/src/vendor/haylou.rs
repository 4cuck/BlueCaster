//! Haylou earbuds and headphones: the battery and noise control over their
//! control channel ([`super::control`]).
//!
//! A frame is `AA BB CC | type | op | length (2) | sequence | body | DD EE
//! FF`, the length big endian and counting the sequence byte and the body;
//! there is no checksum. The host reads with type C0 and writes with type
//! 80; the earbuds answer with type 00, the body starting with a status
//! (00: done) and the request's sequence byte, then the values as
//! `length id value…` items (the length counting the id). Unasked reports
//! (op 0x0E) carry items right after the sequence byte.
//!
//! The battery is read with op 0x02 (attribute mask 0x04): item 0x02, one
//! percent for headphones. The noise control is read with op 0x09 (mask
//! 0x200): item 0x09, 00 off, 01 noise cancelling, 02 transparency, FF for a
//! model without it; a report gives the mode in force under item 0x08. A
//! mode is written with op 0x08 and the item `02 04 mode`, and shown once a
//! read-back or a report gives it: the earbuds answer every write as done,
//! even one that changes nothing. The battery is read again every minute.
//!
//! The battery read comes first: only an answer in Haylou's frame, with a
//! done status and the battery item, makes the channel theirs. Then the
//! noise control is read, and offered unless the earbuds report it absent.
//! A battery item of more than one value (earbuds: each bud's, maybe the
//! case's) is not shown: the order of its values is not known for sure.
//!
//! Only these two reads and the noise control write are ever sent: never a
//! reset, a file transfer, a sound, or the codec, multipoint or game mode
//! settings ([`frame`] builds no other). Nothing is written unless the user
//! changes the mode, and no payload goes to the log. While another app
//! controls the earbuds, its traffic is only watched: the battery and the
//! mode shown come from the earbuds' answers and reports alone.
//!
//! The channel is looked for under the service the maker's control channel
//! is listed with by some models, then on the serial ports a probe may open
//! ([`super::probe::serial_places`]). The maker's company id is taken as
//! theirs in a Device ID record, but none was seen yet; earbuds that name no
//! maker and list a serial port on channel 10 get a probe
//! ([`super::probe`]): the battery read alone, once. Not tried with real
//! earbuds yet ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{BudBattery, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// The noise control of [`super::Vendor::control`]
pub const CONTROL: Control = Control { places, protocol };

/// The service some models list their control channel under
const CONTROL_SERVICE: &str = "0000fd3d-0000-1000-8000-00805f9b34fb";

fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    let mut places = vec![Place::Service(CONTROL_SERVICE)];
    places.extend(super::probe::places(host, addr, "Haylou"));
    places
}

fn protocol(_: &[Place]) -> Box<dyn Protocol> {
    Box::new(Haylou::default())
}

const START: [u8; 3] = [0xAA, 0xBB, 0xCC];
const END: [u8; 3] = [0xDD, 0xEE, 0xFF];
/// A frame's bytes before the sequence byte
const HEADER_LEN: usize = 7;
/// A frame's length field at most
const MAX_LEN: usize = 512;
/// Bytes kept while waiting for the rest of a frame, at most
const MAX_HELD: usize = 1024;

const TYPE_READ: u8 = 0xC0;
const TYPE_WRITE: u8 = 0x80;
const TYPE_ANSWER: u8 = 0x00;
const STATUS_DONE: u8 = 0x00;

/// Device info read, and its battery attribute
const OP_INFO: u8 = 0x02;
const MASK_BATTERY: u32 = 0x04;
const ITEM_BATTERY: u8 = 0x02;
/// Setting write, and the noise control's attribute
const OP_SET: u8 = 0x08;
const ATTR_NOISE: u8 = 0x04;
/// State read, and the noise control's ordinal
const OP_STATE: u8 = 0x09;
const MASK_NOISE: u32 = 1 << ITEM_NOISE;
const ITEM_NOISE: u8 = 0x09;
/// An unasked report, and the noise control's item in it
const OP_REPORT: u8 = 0x0E;
const REPORT_NOISE: u8 = 0x08;
/// A value of a feature the model lacks
const ABSENT: u8 = 0xFF;
/// The sequence bytes Haylou's app sends with each request
const SEQ_INFO: u8 = 0x02;
const SEQ_STATE: u8 = 0x09;
const SEQ_SET: u8 = 0x01;

const MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

/// How long an answer is waited for
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// Sends of a read before it is given up
const MAX_READS: u32 = 2;
/// The pauses before the battery read is tried again when nothing
/// answered (not while probing)
const FIND_PAUSES: [Duration; 2] = [Duration::from_secs(3), Duration::from_secs(6)];
/// From a write to its read-backs
const READ_BACKS: [Duration; 2] = [Duration::from_secs(1), Duration::from_secs(2)];
/// The battery is read again so often
const REFRESH: Duration = Duration::from_secs(60);

/// The only requests there are
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Request {
    Battery,
    Noise,
    SetNoise(u8),
}

fn frame(request: Request) -> Vec<u8> {
    let (kind, op, seq, body) = match request {
        Request::Battery => (TYPE_READ, OP_INFO, SEQ_INFO, MASK_BATTERY.to_be_bytes().to_vec()),
        Request::Noise => (TYPE_READ, OP_STATE, SEQ_STATE, MASK_NOISE.to_be_bytes().to_vec()),
        Request::SetNoise(mode) => (TYPE_WRITE, OP_SET, SEQ_SET, vec![0x02, ATTR_NOISE, mode]),
    };
    let mut f = START.to_vec();
    f.extend_from_slice(&[kind, op]);
    f.extend_from_slice(&((body.len() + 1) as u16).to_be_bytes());
    f.push(seq);
    f.extend_from_slice(&body);
    f.extend_from_slice(&END);
    f
}

/// The `length id value…` items of `b`; None: one runs past the end, or
/// has length 0
fn items(b: &[u8]) -> Option<Vec<(u8, &[u8])>> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let len = usize::from(b[i]);
        if len == 0 || i + 1 + len > b.len() {
            return None;
        }
        items.push((b[i + 1], &b[i + 2..i + 1 + len]));
        i += 1 + len;
    }
    Some(items)
}

/// A frame from the earbuds
#[derive(Debug, PartialEq, Eq)]
enum Frame {
    /// An answer done, to `op`, with its items
    Answer(u8, Vec<(u8, Vec<u8>)>),
    /// An unasked report's items
    Report(Vec<(u8, Vec<u8>)>),
}

fn owned(items: Vec<(u8, &[u8])>) -> Vec<(u8, Vec<u8>)> {
    items.into_iter().map(|(id, v)| (id, v.to_vec())).collect()
}

/// The frames from the earbuds in `buf`, taken out. A start without its end
/// where the length puts it is passed over byte by byte; an answer that is
/// not done, or whose items do not fit, is dropped; a frame cut short stays
/// for the rest.
fn frames(buf: &mut Vec<u8>) -> Vec<Frame> {
    let mut frames = Vec::new();
    loop {
        let Some(at) = buf.windows(3).position(|w| w == START) else {
            let keep = buf.len().min(2);
            buf.drain(..buf.len() - keep);
            break;
        };
        buf.drain(..at);
        if buf.len() < HEADER_LEN {
            break;
        }
        let len = usize::from(u16::from_be_bytes([buf[5], buf[6]]));
        if len == 0 || len > MAX_LEN {
            buf.drain(..1);
            continue;
        }
        let total = HEADER_LEN + len + END.len();
        if buf.len() < total {
            break;
        }
        if buf[total - END.len()..total] != END {
            buf.drain(..1);
            continue;
        }
        let (kind, op, body) = (buf[3], buf[4], &buf[HEADER_LEN..HEADER_LEN + len]);
        let frame = match (kind, op, body) {
            (TYPE_ANSWER, _, [STATUS_DONE, _seq, rest @ ..]) => items(rest).map(|i| Frame::Answer(op, owned(i))),
            (_, OP_REPORT, [_seq, rest @ ..]) if kind != TYPE_ANSWER => items(rest).map(|i| Frame::Report(owned(i))),
            _ => None,
        };
        frames.extend(frame);
        buf.drain(..total);
    }
    if buf.len() > MAX_HELD {
        buf.clear();
    }
    frames
}

fn item(items: &[(u8, Vec<u8>)], id: u8) -> Option<&[u8]> {
    items.iter().find(|(i, _)| *i == id).map(|(_, v)| v.as_slice())
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0x00 => Some(NoiseMode::Off),
        0x01 => Some(NoiseMode::NoiseCancellation),
        0x02 => Some(NoiseMode::Transparency),
        _ => None,
    }
}

fn mode_value(mode: NoiseMode) -> Option<u8> {
    match mode {
        NoiseMode::Off => Some(0x00),
        NoiseMode::NoiseCancellation => Some(0x01),
        NoiseMode::Transparency => Some(0x02),
        NoiseMode::Adaptive => None,
    }
}

/// The battery item of a battery answer: one to three values
fn battery_item(items: &[(u8, Vec<u8>)]) -> Option<&[u8]> {
    item(items, ITEM_BATTERY).filter(|v| (1..=3).contains(&v.len()))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Battery,
    Noise,
}

impl Read {
    fn request(self) -> Request {
        match self {
            Read::Battery => Request::Battery,
            Read::Noise => Request::Noise,
        }
    }
}

#[derive(Default)]
struct Haylou {
    buf: Vec<u8>,
    /// The battery read answered in Haylou's frame
    identified: bool,
    /// Rounds of the first battery read gone unanswered
    rounds: usize,
    /// The first battery read is due again after a pause
    again_at: Option<Instant>,
    /// The read waiting for its answer, until when, sends of it
    waiting: Option<(Read, Instant, u32)>,
    queued: Vec<Read>,
    /// The noise control read never answered: not sent again
    noise_silent: bool,
    refresh_at: Option<Instant>,
    /// The mode asked for, its read-backs so far, and when the next is due
    asked: Option<(NoiseMode, usize, Option<Instant>)>,
    /// A battery of several values was logged
    told_values: bool,
    probing: bool,
    wrong_place: bool,
}

impl Haylou {
    fn read(&mut self, read: Read, sends: u32, now: Instant, out: &mut Out) {
        out.send(frame(read.request()));
        self.waiting = Some((read, now + ANSWER_WAIT, sends + 1));
    }

    fn queue(&mut self, read: Read) {
        if read == Read::Noise && self.noise_silent {
            return;
        }
        if self.waiting.map(|w| w.0) != Some(read) && !self.queued.contains(&read) {
            self.queued.push(read);
        }
    }

    fn next(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_none() && self.identified && !self.queued.is_empty() {
            let read = self.queued.remove(0);
            self.read(read, 0, now, out);
        }
    }

    fn battery(&mut self, values: &[u8], out: &mut Out) {
        match *values {
            [percent] if percent <= 100 => {
                let b = Some(BudBattery { percent, charging: false });
                out.status.left = b;
                out.status.right = b;
            }
            _ if !self.told_values => {
                tracing::info!("Haylou: battery answer of {} values, not shown", values.len());
                self.told_values = true;
            }
            _ => {}
        }
    }

    /// The mode in force, from an answer or a report
    fn noise(&mut self, value: u8, out: &mut Out) {
        let mode = noise_mode(value);
        out.status.noise = mode;
        if let Some((asked, ..)) = self.asked
            && mode == Some(asked)
        {
            self.asked = None;
        }
    }

    fn take(&mut self, frame: Frame, now: Instant, out: &mut Out) {
        match frame {
            Frame::Answer(OP_INFO, items) => {
                let Some(values) = battery_item(&items) else { return };
                if !self.identified {
                    tracing::info!("Haylou: the battery read answered in Haylou's frame");
                    self.identified = true;
                    self.again_at = None;
                    self.refresh_at = Some(now + REFRESH);
                    self.queue(Read::Noise);
                }
                if self.waiting.is_some_and(|w| w.0 == Read::Battery) {
                    self.waiting = None;
                }
                self.battery(values, out);
            }
            Frame::Answer(OP_STATE, items) if self.identified => {
                let Some(&value) = item(&items, ITEM_NOISE).and_then(|v| v.first()) else { return };
                if self.waiting.is_some_and(|w| w.0 == Read::Noise) {
                    self.waiting = None;
                }
                if value == ABSENT {
                    if !self.noise_silent {
                        tracing::info!("Haylou: no noise control on these");
                        self.noise_silent = true;
                    }
                    return;
                }
                if out.status.noise_modes.is_empty() {
                    tracing::info!("Haylou: noise control answers ({:?})", noise_mode(value));
                    out.status.noise_modes = MODES.to_vec();
                }
                self.noise(value, out);
            }
            Frame::Report(items) if self.identified => {
                if let Some(&value) = item(&items, REPORT_NOISE).and_then(|v| v.first())
                    && !out.status.noise_modes.is_empty()
                {
                    self.noise(value, out);
                }
            }
            // A write's answer says nothing: the read-back does
            _ => {}
        }
    }
}

impl Protocol for Haylou {
    fn name(&self) -> &'static str {
        "Haylou"
    }

    fn start(&mut self, out: &mut Out) {
        out.send(frame(Request::Battery));
        self.waiting = Some((Read::Battery, Instant::now() + ANSWER_WAIT, 1));
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.buf.extend_from_slice(data);
        let now = Instant::now();
        for f in frames(&mut self.buf) {
            self.take(f, now, out);
        }
        self.next(now, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        let Some(value) = mode_value(mode) else { return };
        if !self.identified || !out.status.noise_modes.contains(&mode) {
            return;
        }
        out.send(frame(Request::SetNoise(value)));
        self.asked = Some((mode, 0, Some(Instant::now() + READ_BACKS[0])));
    }

    fn deadline(&self) -> Option<Instant> {
        [self.again_at, self.waiting.map(|w| w.1), self.asked.and_then(|a| a.2), self.refresh_at]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.again_at.is_some_and(|at| at <= now) {
            self.again_at = None;
            self.read(Read::Battery, 0, now, out);
            return;
        }
        if let Some((read, at, sends)) = self.waiting
            && at <= now
        {
            self.waiting = None;
            if !self.identified {
                match FIND_PAUSES.get(self.rounds) {
                    Some(&pause) if !self.probing => {
                        self.rounds += 1;
                        tracing::info!(
                            "Haylou: no answer to the battery read yet, reading it again in {} s",
                            pause.as_secs()
                        );
                        self.again_at = Some(now + pause);
                    }
                    _ => {
                        tracing::info!("Haylou: no answer in Haylou's frame to the battery read, no control here");
                        self.wrong_place = true;
                    }
                }
                return;
            }
            if sends < MAX_READS {
                self.read(read, sends, now, out);
            } else {
                tracing::info!("Haylou: no answer to the {read:?} read");
                if read == Read::Noise {
                    self.noise_silent = true;
                    self.asked = None;
                }
            }
        }
        if let Some((mode, checks, Some(at))) = self.asked
            && at <= now
        {
            match READ_BACKS.get(checks + 1) {
                Some(&pause) => self.asked = Some((mode, checks + 1, Some(now + pause))),
                None => self.asked = Some((mode, checks + 1, None)),
            }
            self.queue(Read::Noise);
        } else if let Some((mode, checks, None)) = self.asked
            && checks >= READ_BACKS.len()
            && self.waiting.is_none()
            && !self.queued.contains(&Read::Noise)
        {
            tracing::info!("Haylou: {mode:?} not confirmed by {checks} read-backs");
            self.asked = None;
        }
        if self.refresh_at.is_some_and(|at| at <= now) {
            self.refresh_at = Some(now + REFRESH);
            self.queue(Read::Battery);
        }
        self.next(now, out);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        // The app's requests: nothing in them is needed
        if !from_earbuds {
            return;
        }
        self.buf.extend_from_slice(data);
        for f in frames(&mut self.buf) {
            match f {
                Frame::Answer(OP_INFO, items) => {
                    if let Some(values) = battery_item(&items) {
                        self.battery(values, out);
                    }
                }
                Frame::Answer(OP_STATE, items) => {
                    if let Some(&value) = item(&items, ITEM_NOISE).and_then(|v| v.first()) {
                        out.status.noise = noise_mode(value);
                    }
                }
                Frame::Report(items) => {
                    if let Some(&value) = item(&items, REPORT_NOISE).and_then(|v| v.first()) {
                        out.status.noise = noise_mode(value);
                    }
                }
                _ => {}
            }
        }
    }

    /// No answer in Haylou's frame to the battery read
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    /// The battery read alone, once
    fn probe(&mut self) {
        self.probing = true;
    }

    fn identified(&self) -> bool {
        self.identified
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoiseMode::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    const BATTERY_ANSWER: &str = "AA BB CC 00 02 00 05 00 02 02 02 64 DD EE FF";
    const STATE_ANSWER: &str = "AA BB CC 00 09 00 11 00 09 02 09 01 02 0A FF 02 0B 00 02 0C FF 02 0F 00 DD EE FF";

    /// An answer done to `op` with `items`
    fn answer(op: u8, items: &[u8]) -> Vec<u8> {
        let mut f = START.to_vec();
        f.extend_from_slice(&[TYPE_ANSWER, op]);
        f.extend_from_slice(&((items.len() + 2) as u16).to_be_bytes());
        f.extend_from_slice(&[STATUS_DONE, 0x01]);
        f.extend_from_slice(items);
        f.extend_from_slice(&END);
        f
    }

    fn state(mode: u8) -> Vec<u8> {
        answer(OP_STATE, &[0x02, ITEM_NOISE, mode])
    }

    fn tick(h: &mut Haylou, out: &mut Out) -> Instant {
        let due = h.deadline().unwrap();
        h.timer(due, out);
        due
    }

    /// Started, the battery and the noise control (Off) answered
    fn ready() -> (Haylou, Out) {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC C0 02 00 05 02 00 00 00 04 DD EE FF")]);
        h.received(&hex(BATTERY_ANSWER), &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC C0 09 00 05 09 00 00 02 00 DD EE FF")]);
        h.received(&state(0x00), &mut out);
        assert!(out.take_sent().is_empty());
        (h, out)
    }

    #[test]
    fn requests_are_the_apps() {
        assert_eq!(frame(Request::Battery), hex("AA BB CC C0 02 00 05 02 00 00 00 04 DD EE FF"));
        assert_eq!(frame(Request::SetNoise(0x01)), hex("AA BB CC 80 08 00 04 01 02 04 01 DD EE FF"));
        assert_eq!(frame(Request::SetNoise(0x02)), hex("AA BB CC 80 08 00 04 01 02 04 02 DD EE FF"));
        assert_eq!(frame(Request::SetNoise(0x00)), hex("AA BB CC 80 08 00 04 01 02 04 00 DD EE FF"));
        // The noise control alone of the worked "ANC and game mode" read
        assert_eq!(frame(Request::Noise), hex("AA BB CC C0 09 00 05 09 00 00 02 00 DD EE FF"));
        assert_eq!(MASK_NOISE, 0x200);
    }

    #[test]
    fn the_worked_answers() {
        let mut buf = hex(BATTERY_ANSWER);
        assert_eq!(frames(&mut buf), [Frame::Answer(OP_INFO, vec![(0x02, vec![0x64])])]);
        let mut buf = hex(STATE_ANSWER);
        let [Frame::Answer(OP_STATE, items)] = &frames(&mut buf)[..] else { panic!() };
        assert_eq!(item(items, ITEM_NOISE), Some(&[0x01][..]));
        assert_eq!(item(items, 0x0A), Some(&[ABSENT][..]));
        assert_eq!(items.len(), 5);
        // A button's report
        let mut buf = hex("AA BB CC C0 0E 00 04 0A 02 08 02 DD EE FF");
        assert_eq!(frames(&mut buf), [Frame::Report(vec![(REPORT_NOISE, vec![0x02])])]);
        assert!(buf.is_empty());
    }

    #[test]
    fn identified_by_the_battery_answer() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.probe();
        h.start(&mut out);
        assert!(!h.identified());
        h.received(&hex(BATTERY_ANSWER), &mut out);
        assert!(h.identified() && !h.wrong_place());
        assert_eq!(out.status.left, Some(BudBattery { percent: 100, charging: false }));
        assert_eq!(out.status.right, out.status.left);
    }

    #[test]
    fn probe_gives_up_after_one_read() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.probe();
        h.start(&mut out);
        tick(&mut h, &mut out);
        assert!(h.wrong_place() && !h.identified());
        assert_eq!(out.take_sent().len(), 1);
        assert!(h.deadline().is_none());
    }

    #[test]
    fn not_probed_tries_again_after_pauses() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        let mut ticks = 0;
        while !h.wrong_place() {
            tick(&mut h, &mut out);
            ticks += 1;
            assert!(ticks < 20);
        }
        let sent = out.take_sent();
        assert_eq!(sent.len(), 1 + FIND_PAUSES.len());
        assert!(sent.iter().all(|f| *f == frame(Request::Battery)));
        // A late answer still counts
        let mut h = Haylou::default();
        h.start(&mut out);
        tick(&mut h, &mut out);
        h.received(&hex(BATTERY_ANSWER), &mut out);
        assert!(h.identified() && h.again_at.is_none());
    }

    #[test]
    fn answers_that_tell_nothing() {
        for answer_text in [
            // Not done; the battery item missing; an item past the end
            "AA BB CC 00 02 00 05 01 02 02 02 64 DD EE FF",
            "AA BB CC 00 02 00 05 00 02 02 05 64 DD EE FF",
            "AA BB CC 00 02 00 05 00 02 03 02 64 DD EE FF",
            // No end where the length puts it; cut short
            "AA BB CC 00 02 00 05 00 02 02 02 64 DD EE 00",
            "AA BB CC 00 02 00 05 00 02 02 02 64",
            // A request echoed; a report
            "AA BB CC C0 02 00 05 02 00 00 00 04 DD EE FF",
            "AA BB CC C0 0E 00 04 0A 02 08 02 DD EE FF",
            // Other makers' frames
            "AA 02 64 00 64 01",
            "78 9C 00 0E 02 01 05 02 64 00 64 01 2C 56",
            "FF 03 00 04 00 0A 83 09 00 41 42 43",
        ] {
            let mut h = Haylou::default();
            let mut out = Out::default();
            h.probe();
            h.start(&mut out);
            out.take_sent();
            h.received(&hex(answer_text), &mut out);
            assert!(!h.identified(), "{answer_text}");
            assert!(out.take_sent().is_empty(), "{answer_text}");
            assert_eq!(out.status, ipc::BudsStatus::default(), "{answer_text}");
        }
    }

    #[test]
    fn answers_in_pieces_and_together() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        let a = hex(BATTERY_ANSWER);
        h.received(&[0x00, 0x11], &mut out);
        h.received(&a[..5], &mut out);
        h.received(&a[5..12], &mut out);
        assert!(!h.identified());
        h.received(&a[12..], &mut out);
        assert!(h.identified());
        // Both answers in one piece
        let mut h = Haylou::default();
        h.start(&mut out);
        out.take_sent();
        let mut both = a.clone();
        both.extend(state(0x02));
        h.received(&both, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.noise_modes, MODES);
    }

    #[test]
    fn noise_control_offered_once_read() {
        let (_, out) = ready();
        assert_eq!(out.status.noise_modes, MODES);
        assert_eq!(out.status.noise, Some(Off));
        // The worked answer: noise cancelling
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        h.received(&hex(BATTERY_ANSWER), &mut out);
        h.received(&hex(STATE_ANSWER), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
    }

    #[test]
    fn absent_or_silent_noise_control_is_not_offered() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        h.received(&hex(BATTERY_ANSWER), &mut out);
        h.received(&state(ABSENT), &mut out);
        assert!(out.status.noise_modes.is_empty());
        h.set_noise(NoiseCancellation, &mut out);
        out.take_sent();
        // The refresh reads the battery only
        tick(&mut h, &mut out);
        assert_eq!(out.take_sent(), [frame(Request::Battery)]);
        // Never answered: given up after two sends
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        h.received(&hex(BATTERY_ANSWER), &mut out);
        out.take_sent();
        tick(&mut h, &mut out);
        tick(&mut h, &mut out);
        assert_eq!(out.take_sent(), [frame(Request::Noise)]);
        assert!(out.status.noise_modes.is_empty() && h.noise_silent && !h.wrong_place());
    }

    #[test]
    fn write_confirmed_by_read_back() {
        let (mut h, mut out) = ready();
        h.set_noise(NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), [hex("AA BB CC 80 08 00 04 01 02 04 01 DD EE FF")]);
        // The write's answer says nothing
        h.received(&answer(OP_SET, &[]), &mut out);
        h.received(&hex("AA BB CC 00 08 00 02 01 01 DD EE FF"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        tick(&mut h, &mut out);
        assert_eq!(out.take_sent(), [frame(Request::Noise)]);
        h.received(&state(0x01), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(h.asked.is_none());
    }

    #[test]
    fn write_not_confirmed_is_given_up() {
        let (mut h, mut out) = ready();
        h.set_noise(Transparency, &mut out);
        out.take_sent();
        for _ in 0..READ_BACKS.len() {
            tick(&mut h, &mut out);
            assert_eq!(out.take_sent(), [frame(Request::Noise)]);
            h.received(&state(0x00), &mut out);
        }
        tick(&mut h, &mut out);
        assert!(h.asked.is_none());
        // Never written again
        assert!(out.take_sent().iter().all(|f| f[3] != TYPE_WRITE));
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn a_report_confirms_and_follows_the_button() {
        let (mut h, mut out) = ready();
        h.set_noise(Transparency, &mut out);
        h.received(&hex("AA BB CC C0 0E 00 04 0A 02 08 02 DD EE FF"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(h.asked.is_none());
        // Notify type too
        h.received(&hex("AA BB CC 02 0E 00 04 0A 02 08 01 DD EE FF"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // A value not known: no mode rather than a wrong one
        h.received(&hex("AA BB CC 02 0E 00 04 0A 02 08 04 DD EE FF"), &mut out);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn several_battery_values_are_not_shown() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.start(&mut out);
        h.received(&answer(OP_INFO, &[0x04, ITEM_BATTERY, 0x50, 0x40, 0x30]), &mut out);
        assert!(h.identified());
        assert_eq!(out.status.left, None);
        assert_eq!(out.status.case, None);
        // Over 100: not shown
        h.received(&answer(OP_INFO, &[0x02, ITEM_BATTERY, 0x65]), &mut out);
        assert_eq!(out.status.left, None);
    }

    #[test]
    fn garbage_changes_nothing() {
        let (mut h, mut out) = ready();
        let before = out.status.clone();
        for junk in ["", "00", "AA BB", "AA BB CC 00 09 FF FF", "AA BB CC 00 09 00 00 DD EE FF", "DD EE FF"] {
            h.received(&hex(junk), &mut out);
        }
        assert_eq!(out.status, before);
        let mut buf = hex("AA BB CC 00 09 01 F0");
        buf.extend(vec![0; MAX_HELD]);
        frames(&mut buf);
        assert!(buf.len() <= MAX_HELD);
    }

    #[test]
    fn watched_answers_only_from_the_earbuds() {
        let mut h = Haylou::default();
        let mut out = Out::default();
        h.observe(&frame(Request::SetNoise(0x01)), false, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        h.observe(&answer(OP_SET, &[]), true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus::default());
        h.observe(&hex(STATE_ANSWER), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        h.observe(&hex("AA BB CC C0 0E 00 04 0A 02 08 00 DD EE FF"), true, &mut out);
        assert_eq!(out.status.noise, Some(Off));
        h.observe(&hex(BATTERY_ANSWER), true, &mut out);
        assert_eq!(out.status.left.map(|l| l.percent), Some(100));
        assert!(out.take_sent().is_empty() && out.status.noise_modes.is_empty());
    }

    #[test]
    fn never_a_denied_request() {
        let (mut h, mut out) = ready();
        for mode in [NoiseCancellation, Transparency, Off, Adaptive] {
            h.set_noise(mode, &mut out);
            for _ in 0..4 {
                tick(&mut h, &mut out);
                h.received(&state(0x00), &mut out);
            }
        }
        for _ in 0..5 {
            tick(&mut h, &mut out);
        }
        let sent = out.take_sent();
        assert!(sent.len() > 5);
        for f in &sent {
            let (kind, op, body) = (f[3], f[4], &f[8..f.len() - 3]);
            match (kind, op) {
                (TYPE_READ, OP_INFO) => assert_eq!(body, MASK_BATTERY.to_be_bytes()),
                (TYPE_READ, OP_STATE) => assert_eq!(body, MASK_NOISE.to_be_bytes()),
                // The noise control's attribute only, with a mode known
                (TYPE_WRITE, OP_SET) => assert!(body[..2] == [0x02, ATTR_NOISE] && body[2] <= 0x02, "{f:02X?}"),
                _ => panic!("{f:02X?}"),
            }
            // Never a reset, a file, a config write (sound, equalizer)
            assert!(![0x11, 0x12, 0xF2, 0xF3].contains(&op));
        }
    }

    #[test]
    fn other_makers_probes_take_no_haylou_answer() {
        use super::super::{earfun, moondrop, onemore, soundpeats, ugreen};
        for control in [&soundpeats::CONTROL, &earfun::CONTROL, &moondrop::CONTROL, &ugreen::CONTROL, &onemore::CONTROL]
        {
            for a in [BATTERY_ANSWER, STATE_ANSWER] {
                let mut p = (control.protocol)(&[Place::Channel(10)]);
                p.probe();
                let mut out = Out::default();
                p.start(&mut out);
                while out.take_sent().is_empty() {
                    let t = p.deadline().unwrap();
                    p.timer(t, &mut out);
                }
                p.received(&hex(a), &mut out);
                assert!(!p.identified(), "{} took {a}", p.name());
            }
        }
    }

    #[test]
    fn the_control_service_first() {
        // As a 128-bit UUID the stack parses
        assert!(bt_host::parse_uuid(CONTROL_SERVICE).is_some());
    }
}

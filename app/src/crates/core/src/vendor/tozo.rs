//! TOZO earbuds and headphones: noise control and the custom equalizer
//! ([`super::control`]). Earbuds take TOZO's frames over Bluetooth LE, in
//! TOZO's GATT service (0xB610: commands written without response to
//! 0xB611, answers notified by 0xB612), at their classic address; that place
//! is tried first. Headphones take them over a serial port service's RFCOMM
//! channel: channel 1, where headphones were seen to answer, is tried first,
//! but only when SDP lists a serial port there: nothing is sent to a channel
//! that may be the hands-free service.
//!
//! Over LE, the earbuds send a burst of their state once the answers are
//! subscribed to: what comes in the first 1.2 s is passed over. Then only
//! the noise mode read goes out, and nothing else is sent until it is
//! answered as TOZO's earbuds answer it (a mode from 0 to 4 or 6, or FF);
//! with no such answer in 2.5 s the place is given up. Each notification is
//! whole: what is left of one is no frame and goes. Two settings whose write
//! makes some earbuds drop their LE link (multipoint and LDAC) are never
//! written, here nor over RFCOMM.
//!
//! A frame is `op | id | length | payload | check`, the same both ways:
//! op 00 reads the parameter `id`, op 10 writes it, and the check byte is
//! the sum of the payload bytes. A read is answered with the value under
//! the same op and id; a write is answered with a status (00: received,
//! FF: not supported). A parameter the headphones lack is read as FF. The
//! channel may also carry the chip maker's own frames (`FE DC BA ... EF`):
//! skipped whole.
//!
//! Parameters used, and nothing else:
//!
//! - 0x30 reads the noise mode in force (0 off, 1 noise cancellation,
//!   2 transparency, 6 adaptive; 3 wind noise reduction and 4 leisure have
//!   no mode here and show none, 5 is not known);
//! - 0x04 turns noise cancellation on (01) or off (00);
//! - 0x05 turns transparency on (01);
//! - 0x11 turns adaptive noise cancellation on (01);
//! - 0x0B reads and writes the custom equalizer.
//!
//! They are read one after the other. Off and noise cancellation are
//! offered once 0x04 answers (or the mode read shows noise cancellation),
//! transparency once 0x05 does (or it is in force), adaptive once 0x11
//! answers 00 or 01 (one model family uses that parameter for something
//! else, so it is written only where it reads as a switch); an FF answer
//! offers nothing. A mode read that answers a value not known shows no mode
//! but takes nothing away. Wind noise reduction and leisure are not
//! offered. When nothing answers, the reads are sent again after growing
//! pauses, as headphones may still be settling; after the last pause the
//! place is given up.
//!
//! Writes are never sent twice. A status of 00 only says the write arrived:
//! the mode takes effect later, so it is read back 1.5 and 3 s after the
//! write. When neither read-back shows the mode, an FF status means the
//! parameter is not supported: the modes it writes are no longer offered.
//! Any other non-zero status counts as a refusal, and a mode refused twice in
//! a row is no longer offered. The headphones may send notices of their own
//! (`20 | id | length | payload | check`); one about the noise mode is
//! followed by a mode read 1.5 s later, so a change made on the headphones
//! shows. Other notices are passed over.
//!
//! The equalizer has 10 bands, 20 Hz to 12.8 kHz, one octave apart. Its
//! read answers 20 bytes: each band's gain in tenths of a dB (a signed
//! byte), then 10 more bytes per band whose meaning is not settled. A write
//! carries all 10 gains, those 10 bytes exactly as read, and a last byte:
//! 00 applies the curve at once without saving it, 01 would also replace
//! the curve the headphones keep. Only 00 is sent, so the headphones' own
//! curve comes back when they power off. As a read may lag a write, or not
//! show an unsaved one at all, the write's status (00: taken) confirms it;
//! without a status the curve is read back, twice at most. Gains are offered
//! within +-5 dB, the range seen taken on every model. No preset can be
//! chosen: the maker's app writes its presets as curves, and their names
//! and gains are not known. Multipoint can be read but its write is not
//! known: not offered.
//!
//! While another app controls the headphones, its frames are only watched:
//! the mode and the curve shown come from the headphones' answers to the
//! app's reads. A write's answer is a status, not the value: not used.
//!
//! No Device ID record or service of TOZO's own is known: earbuds and
//! headphones are TOZO's by the address blocks registered to TOZO
//! ([`super::Vendor::owns_address`]), or by developer mode's "Always". Not
//! tried with real headphones yet ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{EqBand, EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};
use super::gatt::GattPlace;

/// What the generic noise control uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol: |_| Box::new(Tozo::new()) };

const NAME: &str = "TOZO";

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
/// A Bluetooth SIG service class UUID ends so
const SIG_BASE: &str = "-0000-1000-8000-00805f9b34fb";
/// The channel headphones were seen to answer on
const KNOWN_CHANNEL: u8 = 1;
/// SDP records asked for while another query runs
const RECORDS_TRIES: usize = 5;
const RECORDS_RETRY: Duration = Duration::from_millis(500);

/// TOZO's GATT service over LE, where earbuds answer
const LE_PLACE: GattPlace = GattPlace { service: 0xB610, command: 0xB611, answers: 0xB612, ..GattPlace::BASE };
/// From the subscription to the answers over LE to the first read: the
/// earbuds' burst of state frames is passed over meanwhile
const LE_SETTLE: Duration = Duration::from_millis(1200);
/// How long the first mode read over LE is waited for
const PROBE_TIMEOUT: Duration = Duration::from_millis(2500);

/// TOZO's GATT service over LE while LE runs, then the serial port channels
/// the SDP records list. None when the records are not known and LE does
/// not run: asked again later.
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    let le = host.le_ready() || host.asha_ready();
    let serial = serial_channels(host, addr);
    if serial.is_none() && !le {
        return Vec::new();
    }
    let mut places = if le { vec![Place::Gatt(LE_PLACE)] } else { Vec::new() };
    places.extend(serial.unwrap_or_default());
    places
}

/// The serial port channels the SDP records list; None when the records
/// are not known
fn serial_channels(host: &BtHost, addr: [u8; 6]) -> Option<Vec<Place>> {
    for _ in 0..RECORDS_TRIES {
        match host.device_services(addr) {
            Ok(records) => return Some(serial_places(&records)),
            Err(bt_host::ServicesError::Busy) => std::thread::sleep(RECORDS_RETRY),
            Err(e) => {
                tracing::info!("{NAME}: SDP records not known ({e:?}), no serial port channel");
                return None;
            }
        }
    }
    tracing::info!("{NAME}: SDP records not known, no serial port channel");
    None
}

/// The channels of serial port records, channel 1 first, then in the
/// records' order. A channel another standard service also lists (hands-free,
/// headset, phonebook...) is never used.
fn serial_places(records: &[bt_host::SdpRecord]) -> Vec<Place> {
    let serial = |r: &bt_host::SdpRecord| r.classes.iter().any(|c| c.eq_ignore_ascii_case(SERIAL_PORT));
    let standard = |c: &String| c.get(8..).is_some_and(|s| s.eq_ignore_ascii_case(SIG_BASE));
    let other_service =
        |ch: u8| records.iter().any(|r| r.rfcomm_channel == Some(ch) && !serial(r) && r.classes.iter().any(standard));
    let mut channels: Vec<u8> = Vec::new();
    for ch in records.iter().filter(|r| serial(r)).filter_map(|r| r.rfcomm_channel) {
        if !channels.contains(&ch) && !other_service(ch) {
            channels.push(ch);
        }
    }
    // Stable: the others keep the records' order
    channels.sort_by_key(|&ch| ch != KNOWN_CHANNEL);
    if channels.is_empty() {
        tracing::info!("{NAME}: no serial port channel in {} SDP records", records.len());
    }
    channels.into_iter().map(Place::Channel).collect()
}

const READ: u8 = 0x00;
const WRITE: u8 = 0x10;
/// A notice the headphones send by themselves
const NOTICE: u8 = 0x20;

const NOISE_MODE: u8 = 0x30;
const NOISE_CANCELLING: u8 = 0x04;
const TRANSPARENCY: u8 = 0x05;
const ADAPTIVE: u8 = 0x11;
const EQ: u8 = 0x0B;
/// Notices about the noise mode: transparency, noise cancellation, wind,
/// leisure, adaptive, the mode in force
const NOISE_NOTICES: [u8; 6] = [0x10, 0x11, 0x13, 0x14, 0x15, 0x30];
/// From a notice about the noise mode to the mode read: the mode reads
/// right only a while after it changed
const NOTICE_READ: Duration = Duration::from_millis(1500);

const OFF: u8 = 0x00;
const ON: u8 = 0x01;
const TAKEN: u8 = 0x00;
/// A read's value or a write's status: the headphones lack the parameter
const UNSUPPORTED: u8 = 0xFF;
/// The mode read's values that make an answer over LE TOZO's: the modes 0
/// to 4 and 6, or none (earbuds without noise control)
const PROBE_VALUES: [u8; 7] = [0, 1, 2, 3, 4, 6, UNSUPPORTED];

/// The chip maker's own frames on the same channel: this start, a flag and
/// an opcode byte, a 16-bit big-endian length, the body, and this end
const RCSP_START: [u8; 3] = [0xFE, 0xDC, 0xBA];
const RCSP_END: u8 = 0xEF;
const RCSP_HEADER: usize = 7;
/// A longer body: not such a frame
const RCSP_MAX_BODY: usize = 512;

/// The equalizer's bands
const EQ_HZ: [u32; 10] = [20, 50, 100, 200, 400, 800, 1600, 3200, 6400, 12800];
/// Gains offered, tenths of a dB
const EQ_MIN: i16 = -50;
const EQ_MAX: i16 = 50;
/// The write's last byte: apply now, do not save. 01 (save, replacing the
/// headphones' own curve) is never sent.
const EQ_LIVE: u8 = 0x00;

/// A longer payload: not a frame of ours (the channel also carries other
/// packets)
const MAX_PAYLOAD: usize = 64;
const MAX_BUFFER: usize = 1024;

/// How long one read's answer is waited for
const READ_TIMEOUT: Duration = Duration::from_millis(800);
/// How often the mode read is sent in a round of reads when no answer comes
const READ_TRIES: u32 = 2;
/// After a round of reads that nothing answered, the pause before the next
/// one; after the last, the place is given up
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From an equalizer read-back that did not show the curve to the next one
const READ_BACK_DELAY: Duration = Duration::from_millis(500);
/// From a mode write to each of its read-backs: a mode takes effect a while
/// after the write's status
const MODE_READ_BACKS: [Duration; 2] = [Duration::from_millis(1500), Duration::from_millis(3000)];
/// Equalizer read-backs per write
const READ_BACKS: u32 = 2;
/// Writes of a mode in a row, each refused (a non-zero status other than
/// FF) and never read back, after which the mode is no longer offered
const REFUSALS_TO_DROP: u32 = 2;

fn sum(payload: &[u8]) -> u8 {
    payload.iter().fold(0u8, |s, &b| s.wrapping_add(b))
}

fn frame(op: u8, id: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = vec![op, id, payload.len() as u8];
    out.extend_from_slice(payload);
    out.push(sum(payload));
    out
}

fn read(id: u8) -> Vec<u8> {
    frame(READ, id, &[])
}

/// The write for a mode; None: none known
fn write(mode: NoiseMode) -> Option<Vec<u8>> {
    match mode {
        NoiseMode::Off => Some(frame(WRITE, NOISE_CANCELLING, &[OFF])),
        NoiseMode::NoiseCancellation => Some(frame(WRITE, NOISE_CANCELLING, &[ON])),
        NoiseMode::Transparency => Some(frame(WRITE, TRANSPARENCY, &[ON])),
        NoiseMode::Adaptive => Some(frame(WRITE, ADAPTIVE, &[ON])),
    }
}

/// The curve of an equalizer read's answer: the gains (tenths of a dB) and
/// the 10 bytes kept for the write
fn eq_curve(payload: &[u8]) -> Option<(Vec<i16>, [u8; 10])> {
    if payload.len() != 2 * EQ_HZ.len() {
        return None;
    }
    let gains = payload[..10].iter().map(|&b| i16::from(b as i8)).collect();
    Some((gains, payload[10..].try_into().ok()?))
}

/// The equalizer write: `gains` (tenths of a dB) and `kept`, as read
fn eq_write(gains: &[i16], kept: &[u8; 10]) -> Option<Vec<u8>> {
    if gains.len() != EQ_HZ.len() {
        return None;
    }
    let mut payload: Vec<u8> = gains.iter().map(|&g| g.clamp(i8::MIN.into(), i8::MAX.into()) as i8 as u8).collect();
    payload.extend(kept);
    payload.push(EQ_LIVE);
    Some(frame(WRITE, EQ, &payload))
}

/// Shows `gains` as the custom curve
fn show_eq(status: &mut ipc::BudsStatus, gains: Vec<i16>) {
    let bands = EQ_HZ.iter().map(|&hz| EqBand { hz, min: EQ_MIN, max: EQ_MAX, step: 1 }).collect();
    status.eq = Some(EqStatus { presets: Vec::new(), preset: None, bands, gains });
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0 => Some(NoiseMode::Off),
        1 => Some(NoiseMode::NoiseCancellation),
        2 => Some(NoiseMode::Transparency),
        6 => Some(NoiseMode::Adaptive),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Reply {
    op: u8,
    id: u8,
    payload: Vec<u8>,
}

/// Frames out of a byte stream that may come in pieces. Bytes that start
/// no valid frame are skipped one at a time.
#[derive(Default)]
struct Frames {
    buf: Vec<u8>,
}

impl Frames {
    fn feed(&mut self, data: &[u8]) -> Vec<Reply> {
        self.buf.extend_from_slice(data);
        let mut replies = Vec::new();
        while self.buf.len() >= 3 {
            if self.buf.starts_with(&RCSP_START) {
                if self.buf.len() < RCSP_HEADER {
                    break;
                }
                let body = usize::from(u16::from_be_bytes([self.buf[5], self.buf[6]]));
                let total = RCSP_HEADER + body + 1;
                if body <= RCSP_MAX_BODY && self.buf.len() < total {
                    break;
                }
                if body <= RCSP_MAX_BODY && self.buf[total - 1] == RCSP_END {
                    self.buf.drain(..total);
                } else {
                    self.buf.remove(0);
                }
                continue;
            }
            let (op, id, len) = (self.buf[0], self.buf[1], usize::from(self.buf[2]));
            if !matches!(op, READ | WRITE | NOTICE) || len > MAX_PAYLOAD {
                self.buf.remove(0);
                continue;
            }
            if self.buf.len() < 4 + len {
                if self.buf.len() > MAX_BUFFER {
                    self.buf.clear();
                }
                break;
            }
            let payload = &self.buf[3..3 + len];
            if sum(payload) != self.buf[3 + len] {
                self.buf.remove(0);
                continue;
            }
            replies.push(Reply { op, id, payload: payload.to_vec() });
            self.buf.drain(..4 + len);
        }
        replies
    }
}

/// A mode asked for and not yet read back
#[derive(Debug, Clone, Copy)]
struct Asked {
    mode: NoiseMode,
    /// When the write was sent: the read-backs are timed from it
    sent: Instant,
    read_backs: u32,
    /// When the next read-back is due; None: one is on its way
    at: Option<Instant>,
    /// The write's status, once answered
    status: Option<u8>,
}

impl Asked {
    fn new(mode: NoiseMode, now: Instant) -> Asked {
        Asked { mode, sent: now, read_backs: 0, at: Some(now + MODE_READ_BACKS[0]), status: None }
    }

    /// The next read-back's time; None: none is left
    fn next_read_back(&self) -> Option<Instant> {
        MODE_READ_BACKS.get(self.read_backs as usize).map(|&d| self.sent + d)
    }
}

/// A curve written and not yet confirmed
#[derive(Debug, Clone)]
struct EqAsked {
    gains: Vec<i16>,
    read_backs: u32,
    /// When the status is given up on, or the next read-back is due; None:
    /// a read-back is on its way
    at: Option<Instant>,
}

/// TOZO's side of [`super::control`]
struct Tozo {
    frames: Frames,
    /// Reads still to send, one at a time
    queue: VecDeque<u8>,
    /// The read sent, and until when its answer is waited for
    waiting: Option<(u8, Instant)>,
    /// Mode reads sent in this round
    mode_reads: u32,
    /// The mode read answered
    mode_known: bool,
    /// One of the reads answered: the place is TOZO's
    answered: bool,
    /// Rounds of reads that nothing answered ([`SETTLE_AGAIN`])
    rounds: usize,
    /// When the next round of reads is sent
    wake: Option<Instant>,
    /// Nothing answered after the last pause
    gave_up: bool,
    cancelling: bool,
    transparency: bool,
    /// The adaptive switch reads as one (00 or 01)
    adaptive: bool,
    /// When the mode is read after a notice about it
    notice_read: Option<Instant>,
    /// Per mode, the writes in a row refused and never read back
    refusals: Vec<(NoiseMode, u32)>,
    /// Parameters whose write was answered "not supported" and never read
    /// back: their modes are not offered
    unsupported: Vec<u8>,
    asked: Option<Asked>,
    /// The 10 bytes after the gains, as read: sent back as they are
    eq_kept: Option<[u8; 10]>,
    eq_asked: Option<EqAsked>,
    /// Watching another app: its frames to the headphones (theirs go
    /// through `frames`), and the parameters it read, not yet answered
    app_frames: Frames,
    app_reads: Vec<u8>,
    /// Over LE ([`LE_PLACE`]): whole notifications, and the first mode read
    /// alone decides the place
    le: bool,
    /// Over LE, until when the earbuds' burst of state is passed over
    settle: Option<Instant>,
    /// Over LE, until when the first mode read's answer is waited for
    probe: Option<Instant>,
}

impl Tozo {
    fn new() -> Tozo {
        Tozo {
            frames: Frames::default(),
            queue: VecDeque::new(),
            waiting: None,
            mode_reads: 0,
            mode_known: false,
            answered: false,
            rounds: 0,
            wake: None,
            gave_up: false,
            cancelling: false,
            transparency: false,
            adaptive: false,
            notice_read: None,
            refusals: Vec::new(),
            unsupported: Vec::new(),
            asked: None,
            eq_kept: None,
            eq_asked: None,
            app_frames: Frames::default(),
            app_reads: Vec::new(),
            le: false,
            settle: None,
            probe: None,
        }
    }

    /// Sends the next read unless one is waiting
    fn pump(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() {
            return;
        }
        if let Some(id) = self.queue.pop_front() {
            if id == NOISE_MODE {
                self.mode_reads += 1;
            }
            self.waiting = Some((id, now + READ_TIMEOUT));
            out.send(read(id));
        }
    }

    /// The reads that tell the headphones' state and settings
    fn queue_reads(&mut self) {
        self.mode_reads = 0;
        for id in [NOISE_MODE, NOISE_CANCELLING, TRANSPARENCY, ADAPTIVE, EQ] {
            if !self.queue.contains(&id) {
                self.queue.push_back(id);
            }
        }
    }

    /// A round of reads ended with no answer: the next after a pause, or
    /// none
    fn round_end(&mut self, now: Instant) {
        // Over LE the first mode read decides alone
        if self.le
            || self.answered
            || self.gave_up
            || self.wake.is_some()
            || self.waiting.is_some()
            || !self.queue.is_empty()
        {
            return;
        }
        match SETTLE_AGAIN.get(self.rounds) {
            // Reads only, never a write
            Some(&pause) => {
                self.rounds += 1;
                tracing::info!("{NAME}: no answer to the reads yet, reading again in {} s", pause.as_secs());
                self.wake = Some(now + pause);
            }
            None => {
                tracing::info!("{NAME}: no answer to the reads, giving up here");
                self.gave_up = true;
            }
        }
    }

    fn refusals(&self, mode: NoiseMode) -> u32 {
        self.refusals.iter().find(|r| r.0 == mode).map_or(0, |r| r.1)
    }

    fn modes(&self, out: &mut Out) {
        let mut modes = Vec::new();
        if self.cancelling {
            modes.extend([NoiseMode::Off, NoiseMode::NoiseCancellation]);
        }
        if self.transparency {
            modes.push(NoiseMode::Transparency);
        }
        if self.adaptive {
            modes.push(NoiseMode::Adaptive);
        }
        modes.retain(|&m| {
            self.refusals(m) < REFUSALS_TO_DROP && !write(m).is_some_and(|w| self.unsupported.contains(&w[1]))
        });
        out.status.noise_modes = modes;
    }

    /// The mode read back
    fn confirmed(&mut self, mode: NoiseMode) {
        self.asked = None;
        self.refusals.retain(|r| r.0 != mode);
    }

    /// No read-back showed the mode asked for
    fn not_confirmed(&mut self, a: Asked, out: &mut Out) {
        self.asked = None;
        let status = match a.status {
            Some(UNSUPPORTED) => {
                // Not supported: every mode this parameter writes goes
                if let Some(w) = write(a.mode) {
                    tracing::info!("{NAME}: {:?} not supported (parameter {:#04X}), no longer offered", a.mode, w[1]);
                    self.unsupported.push(w[1]);
                }
                self.modes(out);
                return;
            }
            Some(s) if s != TAKEN => s,
            _ => {
                tracing::info!("{NAME}: {:?} not confirmed", a.mode);
                return;
            }
        };
        let count = self.refusals(a.mode) + 1;
        self.refusals.retain(|r| r.0 != a.mode);
        self.refusals.push((a.mode, count));
        if count >= REFUSALS_TO_DROP {
            tracing::info!("{NAME}: {:?} refused {count} times in a row, no longer offered", a.mode);
        } else {
            tracing::info!("{NAME}: {:?} refused (status {status}) and not confirmed", a.mode);
        }
        self.modes(out);
    }

    /// A mode read-back that did not show the mode asked for, or that was
    /// not answered: the next read-back, or none is left
    fn read_back_missed(&mut self, now: Instant, out: &mut Out) {
        let Some(a) = self.asked.as_mut() else { return };
        match a.next_read_back() {
            Some(t) => a.at = Some(t.max(now)),
            None => {
                let a = *a;
                self.not_confirmed(a, out);
            }
        }
    }

    /// An equalizer read's answer
    fn eq_read(&mut self, payload: &[u8], now: Instant, out: &mut Out) {
        let Some((gains, kept)) = eq_curve(payload) else {
            tracing::info!("{NAME}: equalizer answer of {} bytes not known", payload.len());
            return;
        };
        if self.eq_kept.is_none() {
            tracing::info!("{NAME}: custom equalizer, 10 bands");
        }
        self.eq_kept = Some(kept);
        if let Some(a) = self.eq_asked.as_mut() {
            if a.gains == gains {
                self.eq_asked = None;
            } else if a.read_backs < READ_BACKS {
                a.at = Some(now + READ_BACK_DELAY);
            } else {
                tracing::info!("{NAME}: custom equalizer not confirmed");
                self.eq_asked = None;
            }
        }
        show_eq(&mut out.status, gains);
    }

    fn reply(&mut self, r: Reply, now: Instant, out: &mut Out) {
        // Over LE, until the first mode read is answered: nothing but its
        // answer counts, and only as TOZO's earbuds give it
        if self.probe.is_some() {
            if r.op != READ || r.id != NOISE_MODE {
                return;
            }
            self.probe = None;
            match r.payload[..] {
                [value] if PROBE_VALUES.contains(&value) => {
                    tracing::info!("{NAME}: the earbuds answer over LE");
                    self.queue.extend([NOISE_CANCELLING, TRANSPARENCY, ADAPTIVE, EQ]);
                }
                _ => {
                    tracing::info!("{NAME}: an answer to the mode read over LE not known, giving up here");
                    self.gave_up = true;
                    return;
                }
            }
        }
        if r.op == NOTICE {
            // About the noise mode: read once it settled, unless a read is due
            if NOISE_NOTICES.contains(&r.id) && self.mode_known && self.notice_read.is_none() {
                tracing::debug!("{NAME}: notice {:#04X}, reading the mode", r.id);
                self.notice_read = Some(now + NOTICE_READ);
            }
            return;
        }
        if r.op == WRITE && r.id == EQ {
            // The status confirms the curve: a read may not show it
            if let ([status], Some(a)) = (&r.payload[..], self.eq_asked.take()) {
                if *status == TAKEN {
                    show_eq(&mut out.status, a.gains);
                } else {
                    tracing::info!("{NAME}: custom equalizer refused (status {status})");
                }
            }
            return;
        }
        if r.op == WRITE {
            // Even 00 means only that the write arrived: the read-backs decide
            if let [status] = r.payload[..]
                && let Some(a) = self.asked.as_mut().filter(|a| write(a.mode).is_some_and(|w| w[1] == r.id))
            {
                if status != TAKEN {
                    tracing::info!("{NAME}: {:?} answered with status {status}, reading back", a.mode);
                }
                a.status = Some(status);
            }
            return;
        }
        if r.op != READ {
            return;
        }
        if self.waiting.is_some_and(|w| w.0 == r.id) {
            self.waiting = None;
        }
        match (r.id, &r.payload[..]) {
            (NOISE_MODE, &[value]) => {
                if value == UNSUPPORTED && !self.mode_known {
                    tracing::info!("{NAME}: no noise mode read on these headphones");
                }
                self.answered = true;
                self.mode_known = true;
                let mode = noise_mode(value);
                out.status.noise = mode;
                match mode {
                    Some(NoiseMode::NoiseCancellation) => self.cancelling = true,
                    Some(NoiseMode::Transparency) => self.transparency = true,
                    _ => {}
                }
                if let Some(a) = self.asked {
                    if Some(a.mode) == mode {
                        self.confirmed(a.mode);
                    } else if a.at.is_none() {
                        self.read_back_missed(now, out);
                    }
                }
                self.modes(out);
            }
            // FF: the headphones lack the parameter
            (NOISE_CANCELLING, &[value]) => {
                self.answered = true;
                self.cancelling |= value != UNSUPPORTED;
                self.modes(out);
            }
            (TRANSPARENCY, &[value]) => {
                self.answered = true;
                self.transparency |= value != UNSUPPORTED;
                self.modes(out);
            }
            // Only a switch's value: elsewhere the parameter is another one
            (ADAPTIVE, &[value]) => {
                self.answered = true;
                self.adaptive |= matches!(value, OFF | ON);
                self.modes(out);
            }
            (EQ, payload) => {
                self.answered = true;
                self.eq_read(payload, now, out);
            }
            _ => {}
        }
        self.pump(now, out);
    }
}

impl Protocol for Tozo {
    fn name(&self) -> &'static str {
        NAME
    }

    fn opened(&mut self, place: &Place) {
        self.le = matches!(place, Place::Gatt(_));
    }

    fn start(&mut self, out: &mut Out) {
        if self.le {
            // Nothing is sent before the burst of state is over
            self.settle = Some(Instant::now() + LE_SETTLE);
            return;
        }
        self.queue_reads();
        self.pump(Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        if self.settle.is_some() {
            return;
        }
        let now = Instant::now();
        for r in self.frames.feed(data) {
            self.reply(r, now, out);
        }
        if self.le {
            // A whole notification: what is left of it is no frame
            self.frames.buf.clear();
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        let Some(w) = write(mode) else { return };
        out.send(w);
        self.asked = Some(Asked::new(mode, Instant::now()));
    }

    fn set_eq_gains(&mut self, gains: &[i16], out: &mut Out) {
        let offered = out.status.eq.as_ref().is_some_and(|e| e.bands.len() == gains.len());
        let gains: Vec<i16> = gains.iter().map(|g| g.clamp(&EQ_MIN, &EQ_MAX)).copied().collect();
        let Some(w) = self.eq_kept.as_ref().filter(|_| offered).and_then(|k| eq_write(&gains, k)) else { return };
        out.send(w);
        self.eq_asked = Some(EqAsked { gains, read_backs: 0, at: Some(Instant::now() + READ_TIMEOUT) });
    }

    fn deadline(&self) -> Option<Instant> {
        [
            self.waiting.map(|w| w.1),
            self.wake,
            self.asked.and_then(|a| a.at),
            self.eq_asked.as_ref().and_then(|a| a.at),
            self.notice_read,
            self.settle,
            self.probe,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    fn wrong_place(&self) -> bool {
        self.gave_up
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if self.settle.is_some_and(|t| t <= now) {
            // The burst is over: the mode read alone, a read that changes
            // nothing
            self.settle = None;
            self.probe = Some(now + PROBE_TIMEOUT);
            out.send(read(NOISE_MODE));
        }
        if self.probe.is_some_and(|t| t <= now) {
            tracing::info!("{NAME}: no answer to the mode read over LE, giving up here");
            self.probe = None;
            self.gave_up = true;
        }
        if let Some((id, _)) = self.waiting.filter(|w| w.1 <= now) {
            self.waiting = None;
            if id == EQ && self.eq_asked.as_ref().is_some_and(|a| a.at.is_none()) {
                tracing::info!("{NAME}: custom equalizer not confirmed");
                self.eq_asked = None;
            }
            if id == NOISE_MODE {
                if self.asked.is_some_and(|a| a.at.is_none()) {
                    self.read_back_missed(now, out);
                } else if !self.mode_known && self.mode_reads < READ_TRIES {
                    self.queue.push_front(NOISE_MODE);
                } else if !self.mode_known && self.answered {
                    tracing::info!("{NAME}: noise mode not read");
                }
            }
        }
        if self.wake.is_some_and(|t| t <= now) {
            self.wake = None;
            self.queue_reads();
        }
        if self.notice_read.is_some_and(|t| t <= now) {
            self.notice_read = None;
            if !self.queue.contains(&NOISE_MODE) && self.waiting.is_none_or(|w| w.0 != NOISE_MODE) {
                self.queue.push_back(NOISE_MODE);
            }
        }
        if let Some(a) = self.asked.as_mut()
            && a.at.is_some_and(|t| t <= now)
        {
            a.at = None;
            a.read_backs += 1;
            self.queue.push_front(NOISE_MODE);
        }
        // No status, or a read-back that did not show the curve: read again
        if let Some(a) = self.eq_asked.as_mut()
            && a.at.is_some_and(|t| t <= now)
        {
            a.at = None;
            a.read_backs += 1;
            if !self.queue.contains(&EQ) {
                self.queue.push_back(EQ);
            }
        }
        self.pump(now, out);
        self.round_end(now);
    }

    /// The mode from the headphones' answer to the app's mode read; a
    /// read answer with no read of that parameter seen is not used
    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            for r in self.app_frames.feed(data) {
                if r.op == READ && r.payload.is_empty() && !self.app_reads.contains(&r.id) {
                    self.app_reads.push(r.id);
                }
            }
            return;
        }
        for r in self.frames.feed(data) {
            if r.op != READ {
                continue;
            }
            let Some(i) = self.app_reads.iter().position(|&id| id == r.id) else { continue };
            self.app_reads.remove(i);
            match (r.id, &r.payload[..]) {
                (NOISE_MODE, &[value]) => out.status.noise = noise_mode(value),
                (EQ, payload) => {
                    if let Some((gains, _)) = eq_curve(payload) {
                        show_eq(&mut out.status, gains);
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn frames_sent() {
        assert_eq!(read(NOISE_MODE), hex("00 30 00 00"));
        assert_eq!(write(NoiseMode::NoiseCancellation), Some(hex("10 04 01 01 01")));
        assert_eq!(write(NoiseMode::Off), Some(hex("10 04 01 00 00")));
        assert_eq!(write(NoiseMode::Transparency), Some(hex("10 05 01 01 01")));
        assert_eq!(write(NoiseMode::Adaptive), Some(hex("10 11 01 01 01")));
        assert_eq!(read(ADAPTIVE), hex("00 11 00 00"));
        // Every value of the mode read: the modes offered here, wind noise
        // reduction and leisure none, 5 not known
        for (value, mode) in [
            (0, Some(NoiseMode::Off)),
            (1, Some(NoiseMode::NoiseCancellation)),
            (2, Some(NoiseMode::Transparency)),
            (3, None),
            (4, None),
            (5, None),
            (6, Some(NoiseMode::Adaptive)),
            (UNSUPPORTED, None),
        ] {
            assert_eq!(noise_mode(value), mode, "{value}");
        }
    }

    #[test]
    fn frames_received() {
        let mut f = Frames::default();
        let mode = Reply { op: READ, id: NOISE_MODE, payload: vec![2] };
        assert!(f.feed(&hex("00 30")).is_empty());
        assert_eq!(f.feed(&hex("01 02 02")), std::slice::from_ref(&mode));
        // Two at once, after bytes of another packet
        let got = f.feed(&hex("AA 55 00 30 01 02 02 10 04 01 01 01"));
        assert_eq!(got, [mode.clone(), Reply { op: WRITE, id: NOISE_CANCELLING, payload: vec![1] }]);
        // A wrong check byte is skipped
        assert_eq!(f.feed(&hex("00 30 01 02 03 00 02 01 59 59")).len(), 1);
        // The chip maker's frame is skipped whole, even with what looks
        // like a mode answer in its body, and in pieces
        let rcsp = hex("FE DC BA 80 C2 00 0C 01 00 30 01 01 01 11 22 33 44 55 66 EF");
        assert!(f.feed(&rcsp[..5]).is_empty());
        assert!(f.feed(&rcsp[5..12]).is_empty());
        let mut rest = rcsp[12..].to_vec();
        rest.extend(hex("00 30 01 02 02"));
        assert_eq!(f.feed(&rest), std::slice::from_ref(&mode));
        // Without its end byte: not such a frame, skipped a byte at a time
        let mut broken = rcsp.clone();
        *broken.last_mut().unwrap() = 0x00;
        assert_eq!(f.feed(&broken), [Reply { op: READ, id: NOISE_MODE, payload: vec![1] }]);
        assert!(f.buf.len() < 4);
    }

    fn sent(out: &mut Out) -> Vec<Vec<u8>> {
        out.take_sent()
    }

    #[test]
    fn run_by_hand() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // Nothing to write yet
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(sent(&mut out), [read(NOISE_CANCELLING)]);
        t.received(&hex("00 04 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(sent(&mut out), [read(TRANSPARENCY)]);
        t.received(&hex("00 05 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        // No adaptive switch on these
        assert_eq!(sent(&mut out), [read(ADAPTIVE)]);
        t.received(&hex("00 11 01 FF FF"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&eq_answer(&[0; 10]), &mut out);
        assert!(t.deadline().is_none());

        // Written, taken, then read back: the old mode first, then the new
        t.set_noise(Anc, &mut out);
        assert_eq!(sent(&mut out), [hex("10 04 01 01 01")]);
        t.received(&hex("10 04 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        let due = t.deadline().unwrap();
        t.timer(due, &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 00 00"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        let due = t.deadline().unwrap();
        t.timer(due, &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(t.asked.is_none());

        // A refusal's status: the read-back still decides, and shows the mode
        t.set_noise(Transparency, &mut out);
        assert_eq!(sent(&mut out), [hex("10 05 01 01 01")]);
        t.received(&hex("10 05 01 01 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 02 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(t.asked.is_none() && t.refusals.is_empty());
        assert!(t.deadline().is_none());

        // Adaptive in force: shown, not offered without the switch read
        t.queue.push_back(NOISE_MODE);
        t.pump(Instant::now(), &mut out);
        t.received(&hex("00 30 01 06 06"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Adaptive));
        assert!(!out.status.noise_modes.contains(&NoiseMode::Adaptive));
        sent(&mut out);
        t.set_noise(NoiseMode::Adaptive, &mut out);
        assert!(sent(&mut out).is_empty());
    }

    #[test]
    fn adaptive_where_its_switch_reads() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        // As the NC9 Pro answers: adaptive in force, every switch there
        for answer in ["00 30 01 06 06", "00 04 01 00 00", "00 05 01 00 00", "00 11 01 01 01"] {
            sent(&mut out);
            t.received(&hex(answer), &mut out);
        }
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert_eq!(out.status.noise, Some(Adaptive));
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&hex("00 0B 01 FF FF"), &mut out);
        // Each mode by its own write, as the maker's app sends it; the mode
        // read 1.5 s later shows it
        for (mode, write, ack, value) in [
            (Off, "10 04 01 00 00", "10 04 01 00 00", "00 30 01 00 00"),
            (Anc, "10 04 01 01 01", "10 04 01 00 00", "00 30 01 01 01"),
            (Transparency, "10 05 01 01 01", "10 05 01 00 00", "00 30 01 02 02"),
            (Adaptive, "10 11 01 01 01", "10 11 01 00 00", "00 30 01 06 06"),
        ] {
            t.set_noise(mode, &mut out);
            assert_eq!(sent(&mut out), [hex(write)]);
            t.received(&hex(ack), &mut out);
            let a = t.asked.unwrap();
            assert_eq!(t.deadline(), Some(a.sent + MODE_READ_BACKS[0]));
            t.timer(a.sent + MODE_READ_BACKS[0], &mut out);
            assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
            t.received(&hex(value), &mut out);
            assert_eq!(out.status.noise, Some(mode));
            assert!(t.asked.is_none());
        }
        // Wind noise reduction and leisure, set on the headphones: no mode
        // shown, every mode still offered
        for value in ["00 30 01 03 03", "00 30 01 04 04"] {
            t.queue.push_back(NOISE_MODE);
            t.pump(Instant::now(), &mut out);
            sent(&mut out);
            t.received(&hex(value), &mut out);
            assert_eq!(out.status.noise, None);
            assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        }
    }

    #[test]
    fn a_notice_about_the_mode_reads_it() {
        use NoiseMode::{NoiseCancellation as Anc, Transparency};
        let (mut t, mut out) = eq_run(&[0; 10]);
        assert!(t.deadline().is_none());
        // A connection notice: passed over, and the frame after it is whole
        let mut bytes = hex("20 0D 02 01 03 04");
        bytes.extend(hex("20 30 01 02 02"));
        let before = Instant::now();
        t.received(&bytes, &mut out);
        let after = Instant::now();
        let at = t.deadline().unwrap();
        assert!(at >= before + NOTICE_READ && at <= after + NOTICE_READ);
        assert!(sent(&mut out).is_empty());
        // A second notice does not put the read off
        t.received(&hex("20 11 01 00 00"), &mut out);
        assert_eq!(t.deadline(), Some(at));
        t.timer(at, &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 02 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(t.deadline().is_none());
        // Other notices read nothing
        t.received(&hex("20 0E 02 64 64 C8 20 0D 02 01 01 02"), &mut out);
        assert!(t.deadline().is_none());
        // Notices between a read and its answer
        t.queue.push_back(NOISE_MODE);
        t.pump(Instant::now(), &mut out);
        t.received(&hex("20 0D 02 01 03 04 00 30 01 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert_eq!(out.status.noise_modes.len(), 3);
    }

    /// Feeds the app's and the headphones' bytes in small, interleaved
    /// pieces; the app's go faster, as a read leaves before its answer comes
    fn watch(t: &mut Tozo, out: &mut Out, app: &str, phones: &str) {
        let (app, phones) = (hex(app), hex(phones));
        let (mut a, mut p) = (app.chunks(2), phones.chunks(1));
        loop {
            let (x, y) = (a.next(), p.next());
            if x.is_none() && y.is_none() {
                break;
            }
            if let Some(x) = x {
                t.observe(x, false, out);
            }
            if let Some(y) = y {
                t.observe(y, true, out);
            }
        }
        assert!(sent(out).is_empty());
    }

    #[test]
    fn observe_another_app() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let mut t = Tozo::new();
        let mut out = Out::default();
        // Battery and mode read; only the mode is used
        watch(&mut t, &mut out, "00 02 00 00 00 30 00 00", "00 02 01 59 59 00 30 01 02 02");
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.status.noise_modes.is_empty());

        // A write and its status: not enough; the read-back is
        watch(&mut t, &mut out, "10 04 01 01 01", "10 04 01 00 00");
        assert_eq!(out.status.noise, Some(Transparency));
        watch(&mut t, &mut out, "00 30 00 00", "00 30 01 01 01");
        assert_eq!(out.status.noise, Some(Anc));
        watch(&mut t, &mut out, "10 04 01 00 00 00 30 00 00", "10 04 01 00 00 00 30 01 00 00");
        assert_eq!(out.status.noise, Some(Off));
        watch(&mut t, &mut out, "00 30 00 00", "00 30 01 06 06");
        assert_eq!(out.status.noise, Some(Adaptive));
        // A mode not offered here (wind) shows none
        watch(&mut t, &mut out, "00 30 00 00", "00 30 01 03 03");
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn observe_without_context() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        // A mode answer with no read of it seen
        t.observe(&hex("00 30 01 02 02"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // The app's write alone, its taken status, and the noise
        // cancelling parameter's answer: none of them is the mode
        t.observe(&hex("10 05 01 01 01 00 04 00 00"), false, &mut out);
        t.observe(&hex("10 05 01 00 00 00 04 01 01 01"), true, &mut out);
        assert_eq!(out.status.noise, None);
        // One read, one answer: a second answer is not used
        t.observe(&hex("00 30 00 00"), false, &mut out);
        t.observe(&hex("00 30 01 01 01 00 30 01 02 02"), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
    }

    #[test]
    fn observe_garbage() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.observe(&hex("00 30 00 00"), false, &mut out);
        // Another packet's bytes, a wrong check byte, an over-long length
        t.observe(&hex("AA 55 FF 00 30 01 02 03 00 30 FF 01"), true, &mut out);
        let mut x = 0x2468_ACE1u32;
        let noise: Vec<u8> = (0..3000)
            .map(|_| {
                x ^= x << 13;
                x ^= x >> 17;
                x ^= x << 5;
                // Never a frame that could carry the mode
                (x as u8) | 0x80
            })
            .collect();
        for piece in noise.chunks(61) {
            t.observe(piece, true, &mut out);
            t.observe(piece, false, &mut out);
        }
        assert_eq!(out.status, ipc::BudsStatus::default());
        assert!(sent(&mut out).is_empty());
        // Any bytes at all, both ways: no panic
        let any: Vec<u8> = noise.iter().map(|b| b.rotate_left(3) ^ 0x5A).collect();
        for piece in any.chunks(7) {
            t.observe(piece, true, &mut out);
            t.observe(piece, false, &mut out);
        }
    }

    #[test]
    fn watcher_shows_read_only() {
        let mut w = super::super::control::Watcher::new(&CONTROL, &[]);
        assert_eq!(w.feed(&hex("00 30 00 00"), false), None);
        let status = w.feed(&hex("00 30 01 01 01"), true).unwrap();
        assert_eq!(status.noise, Some(NoiseMode::NoiseCancellation));
        assert!(status.read_only && status.noise_modes.is_empty());
    }

    /// Runs the timer until nothing is due; what was sent, and when the last
    /// timer ran
    fn run_out(t: &mut Tozo, out: &mut Out, mut now: Instant) -> (Vec<Vec<u8>>, Instant) {
        let mut reads = Vec::new();
        while let Some(due) = t.deadline() {
            now = now.max(due);
            t.timer(now, out);
            reads.extend(sent(out));
        }
        (reads, now)
    }

    #[test]
    fn unanswered() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        let begin = Instant::now();
        t.start(&mut out);
        let mut reads = sent(&mut out);
        // Each round: the mode read twice, then the other reads; again after
        // each pause, then the place is given up
        let (more, end) = run_out(&mut t, &mut out, begin);
        reads.extend(more);
        let round =
            [read(NOISE_MODE), read(NOISE_MODE), read(NOISE_CANCELLING), read(TRANSPARENCY), read(ADAPTIVE), read(EQ)];
        assert_eq!(
            reads,
            round.iter().cycle().take(round.len() * (SETTLE_AGAIN.len() + 1)).cloned().collect::<Vec<_>>()
        );
        assert!(t.wrong_place());
        assert!(end - begin < Duration::from_secs(45));
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.eq, None);
        t.set_eq_gains(&[0; 10], &mut out);
        assert!(sent(&mut out).is_empty());
    }

    #[test]
    fn answered_in_a_later_round() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        sent(&mut out);
        // The first round goes unanswered
        let mut now = Instant::now();
        for _ in 0..6 {
            now = t.deadline().unwrap();
            t.timer(now, &mut out);
        }
        assert_eq!(t.deadline(), Some(now + SETTLE_AGAIN[0]));
        assert!(!t.wrong_place());
        t.timer(now + SETTLE_AGAIN[0], &mut out);
        assert_eq!(sent(&mut out).last(), Some(&read(NOISE_MODE)));
        t.received(&hex("00 30 01 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // The other reads follow; once anything answered, no more rounds
        let (reads, _) = run_out(&mut t, &mut out, now);
        assert_eq!(reads, [read(NOISE_CANCELLING), read(TRANSPARENCY), read(ADAPTIVE), read(EQ)]);
        assert!(!t.wrong_place());
        assert_eq!(out.status.noise_modes, [NoiseMode::Off, NoiseMode::NoiseCancellation]);
    }

    #[test]
    fn modes_without_the_mode_read() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        sent(&mut out);
        // The mode read never answers; the parameter reads do
        let now = t.deadline().unwrap();
        t.timer(now, &mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE), read(NOISE_CANCELLING)]);
        t.received(&hex("00 04 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(sent(&mut out), [read(TRANSPARENCY)]);
        t.received(&hex("00 05 01 00 00"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, None);
        // A value that is no switch's: not the adaptive switch
        assert_eq!(sent(&mut out), [read(ADAPTIVE)]);
        t.received(&hex("00 11 01 02 02"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(sent(&mut out), [read(EQ)]);
        // The equalizer read goes unanswered: no more rounds
        let (reads, _) = run_out(&mut t, &mut out, now);
        assert!(reads.is_empty());
        assert!(!t.wrong_place());
        // A mode value not known: no mode shown, the modes stay
        t.queue.push_back(NOISE_MODE);
        t.pump(Instant::now(), &mut out);
        t.received(&hex("00 30 01 04 04"), &mut out);
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
    }

    #[test]
    fn read_backs_at_one_and_two_and_a_half_seconds() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let (mut t, mut out) = eq_run(&[0; 10]);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        let before = Instant::now();
        t.set_noise(Off, &mut out);
        let after = Instant::now();
        assert_eq!(sent(&mut out), [hex("10 04 01 00 00")]);
        let a = t.asked.unwrap();
        assert!(a.sent >= before && a.sent <= after);
        assert_eq!(t.deadline(), Some(a.sent + MODE_READ_BACKS[0]));
        t.timer(a.sent + MODE_READ_BACKS[0], &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        // An answer not yet the new mode: the second read-back
        t.received(&hex("00 30 01 01 01"), &mut out);
        assert_eq!(t.deadline(), Some(a.sent + MODE_READ_BACKS[1]));
        // Its read never answered: not confirmed, still offered
        t.timer(a.sent + MODE_READ_BACKS[1], &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.timer(t.deadline().unwrap(), &mut out);
        assert!(t.asked.is_none() && t.deadline().is_none());
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        assert_eq!(out.status.noise, Some(Anc));
    }

    #[test]
    fn refused_twice_then_not_offered() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let (mut t, mut out) = eq_run(&[0; 10]);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        let refused_write = |t: &mut Tozo, out: &mut Out| {
            t.set_noise(Transparency, out);
            assert_eq!(sent(out), [hex("10 05 01 01 01")]);
            t.received(&hex("10 05 01 01 01"), out);
            // Never sent again; read back twice, both with the old mode
            for _ in 0..2 {
                t.timer(t.deadline().unwrap(), out);
                assert_eq!(sent(out), [read(NOISE_MODE)]);
                t.received(&hex("00 30 01 01 01"), out);
            }
            assert!(t.deadline().is_none());
        };
        // Once: still offered
        refused_write(&mut t, &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        // A taken write between resets the count
        t.set_noise(Off, &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        sent(&mut out);
        t.received(&hex("00 30 01 00 00"), &mut out);
        t.set_noise(Transparency, &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        sent(&mut out);
        t.received(&hex("00 30 01 02 02"), &mut out);
        assert!(t.refusals.is_empty());
        // Twice in a row: no longer offered
        refused_write(&mut t, &mut out);
        refused_write(&mut t, &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        // A taken status never read back is not a refusal
        t.set_noise(Off, &mut out);
        sent(&mut out);
        t.received(&hex("10 04 01 00 00"), &mut out);
        let (reads, _) = run_out(&mut t, &mut out, Instant::now());
        assert_eq!(reads, [read(NOISE_MODE), read(NOISE_MODE)]);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(t.refusals(Off), 0);
    }

    #[test]
    fn not_supported() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        // Reads answered FF: nothing offered from them; the place is TOZO's
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        for answer in ["00 30 01 FF FF", "00 04 01 FF FF", "00 05 01 01 01", "00 11 01 FF FF", "00 0B 01 FF FF"] {
            t.received(&hex(answer), &mut out);
        }
        assert_eq!(out.status.noise, None);
        assert_eq!(out.status.noise_modes, [Transparency]);
        assert_eq!(out.status.eq, None);
        let (reads, _) = run_out(&mut t, &mut out, Instant::now());
        assert!(reads.is_empty());
        assert!(!t.wrong_place());

        // A write answered FF and never read back: every mode of that
        // parameter goes at once, the others stay
        let (mut t, mut out) = eq_run(&[0; 10]);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        t.set_noise(Off, &mut out);
        assert_eq!(sent(&mut out), [hex("10 04 01 00 00")]);
        t.received(&hex("10 04 01 FF FF"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency]);
        for _ in 0..2 {
            t.timer(t.deadline().unwrap(), &mut out);
            assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
            t.received(&hex("00 30 01 01 01"), &mut out);
        }
        assert!(t.deadline().is_none());
        assert_eq!(out.status.noise_modes, [Transparency]);
        // Answered FF, but the read-back shows the mode: kept
        t.set_noise(Transparency, &mut out);
        sent(&mut out);
        t.received(&hex("10 05 01 FF FF"), &mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        t.received(&hex("00 30 01 02 02"), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert_eq!(out.status.noise_modes, [Transparency]);
    }

    #[test]
    fn serial_port_channels_only() {
        let record = |classes: &[&str], channel: Option<u8>| bt_host::SdpRecord {
            classes: classes.iter().map(|c| c.to_string()).collect(),
            rfcomm_channel: channel,
            ..Default::default()
        };
        let channels = |places: Vec<Place>| {
            places
                .iter()
                .map(|p| match p {
                    Place::Channel(n) => *n,
                    _ => panic!("not a channel"),
                })
                .collect::<Vec<_>>()
        };
        let hands_free = "0000111e-0000-1000-8000-00805f9b34fb";
        let generic_audio = "00001203-0000-1000-8000-00805f9b34fb";
        let own = "4157b611-d129-aeb5-859b-d547e30ffcb1";
        // Hands-free on channel 1, the serial port on 5: only 5
        let r = [record(&[hands_free, generic_audio], Some(1)), record(&[SERIAL_PORT], Some(5))];
        assert_eq!(channels(serial_places(&r)), [5]);
        // A serial port on channel 1: first, then the others in order
        let r = [
            record(&[SERIAL_PORT], Some(7)),
            record(&[hands_free], Some(3)),
            record(&[&SERIAL_PORT.to_uppercase()], Some(1)),
            record(&[SERIAL_PORT], Some(4)),
            record(&[SERIAL_PORT], Some(7)),
        ];
        assert_eq!(channels(serial_places(&r)), [1, 7, 4]);
        // A serial port sharing the hands-free channel: never
        let r = [record(&[SERIAL_PORT], Some(1)), record(&[hands_free], Some(1))];
        assert!(serial_places(&r).is_empty());
        // A maker's own record on the same channel does not exclude it
        let r = [record(&[own], Some(2)), record(&[own, SERIAL_PORT], Some(2))];
        assert_eq!(channels(serial_places(&r)), [2]);
        // No serial port, or one without a channel: nothing at all
        assert!(serial_places(&[record(&[hands_free], Some(1))]).is_empty());
        assert!(serial_places(&[record(&[SERIAL_PORT], None)]).is_empty());
        assert!(serial_places(&[]).is_empty());
    }

    const KEPT: &str = "05 06 07 08 0A 0C 0E 10 12 14";

    /// An equalizer read's answer with `gains` (tenths of a dB)
    fn eq_answer(gains: &[i16; 10]) -> Vec<u8> {
        let mut payload: Vec<u8> = gains.iter().map(|&g| g as i8 as u8).collect();
        payload.extend(hex(KEPT));
        frame(READ, EQ, &payload)
    }

    /// A run up to the equalizer read, answered with `gains`
    fn eq_run(gains: &[i16; 10]) -> (Tozo, Out) {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.start(&mut out);
        // No adaptive switch on these
        for answer in ["00 30 01 01 01", "00 04 01 01 01", "00 05 01 00 00", "00 11 01 FF FF"] {
            sent(&mut out);
            t.received(&hex(answer), &mut out);
        }
        assert_eq!(sent(&mut out), [hex("00 0B 00 00")]);
        t.received(&eq_answer(gains), &mut out);
        (t, out)
    }

    #[test]
    fn eq_frames() {
        let kept: [u8; 10] = hex(KEPT).try_into().unwrap();
        // Flat, and a curve the headphones took, both applied without saving
        assert_eq!(
            eq_write(&[0; 10], &kept),
            Some(hex("10 0B 15 00 00 00 00 00 00 00 00 00 00 05 06 07 08 0A 0C 0E 10 12 14 00 74"))
        );
        assert_eq!(
            eq_write(&[60, 50, 40, 20, 0, 0, 0, 0, 10, 20], &kept),
            Some(hex("10 0B 15 3C 32 28 14 00 00 00 00 0A 14 05 06 07 08 0A 0C 0E 10 12 14 00 3C"))
        );
        // Never the save flag; a byte's range at most; not 10 gains: none
        let w = eq_write(&[-10, 0, 0, 0, 0, 0, 0, 0, 0, 900], &kept).unwrap();
        assert_eq!(w[3], 0xF6);
        assert_eq!(w[12], 127);
        assert_eq!(w[23], EQ_LIVE);
        assert_eq!(eq_write(&[0; 9], &kept), None);
        // The read's answer
        let (gains, k) = eq_curve(&frame_payload(&eq_answer(&[-10, 5, 0, 0, 0, 0, 0, 0, 0, 50]))).unwrap();
        assert_eq!(gains, [-10, 5, 0, 0, 0, 0, 0, 0, 0, 50]);
        assert_eq!(k, kept);
        assert_eq!(eq_curve(&[0; 21]), None);
        assert_eq!(eq_curve(&[0; 10]), None);
    }

    fn frame_payload(f: &[u8]) -> Vec<u8> {
        f[3..f.len() - 1].to_vec()
    }

    #[test]
    fn eq_run_by_hand() {
        let (mut t, mut out) = eq_run(&[10, 0, 0, 0, 0, 0, 0, 0, 0, -20]);
        let eq = out.status.eq.clone().unwrap();
        assert!(eq.presets.is_empty() && eq.preset.is_none());
        assert_eq!(eq.bands.iter().map(|b| b.hz).collect::<Vec<_>>(), EQ_HZ);
        assert!(eq.bands.iter().all(|b| (b.min, b.max, b.step) == (-50, 50, 1)));
        assert_eq!(eq.gains, [10, 0, 0, 0, 0, 0, 0, 0, 0, -20]);
        assert_eq!(out.status.multipoint, None);
        assert_eq!(out.status.noise, Some(NoiseMode::NoiseCancellation));
        // Written, taken: shown
        let curve = [-10, 0, 0, 0, 0, 0, 0, 0, 0, 30];
        t.set_eq_gains(&curve, &mut out);
        let kept: [u8; 10] = hex(KEPT).try_into().unwrap();
        assert_eq!(sent(&mut out), [eq_write(&curve, &kept).unwrap()]);
        assert_eq!(out.status.eq.as_ref().unwrap().gains[0], 10);
        t.received(&hex("10 0B 01 00 00"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, curve);
        assert!(t.deadline().is_none());
        // Refused: as it was
        t.set_eq_gains(&[50; 10], &mut out);
        sent(&mut out);
        t.received(&hex("10 0B 01 01 01"), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, curve);
        assert!(t.deadline().is_none());
        // No status: read back; the first read still has the old curve
        t.set_eq_gains(&[20; 10], &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&eq_answer(&curve), &mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(EQ)]);
        t.received(&eq_answer(&[20; 10]), &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [20; 10]);
        assert!(t.deadline().is_none());
        // Not one gain per band: not sent; beyond the range: clamped
        t.set_eq_gains(&[0; 3], &mut out);
        assert!(sent(&mut out).is_empty());
        t.set_eq_gains(&[90, -90, 0, 0, 0, 0, 0, 0, 0, 0], &mut out);
        assert_eq!(sent(&mut out)[0][3..5], [50, (-50i8) as u8]);
    }

    #[test]
    fn eq_not_confirmed() {
        let (mut t, mut out) = eq_run(&[0; 10]);
        t.set_eq_gains(&[10; 10], &mut out);
        sent(&mut out);
        // No status, two read-backs with the old curve: the curve read shows
        for _ in 0..2 {
            t.timer(t.deadline().unwrap(), &mut out);
            assert_eq!(sent(&mut out), [read(EQ)]);
            t.received(&eq_answer(&[0; 10]), &mut out);
        }
        assert!(t.deadline().is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0; 10]);
        // A read-back never answered
        t.set_eq_gains(&[10; 10], &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        sent(&mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert!(t.deadline().is_none());
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [0; 10]);
        // An answer of another length: no equalizer
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.waiting = Some((EQ, Instant::now() + READ_TIMEOUT));
        t.received(&frame(READ, EQ, &[0; 20][..19]), &mut out);
        assert_eq!(out.status.eq, None);
    }

    #[test]
    fn eq_watched() {
        let mut t = Tozo::new();
        let mut out = Out::default();
        let answer = eq_answer(&[-5, 0, 0, 0, 0, 0, 0, 0, 0, 5]);
        // An answer with no read of it seen
        t.observe(&answer, true, &mut out);
        assert_eq!(out.status.eq, None);
        t.observe(&read(EQ), false, &mut out);
        for piece in answer.chunks(3) {
            t.observe(piece, true, &mut out);
        }
        assert_eq!(out.status.eq.as_ref().unwrap().gains, [-5, 0, 0, 0, 0, 0, 0, 0, 0, 5]);
        // The app's write and its status alone change nothing
        let kept: [u8; 10] = hex(KEPT).try_into().unwrap();
        t.observe(&eq_write(&[0; 10], &kept).unwrap(), false, &mut out);
        t.observe(&hex("10 0B 01 00 00"), true, &mut out);
        assert_eq!(out.status.eq.as_ref().unwrap().gains[0], -5);
        assert!(sent(&mut out).is_empty());
    }

    /// A run over LE up to the probe's mode read: the burst after the
    /// subscription passed over
    fn le_probe() -> (Tozo, Out, Instant) {
        let mut t = Tozo::new();
        let mut out = Out::default();
        t.opened(&Place::Gatt(LE_PLACE));
        let begin = Instant::now();
        t.start(&mut out);
        // Nothing sent while the earbuds send their state
        assert!(sent(&mut out).is_empty());
        for burst in ["00 30 01 01 01", "00 02 02 64 64 C8", "20 0D 02 01 03 04", "00 30 01 01 01"] {
            t.received(&hex(burst), &mut out);
        }
        assert_eq!(out.status, ipc::BudsStatus::default());
        let due = t.deadline().unwrap();
        assert!(due >= begin + LE_SETTLE);
        t.timer(due, &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        (t, out, due)
    }

    #[test]
    fn over_le_the_mode_read_alone_first() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let (mut t, mut out, at) = le_probe();
        assert_eq!(t.deadline(), Some(at + PROBE_TIMEOUT));
        // Other frames do not count, and nothing else is sent meanwhile
        t.received(&hex("20 0D 02 01 01 02"), &mut out);
        t.received(&hex("00 02 02 64 64 C8"), &mut out);
        assert!(sent(&mut out).is_empty());
        // The answer, then the other reads one after the other, each a
        // notification of its own
        t.received(&hex("00 30 01 06 06"), &mut out);
        assert_eq!(out.status.noise, Some(Adaptive));
        assert_eq!(sent(&mut out), [read(NOISE_CANCELLING)]);
        for (answer, next) in [
            ("00 04 01 00 00", Some(TRANSPARENCY)),
            ("00 05 01 00 00", Some(ADAPTIVE)),
            ("00 11 01 01 01", Some(EQ)),
            ("00 0B 01 FF FF", None),
        ] {
            t.received(&hex(answer), &mut out);
            assert_eq!(sent(&mut out), next.map(read).into_iter().collect::<Vec<_>>());
        }
        assert_eq!(out.status.noise_modes, [Off, Anc, Transparency, Adaptive]);
        assert!(!t.wrong_place());
        // A mode written and read back, as over RFCOMM
        t.set_noise(Anc, &mut out);
        assert_eq!(sent(&mut out), [hex("10 04 01 01 01")]);
        t.received(&hex("10 04 01 00 00"), &mut out);
        t.timer(t.deadline().unwrap(), &mut out);
        assert_eq!(sent(&mut out), [read(NOISE_MODE)]);
        t.received(&hex("00 30 01 01 01"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        assert!(t.asked.is_none());
    }

    #[test]
    fn over_le_earbuds_without_noise_control_are_tozo_s() {
        let (mut t, mut out, _) = le_probe();
        t.received(&hex("00 30 01 FF FF"), &mut out);
        assert!(!t.wrong_place());
        assert_eq!(sent(&mut out), [read(NOISE_CANCELLING)]);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn over_le_no_answer_or_another_gives_the_place_up() {
        // No answer in time: nothing more sent
        let (mut t, mut out, at) = le_probe();
        t.timer(at + PROBE_TIMEOUT, &mut out);
        assert!(t.wrong_place());
        assert!(sent(&mut out).is_empty());
        let (reads, _) = run_out(&mut t, &mut out, at + PROBE_TIMEOUT);
        assert!(reads.is_empty());
        // A mode value not known, a longer answer
        for answer in ["00 30 01 05 05", "00 30 02 01 01 02"] {
            let (mut t, mut out, _) = le_probe();
            t.received(&hex(answer), &mut out);
            assert!(t.wrong_place(), "{answer}");
            assert!(sent(&mut out).is_empty());
            assert_eq!(out.status.noise, None);
        }
    }

    #[test]
    fn over_le_a_notification_is_whole() {
        let (mut t, mut out, _) = le_probe();
        // Cut short (a small MTU): its rest is dropped, the next is read
        t.received(&hex("00 30 01"), &mut out);
        t.received(&hex("00 30 01 02 02"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseMode::Transparency));
        // Two frames in one notification
        sent(&mut out);
        t.received(&hex("20 0D 02 01 03 04 00 04 01 00 00"), &mut out);
        assert_eq!(sent(&mut out), [read(TRANSPARENCY)]);
    }

    #[test]
    fn frames_fit_the_le_link() {
        // Reads and mode writes fit the smallest ATT MTU (23); the
        // equalizer's write needs the larger one BTstack exchanges first
        let (mut t, mut out) = eq_run(&[0; 10]);
        for mode in [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive] {
            assert!(write(mode).unwrap().len() <= 20);
        }
        assert!([NOISE_MODE, NOISE_CANCELLING, TRANSPARENCY, ADAPTIVE, EQ].iter().all(|&id| read(id).len() <= 20));
        t.set_eq_gains(&[0; 10], &mut out);
        assert_eq!(sent(&mut out)[0].len(), 25);
    }

    #[test]
    fn never_writes_what_drops_the_link_or_changes_more_than_asked() {
        // Multipoint and LDAC (some earbuds drop their LE link after them),
        // power off, the equalizer's reset, the mode kept across power off,
        // the setting nobody knows
        const NEVER: [u8; 6] = [0x25, 0x29, 0x10, 0x0C, 0x12, 0x22];
        let mut frames = Vec::new();
        for le in [false, true] {
            let (mut t, mut out) = eq_run(&[0; 10]);
            if le {
                t.opened(&Place::Gatt(LE_PLACE));
            }
            for mode in [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive] {
                t.set_noise(mode, &mut out);
                frames.extend(sent(&mut out));
            }
            t.set_eq_gains(&[10; 10], &mut out);
            t.set_eq_preset(0, &mut out);
            t.set_multipoint(true, &mut out);
            t.set_multipoint(false, &mut out);
            frames.extend(sent(&mut out));
            frames.extend(run_out(&mut t, &mut out, Instant::now()).0);
        }
        assert!(!frames.is_empty());
        for f in &frames {
            assert!(!NEVER.contains(&f[1]), "{f:02X?}");
            // The equalizer is written live only, never saved
            if f[..2] == [WRITE, EQ] {
                assert_eq!(f[f.len() - 2], EQ_LIVE);
            }
        }
    }
}

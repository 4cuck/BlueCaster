//! 1MORE SonoFlow headphones: noise control, the equalizer's presets and
//! multipoint over their serial port service ([`super::control`]).
//!
//! A request is `11 01 | command (2) | payload length (2) | sequence (2) |
//! XOR of the 8 bytes before | payload`, numbers big endian; an answer starts
//! `01 01` and has the same header. The requests of the first version stay
//! byte for byte as 1MORE's app sent them; the preset's are built the same
//! way. An answer carries its value in byte 9 of 10; it is told by its
//! command and the header's XOR; its first two bytes are not checked, nor
//! its length (wrong on some answers). A write's answer is
//! 01 when taken, 00 when turned down. The noise control is
//! read with 0x5F and written with 0x5E; its values are 00 off, 01 noise
//! cancelling, 03 transparency. Multipoint ("dual device") is read with 0x77
//! and written with 0x76; 01 is on, 00 off. The equalizer's preset is read
//! with 0x6A and written with 0x69, its id one byte.
//!
//! The noise control is read when the channel opens, and again when no
//! answer comes: some answers never arrive. A read answer offers the three
//! modes, even with a value not known. With no answer the read is tried
//! again after longer and longer pauses, as the headphones may take a while
//! to settle; then nothing of 1MORE's is taken to be at that place. Once
//! the noise control answered, multipoint and then the preset are read the
//! same way, and offered once answered. One frame is in flight at a time,
//! as the headphones drop a frame sent before the last one is answered: a
//! write waits for the read in flight, and nothing goes out after a write
//! until its answer comes (or 2 s pass). Writes are never sent twice, and
//! are confirmed by reading the value back 0.3 s after the write (the
//! headphones report the new mode before they answer the write): it is
//! shown once a read-back or that report gives it, and a read-back giving
//! another value is followed by later ones. A noise mode is dropped from the
//! modes offered only once its writes were turned down twice.
//! The headphones restart to change multipoint: they leave some 3 s after
//! the write and are back after some 12 s, so the channel closes and the
//! stream connects again. The presets offered are those of SonoFlow
//! headphones; the custom bands are not offered (their write was never
//! tried on real headphones). Nothing but the noise control, the preset and
//! multipoint is ever written. The battery is the headphones' own, not per
//! bud: not shown.
//!
//! The headphones list a firmware update service as a serial port too, and
//! the stack opens the first record of a class: the channel is opened by
//! the RFCOMM channel number of a serial port record that is not that
//! service. Every such record is a place, the one named like 1MORE's own
//! ("Spp...") first, so the next is tried when nothing answers at one. With
//! no such record the channel is not opened.
//!
//! While another app controls the headphones, its traffic is only watched:
//! the mode, the preset and multipoint shown come from the headphones' read
//! answers alone. The app's requests carry nothing needed, and a write is
//! not taken as done.
//!
//! No Device ID record or service of 1MORE's own is known: developer mode's
//! "Always" uses the protocol, and headphones that name no maker and list a
//! firmware update service beside the serial port get a probe
//! ([`super::probe`]): the info read (0x4E) alone, once, taken only as an
//! answer starting `01` with the header's XOR and 10 or 12 bytes of payload.
//! Not tried with real headphones yet ([`super::Vendor::untested`]).

use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::{EqStatus, NoiseMode};

use super::channel::Place;
use super::control::{Control, Out, Protocol};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";

/// The noise control of [`super::Vendor::control`]
pub const CONTROL: Control = Control { places, protocol };

/// The firmware update service's UUIDs start so
const UPDATE_SERVICE: &str = "66666666-";
/// The firmware update service's name starts so
const UPDATE_NAME: &str = "OTA";
/// The serial port record 1MORE's headphones use for control is named so
const CONTROL_NAME: &str = "Spp";
/// The pauses before the SDP records are asked for again while another
/// query runs
const RECORDS_RETRY: [Duration; 5] = [
    Duration::from_millis(250),
    Duration::from_millis(500),
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(4),
];

/// The serial port's channels, never the firmware update service's (none
/// when the records are not known)
fn places(host: &BtHost, addr: [u8; 6]) -> Vec<Place> {
    let mut pauses = RECORDS_RETRY.iter();
    loop {
        match host.device_services(addr) {
            Ok(records) => return safe_places(&records),
            Err(bt_host::ServicesError::Busy) => match pauses.next() {
                Some(&pause) => std::thread::sleep(pause),
                None => break,
            },
            Err(e) => {
                tracing::info!("1MORE: SDP records not known ({e:?}), no control channel");
                return Vec::new();
            }
        }
    }
    tracing::info!("1MORE: SDP records not known, no control channel");
    Vec::new()
}

/// Starts with `prefix`, case aside
fn starts(s: &str, prefix: &str) -> bool {
    s.get(..prefix.len()).is_some_and(|p| p.eq_ignore_ascii_case(prefix))
}

/// The channels of the serial port records that are not the firmware update
/// service, nor share its channel: the one named like 1MORE's control
/// record first, then the others as listed. Only with no update service
/// listed at all may the stack choose the serial port record.
fn safe_places(records: &[bt_host::SdpRecord]) -> Vec<Place> {
    let is_update = |r: &bt_host::SdpRecord| {
        r.classes.iter().any(|c| starts(c, UPDATE_SERVICE)) || r.name.as_deref().is_some_and(|n| starts(n, UPDATE_NAME))
    };
    let update: Vec<_> = records.iter().filter(|r| is_update(r)).collect();
    let mut control: Vec<(bool, u8)> = Vec::new();
    for r in records {
        let Some(channel) = r.rfcomm_channel else { continue };
        let serial = r.classes.iter().any(|c| c.eq_ignore_ascii_case(SERIAL_PORT));
        let shared = update.iter().any(|u| u.rfcomm_channel == Some(channel));
        if serial && !is_update(r) && !shared && !control.iter().any(|&(_, c)| c == channel) {
            let named = r.name.as_deref().is_some_and(|n| starts(n, CONTROL_NAME));
            control.push((named, channel));
        }
    }
    // Stable: the named one first, the rest in the order listed
    control.sort_by_key(|&(named, _)| !named);
    if !control.is_empty() {
        control.into_iter().map(|(_, channel)| Place::Channel(channel)).collect()
    } else if update.is_empty() {
        vec![Place::Service(SERIAL_PORT)]
    } else {
        tracing::info!("1MORE: no serial port apart from the firmware update service, no control channel");
        Vec::new()
    }
}

fn protocol(_: &[super::Place]) -> Box<dyn Protocol> {
    Box::new(SonoFlow::default())
}

const NOISE_READ: [u8; 9] = [0x11, 0x01, 0x00, 0x5F, 0x00, 0x00, 0x00, 0x0C, 0x43];
/// Followed by the value
const NOISE_WRITE: [u8; 9] = [0x11, 0x01, 0x00, 0x5E, 0x00, 0x01, 0x00, 0x13, 0x5C];
const DUAL_READ: [u8; 9] = [0x11, 0x01, 0x00, 0x77, 0x00, 0x00, 0x00, 0x0C, 0x6B];
/// Followed by the value
const DUAL_WRITE: [u8; 9] = [0x11, 0x01, 0x00, 0x76, 0x00, 0x01, 0x00, 0x0D, 0x6A];
/// An answer's header: two bytes, command, length, sequence, XOR
const HEADER_LEN: usize = 9;
const CMD_NOISE_READ: u8 = 0x5F;
const CMD_NOISE_WRITE: u8 = 0x5E;
const CMD_DUAL_READ: u8 = 0x77;
const CMD_DUAL_WRITE: u8 = 0x76;
/// A write's answer: turned down (01: taken; 02 asks for both earbuds to be
/// paired first, not a refusal of the value)
const WRITE_REFUSED: u8 = 0x00;
const WRITE_TAKEN: u8 = 0x01;
/// The equalizer's preset: read, write (answered 01 when taken)
const CMD_PRESET_READ: u8 = 0x6A;
const CMD_PRESET_WRITE: u8 = 0x69;
/// The sequence numbers of the preset's requests, as 1MORE's apps sent them
const PRESET_READ_SEQ: u16 = 3;
const PRESET_WRITE_SEQ: u16 = 1;
/// The presets of SonoFlow headphones, as their app names them, by id
const PRESETS: [&str; 12] = [
    "Studio",
    "Bass Reducer",
    "Bass Booster",
    "Acoustic",
    "Classical",
    "Podcast",
    "Deep",
    "Electronic",
    "Hip-Hop",
    "Lounge",
    "Pop",
    "Vocal Booster",
];
const ANSWER_LEN: usize = 10;
/// More held than this without an answer: not theirs, dropped
const MAX_HELD: usize = 256;

const MODES: [NoiseMode; 3] = [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency];

/// How long a read's answer is waited for
const ANSWER_WAIT: Duration = Duration::from_secs(2);
/// Reads sent per answer wanted
const MAX_READS: u32 = 3;
/// When the noise control's first read went unanswered that often: the
/// pauses before it is read again, as the headphones may take a while to
/// settle once connected. Then nothing of 1MORE's is at that place.
const SETTLE_AGAIN: [Duration; 3] = [Duration::from_secs(3), Duration::from_secs(6), Duration::from_secs(12)];
/// From a write to its read-back, and to each later one while the value
/// read is another; after the last the value read stays. The headphones
/// report the new mode before they answer the write, within some 0.2 s.
const READ_BACKS: [Duration; 3] = [Duration::from_millis(300), Duration::from_secs(2), Duration::from_secs(4)];
/// How long a write's answer is waited for before the next frame goes out
const WRITE_WAIT: Duration = Duration::from_secs(2);
/// Writes of a noise mode turned down before it is no longer offered
const MAX_REFUSALS: u32 = 2;

/// A request: `11 01 | command | length | sequence | XOR of the header | payload`
fn frame(command: u16, seq: u16, payload: &[u8]) -> Vec<u8> {
    let mut f = vec![0x11, 0x01];
    f.extend(command.to_be_bytes());
    f.extend((payload.len() as u16).to_be_bytes());
    f.extend(seq.to_be_bytes());
    f.push(f.iter().fold(0, |x, b| x ^ b));
    f.extend(payload);
    f
}

fn preset_read() -> Vec<u8> {
    frame(CMD_PRESET_READ.into(), PRESET_READ_SEQ, &[])
}

fn preset_write(id: u8) -> Vec<u8> {
    frame(CMD_PRESET_WRITE.into(), PRESET_WRITE_SEQ, &[id])
}

/// The presets offered, `id` in force (None: Custom, or one not offered)
fn eq_status(id: u8) -> EqStatus {
    EqStatus {
        presets: PRESETS.iter().map(|s| s.to_string()).collect(),
        preset: (usize::from(id) < PRESETS.len()).then_some(u32::from(id)),
        ..Default::default()
    }
}

fn noise_write(mode: NoiseMode) -> Vec<u8> {
    let value = match mode {
        NoiseMode::Off => 0x00,
        NoiseMode::NoiseCancellation => 0x01,
        NoiseMode::Transparency => 0x03,
        // Never offered
        NoiseMode::Adaptive => 0x00,
    };
    let mut f = NOISE_WRITE.to_vec();
    f.push(value);
    f
}

fn dual_write(on: bool) -> Vec<u8> {
    let mut f = DUAL_WRITE.to_vec();
    f.push(u8::from(on));
    f
}

fn noise_mode(value: u8) -> Option<NoiseMode> {
    match value {
        0x00 => Some(NoiseMode::Off),
        0x01 => Some(NoiseMode::NoiseCancellation),
        0x03 => Some(NoiseMode::Transparency),
        _ => None,
    }
}

fn dual(value: u8) -> Option<bool> {
    match value {
        0x00 => Some(false),
        0x01 => Some(true),
        _ => None,
    }
}

/// What a read asks for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    Noise,
    Dual,
    Preset,
}

impl Read {
    fn frame(self) -> Vec<u8> {
        match self {
            Read::Noise => NOISE_READ.to_vec(),
            Read::Dual => DUAL_READ.to_vec(),
            Read::Preset => preset_read(),
        }
    }

    fn of(command: u8) -> Option<Read> {
        match command {
            CMD_NOISE_READ => Some(Read::Noise),
            CMD_DUAL_READ => Some(Read::Dual),
            CMD_PRESET_READ => Some(Read::Preset),
            _ => None,
        }
    }
}

/// The command of the answer starting `b`, if its header is whole and
/// valid: a command below 0x100 and the XOR of the 8 bytes before it. The
/// first two bytes and the length are not checked.
fn header(b: &[u8]) -> Option<u8> {
    let h = b.get(..HEADER_LEN)?;
    (h[2] == 0x00 && h[..HEADER_LEN - 1].iter().fold(0, |x, b| x ^ b) == h[HEADER_LEN - 1]).then_some(h[3])
}

/// Answers taken: the reads', and the writes' (taken or turned down)
fn known(command: u8) -> bool {
    Read::of(command).is_some() || matches!(command, CMD_NOISE_WRITE | CMD_DUAL_WRITE | CMD_PRESET_WRITE)
}

/// The answers in `buf` taken, as (command, value), the rest kept for more
/// bytes. Other answers are skipped byte by byte (their length is not
/// known).
fn answers(buf: &mut Vec<u8>) -> Vec<(u8, u8)> {
    let mut got = Vec::new();
    let mut i = 0;
    while buf.len() - i >= HEADER_LEN {
        match header(&buf[i..]) {
            Some(command) if known(command) => {
                if buf.len() - i < ANSWER_LEN {
                    break;
                }
                got.push((command, buf[i + ANSWER_LEN - 1]));
                i += ANSWER_LEN;
            }
            _ => i += 1,
        }
    }
    buf.drain(..i);
    if buf.len() > MAX_HELD {
        buf.clear();
    }
    got
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Due {
    /// A read's answer
    Answer,
    /// A read-back after a write
    ReadBack(Read),
    /// The noise control read again after a pause ([`SETTLE_AGAIN`])
    Again,
}

#[derive(Default)]
struct SonoFlow {
    buf: Vec<u8>,
    /// The read waiting for its answer
    waiting: Option<Read>,
    /// Reads of it sent since the last answer
    reads: u32,
    due: Option<(Due, Instant)>,
    /// Reads to send once nothing is in flight
    queued: Vec<Read>,
    /// Writes to send once nothing is in flight, before the reads: command,
    /// frame, and the read that reads it back
    writes: Vec<(u8, Vec<u8>, Read)>,
    /// The write waiting for its answer (its command), and until when
    in_flight_write: Option<(u8, Instant)>,
    /// The mode asked for, and its read-backs that gave another one
    asked: Option<(NoiseMode, u32)>,
    /// Multipoint asked for, and its read-backs that gave another value
    asked_dual: Option<(bool, u32)>,
    /// The preset asked for, and its read-backs that gave another one
    asked_preset: Option<(u8, u32)>,
    /// Writes turned down, by mode
    refusals: Vec<(NoiseMode, u32)>,
    /// Modes no longer offered: their writes were turned down that often
    refused: Vec<NoiseMode>,
    answered: bool,
    /// Rounds of the first noise control read gone unanswered after the
    /// first ([`SETTLE_AGAIN`])
    rounds: usize,
    /// Nothing answered the noise control read at this place
    wrong_place: bool,
    /// Only the earbuds' answer to the info read tells whether they are
    /// 1MORE's ([`Protocol::probe`]): until when it is waited for
    probe_until: Option<Instant>,
    /// The info read was answered in 1MORE's shape ([`probe_answer`])
    identified: bool,
}

/// The read of the earbuds' info (firmware and batteries of both), as
/// sequence 1: read only, the probe
const INFO_READ: u16 = 0x004E;
/// The info answer's payload lengths seen (SonoFlow 10, PistonBuds Pro Q30
/// 12)
const INFO_LENGTHS: [usize; 2] = [10, 12];

/// Whether `buf` holds an answer to [`INFO_READ`] in 1MORE's shape: `01`
/// first (the second byte varies), the command, the header's XOR, a payload
/// length of [`INFO_LENGTHS`] and that many bytes
fn probe_answer(buf: &[u8]) -> bool {
    (0..buf.len()).any(|i| {
        let b = &buf[i..];
        let Some(h) = b.get(..HEADER_LEN) else { return false };
        let len = usize::from(u16::from_be_bytes([h[4], h[5]]));
        h[0] == 0x01
            && u16::from_be_bytes([h[2], h[3]]) == INFO_READ
            && h[..HEADER_LEN - 1].iter().fold(0, |x, b| x ^ b) == h[HEADER_LEN - 1]
            && INFO_LENGTHS.contains(&len)
            && b.len() >= HEADER_LEN + len
    })
}

/// The pause before the read-back after `checks` that gave another value;
/// None after the last
fn next_read_back(checks: u32) -> Option<Duration> {
    READ_BACKS.get(checks as usize + 1).copied()
}

impl SonoFlow {
    fn read(&mut self, read: Read, now: Instant, out: &mut Out) {
        out.send(read.frame());
        self.waiting = Some(read);
        self.reads += 1;
        self.due = Some((Due::Answer, now + ANSWER_WAIT));
    }

    /// Sends the next frame, one at a time: the headphones drop a frame
    /// sent before the one in flight is answered. A write waiting goes
    /// first, its read-back timed from it; a read queued only while nothing
    /// is due either.
    fn next(&mut self, now: Instant, out: &mut Out) {
        if self.waiting.is_some() || self.in_flight_write.is_some() {
            return;
        }
        if !self.writes.is_empty() {
            let (command, frame, read) = self.writes.remove(0);
            out.send(frame);
            self.in_flight_write = Some((command, now + WRITE_WAIT));
            self.read_back(read, now, READ_BACKS[0]);
            return;
        }
        if self.due.is_none() && !self.queued.is_empty() {
            let read = self.queued.remove(0);
            self.reads = 0;
            self.read(read, now, out);
        }
    }

    /// Sends a write once nothing is in flight; one waiting with the same
    /// command is replaced
    fn write(&mut self, command: u8, frame: Vec<u8>, read: Read, now: Instant, out: &mut Out) {
        self.writes.retain(|(c, _, _)| *c != command);
        self.writes.push((command, frame, read));
        self.next(now, out);
    }

    /// A read-back of `read` after a write: after `pause`, or after the
    /// read in flight
    fn read_back(&mut self, read: Read, now: Instant, pause: Duration) {
        match self.due {
            None => self.due = Some((Due::ReadBack(read), now + pause)),
            Some((Due::ReadBack(r), _)) if r == read => {}
            Some(_) if !self.queued.contains(&read) => self.queued.push(read),
            Some(_) => {}
        }
    }

    /// An answer to `read` arrived; true when ours (not one sent unasked)
    fn answered_read(&mut self, read: Read) -> bool {
        let ours = self.waiting == Some(read);
        if ours {
            self.waiting = None;
            self.reads = 0;
            self.due = None;
        }
        ours
    }

    fn offer(&self, out: &mut Out) {
        out.status.noise_modes = MODES.iter().copied().filter(|m| !self.refused.contains(m)).collect();
    }

    fn noise_answer(&mut self, value: u8, now: Instant, out: &mut Out) {
        let ours = self.answered_read(Read::Noise);
        let mode = noise_mode(value);
        if !self.answered {
            self.answered = true;
            // A value not known still offers the modes: the read answered
            tracing::info!("1MORE: noise control answers ({mode:?})");
            self.offer(out);
            self.queued.push(Read::Dual);
            self.queued.push(Read::Preset);
        }
        out.status.noise = mode;
        if let Some(m) = mode {
            self.refusals.retain(|&(r, _)| r != m);
            if self.refused.contains(&m) {
                self.refused.retain(|&r| r != m);
                self.offer(out);
            }
        }
        let Some((asked, checks)) = self.asked else { return };
        if mode == Some(asked) {
            self.asked = None;
            return;
        }
        // Sent unasked, maybe before the write took: the read-back decides
        if !ours {
            return;
        }
        match next_read_back(checks) {
            Some(pause) => {
                self.asked = Some((asked, checks + 1));
                self.read_back(Read::Noise, now, pause);
            }
            None => {
                tracing::info!("1MORE: {asked:?} not confirmed by {} read-backs", checks + 1);
                self.asked = None;
            }
        }
    }

    fn dual_answer(&mut self, value: u8, now: Instant, out: &mut Out) {
        let ours = self.answered_read(Read::Dual);
        let Some(on) = dual(value) else { return };
        if out.status.multipoint.is_none() {
            tracing::info!("1MORE: multipoint answers ({})", if on { "on" } else { "off" });
        }
        out.status.multipoint = Some(on);
        let Some((asked, checks)) = self.asked_dual else { return };
        if on == asked {
            self.asked_dual = None;
            return;
        }
        if !ours {
            return;
        }
        match next_read_back(checks) {
            Some(pause) => {
                self.asked_dual = Some((asked, checks + 1));
                self.read_back(Read::Dual, now, pause);
            }
            None => {
                let asked = if asked { "on" } else { "off" };
                tracing::info!("1MORE: multipoint {asked} not confirmed by {} read-backs", checks + 1);
                self.asked_dual = None;
            }
        }
    }

    fn preset_answer(&mut self, id: u8, now: Instant, out: &mut Out) {
        let ours = self.answered_read(Read::Preset);
        if out.status.eq.is_none() {
            tracing::info!("1MORE: equalizer preset answers ({id})");
        }
        out.status.eq = Some(eq_status(id));
        let Some((asked, checks)) = self.asked_preset else { return };
        if id == asked {
            self.asked_preset = None;
            return;
        }
        if !ours {
            return;
        }
        match next_read_back(checks) {
            Some(pause) => {
                self.asked_preset = Some((asked, checks + 1));
                self.read_back(Read::Preset, now, pause);
            }
            None => {
                tracing::info!("1MORE: equalizer preset {asked} not confirmed by {} read-backs", checks + 1);
                self.asked_preset = None;
            }
        }
    }

    /// A write's own answer: taken, or turned down. A noise mode turned down
    /// [`MAX_REFUSALS`] times is no longer offered; the read-back still shows
    /// the mode in force.
    fn write_answer(&mut self, command: u8, value: u8, out: &mut Out) {
        // The next frame may go (received sends it)
        if self.in_flight_write.is_some_and(|(c, _)| c == command) {
            self.in_flight_write = None;
        }
        if value == WRITE_TAKEN {
            return;
        }
        match command {
            CMD_NOISE_WRITE => {
                let Some((mode, _)) = self.asked else { return };
                if value != WRITE_REFUSED {
                    tracing::info!("1MORE: {mode:?} not taken now ({value:#04X})");
                    return;
                }
                let refusals = match self.refusals.iter_mut().find(|(m, _)| *m == mode) {
                    Some((_, n)) => {
                        *n += 1;
                        *n
                    }
                    None => {
                        self.refusals.push((mode, 1));
                        1
                    }
                };
                if refusals >= MAX_REFUSALS && !self.refused.contains(&mode) {
                    tracing::info!("1MORE: {mode:?} turned down {refusals} times, no longer offered");
                    self.refused.push(mode);
                    self.offer(out);
                } else {
                    tracing::info!("1MORE: {mode:?} turned down");
                }
                self.asked = None;
            }
            CMD_DUAL_WRITE => tracing::info!("1MORE: multipoint write turned down ({value:#04X})"),
            _ => tracing::info!("1MORE: equalizer preset write turned down ({value:#04X})"),
        }
    }

    fn take(&mut self, command: u8, value: u8, now: Instant, out: &mut Out) {
        match Read::of(command) {
            Some(Read::Noise) => self.noise_answer(value, now, out),
            Some(Read::Dual) => self.dual_answer(value, now, out),
            Some(Read::Preset) => self.preset_answer(value, now, out),
            None => self.write_answer(command, value, out),
        }
    }
}

impl Protocol for SonoFlow {
    fn name(&self) -> &'static str {
        "1MORE"
    }

    fn start(&mut self, out: &mut Out) {
        if self.probe_until.is_some() {
            out.send(frame(INFO_READ, 1, &[]));
            self.probe_until = Some(Instant::now() + ANSWER_WAIT);
            return;
        }
        self.read(Read::Noise, Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        self.buf.extend_from_slice(data);
        let now = Instant::now();
        if self.probe_until.is_some() {
            if probe_answer(&self.buf) {
                tracing::info!("1MORE: the info read answered in 1MORE's shape");
                self.identified = true;
                self.probe_until = None;
                self.buf.clear();
                self.read(Read::Noise, now, out);
            } else if self.buf.len() > MAX_HELD {
                self.buf.clear();
            }
            return;
        }
        for (command, value) in answers(&mut self.buf) {
            self.take(command, value, now, out);
        }
        self.next(now, out);
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if !out.status.noise_modes.contains(&mode) {
            return;
        }
        self.asked = Some((mode, 0));
        self.write(CMD_NOISE_WRITE, noise_write(mode), Read::Noise, Instant::now(), out);
    }

    fn set_eq_preset(&mut self, preset: usize, out: &mut Out) {
        let Ok(id) = u8::try_from(preset) else { return };
        if out.status.eq.is_none() || preset >= PRESETS.len() {
            return;
        }
        self.asked_preset = Some((id, 0));
        self.write(CMD_PRESET_WRITE, preset_write(id), Read::Preset, Instant::now(), out);
    }

    /// The headphones restart for it (the channel closes, then the stream
    /// connects again); read back if they do not
    fn set_multipoint(&mut self, on: bool, out: &mut Out) {
        if out.status.multipoint.is_none() {
            return;
        }
        self.asked_dual = Some((on, 0));
        self.write(CMD_DUAL_WRITE, dual_write(on), Read::Dual, Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        [self.due.map(|(_, at)| at), self.in_flight_write.map(|(_, until)| until), self.probe_until]
            .into_iter()
            .flatten()
            .min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        if let Some(until) = self.probe_until {
            if until <= now {
                tracing::info!("1MORE: no answer in 1MORE's shape to the info read, no noise control here");
                self.probe_until = None;
                self.wrong_place = true;
            }
            return;
        }
        // A write never answered: the next frame may go
        if let Some((command, until)) = self.in_flight_write
            && until <= now
        {
            tracing::info!("1MORE: no answer to write {command:#04X}");
            self.in_flight_write = None;
            self.next(now, out);
        }
        let Some((due, at)) = self.due else { return };
        if at > now {
            return;
        }
        match (due, self.waiting) {
            // Not while a write waits for its answer: after it
            (Due::ReadBack(read), _) if self.in_flight_write.is_some() => {
                self.due = None;
                if !self.queued.contains(&read) {
                    self.queued.insert(0, read);
                }
            }
            (Due::ReadBack(read), _) => {
                self.reads = 0;
                self.read(read, now, out);
            }
            (Due::Again, _) => {
                self.reads = 0;
                self.read(Read::Noise, now, out);
            }
            (Due::Answer, Some(read)) if self.reads < MAX_READS => self.read(read, now, out),
            // Nothing answered yet: read again after a pause, a read only
            (Due::Answer, Some(Read::Noise)) if !self.answered => {
                self.waiting = None;
                match SETTLE_AGAIN.get(self.rounds) {
                    Some(&pause) => {
                        self.rounds += 1;
                        tracing::info!(
                            "1MORE: no answer to the noise control read yet, reading it again in {} s",
                            pause.as_secs()
                        );
                        self.due = Some((Due::Again, now + pause));
                    }
                    None => {
                        tracing::info!("1MORE: no answer to the noise control read, no noise control here");
                        self.due = None;
                        self.wrong_place = true;
                    }
                }
            }
            (Due::Answer, waiting) => {
                tracing::info!("1MORE: no answer to {} {:?} reads", self.reads, waiting);
                self.due = None;
                self.waiting = None;
                match waiting {
                    Some(Read::Dual) => self.asked_dual = None,
                    Some(Read::Preset) => self.asked_preset = None,
                    _ => self.asked = None,
                }
                self.next(now, out);
            }
        }
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        // The app's requests: nothing in them is needed
        if !from_earbuds {
            return;
        }
        self.buf.extend_from_slice(data);
        for (command, value) in answers(&mut self.buf) {
            // A write's answer is not taken as done
            match Read::of(command) {
                // A value not known: no mode rather than a wrong one
                Some(Read::Noise) => out.status.noise = noise_mode(value),
                Some(Read::Dual) => {
                    if let Some(on) = dual(value) {
                        out.status.multipoint = Some(on);
                    }
                }
                Some(Read::Preset) => out.status.eq = Some(eq_status(value)),
                None => {}
            }
        }
    }

    /// No answer to the noise control read, even after the pauses
    fn wrong_place(&self) -> bool {
        self.wrong_place
    }

    /// The info read alone, once (2 s): the noise control is read only once
    /// it is answered in 1MORE's shape
    fn probe(&mut self) {
        self.probe_until = Some(Instant::now() + ANSWER_WAIT);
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

    /// An answer to `command` with `payload`, its header's XOR valid
    fn reply(command: u8, payload: &[u8]) -> Vec<u8> {
        let mut f = frame(command.into(), 1, payload);
        f[..2].copy_from_slice(&[0x01, 0x01]);
        f[8] = f[..8].iter().fold(0, |x, b| x ^ b);
        f
    }

    /// A noise control read answer with `value`
    fn answer(value: u8) -> Vec<u8> {
        reply(CMD_NOISE_READ, &[value])
    }

    /// A multipoint read answer with `value`
    fn dual_answer(value: u8) -> Vec<u8> {
        reply(CMD_DUAL_READ, &[value])
    }

    fn started() -> (SonoFlow, Out) {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.start(&mut out);
        (s, out)
    }

    /// A preset read answer with `id`
    fn preset_answer(id: u8) -> Vec<u8> {
        reply(CMD_PRESET_READ, &[id])
    }

    /// The headphones answer a write: taken
    fn taken(s: &mut SonoFlow, out: &mut Out, command: u8) {
        s.received(&reply(command, &[WRITE_TAKEN]), out);
    }

    /// Runs the timer once at its deadline
    fn tick(s: &mut SonoFlow, out: &mut Out) -> Instant {
        let due = s.deadline().unwrap();
        s.timer(due, out);
        due
    }

    /// Started, every read answered (preset Studio)
    fn ready(noise: u8, dual: u8) -> (SonoFlow, Out) {
        let (mut s, mut out) = started();
        s.received(&answer(noise), &mut out);
        s.received(&dual_answer(dual), &mut out);
        s.received(&preset_answer(0), &mut out);
        out.take_sent();
        assert!(s.deadline().is_none());
        (s, out)
    }

    #[test]
    fn requests_are_the_apps() {
        assert_eq!(NOISE_READ.to_vec(), hex("11 01 00 5f 00 00 00 0c 43"));
        assert_eq!(noise_write(Off), hex("11 01 00 5e 00 01 00 13 5c 00"));
        assert_eq!(noise_write(NoiseCancellation), hex("11 01 00 5e 00 01 00 13 5c 01"));
        assert_eq!(noise_write(Transparency), hex("11 01 00 5e 00 01 00 13 5c 03"));
        assert_eq!(DUAL_READ.to_vec(), hex("11 01 00 77 00 00 00 0c 6b"));
        assert_eq!(dual_write(true), hex("11 01 00 76 00 01 00 0d 6a 01"));
        assert_eq!(dual_write(false), hex("11 01 00 76 00 01 00 0d 6a 00"));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        let mut buf = Vec::new();
        let a = answer(3);
        let mut got = Vec::new();
        for b in &a {
            buf.push(*b);
            got.extend(answers(&mut buf));
        }
        assert_eq!(got, vec![(CMD_NOISE_READ, 3)]);
        // Noise, another answer (device info, 19 bytes), then three answers
        let mut bytes = vec![0xAA];
        bytes.extend(reply(0x4E, &hex("00 00 00 01 02 03 50 00 00 00")));
        bytes.extend(answer(1));
        bytes.extend(dual_answer(1));
        bytes.extend(answer(0));
        assert_eq!(answers(&mut bytes), vec![(CMD_NOISE_READ, 1), (CMD_DUAL_READ, 1), (CMD_NOISE_READ, 0)]);
        assert!(bytes.is_empty());
    }

    #[test]
    fn answers_told_by_command_and_xor() {
        // Other first two bytes, and a length field that is wrong: taken
        let mut a = answer(3);
        a[..2].copy_from_slice(&[0x02, 0x7F]);
        a[5] = 0x0C;
        a[8] = a[..8].iter().fold(0, |x, b| x ^ b);
        let mut bytes = a.clone();
        // A wrong XOR: not an answer
        let mut bad = answer(1);
        bad[8] ^= 0x01;
        bytes.extend(&bad);
        // A run of zeros before an answer does not swallow it
        bytes.extend([0x00; 12]);
        bytes.extend(dual_answer(1));
        // A write's answer is taken too
        bytes.extend(reply(CMD_NOISE_WRITE, &[WRITE_REFUSED]));
        assert_eq!(
            answers(&mut bytes),
            vec![(CMD_NOISE_READ, 3), (CMD_DUAL_READ, 1), (CMD_NOISE_WRITE, WRITE_REFUSED)]
        );
        assert!(bytes.is_empty());
    }

    #[test]
    fn read_answer_offers_the_modes() {
        let (mut s, mut out) = started();
        assert!(out.status.noise_modes.is_empty());
        s.received(&answer(1), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // Then multipoint is read
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec(), DUAL_READ.to_vec()]);
        assert_eq!(out.status.multipoint, None);
        s.received(&dual_answer(1), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // Then the preset
        assert_eq!(out.take_sent(), vec![preset_read()]);
        s.received(&preset_answer(0x0A), &mut out);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(10));
        assert!(s.deadline().is_none());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn no_answer_no_noise_control() {
        let (mut s, mut out) = started();
        // Each round: its reads, then a longer pause
        for pause in SETTLE_AGAIN {
            for _ in 1..MAX_READS {
                tick(&mut s, &mut out);
            }
            let last = tick(&mut s, &mut out);
            assert_eq!(s.deadline(), Some(last + pause));
            assert!(!s.wrong_place());
            tick(&mut s, &mut out);
        }
        for _ in 1..MAX_READS {
            tick(&mut s, &mut out);
        }
        assert!(!s.wrong_place());
        tick(&mut s, &mut out);
        assert!(s.wrong_place());
        assert!(s.deadline().is_none());
        assert!(out.status.noise_modes.is_empty());
        // Reads only; multipoint not read either
        let rounds = SETTLE_AGAIN.len() + 1;
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec(); rounds * MAX_READS as usize]);
        assert_eq!(out.status.multipoint, None);
    }

    #[test]
    fn late_answer_after_a_pause_offers_the_modes() {
        let (mut s, mut out) = started();
        for _ in 0..MAX_READS {
            tick(&mut s, &mut out);
        }
        // The pause, then the read again: now it answers, with a value not
        // known
        tick(&mut s, &mut out);
        s.received(&answer(0x07), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        assert_eq!(out.status.noise, None);
        assert!(!s.wrong_place());
        // Then multipoint is read
        assert_eq!(out.take_sent().last(), Some(&DUAL_READ.to_vec()));
    }

    #[test]
    fn write_confirmed_by_read_back() {
        let (mut s, mut out) = ready(0, 0);
        let before = Instant::now();
        s.set_noise(Transparency, &mut out);
        taken(&mut s, &mut out, CMD_NOISE_WRITE);
        // Not shown before the read-back, 0.3 s after the write
        assert_eq!(out.status.noise, Some(Off));
        let due = s.deadline().unwrap();
        assert!(due >= before + READ_BACKS[0] && due <= Instant::now() + READ_BACKS[0]);
        s.timer(due, &mut out);
        assert_eq!(s.due.map(|d| d.0), Some(Due::Answer));
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(s.asked.is_none());
        assert!(s.deadline().is_none());
    }

    #[test]
    fn watched_answers_in_pieces_and_interleaved() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        let a = answer(3);
        let read = NOISE_READ;
        s.observe(&read[..4], false, &mut out);
        s.observe(&a[..5], true, &mut out);
        s.observe(&read[4..], false, &mut out);
        assert_eq!(out.status.noise, None);
        s.observe(&a[5..], true, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.status.noise_modes.is_empty());
        // A write alone shows nothing; the read answer after it does
        s.observe(&noise_write(Off), false, &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        let mut two = answer(1);
        two.extend(answer(0));
        s.observe(&two, true, &mut out);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn watched_unknown_value_shows_no_mode() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.observe(&answer(1), true, &mut out);
        s.observe(&answer(2), true, &mut out);
        assert_eq!(out.status.noise, None);
    }

    #[test]
    fn watched_garbage_changes_nothing() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        s.observe(&answer(1), true, &mut out);
        // Other answers, the app's requests, a read answer sent by the app
        let mut junk = hex("01 01 00 4E 00 00 00 00 00 01 02 03 50 00 00 00 00 00 FF 01 01");
        junk.extend(hex("00 6C 00 00 00 00 00 02"));
        s.observe(&junk, true, &mut out);
        s.observe(&answer(3), false, &mut out);
        s.observe(&noise_write(Transparency), false, &mut out);
        for n in 0..=255u8 {
            s.observe(&[n, 0x01, n], n % 3 == 0, &mut out);
        }
        // A write's answer is not taken as done
        s.observe(&reply(CMD_NOISE_WRITE, &[WRITE_TAKEN]), true, &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn mismatching_read_backs_keep_the_mode() {
        let (mut s, mut out) = ready(1, 0);
        s.set_noise(Transparency, &mut out);
        taken(&mut s, &mut out, CMD_NOISE_WRITE);
        for i in 0..READ_BACKS.len() {
            tick(&mut s, &mut out);
            let before = Instant::now();
            s.received(&answer(1), &mut out);
            // The next read-back comes later each time
            if let Some(&pause) = READ_BACKS.get(i + 1) {
                let due = s.deadline().unwrap();
                assert!(due >= before + pause && due <= Instant::now() + pause);
            }
        }
        assert!(s.asked.is_none());
        assert!(s.deadline().is_none());
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        // One write, read-backs only after it
        let mut sent = vec![noise_write(Transparency)];
        sent.extend(vec![NOISE_READ.to_vec(); READ_BACKS.len()]);
        assert_eq!(out.take_sent(), sent);
    }

    #[test]
    fn late_read_back_confirms() {
        let (mut s, mut out) = ready(1, 0);
        s.set_noise(Transparency, &mut out);
        taken(&mut s, &mut out, CMD_NOISE_WRITE);
        tick(&mut s, &mut out);
        s.received(&answer(1), &mut out);
        // An unasked report of the old mode uses up no read-back
        s.received(&answer(1), &mut out);
        assert_eq!(s.asked, Some((Transparency, 1)));
        tick(&mut s, &mut out);
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(s.asked.is_none());
        assert!(s.deadline().is_none());
    }

    #[test]
    fn report_before_the_writes_answer_confirms_it() {
        let (mut s, mut out) = ready(0, 0);
        s.set_noise(NoiseCancellation, &mut out);
        // As SonoFlow headphones answer: the mode in force first, then the
        // write's answer, both with the headphones' own counter
        s.received(&hex("01 01 00 5F 00 01 02 70 2C 01 01 01 00 5E 00 01 02 70 2D 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(s.asked.is_none());
        assert!(s.refusals.is_empty());
        // The read-back only reads again
        tick(&mut s, &mut out);
        s.received(&answer(1), &mut out);
        assert_eq!(out.take_sent(), vec![noise_write(NoiseCancellation), NOISE_READ.to_vec()]);
        assert!(s.deadline().is_none());
        // A report of another mode before the answer uses up no read-back
        s.set_noise(Transparency, &mut out);
        s.received(&hex("01 01 00 5F 00 01 02 71 2D 01 01 01 00 5E 00 01 02 71 2C 01"), &mut out);
        assert_eq!(s.asked, Some((Transparency, 0)));
        tick(&mut s, &mut out);
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(s.asked.is_none());
    }

    #[test]
    fn mode_dropped_only_when_turned_down_twice() {
        let (mut s, mut out) = ready(1, 0);
        s.set_noise(Transparency, &mut out);
        s.received(&reply(CMD_NOISE_WRITE, &[WRITE_REFUSED]), &mut out);
        assert!(s.asked.is_none());
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        // The read-back still runs and shows the mode in force
        tick(&mut s, &mut out);
        s.received(&answer(1), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        // "Pair both earbuds first" is no refusal of the mode
        s.set_noise(Transparency, &mut out);
        s.received(&reply(CMD_NOISE_WRITE, &[0x02]), &mut out);
        assert_eq!(s.asked, Some((Transparency, 0)));
        tick(&mut s, &mut out);
        s.received(&answer(1), &mut out);
        // Taken: no refusal either
        s.set_noise(Off, &mut out);
        s.received(&reply(CMD_NOISE_WRITE, &[WRITE_TAKEN]), &mut out);
        assert_eq!(s.asked, Some((Off, 0)));
        while s.deadline().is_some() {
            tick(&mut s, &mut out);
            s.received(&answer(1), &mut out);
        }
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        // Turned down again: no longer offered
        s.set_noise(Transparency, &mut out);
        s.received(&reply(CMD_NOISE_WRITE, &[WRITE_REFUSED]), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation]);
        tick(&mut s, &mut out);
        s.received(&answer(1), &mut out);
        out.take_sent();
        s.set_noise(Transparency, &mut out);
        assert!(out.take_sent().is_empty());
        // Read as the mode in force (set on the headphones): offered again
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise_modes, vec![Off, NoiseCancellation, Transparency]);
        assert!(s.refusals.is_empty());
    }

    #[test]
    fn multipoint_not_answered_not_offered() {
        let (mut s, mut out) = started();
        s.received(&answer(1), &mut out);
        // Multipoint, then the preset: three reads each
        while let Some(due) = s.deadline() {
            s.timer(due, &mut out);
        }
        assert_eq!(out.take_sent().len(), 1 + 2 * MAX_READS as usize);
        assert_eq!(out.status.multipoint, None);
        assert_eq!(out.status.eq, None);
        // A value not known offers nothing either
        let (mut s, mut out) = started();
        s.received(&answer(1), &mut out);
        s.received(&dual_answer(7), &mut out);
        assert_eq!(out.status.multipoint, None);
        s.received(&preset_answer(0), &mut out);
        assert!(s.deadline().is_none());
        // Not offered: not written
        out.take_sent();
        s.set_multipoint(true, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn multipoint_write_confirmed_by_read_back() {
        let (mut s, mut out) = ready(1, 0);
        s.set_multipoint(true, &mut out);
        assert_eq!(out.take_sent(), vec![dual_write(true)]);
        taken(&mut s, &mut out, CMD_DUAL_WRITE);
        // Not shown before the read-back
        assert_eq!(out.status.multipoint, Some(false));
        let due = s.deadline().unwrap();
        s.timer(due, &mut out);
        assert_eq!(out.take_sent(), vec![DUAL_READ.to_vec()]);
        s.received(&dual_answer(1), &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        assert!(s.asked_dual.is_none());
        assert!(s.deadline().is_none());
        // The noise control is untouched
        assert_eq!(out.status.noise, Some(NoiseCancellation));
    }

    #[test]
    fn multipoint_write_not_taken() {
        let (mut s, mut out) = ready(1, 1);
        s.set_multipoint(false, &mut out);
        // Turned down: logged, the read-backs still show the value
        s.received(&reply(CMD_DUAL_WRITE, &[WRITE_REFUSED]), &mut out);
        for _ in READ_BACKS {
            tick(&mut s, &mut out);
            s.received(&dual_answer(1), &mut out);
        }
        assert!(s.asked_dual.is_none());
        assert!(s.deadline().is_none());
        // Still offered, as read
        assert_eq!(out.status.multipoint, Some(true));
        let mut sent = vec![dual_write(false)];
        sent.extend(vec![DUAL_READ.to_vec(); READ_BACKS.len()]);
        assert_eq!(out.take_sent(), sent);
    }

    #[test]
    fn one_read_in_flight() {
        let (mut s, mut out) = started();
        s.received(&answer(0), &mut out);
        out.take_sent();
        // A noise write while multipoint's read waits: not sent before that
        // read is answered
        s.set_noise(Transparency, &mut out);
        assert!(out.take_sent().is_empty());
        assert_eq!(s.waiting, Some(Read::Dual));
        // Answered: the write goes first, the preset read waits for its answer
        s.received(&dual_answer(0), &mut out);
        assert_eq!(out.take_sent(), vec![noise_write(Transparency)]);
        // The headphones report the new mode, then answer the write
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(out.take_sent().is_empty());
        taken(&mut s, &mut out, CMD_NOISE_WRITE);
        assert!(out.take_sent().is_empty(), "the read-back is due first");
        // The read-back 0.3 s after the write, then the preset read
        tick(&mut s, &mut out);
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec()]);
        s.received(&answer(3), &mut out);
        assert_eq!(out.take_sent(), vec![preset_read()]);
        s.received(&preset_answer(0), &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(s.deadline().is_none());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn nothing_goes_out_while_a_write_waits_for_its_answer() {
        let (mut s, mut out) = ready(1, 0);
        s.set_noise(Transparency, &mut out);
        assert_eq!(out.take_sent(), vec![noise_write(Transparency)]);
        // Another write meanwhile waits, and replaces one of its kind
        s.set_eq_preset(3, &mut out);
        s.set_eq_preset(4, &mut out);
        assert!(out.take_sent().is_empty());
        // The read-back falls due before the answer: it waits too
        let due = tick(&mut s, &mut out);
        assert!(out.take_sent().is_empty());
        // No answer at all: after 2 s the next frame goes, the waiting
        // write first, then the reads
        let at = s.deadline().unwrap();
        assert!(at >= due);
        s.timer(at, &mut out);
        assert_eq!(out.take_sent(), vec![preset_write(4)]);
        taken(&mut s, &mut out, CMD_PRESET_WRITE);
        assert!(out.take_sent().is_empty());
        // The preset's read-back, then the noise read-back that waited
        tick(&mut s, &mut out);
        assert_eq!(out.take_sent(), vec![preset_read()]);
        s.received(&preset_answer(4), &mut out);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(4));
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec()]);
        s.received(&answer(3), &mut out);
        assert_eq!(out.status.noise, Some(Transparency));
        assert!(s.deadline().is_none());
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn the_hardware_logs_exchange() {
        // A SonoFlow's answers to a noise write as logged: the report of the
        // new mode, then the write's answer, both with the headphones' own
        // counter, within some 0.2 s
        let (mut s, mut out) = ready(0, 0);
        s.set_noise(NoiseCancellation, &mut out);
        assert_eq!(out.take_sent(), vec![hex("11 01 00 5E 00 01 00 13 5C 01")]);
        s.received(&hex("01 01 00 5F 00 01 02 70 2C 01"), &mut out);
        assert_eq!(out.status.noise, Some(NoiseCancellation));
        assert!(s.in_flight_write.is_some());
        s.received(&hex("01 01 00 5E 00 01 02 70 2D 01"), &mut out);
        assert!(s.in_flight_write.is_none());
        assert!(s.asked.is_none());
    }

    #[test]
    fn watched_multipoint() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        // The app's write alone shows nothing
        s.observe(&dual_write(true), false, &mut out);
        assert_eq!(out.status.multipoint, None);
        let a = dual_answer(1);
        s.observe(&a[..6], true, &mut out);
        s.observe(&DUAL_READ, false, &mut out);
        s.observe(&a[6..], true, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        // A value not known leaves it; an answer sent by the app is not read
        s.observe(&dual_answer(9), true, &mut out);
        s.observe(&dual_answer(0), false, &mut out);
        assert_eq!(out.status.multipoint, Some(true));
        s.observe(&dual_answer(0), true, &mut out);
        assert_eq!(out.status.multipoint, Some(false));
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn frames_built_match_the_apps() {
        // The first version's requests, as captured
        assert_eq!(frame(0x5F, 0x0C, &[]), NOISE_READ);
        assert_eq!(frame(0x5E, 0x13, &[0x03]), noise_write(Transparency));
        assert_eq!(frame(0x77, 0x0C, &[]), DUAL_READ);
        assert_eq!(frame(0x76, 0x0D, &[0x01]), dual_write(true));
        assert_eq!(frame(0x4E, 0x1C, &[]), hex("11 01 00 4e 00 00 00 1c 42"));
        assert_eq!(frame(0x6B, 0x2D, &[0x02]), hex("11 01 00 6b 00 01 00 2d 57 02"));
        // The preset's, as real headphones and 1MORE's app saw them
        assert_eq!(preset_read(), hex("11 01 00 6A 00 00 00 03 79"));
        assert_eq!(preset_write(0x0A), hex("11 01 00 69 00 01 00 01 79 0A"));
        assert_eq!(preset_write(0x0C), hex("11 01 00 69 00 01 00 01 79 0C"));
        assert_eq!(frame(0x76, 1, &[0x01]), hex("11 01 00 76 00 01 00 01 66 01"));
        assert_eq!(frame(0x77, 1, &[]), hex("11 01 00 77 00 00 00 01 66"));
    }

    #[test]
    fn presets_offered_by_name() {
        let e = eq_status(0x00);
        assert_eq!(e.presets.len(), 12);
        assert_eq!((e.presets[0].as_str(), e.presets[11].as_str()), ("Studio", "Vocal Booster"));
        assert_eq!(e.preset, Some(0));
        assert!(e.bands.is_empty() && e.gains.is_empty());
        // Custom and THX: none of the presets offered
        assert_eq!(eq_status(0x0C).preset, None);
        assert_eq!(eq_status(0x0D).preset, None);
    }

    #[test]
    fn preset_written_and_read_back() {
        let (mut s, mut out) = ready(1, 0);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(0));
        s.set_eq_preset(10, &mut out);
        assert_eq!(out.take_sent(), vec![preset_write(0x0A)]);
        // The write's answer (01: taken) is not the read-back
        s.received(&reply(CMD_PRESET_WRITE, &[WRITE_TAKEN]), &mut out);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(0));
        let due = s.deadline().unwrap();
        s.timer(due, &mut out);
        assert_eq!(out.take_sent(), vec![preset_read()]);
        s.received(&preset_answer(0x0A), &mut out);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(10));
        assert!(s.asked_preset.is_none());
        assert!(s.deadline().is_none());
        // One not offered is not written
        s.set_eq_preset(12, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn preset_not_taken() {
        let (mut s, mut out) = ready(1, 0);
        s.set_eq_preset(3, &mut out);
        taken(&mut s, &mut out, CMD_PRESET_WRITE);
        for _ in READ_BACKS {
            tick(&mut s, &mut out);
            s.received(&preset_answer(0), &mut out);
        }
        assert!(s.asked_preset.is_none());
        assert!(s.deadline().is_none());
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(0));
        let mut sent = vec![preset_write(3)];
        sent.extend(vec![preset_read(); READ_BACKS.len()]);
        assert_eq!(out.take_sent(), sent);
        // Not offered before it answered: not written
        let (mut s, mut out) = started();
        s.set_eq_preset(1, &mut out);
        assert_eq!(out.take_sent(), vec![NOISE_READ.to_vec()]);
    }

    #[test]
    fn watched_preset() {
        let mut s = SonoFlow::default();
        let mut out = Out::default();
        // The app's write and read alone show nothing
        s.observe(&preset_write(2), false, &mut out);
        s.observe(&preset_read(), false, &mut out);
        assert_eq!(out.status.eq, None);
        let a = preset_answer(2);
        s.observe(&a[..4], true, &mut out);
        s.observe(&a[4..], true, &mut out);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(2));
        // An answer sent by the app is not read
        s.observe(&preset_answer(5), false, &mut out);
        assert_eq!(out.status.eq.as_ref().and_then(|e| e.preset), Some(2));
        assert!(out.take_sent().is_empty());
        assert!(out.status.noise_modes.is_empty());
    }

    #[test]
    fn never_to_the_update_service() {
        let record = |classes: &[&str], channel: Option<u8>| bt_host::SdpRecord {
            classes: classes.iter().map(|c| c.to_string()).collect(),
            rfcomm_channel: channel,
            ..Default::default()
        };
        let update = "66666666-6666-6666-6666-666666666666";
        let one = |places: Vec<Place>| match places[..] {
            [Place::Channel(n)] => Some(n),
            _ => None,
        };
        // The serial port after the update service: its own channel
        let r = [record(&[update, SERIAL_PORT], Some(9)), record(&[SERIAL_PORT], Some(4))];
        assert_eq!(one(safe_places(&r)), Some(4));
        // The update service listed after, or without the serial port class
        let r = [record(&[SERIAL_PORT], Some(4)), record(&[update], Some(9))];
        assert_eq!(one(safe_places(&r)), Some(4));
        // A serial port on the update service's channel is never opened
        let r = [record(&[SERIAL_PORT], Some(9)), record(&[update], Some(9)), record(&[SERIAL_PORT], Some(2))];
        assert_eq!(one(safe_places(&r)), Some(2));
        assert!(safe_places(&r[..2]).is_empty());
        // Only the update service, or a serial port without its channel
        assert!(safe_places(&[record(&[update, SERIAL_PORT], Some(9))]).is_empty());
        assert!(safe_places(&[record(&[update], Some(9)), record(&[SERIAL_PORT], None)]).is_empty());
        // No update service listed: the serial port's channel, or the
        // stack's choice without one
        assert_eq!(one(safe_places(&[record(&[SERIAL_PORT], Some(3))])), Some(3));
        assert!(matches!(safe_places(&[record(&[SERIAL_PORT], None)])[..], [Place::Service(s)] if s == SERIAL_PORT));
    }

    #[test]
    fn every_serial_port_a_place_the_named_one_first() {
        let record = |classes: &[&str], name: Option<&str>, channel: u8| bt_host::SdpRecord {
            classes: classes.iter().map(|c| c.to_string()).collect(),
            name: name.map(str::to_string),
            rfcomm_channel: Some(channel),
            ..Default::default()
        };
        let update = "66666666-6666-6666-6666-666666666666";
        let channels = |places: Vec<Place>| {
            places
                .into_iter()
                .map(|p| match p {
                    Place::Channel(n) => n,
                    _ => panic!("not a channel"),
                })
                .collect::<Vec<_>>()
        };
        // As SonoFlow headphones list them: the update service first
        let r = [
            record(&[update, SERIAL_PORT], Some("OTA1"), 13),
            record(&[SERIAL_PORT], None, 5),
            record(&[SERIAL_PORT], Some("Spp1"), 18),
            record(&[SERIAL_PORT], Some("Other"), 7),
            record(&[SERIAL_PORT], Some("SPP2"), 18),
        ];
        assert_eq!(channels(safe_places(&r)), vec![18, 5, 7]);
        // Named as the update service without its UUID: never opened
        let r = [record(&[SERIAL_PORT], Some("ota"), 13), record(&[SERIAL_PORT], None, 4)];
        assert_eq!(channels(safe_places(&r)), vec![4]);
        assert!(safe_places(&r[..1]).is_empty());
    }

    fn probing() -> (SonoFlow, Out) {
        let mut p = SonoFlow::default();
        p.probe();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [vec![0x11, 0x01, 0x00, 0x4E, 0x00, 0x00, 0x00, 0x01, 0x5F]]);
        (p, out)
    }

    /// An info answer: header (XOR computed) and `payload`
    fn info(first: [u8; 2], seq: u16, payload: &[u8]) -> Vec<u8> {
        let mut f = vec![first[0], first[1], 0x00, 0x4E];
        f.extend((payload.len() as u16).to_be_bytes());
        f.extend(seq.to_be_bytes());
        f.push(f.iter().fold(0, |x, b| x ^ b));
        f.extend(payload);
        f
    }

    #[test]
    fn a_probe_takes_only_1mores_info_answer() {
        // SonoFlow fw 1.3.0, as captured; the PistonBuds Pro Q30's 12 bytes
        let sonoflow = [0x01, 0x01, 0x00, 0x4E, 0x00, 0x0A, 0x00, 0x02, 0x46, 0, 1, 3, 0, 0x3C, 0, 0, 0, 0, 0];
        assert_eq!(info([1, 1], 2, &sonoflow[9..]), sonoflow);
        let q30 = info([1, 1], 1, &[0, 1, 0, 2, 0x64, 1, 0, 2, 0x64, 0x5A, 0, 0]);
        for answer in [sonoflow.to_vec(), q30] {
            let (mut p, mut out) = probing();
            // In two pieces
            let (a, b) = answer.split_at(5);
            p.received(a, &mut out);
            assert!(!p.identified());
            p.received(b, &mut out);
            assert!(p.identified() && !p.wrong_place());
            assert_eq!(out.take_sent(), [NOISE_READ.to_vec()]);
        }
        // A wrong XOR, a length not seen, another command, the request's
        // own first byte, another maker's frame: not taken, and given up
        // once the wait ends
        let mut wrong_xor = sonoflow.to_vec();
        wrong_xor[8] ^= 1;
        for answer in [
            wrong_xor,
            info([1, 1], 1, &[0; 4]),
            info([0x11, 0x01], 1, &[0; 10]),
            vec![0x01, 0x01, 0x00, 0x5F, 0x00, 0x01, 0x00, 0x01, 0x4E, 0x01],
            vec![0xFF, 0x03, 0x00, 0x01, 0x00, 0x0A, 0x83, 0x09, 0x01],
        ] {
            let (mut p, mut out) = probing();
            p.received(&answer, &mut out);
            assert!(!p.identified(), "{answer:02X?}");
            let t = p.deadline().unwrap();
            p.timer(t, &mut out);
            assert!(p.wrong_place(), "{answer:02X?}");
            assert!(out.take_sent().is_empty());
            assert!(out.status.noise_modes.is_empty());
            assert_eq!(p.deadline(), None);
        }
    }
}

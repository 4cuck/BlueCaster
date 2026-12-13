//! Noise cancelling of Jabra headsets (the Evolve2 55), over their serial
//! port service, while a stream runs ([`CONTROL`]): on or off. Their
//! hear-through mode and their battery are not used.
//!
//! A request is `04 09 | sequence | command | feature (2 bytes) | params`,
//! an answer `09 04 | sequence | result | feature | data`. The sequence
//! counts up per request. The command byte is its kind plus the number of
//! bytes after the feature: 46 a read, 47 a read with one parameter, 88 a
//! write of a parameter and a value. A result of C6 or more carries
//! `result - C6` data bytes; CB is an error; below C6 there is no data.
//!
//! The serial port service is common to many makers, and the model numbers
//! of the headsets known to work are not known: noise control is offered
//! only after the headset answered the product id read and the noise
//! cancelling read in this format, with an on or off value. The product id
//! goes to the log. A mode is shown once a read-back reports it; a write the
//! headset refuses takes noise control away. The headset gets a read every
//! 15 seconds, which also picks up a change made with its button.
//!
//! While another app controls the headset ([`control::Protocol::observe`]),
//! the mode is taken from the headset's answers to that app's reads of the
//! noise cancelling mode, told by their sequence. A write's bare
//! acknowledgement shows nothing: only the next read does.
//!
//! Not tried with real headsets yet: used only in developer mode
//! ([`super::Vendor::untested`]).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use ipc::NoiseMode;

use super::channel::Place;
use super::control::{self, Control, Out};

/// The serial port service
const SERIAL_PORT: &str = "00001101-0000-1000-8000-00805f9b34fb";
const PLACES: [Place; 1] = [Place::Service(SERIAL_PORT)];

/// What the stream's control session uses ([`super::Vendor::control`])
pub const CONTROL: Control = Control { places, protocol };

fn places(_: &BtHost, _: [u8; 6]) -> Vec<Place> {
    PLACES.to_vec()
}

fn protocol(_: &[super::Place]) -> Box<dyn control::Protocol> {
    Box::new(Jabra::default())
}

const REQUEST: [u8; 2] = [0x04, 0x09];
const ANSWER: [u8; 2] = [0x09, 0x04];
const READ: u8 = 0x46;
const READ_PARAM: u8 = 0x47;
const WRITE_PARAM: u8 = 0x88;
const PRODUCT_ID: [u8; 2] = [0x02, 0x11];
const NOISE: [u8; 2] = [0x13, 0xBE];
/// The parameter of the noise cancelling mode
const NOISE_MODE: u8 = 0x01;
const NOISE_OFF: u8 = 0x01;
const NOISE_ON: u8 = 0x04;
/// Pushed by the headset (only after a subscription, which is never sent)
const NOTIFICATION: [u8; 2] = [0x0D, 0x4C];
const WITH_DATA: u8 = 0xC6;
const ERROR: u8 = 0xCB;
const HEADER: usize = 6;

/// How long an answer is waited for
const ANSWER_TIMEOUT: Duration = Duration::from_secs(2);
/// Between reads while nothing else is asked: keeps the link in use and
/// picks up the button
const POLL_GAP: Duration = Duration::from_secs(15);
/// Bytes kept while a frame is not whole (more: not this protocol)
const MAX_BUFFER: usize = 1024;

/// An answer received
#[derive(Debug, Clone, PartialEq, Eq)]
struct Answer {
    seq: u8,
    result: u8,
    feature: [u8; 2],
    data: Vec<u8>,
}

impl Answer {
    fn error(&self) -> bool {
        self.result == ERROR
    }
}

/// The whole length of a frame from its header
fn frame_len(result: u8, feature: [u8; 2]) -> usize {
    if feature == NOTIFICATION {
        usize::from(result).max(HEADER)
    } else if result == ERROR || result < WITH_DATA {
        HEADER
    } else {
        HEADER + usize::from(result - WITH_DATA)
    }
}

/// Cuts the bytes received into answers: one may come in pieces, one piece
/// may hold several. Bytes before an answer's start are dropped.
#[derive(Default)]
struct Answers {
    buf: Vec<u8>,
}

impl Answers {
    fn feed(&mut self, data: &[u8]) -> Vec<Answer> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match self.buf.windows(2).position(|w| w == ANSWER) {
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
                None => {
                    // Keeps a last byte that may start the next answer
                    let keep = usize::from(self.buf.last() == Some(&ANSWER[0]));
                    self.buf.drain(..self.buf.len() - keep);
                    break;
                }
            }
            let [_, _, seq, result, f0, f1, ..] = self.buf[..] else { break };
            let len = frame_len(result, [f0, f1]);
            if self.buf.len() < len {
                break;
            }
            let data = self.buf[HEADER..len].to_vec();
            self.buf.drain(..len);
            out.push(Answer { seq, result, feature: [f0, f1], data });
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// A request another app sent
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    seq: u8,
    command: u8,
    feature: [u8; 2],
    params: Vec<u8>,
}

impl Request {
    /// A read of the noise cancelling mode
    fn reads_noise(&self) -> bool {
        self.command == READ_PARAM && self.feature == NOISE && self.params == [NOISE_MODE]
    }
}

/// The bytes after a request's feature, by its command: a read or a write
/// kind plus their number; None: not a command
fn params_len(command: u8) -> Option<usize> {
    match command {
        0x46..=0x7F => Some(usize::from(command - 0x46)),
        0x86..=0xBF => Some(usize::from(command - 0x86)),
        _ => None,
    }
}

/// Cuts the bytes another app sends into requests, as [`Answers`] does
#[derive(Default)]
struct Requests {
    buf: Vec<u8>,
}

impl Requests {
    fn feed(&mut self, data: &[u8]) -> Vec<Request> {
        self.buf.extend_from_slice(data);
        let mut out = Vec::new();
        loop {
            match self.buf.windows(2).position(|w| w == REQUEST) {
                Some(0) => {}
                Some(i) => {
                    self.buf.drain(..i);
                }
                None => {
                    let keep = usize::from(self.buf.last() == Some(&REQUEST[0]));
                    self.buf.drain(..self.buf.len() - keep);
                    break;
                }
            }
            let [_, _, seq, command, f0, f1, ..] = self.buf[..] else { break };
            let Some(params) = params_len(command) else {
                // Not a request's start: look for the next one
                self.buf.drain(..1);
                continue;
            };
            let len = HEADER + params;
            if self.buf.len() < len {
                break;
            }
            let params = self.buf[HEADER..len].to_vec();
            self.buf.drain(..len);
            out.push(Request { seq, command, feature: [f0, f1], params });
        }
        if self.buf.len() > MAX_BUFFER {
            self.buf.clear();
        }
        out
    }
}

/// A request's frame
fn request(seq: u8, command: u8, feature: [u8; 2], params: &[u8]) -> Vec<u8> {
    let mut out = vec![REQUEST[0], REQUEST[1], seq, command, feature[0], feature[1]];
    out.extend_from_slice(params);
    out
}

/// The noise cancelling mode in a read's answer: exactly one byte, on or off
fn noise_mode(a: &Answer) -> Option<NoiseMode> {
    match (a.feature, a.error(), a.data.as_slice()) {
        (NOISE, false, [NOISE_OFF]) => Some(NoiseMode::Off),
        (NOISE, false, [NOISE_ON]) => Some(NoiseMode::NoiseCancellation),
        _ => None,
    }
}

/// The product id in its answer (little endian)
fn product_id(a: &Answer) -> Option<u16> {
    match (a.feature, a.error(), a.data.as_slice()) {
        (PRODUCT_ID, false, &[lo, hi]) => Some(u16::from_le_bytes([lo, hi])),
        _ => None,
    }
}

/// What a request was for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    ProductId,
    /// A read of the mode
    Noise,
    Write(NoiseMode),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Phase {
    #[default]
    ProductId,
    Noise,
    Ready,
    /// No noise control on this channel
    Done,
}

#[derive(Default)]
struct Jabra {
    answers: Answers,
    seq: u8,
    /// Requests out: sequence, what for, given up at
    out: VecDeque<(u8, Asked, Instant)>,
    phase: Phase,
    /// A mode written and not read back yet
    asking: Option<NoiseMode>,
    next_poll: Option<Instant>,
    /// Another app's requests, while it controls the headset
    requests: Requests,
    /// The sequences of that app's mode reads not answered yet
    reads: VecDeque<u8>,
}

/// Mode reads of another app remembered at most
const MAX_READS: usize = 8;

impl Jabra {
    fn ask(&mut self, asked: Asked, now: Instant, out: &mut Out) {
        let frame = match asked {
            Asked::ProductId => request(self.seq, READ, PRODUCT_ID, &[]),
            Asked::Noise => request(self.seq, READ_PARAM, NOISE, &[NOISE_MODE]),
            Asked::Write(mode) => {
                let value = if mode == NoiseMode::Off { NOISE_OFF } else { NOISE_ON };
                request(self.seq, WRITE_PARAM, NOISE, &[NOISE_MODE, value])
            }
        };
        out.send(frame);
        self.out.push_back((self.seq, asked, now + ANSWER_TIMEOUT));
        self.seq = self.seq.wrapping_add(1);
        self.next_poll = None;
    }

    fn give_up(&mut self, why: &str) {
        tracing::info!("Jabra: {why}, no noise control");
        self.phase = Phase::Done;
        self.out.clear();
        self.next_poll = None;
    }

    /// Reads again after a while, once nothing else is out
    fn idle(&mut self, now: Instant) {
        if self.phase == Phase::Ready && self.out.is_empty() {
            self.next_poll = Some(now + POLL_GAP);
        }
    }

    fn handle(&mut self, a: &Answer, now: Instant, out: &mut Out) {
        let Some(i) = self.out.iter().position(|o| o.0 == a.seq) else { return };
        let Some((_, asked, _)) = self.out.remove(i) else { return };
        match (asked, self.phase) {
            (Asked::ProductId, Phase::ProductId) => match product_id(a) {
                Some(id) => {
                    tracing::info!("Jabra: product id {id:#06X}");
                    self.phase = Phase::Noise;
                    self.ask(Asked::Noise, now, out);
                }
                None => self.give_up("the product id answer is not in their format"),
            },
            (Asked::Noise, Phase::Noise) => match noise_mode(a) {
                Some(mode) => {
                    tracing::info!("Jabra: noise cancelling is {mode:?}");
                    self.phase = Phase::Ready;
                    out.status.noise_modes = vec![NoiseMode::Off, NoiseMode::NoiseCancellation];
                    out.status.noise = Some(mode);
                }
                None => self.give_up("the noise cancelling read is not answered with on or off"),
            },
            (Asked::Noise, Phase::Ready) => {
                let mode = noise_mode(a);
                if let (Some(asked), Some(_)) = (self.asking.take(), mode) {
                    if mode == Some(asked) {
                        tracing::info!("Jabra: noise control set to {asked:?}");
                    } else {
                        tracing::info!("Jabra: the headset did not take {asked:?} (it reports {mode:?})");
                    }
                }
                if mode.is_some() {
                    out.status.noise = mode;
                }
            }
            (Asked::Write(mode), Phase::Ready) => {
                if a.error() {
                    tracing::info!("Jabra: the headset refused {mode:?}");
                    self.asking = None;
                    out.status.noise_modes.retain(|&m| m != mode);
                    // Off alone is no control
                    if out.status.noise_modes.len() < 2 {
                        out.status.noise_modes.clear();
                        out.status.noise = None;
                        self.give_up("a write refused");
                    }
                } else {
                    // Confirmed by a read-back
                    self.ask(Asked::Noise, now, out);
                }
            }
            _ => {}
        }
        self.idle(now);
    }
}

impl control::Protocol for Jabra {
    fn name(&self) -> &'static str {
        "Jabra"
    }

    fn start(&mut self, out: &mut Out) {
        self.ask(Asked::ProductId, Instant::now(), out);
    }

    fn received(&mut self, data: &[u8], out: &mut Out) {
        let now = Instant::now();
        for a in self.answers.feed(data) {
            self.handle(&a, now, out);
        }
    }

    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out) {
        if self.phase != Phase::Ready || !out.status.noise_modes.contains(&mode) {
            return;
        }
        self.asking = Some(mode);
        self.ask(Asked::Write(mode), Instant::now(), out);
    }

    fn deadline(&self) -> Option<Instant> {
        self.out.iter().map(|o| o.2).chain(self.next_poll).min()
    }

    fn timer(&mut self, now: Instant, out: &mut Out) {
        while let Some(&(_, asked, until)) = self.out.front()
            && until <= now
        {
            self.out.pop_front();
            match (asked, self.phase) {
                (Asked::ProductId | Asked::Noise, Phase::ProductId | Phase::Noise) => {
                    self.give_up("no answer");
                    return;
                }
                // No answer to the write: read back what is in force
                (Asked::Write(_), Phase::Ready) => self.ask(Asked::Noise, now, out),
                (Asked::Noise, Phase::Ready) => {
                    if let Some(m) = self.asking.take() {
                        tracing::info!("Jabra: {m:?} not confirmed");
                    }
                }
                _ => {}
            }
        }
        if self.next_poll.is_some_and(|t| t <= now) {
            self.ask(Asked::Noise, now, out);
        }
        self.idle(now);
    }

    fn observe(&mut self, data: &[u8], from_earbuds: bool, out: &mut Out) {
        if !from_earbuds {
            for r in self.requests.feed(data) {
                // A sequence used again is for this request only
                self.reads.retain(|&s| s != r.seq);
                if r.reads_noise() {
                    if self.reads.len() == MAX_READS {
                        self.reads.pop_front();
                    }
                    self.reads.push_back(r.seq);
                }
            }
            return;
        }
        for a in self.answers.feed(data) {
            if a.feature == NOTIFICATION {
                continue;
            }
            let Some(i) = self.reads.iter().position(|&s| s == a.seq) else { continue };
            self.reads.remove(i);
            if let Some(mode) = noise_mode(&a) {
                out.status.noise = Some(mode);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use NoiseMode::{NoiseCancellation as Anc, Off};
    use control::Protocol as _;

    fn hex(s: &str) -> Vec<u8> {
        s.split_whitespace().map(|b| u8::from_str_radix(b, 16).unwrap()).collect()
    }

    #[test]
    fn request_frames() {
        assert_eq!(request(0x05, READ, PRODUCT_ID, &[]), hex("04 09 05 46 02 11"));
        assert_eq!(request(0x06, READ_PARAM, NOISE, &[NOISE_MODE]), hex("04 09 06 47 13 BE 01"));
        assert_eq!(request(0x07, WRITE_PARAM, NOISE, &[NOISE_MODE, NOISE_ON]), hex("04 09 07 88 13 BE 01 04"));
        assert_eq!(request(0x08, WRITE_PARAM, NOISE, &[NOISE_MODE, NOISE_OFF]), hex("04 09 08 88 13 BE 01 01"));
    }

    #[test]
    fn answers_in_pieces_and_together() {
        // A product id, a mode, an error, an ACK of a write; noise before
        let stream = hex("00 09 09 04 01 C8 02 11 34 12 09 04 02 C7 13 BE 04 09 04 03 CB 13 BE 09 04 04 80 13 BE");
        let whole = Answers::default().feed(&stream);
        let mut answers = Answers::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(answers.feed(piece));
        }
        assert_eq!(got, whole);
        assert_eq!(got.len(), 4);
        assert_eq!(product_id(&got[0]), Some(0x1234));
        assert_eq!(noise_mode(&got[1]), Some(Anc));
        assert!(got[2].error() && got[2].data.is_empty());
        assert_eq!(got[3], Answer { seq: 4, result: 0x80, feature: NOISE, data: vec![] });
        // Off; a longer blob or an error is no mode
        let off = Answers::default().feed(&hex("09 04 05 C7 13 BE 01"));
        assert_eq!(noise_mode(&off[0]), Some(Off));
        let blob = Answers::default().feed(&hex("09 04 05 CA 13 BE 00 00 00 04"));
        assert_eq!(noise_mode(&blob[0]), None);
        assert_eq!(product_id(&blob[0]), None);
    }

    /// Up to the modes offered: product id, then the read
    fn ready() -> (Jabra, Out) {
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        assert_eq!(out.take_sent(), [hex("04 09 00 46 02 11")]);
        p.received(&hex("09 04 00 C8 02 11 4B 25"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 01 47 13 BE 01")]);
        assert!(out.status.noise_modes.is_empty());
        p.received(&hex("09 04 01 C7 13"), &mut out);
        p.received(&hex("BE 01"), &mut out);
        assert_eq!(out.status.noise_modes, [Off, Anc]);
        assert_eq!(out.status.noise, Some(Off));
        (p, out)
    }

    #[test]
    fn a_run_by_hand() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 02 88 13 BE 01 04")]);
        assert_eq!(out.status.noise, Some(Off));
        // Acknowledged: read back, then shown
        p.received(&hex("09 04 02 80 13 BE"), &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 03 47 13 BE 01")]);
        p.received(&hex("09 04 03 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // A read later picks up the button
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 04 47 13 BE 01")]);
        p.received(&hex("09 04 04 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        // An answer to no request is ignored
        p.received(&hex("09 04 33 C7 13 BE 04"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
    }

    #[test]
    fn an_unanswered_write_is_read_back() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert_eq!(out.take_sent(), [hex("04 09 03 47 13 BE 01")]);
        // Still off: not taken
        p.received(&hex("09 04 03 C7 13 BE 01"), &mut out);
        assert_eq!(out.status.noise, Some(Off));
        assert!(p.asking.is_none());
    }

    #[test]
    fn a_refused_write_takes_noise_control_away() {
        let (mut p, mut out) = ready();
        p.set_noise(Anc, &mut out);
        out.take_sent();
        p.received(&hex("09 04 02 CB 13 BE"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(out.status.noise, None);
        assert!(p.deadline().is_none());
        p.set_noise(Anc, &mut out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_device_gets_nothing() {
        // No answer at all
        let mut p = Jabra::default();
        let mut out = Out::default();
        p.start(&mut out);
        out.take_sent();
        let t = p.deadline().unwrap();
        p.timer(t, &mut out);
        assert!(out.take_sent().is_empty());
        assert!(p.deadline().is_none());
        // Answers in the format, but no on/off value
        let mut p = Jabra::default();
        p.start(&mut out);
        p.received(&hex("09 04 00 C8 02 11 4B 25"), &mut out);
        p.received(&hex("09 04 01 C8 13 BE 00 04"), &mut out);
        assert!(out.status.noise_modes.is_empty());
        assert_eq!(p.phase, Phase::Done);
        // Other bytes: nothing
        let mut p = Jabra::default();
        p.start(&mut out);
        p.received(b"AT+BRSF=0\r\nOK\r\n", &mut out);
        assert_eq!(p.phase, Phase::ProductId);
    }

    #[test]
    fn requests_in_pieces_and_together() {
        // A product id read, a mode read, a write, a subscription; noise before
        let stream =
            hex("00 04 04 09 00 46 02 11 04 09 01 47 13 BE 01 04 09 02 88 13 BE 01 04 04 09 03 8A 0D 4C 00 00 01 00");
        let whole = Requests::default().feed(&stream);
        let mut requests = Requests::default();
        let mut got = Vec::new();
        for piece in stream.chunks(3) {
            got.extend(requests.feed(piece));
        }
        assert_eq!(got, whole);
        assert_eq!(got.len(), 4);
        assert_eq!(got[0], Request { seq: 0, command: READ, feature: PRODUCT_ID, params: vec![] });
        assert!(got[1].reads_noise());
        assert_eq!(got[2].params, [NOISE_MODE, NOISE_ON]);
        assert!(!got[2].reads_noise());
        assert_eq!(got[3].params.len(), 4);
        // A read of another parameter of the feature is not the mode's
        let level = Requests::default().feed(&hex("04 09 05 47 13 BE 03"));
        assert!(!level[0].reads_noise());
    }

    /// Another app's traffic, as the watcher feeds it
    fn watch(p: &mut Jabra, out: &mut Out, app: &str, headset: &str) {
        p.observe(&hex(app), false, out);
        p.observe(&hex(headset), true, out);
        assert!(out.take_sent().is_empty());
    }

    #[test]
    fn another_apps_reads_show_the_mode() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        watch(&mut p, &mut out, "04 09 10 46 02 11", "09 04 10 C8 02 11 4B 25");
        assert_eq!(out.status.noise, None);
        // A mode read, its answer in pieces with the app's next request between
        p.observe(&hex("04 09 11 47 13 BE 01"), false, &mut out);
        p.observe(&hex("09 04 11 C7"), true, &mut out);
        p.observe(&hex("04 09 12 88 13"), false, &mut out);
        p.observe(&hex("13 BE 04"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // The write's bare acknowledgement shows nothing; the read after it does
        p.observe(&hex("BE 01 01"), false, &mut out);
        p.observe(&hex("09 04 12 80 13 BE"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        watch(&mut p, &mut out, "04 09 13 47 13 BE 01", "09 04 13 C7 13 BE 01");
        assert_eq!(out.status.noise, Some(Off));
        assert!(out.status.noise_modes.is_empty());
        assert!(p.reads.is_empty());
    }

    #[test]
    fn what_cannot_be_placed_leaves_the_mode() {
        let mut p = Jabra::default();
        let mut out = Out::default();
        // An answer to a read not seen: no mode
        p.observe(&hex("09 04 20 C7 13 BE 04"), true, &mut out);
        assert_eq!(out.status.noise, None);
        watch(&mut p, &mut out, "04 09 21 47 13 BE 01", "09 04 21 C7 13 BE 04");
        assert_eq!(out.status.noise, Some(Anc));
        // The level parameter's answer, an error, a blob, a notification, garbage
        watch(&mut p, &mut out, "04 09 22 47 13 BE 03", "09 04 22 C7 13 BE 01");
        watch(&mut p, &mut out, "04 09 23 47 13 BE 01", "09 04 23 CB 13 BE");
        watch(&mut p, &mut out, "04 09 24 47 13 BE 01", "09 04 24 CA 13 BE 00 00 00 01");
        watch(&mut p, &mut out, "", "09 04 00 08 0D 4C 09 00");
        p.observe(&[0xFF; 64], false, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        // A sequence used again by another request: its answer is not the mode's
        p.observe(&hex("04 09 25 47 13 BE 01 04 09 25 46 02 11"), false, &mut out);
        p.observe(&hex("09 04 25 C7 13 BE 01"), true, &mut out);
        assert_eq!(out.status.noise, Some(Anc));
        p.observe(b"AT+BRSF=0\r\nOK\r\n", true, &mut out);
        assert_eq!(out.status, ipc::BudsStatus { noise: Some(Anc), ..Default::default() });
    }
}

//! Developer > Tools > Bit rate test (issue #897): the A2DP stream that
//! plays steps through bit rates (or the codec's own steps), each for a
//! while, and the drops of each are counted: those of the first seconds
//! after the change apart from steady playback. The best steps then run
//! again for longer. A tester compares adapters and headphones with it, and
//! finds the highest rate a link carries without drops.
//!
//! What a step changes, by codec:
//! - LHDC V5, AAC, Opus, Opus 05: the encoder's bit rate, as developer
//!   mode's bit rate field sets it (codec::dev), in a layer of its own that
//!   is never saved ([`codec::dev::set_test_kbps`])
//! - LDAC: its quality mode (990, 660, 330 kbps)
//! - SBC, SBC XQ: the bitpool, within the configured range
//! - every other codec: nothing (a fixed rate, or one tied to the stream's
//!   configuration, such as aptX Adaptive's low latency)
//!
//! A step changes only the encoder: the session stops the encoding
//! pipeline and starts it again with a new encoder, on the same link and
//! the same AVDTP configuration, as for an SBC bitpool change. ABR is off
//! during a step. At the end, on a stop and when the stream ends, the
//! session's own encoder setup comes back; nothing of the test is saved, so
//! an exit of the app leaves nothing behind either.
//!
//! The parts: [`Shared`] in the service, which the session thread
//! ([`crate::stream`]) and the test's own thread meet at; the plan
//! ([`plan`]); the measurement ([`Counts`]) and the results ([`table`]).

use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bt_host::LinkStats;
use codec::{CodecKind, EncoderConfig, Quality};
use ipc::{RateDrops, RateTestPhase, RateTestPlan, RateTestRow, RateTestState, RateUnit};

/// Drops this long after a change count as its startup
pub const STARTUP: Duration = Duration::from_secs(5);
/// The range of a step's length (s)
pub const STEP_SECS: RangeInclusive<u32> = 10..=600;
/// The longest long run (s)
pub const LONG_SECS_MAX: u32 = 3600;
/// The most steps one test takes
pub const MAX_STEPS: usize = 16;
/// The best steps that run again for longer
const BEST: usize = 2;
/// The packet-size boundaries a default plan steps around (the highest)
const BOUNDARIES: usize = 3;
/// How long the session has to take a change
const APPLY_TIMEOUT: Duration = Duration::from_secs(5);
/// How long a step waits for a stream that restarts to stream again
const STREAM_BACK: Duration = Duration::from_secs(30);

/// LDAC's quality modes, as the plan lists them (kbps)
const LDAC_STEPS: [(u32, Quality); 3] = [(330, Quality::Mobile), (660, Quality::Standard), (990, Quality::High)];

/// One step, as the session takes it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Step {
    /// The encoder's bit rate (codec::dev's field of the codec)
    Kbps(u32),
    /// LDAC's quality mode
    Quality(Quality),
    /// SBC's and SBC XQ's bitpool
    Bitpool(u8),
}

/// What the test asks of the session
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Step(Step),
    /// The session's own encoder setup again
    Restore,
}

/// The encoder a change left running
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Applied {
    pub kbps: u32,
    pub frames_per_packet: Option<u32>,
}

/// Why a test ended early
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum End {
    /// rate_test.stop, or a new test
    Stopped,
    /// The stream ended or did not stream again
    Stream,
    /// Headset mode's voice link holds the link
    Voice,
    /// The encoder could not be set up
    Encoder,
}

impl End {
    /// The language key the UI shows
    pub fn key(self) -> &'static str {
        match self {
            End::Stopped => "rate_test.end_stopped",
            End::Stream => "rate_test.end_stream",
            End::Voice => "rate_test.end_voice",
            End::Encoder => "rate_test.end_encoder",
        }
    }

    /// The same for the log and the copied table (English, for issues)
    fn text(self) -> &'static str {
        match self {
            End::Stopped => "stopped by hand",
            End::Stream => "the stream ended",
            End::Voice => "headset mode took the link",
            End::Encoder => "the encoder could not be set up",
        }
    }
}

/// The stream's encoder setup, as the session published it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Setup {
    pub kind: CodecKind,
    /// The session's own, not a step's
    pub config: EncoderConfig,
    /// Which session (a new one is another stream)
    pub session: u64,
}

// ---------------------------------------------------------------------------
// The plan
// ---------------------------------------------------------------------------

/// What can be stepped for a stream
#[derive(Debug, Clone, PartialEq, Eq)]
enum Stepping {
    Kbps(RangeInclusive<u32>),
    Ldac,
    Bitpool(RangeInclusive<u8>),
}

fn stepping(kind: CodecKind, c: &EncoderConfig) -> Option<Stepping> {
    match kind {
        CodecKind::LhdcV5 => Some(Stepping::Kbps(codec::lhdcv5::set_kbps_range(c))),
        CodecKind::Aac => {
            // The encoder caps a rate at what one packet carries and at the
            // configuration's maximum (codec::aac)
            let payload = (u64::from(c.mtu) * 8 * u64::from(c.sample_rate) / 1024 / 1000) as u32;
            let mut hi = (*codec::dev::AAC_KBPS.end()).min(payload);
            if c.peer.aac_max_bitrate > 0 {
                hi = hi.min(c.peer.aac_max_bitrate / 1000);
            }
            let lo = *codec::dev::AAC_KBPS.start();
            Some(Stepping::Kbps(lo..=hi.max(lo)))
        }
        CodecKind::Opus | CodecKind::Opus05 => {
            // One frame per packet: the payload caps the rate (codec::opus)
            let frame_ms = if c.peer.opus_frame_ms == 0 { 20 } else { u32::from(c.peer.opus_frame_ms) };
            let payload = u32::from(c.mtu).saturating_sub(1) * 8 / frame_ms;
            let mut hi = (*codec::dev::OPUS_KBPS.end()).min(payload);
            if kind == CodecKind::Opus05 && c.peer.opus_max_bitrate > 0 {
                hi = hi.min(c.peer.opus_max_bitrate / 1000);
            }
            let lo = *codec::dev::OPUS_KBPS.start();
            Some(Stepping::Kbps(lo..=hi.max(lo)))
        }
        CodecKind::Ldac => Some(Stepping::Ldac),
        CodecKind::Sbc | CodecKind::SbcXq => {
            let cap = codec::sbc::max_bitpool(kind, c.sample_rate, c.peer.sbc_unlisted);
            let hi = match c.peer.sbc_max_bitpool {
                0 => cap,
                m => m.min(cap),
            };
            let lo = c.peer.sbc_min_bitpool.max(2).min(hi);
            Some(Stepping::Bitpool(lo..=hi))
        }
        _ => None,
    }
}

/// SBC frames in one packet at `bitpool` (4 bits count them)
fn sbc_frames_per_packet(kind: CodecKind, c: &EncoderConfig, bitpool: u8) -> u32 {
    let frame = codec::sbc::SbcConfig {
        sample_rate: c.sample_rate,
        channel_mode: c.peer.sbc.channel_mode(kind, c.channels),
        blocks: c.peer.sbc.blocks(),
        subbands: c.peer.sbc.subbands(),
        allocation: c.peer.sbc.allocation(),
        bitpool,
    }
    .frame_len();
    let raw = pipeline::packetizer::max_raw(kind, c.mtu, c.sample_rate);
    (raw / frame.max(1)).min(15) as u32
}

/// The values on both sides of each change of `frames` in `range`: the
/// highest with more frames per packet and the lowest with fewer, for the
/// [`BOUNDARIES`] highest changes
fn boundary_steps(range: RangeInclusive<u32>, frames: impl Fn(u32) -> u32) -> Vec<u32> {
    let (lo, hi) = range.into_inner();
    let mut pairs = Vec::new();
    let mut prev = frames(lo);
    for v in lo..hi {
        let next = frames(v + 1);
        if next != prev {
            pairs.push((v, v + 1));
        }
        prev = next;
    }
    pairs.iter().rev().take(BOUNDARIES).flat_map(|&(a, b)| [a, b]).collect()
}

/// `steps` sorted, without duplicates, at most [`MAX_STEPS`] (the highest
/// kept)
fn tidy(mut steps: Vec<u32>) -> Vec<u32> {
    steps.sort_unstable();
    steps.dedup();
    let cut = steps.len().saturating_sub(MAX_STEPS);
    steps.split_off(cut)
}

/// The plan for a `kind` stream set up as `c`; None when its codec has
/// nothing to step
pub(crate) fn plan(kind: CodecKind, c: &EncoderConfig) -> Option<RateTestPlan> {
    let stepping = stepping(kind, c)?;
    let (unit, min, max, fixed, steps) = match &stepping {
        Stepping::Kbps(r) => {
            let (lo, hi) = (*r.start(), *r.end());
            let mut steps: Vec<u32> = match kind {
                // Both sides of the frames-per-packet boundaries, and
                // Android's top ABR rate
                CodecKind::LhdcV5 => {
                    let frames = |k| codec::lhdcv5::set_kbps_frames_per_packet(c, k) as u32;
                    let mut s = boundary_steps(r.clone(), frames);
                    s.push(400);
                    s
                }
                CodecKind::Aac => vec![128, 192, 256, 320],
                _ => vec![96, 128, 192, 256, 320],
            };
            steps.push(hi);
            steps.retain(|v| r.contains(v));
            (RateUnit::Kbps, lo, hi, false, tidy(steps))
        }
        Stepping::Ldac => (RateUnit::Kbps, 330, 990, true, LDAC_STEPS.iter().map(|&(k, _)| k).collect()),
        Stepping::Bitpool(r) => {
            let (lo, hi) = (u32::from(*r.start()), u32::from(*r.end()));
            let frames = |b: u32| sbc_frames_per_packet(kind, c, b as u8);
            let mut steps = boundary_steps(lo..=hi, frames);
            steps.push(hi);
            (RateUnit::Bitpool, lo, hi, false, tidy(steps))
        }
    };
    Some(RateTestPlan { codec: kind.name().into(), unit, steps, min, max, fixed })
}

/// The steps of `values` for a `kind` stream set up as `c`, checked against
/// its plan: None when one is out of its range (or not one of LDAC's)
pub(crate) fn steps_of(kind: CodecKind, c: &EncoderConfig, values: &[u32]) -> Option<Vec<(u32, Step)>> {
    let stepping = stepping(kind, c)?;
    if values.is_empty() || values.len() > MAX_STEPS {
        return None;
    }
    values
        .iter()
        .map(|&v| {
            let step = match &stepping {
                Stepping::Kbps(r) => r.contains(&v).then_some(Step::Kbps(v))?,
                Stepping::Ldac => LDAC_STEPS.iter().find(|&&(k, _)| k == v).map(|&(_, q)| Step::Quality(q))?,
                Stepping::Bitpool(r) => {
                    let b = u8::try_from(v).ok().filter(|b| r.contains(b))?;
                    Step::Bitpool(b)
                }
            };
            Some((v, step))
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The measurement and the results
// ---------------------------------------------------------------------------

/// The link's counters at one moment
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Counts {
    pub packets: u64,
    pub bytes: u64,
    pub queue: u64,
    pub controller: u64,
    pub errors: u64,
}

impl Counts {
    pub fn read(s: &LinkStats) -> Counts {
        Counts {
            packets: s.packets_sent.load(Ordering::Relaxed),
            bytes: s.bytes_sent.load(Ordering::Relaxed),
            queue: s.queue_drops.load(Ordering::Relaxed),
            controller: s.controller_flushes.load(Ordering::Relaxed),
            errors: s.send_errors.load(Ordering::Relaxed),
        }
    }

    /// What happened between `earlier` and `self`
    pub fn since(self, earlier: Counts) -> Counts {
        Counts {
            packets: self.packets.saturating_sub(earlier.packets),
            bytes: self.bytes.saturating_sub(earlier.bytes),
            queue: self.queue.saturating_sub(earlier.queue),
            controller: self.controller.saturating_sub(earlier.controller),
            errors: self.errors.saturating_sub(earlier.errors),
        }
    }

    fn drops(self) -> RateDrops {
        RateDrops { queue: self.queue, controller: self.controller, errors: self.errors }
    }
}

/// `row`'s counts from the readings at the change (`start`), at the end of
/// its startup (`settled`, None while still in it) and now, `secs` after the
/// change
fn fill(row: &mut RateTestRow, start: Counts, settled: Option<Counts>, now: Counts, secs: f64) {
    row.seconds = secs as u32;
    match settled {
        None => {
            row.startup = now.since(start).drops();
            row.steady = RateDrops::default();
        }
        Some(s) => {
            row.startup = s.since(start).drops();
            let steady = now.since(s);
            row.steady = steady.drops();
            let t = (secs - STARTUP.as_secs_f64()).max(0.001);
            row.packets_per_sec = (steady.packets as f64 / t * 10.0).round() / 10.0;
            row.sent_kbps = (steady.bytes as f64 * 8.0 / t / 1000.0).round() as u32;
        }
    }
}

/// The values of the best complete sweep rows: fewest steady drops, then
/// fewest at startup, then the highest bit rate
pub(crate) fn best(rows: &[RateTestRow], n: usize) -> Vec<u32> {
    let mut done: Vec<&RateTestRow> = rows.iter().filter(|r| r.complete && !r.long).collect();
    done.sort_by_key(|r| (r.steady.total(), r.startup.total(), std::cmp::Reverse(r.kbps), std::cmp::Reverse(r.value)));
    let mut out: Vec<u32> = Vec::new();
    for r in done {
        if !out.contains(&r.value) {
            out.push(r.value);
        }
        if out.len() == n {
            break;
        }
    }
    out
}

fn step_name(unit: RateUnit, value: u32) -> String {
    match unit {
        RateUnit::Kbps => format!("{value} kbps"),
        RateUnit::Bitpool => format!("bitpool {value}"),
    }
}

fn drops_text(d: &RateDrops) -> String {
    format!("{}/{}/{}", d.queue, d.controller, d.errors)
}

/// The results as a Markdown table, for the log and to paste into an issue
/// (English, as the log)
pub(crate) fn table(state: &RateTestState, setup: Option<&Setup>) -> String {
    let mut out = String::from("BlueCaster bit rate test: ");
    out += &state.codec;
    if let Some(s) = setup {
        out += &format!(", {} Hz, media payload up to {} bytes", s.config.sample_rate, s.config.mtu);
    }
    out += &format!(
        "\nStartup = the first {} s after each change. Drops = queue/controller/send errors.\n\n",
        STARTUP.as_secs()
    );
    out += "| Step | Run | Encoder kbps | Frames/packet | Packets/s | Sent kbps | Startup drops | Steady drops |\n";
    out += "|---|---|---:|---:|---:|---:|---:|---:|\n";
    for r in &state.rows {
        let run = format!(
            "{}{} s{}",
            if r.long { "long, " } else { "" },
            r.seconds,
            if r.complete { "" } else { " (cut short)" }
        );
        let fpp = r.frames_per_packet.map_or_else(|| "-".to_string(), |n| n.to_string());
        out += &format!(
            "| {} | {run} | {} | {fpp} | {:.1} | {} | {} | {} |\n",
            step_name(state.unit, r.value),
            r.kbps,
            r.packets_per_sec,
            r.sent_kbps,
            drops_text(&r.startup),
            drops_text(&r.steady)
        );
    }
    match (state.phase, state.end.as_deref()) {
        (RateTestPhase::Stopped, Some(key)) => {
            let why = [End::Stopped, End::Stream, End::Voice, End::Encoder]
                .into_iter()
                .find(|e| e.key() == key)
                .map_or_else(|| key.to_string(), |e| e.text().to_string());
            out += &format!("\nEnded early: {why}. The stream's own settings are back.\n");
        }
        (RateTestPhase::Done, _) => out += "\nThe stream's own settings are back.\n",
        _ => {}
    }
    out
}

// ---------------------------------------------------------------------------
// The session's side and the test's thread
// ---------------------------------------------------------------------------

/// Where the session and the test meet ([`crate::service::Inner`] has one)
#[derive(Default)]
pub(crate) struct Shared {
    /// The A2DP stream that plays
    setup: Mutex<Option<Setup>>,
    sessions: AtomicU64,
    /// A change for the session, and its result
    change: Mutex<Option<(u64, Change)>>,
    done: Mutex<Option<(u64, Result<Applied, End>)>>,
    changes: AtomicU64,
    /// The test's thread while it runs
    run: Mutex<Option<Run>>,
    /// The test running, or the last one's results
    state: Mutex<Option<RateTestState>>,
}

struct Run {
    cancel: Arc<AtomicBool>,
    thread: std::thread::JoinHandle<()>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// An A2DP session starts: anything of an earlier one goes. Returns its
    /// number for [`Shared::publish`].
    pub fn session_started(&self) -> u64 {
        let mut setup = lock(&self.setup);
        *setup = None;
        *lock(&self.change) = None;
        codec::dev::set_test_kbps(None);
        self.sessions.fetch_add(1, Ordering::AcqRel) + 1
    }

    /// The session streams with this encoder setup (its own)
    pub fn publish(&self, setup: Setup) {
        *lock(&self.setup) = Some(setup);
    }

    /// The session ended: a test on it ends, its rate goes
    pub fn session_ended(&self, session: u64) {
        let mut setup = lock(&self.setup);
        if setup.is_some_and(|s| s.session == session) {
            *setup = None;
        }
        *lock(&self.change) = None;
        codec::dev::set_test_kbps(None);
    }

    pub fn setup(&self) -> Option<Setup> {
        *lock(&self.setup)
    }

    /// The change the test asked for (the session's tick)
    pub fn take_change(&self) -> Option<(u64, Change)> {
        lock(&self.change).take()
    }

    /// The session took change `id`, or could not
    pub fn applied(&self, id: u64, result: Result<Applied, End>) {
        *lock(&self.done) = Some((id, result));
    }

    pub fn state(&self) -> Option<RateTestState> {
        lock(&self.state).clone()
    }

    fn running(&self) -> bool {
        lock(&self.run).as_ref().is_some_and(|r| !r.thread.is_finished())
    }

    /// Ends a test that runs without waiting: its thread puts the settings
    /// back
    pub fn cancel(&self) {
        if let Some(r) = lock(&self.run).as_ref() {
            r.cancel.store(true, Ordering::Release);
        }
    }

    /// Ends a test that runs and waits for its thread (the settings are
    /// back once it returns)
    pub fn stop(&self) {
        let run = lock(&self.run).take();
        if let Some(r) = run {
            r.cancel.store(true, Ordering::Release);
            let _ = r.thread.join();
        }
    }
}

/// The session's side of a test: created when an A2DP session starts, it
/// clears the test's rate and setup when the session ends however it ends
pub(crate) struct SessionGuard {
    inner: Arc<crate::service::Inner>,
    pub session: u64,
}

impl SessionGuard {
    pub fn new(inner: &Arc<crate::service::Inner>) -> SessionGuard {
        let session = inner.rate_test().session_started();
        SessionGuard { inner: inner.clone(), session }
    }
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        self.inner.rate_test().session_ended(self.session);
    }
}

/// What a start asks for
pub(crate) struct Request {
    pub steps: Option<Vec<u32>>,
    pub step_secs: u32,
    pub long_secs: u32,
}

/// Why a start was refused: an error code of rate_test.start
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refused {
    NoStream,
    Unsupported,
    BadSteps,
}

impl Refused {
    pub fn code(self) -> &'static str {
        match self {
            Refused::NoStream => "rate_test.no_stream",
            Refused::Unsupported => "rate_test.unsupported",
            Refused::BadSteps => "rate_test.bad_steps",
        }
    }
}

/// The plan for the stream that plays
pub(crate) fn current_plan(shared: &Shared) -> Result<RateTestPlan, Refused> {
    let setup = shared.setup().ok_or(Refused::NoStream)?;
    plan(setup.kind, &setup.config).ok_or(Refused::Unsupported)
}

/// Starts a test on the stream that plays (one running before ends first)
pub(crate) fn start(inner: &Arc<crate::service::Inner>, req: Request) -> Result<RateTestState, Refused> {
    let shared = inner.rate_test();
    shared.stop();
    let setup = shared.setup().ok_or(Refused::NoStream)?;
    let plan = plan(setup.kind, &setup.config).ok_or(Refused::Unsupported)?;
    let values = req.steps.unwrap_or_else(|| plan.steps.clone());
    let steps = steps_of(setup.kind, &setup.config, &values).ok_or(Refused::BadSteps)?;
    let step_secs = req.step_secs.clamp(*STEP_SECS.start(), *STEP_SECS.end());
    let long_secs = req.long_secs.min(LONG_SECS_MAX);
    let state = RateTestState {
        codec: plan.codec,
        unit: plan.unit,
        phase: RateTestPhase::Sweep,
        left: steps.len() as u32,
        ..Default::default()
    };
    *lock(&shared.state) = Some(state.clone());
    tracing::info!(
        "bit rate test: {} {:?} {:?}, {step_secs} s each, the best {BEST} for {long_secs} s",
        setup.kind.name(),
        plan.unit,
        values
    );
    let cancel = Arc::new(AtomicBool::new(false));
    let test = Test { inner: inner.clone(), setup, cancel: cancel.clone() };
    let thread = std::thread::Builder::new()
        .name("rate test".into())
        .spawn(move || test.run(steps, step_secs, long_secs))
        .map_err(|_| Refused::NoStream)?;
    *lock(&shared.run) = Some(Run { cancel, thread });
    inner.send_event(crate::service::ServiceEvent::RateTest);
    Ok(state)
}

/// The test's thread
struct Test {
    inner: Arc<crate::service::Inner>,
    setup: Setup,
    cancel: Arc<AtomicBool>,
}

impl Test {
    fn shared(&self) -> &Shared {
        self.inner.rate_test()
    }

    fn update(&self, f: impl FnOnce(&mut RateTestState)) {
        if let Some(s) = lock(&self.shared().state).as_mut() {
            f(s);
        }
        self.inner.send_event(crate::service::ServiceEvent::RateTest);
    }

    /// The stream of the test still plays
    fn same_stream(&self) -> bool {
        self.shared().setup().is_some_and(|s| s.session == self.setup.session)
    }

    fn check(&self) -> Result<(), End> {
        if self.cancel.load(Ordering::Acquire) {
            Err(End::Stopped)
        } else if !self.same_stream() {
            Err(End::Stream)
        } else {
            Ok(())
        }
    }

    /// Asks the session for `change` and waits for its result
    fn ask(&self, change: Change) -> Result<Applied, End> {
        let shared = self.shared();
        let id = shared.changes.fetch_add(1, Ordering::AcqRel) + 1;
        *lock(&shared.done) = None;
        *lock(&shared.change) = Some((id, change));
        self.inner.wake_tick();
        let asked = Instant::now();
        loop {
            if let Some((done, result)) = *lock(&shared.done)
                && done == id
            {
                return result;
            }
            if !self.same_stream() {
                return Err(End::Stream);
            }
            if asked.elapsed() > APPLY_TIMEOUT {
                tracing::warn!("bit rate test: the session did not take {change:?}");
                return Err(End::Stream);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Waits for the stream to stream (it may be resuming)
    fn wait_streaming(&self) -> Result<(), End> {
        let since = Instant::now();
        while self.inner.state() != crate::stream::StreamState::Streaming {
            self.check()?;
            if since.elapsed() > STREAM_BACK {
                return Err(End::Stream);
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        Ok(())
    }

    /// One step for `secs`: its row grows in the state as it runs. Err:
    /// the test ends (the row so far stays).
    fn step(&self, value: u32, step: Step, secs: u32, long: bool) -> Result<(), End> {
        self.wait_streaming()?;
        let applied = self.ask(Change::Step(step))?;
        let stats = self.inner.link_stats();
        let starts = stats.stream_starts.load(Ordering::Acquire);
        let start = Counts::read(&stats);
        let t0 = Instant::now();
        let mut row = RateTestRow {
            value,
            long,
            kbps: applied.kbps,
            frames_per_packet: applied.frames_per_packet,
            ..Default::default()
        };
        tracing::info!(
            "bit rate test: {}{} -> encoder {} kbps, {:?} frames per packet",
            step_name(self.unit(), value),
            if long { " (long run)" } else { "" },
            applied.kbps,
            applied.frames_per_packet
        );
        self.update(|s| s.rows.push(row.clone()));
        let length = Duration::from_secs(secs.into());
        let mut settled = None;
        let mut last_shown = Instant::now();
        let mut result = Ok(());
        loop {
            std::thread::sleep(Duration::from_millis(100));
            let elapsed = t0.elapsed();
            let now = Counts::read(&stats);
            if settled.is_none() && elapsed >= STARTUP {
                settled = Some(now);
            }
            fill(&mut row, start, settled, now, elapsed.as_secs_f64());
            // The stream started again (a resync, a resume): what follows is
            // another startup, the step's counts no longer hold
            if stats.stream_starts.load(Ordering::Acquire) != starts {
                tracing::info!("bit rate test: the stream started again, step cut short");
                break;
            }
            if let Err(e) = self.check() {
                result = Err(e);
                break;
            }
            if elapsed >= length {
                row.complete = true;
                break;
            }
            if last_shown.elapsed() >= Duration::from_secs(1) {
                last_shown = Instant::now();
                let left = (length.saturating_sub(elapsed)).as_secs() as u32;
                let r = row.clone();
                self.update(|s| {
                    s.step_left_secs = left;
                    if let Some(last) = s.rows.last_mut() {
                        *last = r;
                    }
                });
            }
        }
        tracing::info!(
            "bit rate test: {} done{}: {:.1} packets/s, {} kbps sent, drops (queue/controller/errors) startup {}, \
             steady {}",
            step_name(self.unit(), value),
            if row.complete { "" } else { " (cut short)" },
            row.packets_per_sec,
            row.sent_kbps,
            drops_text(&row.startup),
            drops_text(&row.steady)
        );
        self.update(|s| {
            s.step_left_secs = 0;
            s.left = s.left.saturating_sub(1);
            if let Some(last) = s.rows.last_mut() {
                *last = row;
            }
        });
        result
    }

    fn unit(&self) -> RateUnit {
        lock(&self.shared().state).as_ref().map_or(RateUnit::Kbps, |s| s.unit)
    }

    fn run(self, steps: Vec<(u32, Step)>, step_secs: u32, long_secs: u32) {
        let mut end = None;
        for &(value, step) in &steps {
            if let Err(e) = self.step(value, step, step_secs, false) {
                end = Some(e);
                break;
            }
        }
        if end.is_none() && long_secs > 0 {
            let rows = self.shared().state().map(|s| s.rows).unwrap_or_default();
            let best = best(&rows, BEST);
            tracing::info!("bit rate test: the best steps {best:?} run for {long_secs} s each");
            self.update(|s| {
                s.phase = RateTestPhase::Long;
                s.left = best.len() as u32;
            });
            for value in best {
                let Some(&(_, step)) = steps.iter().find(|(v, _)| *v == value) else { continue };
                if let Err(e) = self.step(value, step, long_secs, true) {
                    end = Some(e);
                    break;
                }
            }
        }
        // The session's own encoder again; a session that ended cleared it
        // already
        if self.same_stream() {
            match self.ask(Change::Restore) {
                Ok(a) => tracing::info!("bit rate test: the stream's own settings are back ({} kbps)", a.kbps),
                Err(e) => tracing::warn!("bit rate test: settings not put back by the session ({e:?})"),
            }
        }
        let setup = self.setup;
        let mut text = String::new();
        self.update(|s| {
            s.left = 0;
            s.step_left_secs = 0;
            match end {
                Some(e) => {
                    s.phase = RateTestPhase::Stopped;
                    s.end = Some(e.key().into());
                }
                None => s.phase = RateTestPhase::Done,
            }
            s.text = table(s, Some(&setup));
            text = s.text.clone();
        });
        tracing::info!("bit rate test results:\n{text}");
    }
}

impl crate::service::Service {
    /// rate_test.plan
    pub fn rate_test_plan(&self) -> Result<RateTestPlan, &'static str> {
        current_plan(self.inner().rate_test()).map_err(Refused::code)
    }

    /// rate_test.start
    pub fn rate_test_start(
        &self,
        steps: Option<Vec<u32>>,
        step_secs: u32,
        long_secs: u32,
    ) -> Result<RateTestState, &'static str> {
        start(self.inner(), Request { steps, step_secs, long_secs }).map_err(Refused::code)
    }

    /// rate_test.stop: the test ends, the stream's settings come back
    pub fn rate_test_stop(&self) {
        self.inner().rate_test().stop();
    }

    /// The test running or the last one's results
    pub fn rate_test_status(&self) -> Option<RateTestState> {
        self.inner().rate_test().state()
    }

    /// A test runs
    pub fn rate_test_running(&self) -> bool {
        self.inner().rate_test().running()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config(sample_rate: u32, mtu: u16) -> EncoderConfig {
        EncoderConfig {
            sample_rate,
            channels: 2,
            quality: Quality::High,
            mtu,
            bits_per_sample: 24,
            abr: true,
            peer: Default::default(),
        }
    }

    #[test]
    fn lhdcv5_steps_sit_on_both_sides_of_the_packet_boundaries() {
        let c = config(96000, 665);
        let p = plan(CodecKind::LhdcV5, &c).unwrap();
        assert_eq!(p.unit, RateUnit::Kbps);
        assert!(!p.fixed);
        assert!(p.steps.len() <= MAX_STEPS && p.steps.windows(2).all(|w| w[0] < w[1]), "{:?}", p.steps);
        assert!(p.steps.contains(&400) && p.steps.contains(&p.max));
        let frames = |k| codec::lhdcv5::set_kbps_frames_per_packet(&c, k);
        // Each boundary: one step with more frames per packet, the next with
        // fewer
        let pairs: Vec<_> = p.steps.windows(2).filter(|w| w[1] == w[0] + 1).collect();
        assert!(!pairs.is_empty(), "{:?}", p.steps);
        for w in pairs {
            assert!(frames(w[0]) > frames(w[1]), "{w:?}");
        }
        // The highest boundary: 2 frames below it, 1 above
        let top = p.steps.windows(2).rfind(|w| w[1] == w[0] + 1).unwrap();
        assert_eq!((frames(top[0]), frames(top[1])), (2, 1));
    }

    #[test]
    fn sbc_steps_are_bitpools_around_the_frame_count_changes() {
        let mut c = config(48000, 895);
        c.peer.sbc_min_bitpool = 2;
        c.peer.sbc_max_bitpool = 53;
        let p = plan(CodecKind::Sbc, &c).unwrap();
        assert_eq!(p.unit, RateUnit::Bitpool);
        assert_eq!((p.min, p.max), (2, 53));
        assert_eq!(p.steps.last(), Some(&53));
        for w in p.steps.windows(2).filter(|w| w[1] == w[0] + 1) {
            assert!(
                sbc_frames_per_packet(CodecKind::Sbc, &c, w[0] as u8)
                    > sbc_frames_per_packet(CodecKind::Sbc, &c, w[1] as u8)
            );
        }
        // Out of the configured range: refused
        assert!(steps_of(CodecKind::Sbc, &c, &[54]).is_none());
        assert_eq!(steps_of(CodecKind::Sbc, &c, &[40]), Some(vec![(40, Step::Bitpool(40))]));
    }

    #[test]
    fn ldac_steps_its_quality_modes_only() {
        let c = config(96000, 679);
        let p = plan(CodecKind::Ldac, &c).unwrap();
        assert!(p.fixed);
        assert_eq!(p.steps, vec![330, 660, 990]);
        assert_eq!(
            steps_of(CodecKind::Ldac, &c, &[990, 330]),
            Some(vec![(990, Step::Quality(Quality::High)), (330, Step::Quality(Quality::Mobile))])
        );
        assert!(steps_of(CodecKind::Ldac, &c, &[500]).is_none());
    }

    #[test]
    fn rates_stay_within_what_the_encoder_takes() {
        // AAC: the configuration's maximum caps it
        let mut c = config(48000, 895);
        c.peer.aac_max_bitrate = 256_000;
        let p = plan(CodecKind::Aac, &c).unwrap();
        assert_eq!(p.max, 256);
        assert_eq!(p.steps, vec![128, 192, 256]);
        // Opus 05: its configured maximum
        let mut c = config(48000, 895);
        c.peer.opus_max_bitrate = 192_000;
        let p = plan(CodecKind::Opus05, &c).unwrap();
        assert_eq!(p.max, 192);
        assert!(p.steps.iter().all(|&k| k <= 192));
        assert!(steps_of(CodecKind::Opus05, &c, &[320]).is_none());
        assert!(steps_of(CodecKind::Opus05, &c, &[]).is_none());
    }

    #[test]
    fn codecs_with_nothing_to_step_have_no_plan() {
        let c = config(48000, 895);
        for kind in [
            CodecKind::Aptx,
            CodecKind::AptxHd,
            CodecKind::AptxLl,
            CodecKind::FastStream,
            CodecKind::AptxAdaptive,
            CodecKind::Ssc,
        ] {
            assert!(plan(kind, &c).is_none(), "{kind}");
        }
    }

    #[test]
    fn boundaries_keep_the_highest() {
        // A change every 10 values: 9|10, 19|20, ..., the top three pairs
        let s = boundary_steps(0..=100, |v| 10 - v / 10);
        assert_eq!(s, vec![99, 100, 89, 90, 79, 80]);
        assert_eq!(tidy(s), vec![79, 80, 89, 90, 99, 100]);
        assert!(boundary_steps(5..=5, |_| 1).is_empty());
        assert_eq!(tidy((0..40).collect()).len(), MAX_STEPS);
    }

    #[test]
    fn counts_split_startup_from_steady() {
        let mut row = RateTestRow::default();
        let start = Counts { packets: 100, bytes: 10_000, queue: 1, controller: 0, errors: 0 };
        let settled = Counts { packets: 600, bytes: 60_000, queue: 6, controller: 2, errors: 0 };
        let now = Counts { packets: 2100, bytes: 210_000, queue: 6, controller: 3, errors: 1 };
        fill(&mut row, start, Some(settled), now, 20.0);
        assert_eq!(row.startup, RateDrops { queue: 5, controller: 2, errors: 0 });
        assert_eq!(row.steady, RateDrops { queue: 0, controller: 1, errors: 1 });
        // 1500 packets, 150 000 bytes in 15 s
        assert_eq!(row.packets_per_sec, 100.0);
        assert_eq!(row.sent_kbps, 80);
        // Still in the startup: everything counts there
        fill(&mut row, start, None, settled, 3.0);
        assert_eq!(row.startup.total(), 7);
        assert_eq!(row.steady.total(), 0);
    }

    #[test]
    fn the_best_have_the_fewest_drops_then_the_highest_rate() {
        let row = |value, steady, startup, complete| RateTestRow {
            value,
            kbps: value,
            complete,
            steady: RateDrops { queue: steady, ..Default::default() },
            startup: RateDrops { controller: startup, ..Default::default() },
            ..Default::default()
        };
        let rows = vec![
            row(400, 0, 4, true),
            row(500, 0, 4, true),
            row(530, 0, 20, true),
            row(540, 3, 0, true),
            row(900, 0, 0, false),
        ];
        assert_eq!(best(&rows, 2), vec![500, 400]);
        assert_eq!(best(&rows, 4), vec![500, 400, 530, 540]);
        assert!(best(&[], 2).is_empty());
    }

    #[test]
    fn the_table_names_each_step_and_the_end() {
        let state = RateTestState {
            codec: "LHDC V5".into(),
            unit: RateUnit::Kbps,
            phase: RateTestPhase::Stopped,
            end: Some(End::Stream.key().into()),
            rows: vec![RateTestRow {
                value: 530,
                kbps: 530,
                frames_per_packet: Some(2),
                seconds: 20,
                packets_per_sec: 100.0,
                sent_kbps: 545,
                startup: RateDrops { queue: 20, controller: 0, errors: 0 },
                complete: true,
                ..Default::default()
            }],
            ..Default::default()
        };
        let t = table(&state, None);
        assert!(t.contains("| 530 kbps | 20 s | 530 | 2 | 100.0 | 545 | 20/0/0 | 0/0/0 |"), "{t}");
        assert!(t.contains("Ended early: the stream ended."), "{t}");
    }

    #[test]
    fn the_test_rate_is_a_layer_over_the_saved_overrides() {
        let saved = codec::dev::DevOverrides { opus_bitrate_kbps: 128, ..Default::default() };
        codec::dev::set_overrides(saved);
        let shared = Shared::default();
        let session = shared.session_started();
        codec::dev::set_test_kbps(Some((CodecKind::LhdcV5, 530)));
        let o = codec::dev::overrides();
        assert_eq!((o.lhdcv5_bitrate_kbps, o.opus_bitrate_kbps), (530, 128));
        // The session ends: the saved ones alone again
        shared.session_ended(session);
        assert_eq!(codec::dev::overrides(), saved);
        codec::dev::set_overrides(Default::default());
    }
}

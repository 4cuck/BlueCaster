//! More headphones (developer mode): Windows audio on further headphones at
//! the same time as on the stream's own, over A2DP.
//!
//! The stream's session runs as before. While it streams, each further
//! headphone the user added ([`MultiOut::add`]) gets a thread of its own
//! here: it connects the headphone beside the stream
//! ([`bt_host::BtHost::output_connect`]), lets it negotiate its own codec
//! ([`crate::stream::extra_codec`]: Auto from what it lists), and runs an
//! encode thread ([`Pipeline`]) with its own send queue, ABR and stale-audio
//! drops. All of them are fed from the stream's capture ([`tap_audio`]),
//! converted to float and to the headphone's rate where it differs.
//!
//! Alignment: every headphone plays a packet some time after it arrives
//! (the delay it reports, AVDTP Delay Reporting). Those that play sooner get
//! the audio later ([`added_delays`]), so all play together as far as the
//! reports are right; a developer offset per headphone corrects one that is
//! not. The stream's own headphones are delayed too when a further one
//! plays later than they do: the stream then has one pause of that length.
//!
//! One radio carries every stream, so Auto keeps a further headphone's
//! codec modest ([`auto_codec`], [`Budget`]): the stream's codec where it is
//! a modest one (the same codec also plays with about the same delay), else
//! AAC, aptX Adaptive under ABR, aptX or SBC, each at a moderate bit rate;
//! never aptX HD, LDAC or another high-rate codec. One that keeps dropping
//! packets ([`DropWatch`]) steps down once to [`Budget::Low`] (a new
//! connection). A codec chosen for a headphone ([`MultiOut::set_codec`]) is
//! used as it is. Each stream's queue still fills when the radio cannot keep
//! up, and its ABR (where the codec has one) and its stale-audio drops act on
//! it as with a single stream. docs/advanced.md states the limit.
//!
//! A TWS pair ([`MultiOut::add`] with `tws`): the stream's own headphones
//! and one added play as one pair, the stream's on the left and the other
//! on the right ([`Pair`]: swapped, both mono, a shift between the two to a
//! tenth of a millisecond). The one added takes the stream's codec where
//! it lists it, and the stream's processing: the whole capture (every
//! channel, as the stream's encoder gets it), the TWS matrix mixer with its
//! stereo width, EQ, crossfeed, Swap L/R and the mute key. Each one keeps
//! its own volume (AVRCP absolute volume; the one added's AVRCP is kept for
//! it, and its buttons act as the stream's headphones'), moved together
//! while [`Pair::linked`].
//!
//! Channels: each one, the stream's own headphones too, plays the sound in
//! stereo, its left or right channel alone, or both mixed
//! ([`MultiOut::set_pick`]): two speakers as a pair, each one side.
//!
//! None of this runs unless a headphone was added: the stream's capture then
//! goes to its encoder exactly as before.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use audio_capture::{Format, SampleFormat};
use bt_host::BtHost;
use bt_host::stats::LinkStats;
use codec::CodecKind;
use codec::caps::RemoteCaps;
use pipeline::channels::{Pick, PickHandle};
use pipeline::{BufferPreset, CaptureInput, InputFormat, Pipeline, PipelineConfig, SampleType};

use crate::stream::StreamRequest;

/// Further headphones beside the stream's at most
pub const MAX_OUTPUTS: usize = bt_host::outputs::MAX_OUTPUTS;
/// The developer offset of a headphone: -500 to 500 ms
pub const MAX_OFFSET_MS: i32 = 500;
/// The pause before a headphone that went away is looked for again
const RETRY: Duration = Duration::from_secs(5);
/// The pause before a headphone connects again for another codec (its
/// link going down first)
const RESTART_PAUSE: Duration = Duration::from_millis(1500);
/// Audio dropped and nothing sent this long: the connection is stuck
const STUCK: Duration = Duration::from_secs(3);
/// How often a headphone's figures are logged and its drops looked at
const WATCH_WINDOW: Duration = Duration::from_secs(5);

/// What Auto keeps a further headphone's stream to. Several streams share
/// one radio: classic Bluetooth carries roughly 1 to 1.4 Mbit/s in practice,
/// less with interference, and each link also needs its polls and
/// retransmissions. Three streams of 200 to 380 kbps leave room for that;
/// aptX HD (576 kbps) or LDAC (330 to 990) beside two others do not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Budget {
    /// AAC at 192 kbps, aptX Adaptive under ABR from its middle level (318
    /// to 364 kbps), aptX (352 / 384 kbps), SBC at bitpool 35 (229 / 249
    /// kbps)
    #[default]
    Modest,
    /// After sustained drops: AAC at 128 kbps or SBC at bitpool 29 (196 /
    /// 213 kbps)
    Low,
}

impl Budget {
    /// The codecs Auto takes, best first
    fn codecs(self) -> &'static [CodecKind] {
        match self {
            Budget::Modest => &[CodecKind::Aac, CodecKind::AptxAdaptive, CodecKind::Aptx, CodecKind::Sbc],
            Budget::Low => &[CodecKind::Aac, CodecKind::Sbc],
        }
    }

    /// AAC's bit rate at most (bps)
    pub(crate) fn aac_bitrate(self) -> u32 {
        match self {
            Budget::Modest => 192_000,
            Budget::Low => 128_000,
        }
    }

    /// SBC's bitpool (joint stereo; the sink's range still applies)
    pub(crate) fn sbc_bitpool(self) -> u8 {
        match self {
            Budget::Modest => 35,
            Budget::Low => 29,
        }
    }
}

/// How a further headphone's codec is picked ([`crate::stream::extra_codec`])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExtraPick {
    /// Chosen for it (None: Auto)
    pub choice: Option<CodecKind>,
    /// The stream's own codec
    pub primary: Option<CodecKind>,
    pub budget: Budget,
}

/// Auto's codec for a further headphone that lists `remote`: the stream's
/// (`primary`) where it is within the budget and listed, else the first of
/// the budget's codecs it lists. None when it lists none of them (every
/// sink lists SBC).
pub(crate) fn auto_codec(remote: &RemoteCaps, primary: Option<CodecKind>, budget: Budget) -> Option<CodecKind> {
    let usable = |k: CodecKind| k.available() && remote.has(k);
    let list = budget.codecs();
    primary.filter(|&p| list.contains(&p) && usable(p)).or_else(|| list.iter().copied().find(|&k| usable(k)))
}

/// A headphone that keeps dropping packets: [`DropWatch::BAD_WINDOWS`]
/// windows in a row (not the first one, which holds the start) each with at
/// least [`DropWatch::MIN_DROPS`] packets dropped and
/// [`DropWatch::PERCENT`] % of those sent or dropped
#[derive(Debug, Default)]
struct DropWatch {
    sent: u64,
    dropped: u64,
    windows: u32,
    bad: u32,
}

impl DropWatch {
    const BAD_WINDOWS: u32 = 3;
    const MIN_DROPS: u64 = 10;
    const PERCENT: u64 = 2;

    fn new(sent: u64, dropped: u64) -> DropWatch {
        DropWatch { sent, dropped, ..Default::default() }
    }

    /// The totals at the end of a window; true when it keeps dropping
    fn window(&mut self, sent: u64, dropped: u64) -> bool {
        let ds = sent.saturating_sub(self.sent);
        let dd = dropped.saturating_sub(self.dropped);
        (self.sent, self.dropped) = (sent, dropped);
        self.windows += 1;
        let bad = self.windows > 1 && dd >= Self::MIN_DROPS && dd * 100 >= (ds + dd) * Self::PERCENT;
        self.bad = if bad { self.bad + 1 } else { 0 };
        self.bad >= Self::BAD_WINDOWS
    }
}

/// What a further headphone is doing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputPhase {
    /// Waiting for the stream to start
    #[default]
    Waiting,
    Connecting,
    Playing,
    /// Not found, gone, or its codec could not be set up; tried again
    Missing,
}

impl OutputPhase {
    pub fn key(self) -> &'static str {
        match self {
            OutputPhase::Waiting => "waiting",
            OutputPhase::Connecting => "connecting",
            OutputPhase::Playing => "playing",
            OutputPhase::Missing => "missing",
        }
    }
}

/// A further headphone as the UI and the command line show it
#[derive(Debug, Clone, Default, PartialEq)]
pub struct OutputStatus {
    pub addr: [u8; 6],
    pub name: String,
    pub phase: OutputPhase,
    /// "SBC, 48 kHz" once it plays
    pub codec: Option<String>,
    pub bitrate_kbps: u32,
    /// The delay it reports, ms
    pub reported_ms: Option<u32>,
    /// The developer offset, ms
    pub offset_ms: i32,
    /// How much later it gets the audio than it would alone, ms
    pub added_ms: u32,
    /// The codec chosen for it (None: Auto)
    pub choice: Option<CodecKind>,
    /// The codecs it lists that can be used, once it connected
    pub codecs: Vec<CodecKind>,
    /// What it plays of the sound
    pub pick: Pick,
    /// It plays as a TWS pair with the stream's own headphones; the pair's
    /// settings
    pub tws: Option<Pair>,
    /// Its absolute volume (0..127) while its AVRCP is up (a TWS pair's)
    pub volume: Option<u8>,
    /// Its slot while connected
    pub slot: Option<usize>,
}

/// A TWS pair's settings: the stream's own headphones on the left and the
/// one added on the right, unless swapped
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pair {
    /// The stream's own on the right, the one added on the left
    pub swap: bool,
    /// Both play both channels mixed
    pub mono: bool,
    /// us, -100 to 100 ms; positive: the left one later (the sound moves
    /// to the right), as Developer > TWS's shift
    pub shift_us: i32,
    /// The two volumes move together: one changed (here, on the device or
    /// by Windows) sets the other
    pub linked: bool,
}

impl Default for Pair {
    fn default() -> Pair {
        Pair { swap: false, mono: false, shift_us: 0, linked: true }
    }
}

/// A pair's shift at most, either way (us)
pub const MAX_SHIFT_US: i32 = 100_000;

impl Pair {
    /// What the stream's own headphones and the one added play
    pub fn picks(self) -> (Pick, Pick) {
        match (self.mono, self.swap) {
            (true, _) => (Pick::Mono, Pick::Mono),
            (false, false) => (Pick::Left, Pick::Right),
            (false, true) => (Pick::Right, Pick::Left),
        }
    }

    /// The offset of the one added (us): later when it is the left one
    /// and the left is to be later
    pub fn offset_us(self) -> i32 {
        if self.swap { self.shift_us } else { -self.shift_us }
    }
}

/// What the stream's own headphones play of the sound, read by their
/// encode thread
static PRIMARY_PICK: std::sync::LazyLock<PickHandle> = std::sync::LazyLock::new(PickHandle::default);

/// The stream's own headphones' [`Pick`] for their encode thread
pub(crate) fn primary_pick() -> PickHandle {
    PRIMARY_PICK.clone()
}

struct Worker {
    addr: [u8; 6],
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Worker {
    fn halt(mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// What a running stream gives the workers
#[derive(Clone)]
struct Attached {
    host: Arc<BtHost>,
    req: StreamRequest,
    /// The stream's own codec
    codec: CodecKind,
    /// The capture's rate and channels (the encoders' input)
    rate: u32,
    channels: u32,
    /// The capture's own channels and their mask (a TWS pair's input)
    capture_channels: u32,
    mask: u32,
    /// Told when a headphone's state changes
    events: std::sync::mpsc::Sender<crate::service::ServiceEvent>,
}

#[derive(Default)]
struct State {
    /// Streams set up for further headphones also without one added (the
    /// command line adds them later)
    allowed: bool,
    /// Added, in order; offsets shared with the tap
    wanted: Vec<(Arc<Mutex<OutputStatus>>, Arc<AtomicI32>)>,
    attached: Option<Attached>,
    workers: Vec<Worker>,
}

/// The further headphones (service-wide: they stay added across streams)
#[derive(Clone, Default)]
pub struct MultiOut(Arc<Mutex<State>>);

impl MultiOut {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Adds a headphone; it connects at once if a stream runs. Err with
    /// the reason when [`MAX_OUTPUTS`] are added already.
    /// `tws`: as a TWS pair with the stream's own headphones (one pair at
    /// a time: Err "tws" while there is one).
    pub fn add(&self, addr: [u8; 6], name: String, tws: bool) -> Result<(), &'static str> {
        let mut s = self.lock();
        if s.wanted.iter().any(|(st, _)| st.lock().is_ok_and(|st| st.addr == addr)) {
            return Ok(());
        }
        if s.wanted.len() >= MAX_OUTPUTS {
            return Err("full");
        }
        if tws && s.wanted.iter().any(|(st, _)| st.lock().is_ok_and(|st| st.tws.is_some())) {
            return Err("tws");
        }
        let status =
            Arc::new(Mutex::new(OutputStatus { addr, name, tws: tws.then(Pair::default), ..Default::default() }));
        let offset = Arc::new(AtomicI32::new(0));
        tracing::info!(
            "more headphones: one added{} ({} of {MAX_OUTPUTS})",
            if tws { " as a TWS pair with the stream's headphones" } else { "" },
            s.wanted.len() + 1
        );
        s.wanted.push((status.clone(), offset.clone()));
        if tws {
            apply_pair(&status, &offset);
        }
        // Not the stream's own headphones: they play already
        if let Some(a) = s.attached.clone().filter(|a| a.req.device != addr) {
            let w = spawn(a, addr, status, offset);
            s.workers.push(w);
        }
        Ok(())
    }

    /// Removes a headphone; its connection closes
    pub fn remove(&self, addr: [u8; 6]) {
        let worker = {
            let mut s = self.lock();
            let pair_gone =
                s.wanted.iter().any(|(st, _)| st.lock().is_ok_and(|st| st.addr == addr && st.tws.is_some()));
            s.wanted.retain(|(st, _)| st.lock().map_or(true, |st| st.addr != addr));
            // None left, or the pair gone: the stream's headphones play in
            // stereo again
            if (s.wanted.is_empty() || pair_gone) && PRIMARY_PICK.get() != Pick::Stereo {
                tracing::info!("more headphones: the stream's headphones play stereo again");
                PRIMARY_PICK.set(Pick::Stereo);
            }
            s.workers.iter().position(|w| w.addr == addr).map(|i| s.workers.remove(i))
        };
        tracing::info!("more headphones: one removed");
        if let Some(w) = worker {
            w.halt();
        }
    }

    /// The developer offset of a headphone added, -500 to 500 ms
    pub fn set_offset(&self, addr: [u8; 6], ms: i32) -> bool {
        let ms = ms.clamp(-MAX_OFFSET_MS, MAX_OFFSET_MS);
        let s = self.lock();
        for (st, off) in &s.wanted {
            if let Ok(mut st) = st.lock()
                && st.addr == addr
            {
                if st.tws.is_some() {
                    // A pair's shift is its own (MultiOut::set_pair)
                    return false;
                }
                st.offset_ms = ms;
                off.store(ms * 1000, Ordering::Release);
                return true;
            }
        }
        false
    }

    /// The codec of a headphone added (None: Auto); its stream starts again
    /// with it
    pub fn set_codec(&self, addr: [u8; 6], choice: Option<CodecKind>) -> bool {
        let s = self.lock();
        for (st, _) in &s.wanted {
            if let Ok(mut st) = st.lock()
                && st.addr == addr
            {
                if st.choice != choice {
                    tracing::info!("more headphones: codec {}", choice.map_or("Auto", |k| k.name()));
                }
                st.choice = choice;
                return true;
            }
        }
        false
    }

    /// What a headphone plays of the sound: one added, or else the
    /// stream's own (any other address); followed from the next frames
    /// A TWS pair's two are set with [`MultiOut::set_pair`] instead.
    pub fn set_pick(&self, addr: [u8; 6], pick: Pick) {
        let s = self.lock();
        let paired = s.wanted.iter().any(|(st, _)| st.lock().is_ok_and(|st| st.tws.is_some()));
        for (st, _) in &s.wanted {
            if let Ok(mut st) = st.lock()
                && st.addr == addr
            {
                if st.tws.is_some() {
                    return;
                }
                if st.pick != pick {
                    tracing::info!("more headphones: a headphone plays {}", pick.key());
                }
                st.pick = pick;
                return;
            }
        }
        // Nothing added: the stream's headphones play alone, in stereo
        if paired || s.wanted.is_empty() {
            return;
        }
        if PRIMARY_PICK.get() != pick {
            tracing::info!("more headphones: the stream's headphones play {}", pick.key());
        }
        PRIMARY_PICK.set(pick);
    }

    /// The TWS pair's settings (each one left as it is where None); false
    /// without a pair
    pub fn set_pair(
        &self,
        swap: Option<bool>,
        mono: Option<bool>,
        shift_us: Option<i32>,
        linked: Option<bool>,
    ) -> bool {
        let s = self.lock();
        for (st, off) in &s.wanted {
            let changed = st.lock().ok().and_then(|mut st| {
                let before = st.tws?;
                let mut p = before;
                p.swap = swap.unwrap_or(p.swap);
                p.mono = mono.unwrap_or(p.mono);
                p.linked = linked.unwrap_or(p.linked);
                p.shift_us = shift_us.map_or(p.shift_us, |v| v.clamp(-MAX_SHIFT_US, MAX_SHIFT_US));
                st.tws = Some(p);
                Some(p != before)
            });
            match changed {
                Some(changed) => {
                    if changed {
                        apply_pair(st, off);
                    }
                    return true;
                }
                None => continue,
            }
        }
        false
    }

    /// A headphone's volume (0..127, AVRCP): one added with its AVRCP up
    /// (a TWS pair's); false otherwise. The stream's own: stream.set_volume.
    pub fn set_volume(&self, addr: [u8; 6], volume: u8) -> bool {
        let (host, slot) = {
            let s = self.lock();
            let Some(host) = s.attached.as_ref().map(|a| a.host.clone()) else { return false };
            let slot = s.wanted.iter().find_map(|(st, _)| st.lock().ok().filter(|st| st.addr == addr)?.slot);
            (host, slot)
        };
        let Some(slot) = slot else { return false };
        host.output_set_volume(slot, volume);
        true
    }

    /// A TWS pair is added
    pub fn has_pair(&self) -> bool {
        self.lock().wanted.iter().any(|(st, _)| st.lock().is_ok_and(|st| st.tws.is_some()))
    }

    /// What the stream's own headphones play of the sound
    pub fn primary_pick(&self) -> Pick {
        PRIMARY_PICK.get()
    }

    /// The headphones added, in order
    pub fn status(&self) -> Vec<OutputStatus> {
        self.lock().wanted.iter().filter_map(|(st, _)| st.lock().ok().map(|s| s.clone())).collect()
    }

    /// A headphone is added (not only allowed)
    pub(crate) fn has_outputs(&self) -> bool {
        !self.lock().wanted.is_empty()
    }

    /// Streams are set up for further headphones: one is added, or
    /// [`MultiOut::allow`] said so
    pub fn allowed(&self) -> bool {
        let s = self.lock();
        s.allowed || !s.wanted.is_empty()
    }

    /// Streams are set up for further headphones from now on, also before
    /// one is added (the command line's --also-at)
    pub fn allow(&self) {
        self.lock().allowed = true;
    }

    /// A stream to `primary` started on `host`: the headphones added connect
    /// beside it (not `primary` itself) until the guard is dropped
    pub(crate) fn attach(
        &self,
        host: Arc<BtHost>,
        req: &StreamRequest,
        codec: CodecKind,
        format: Format,
        mask: u32,
        events: std::sync::mpsc::Sender<crate::service::ServiceEvent>,
    ) -> AttachGuard {
        let channels = u32::from(format.channels).min(2);
        let attached = Attached {
            host: host.clone(),
            req: req.clone(),
            codec,
            rate: format.sample_rate,
            channels,
            capture_channels: u32::from(format.channels).max(1),
            mask,
            events,
        };
        let mut s = self.lock();
        let primary = req.device;
        {
            let mut tap = tap();
            *tap = Some(Tap {
                primary: PrimaryLine::new(host.stats().clone()),
                outs: Vec::new(),
                next_log: Instant::now(),
            });
        }
        let pending: Vec<_> = s
            .wanted
            .iter()
            .filter_map(|(st, off)| {
                let addr = st.lock().ok()?.addr;
                (addr != primary).then(|| (addr, st.clone(), off.clone()))
            })
            .collect();
        if !pending.is_empty() {
            tracing::info!("more headphones: {} connecting beside the stream", pending.len());
        }
        for (addr, st, off) in pending {
            s.workers.push(spawn(attached.clone(), addr, st, off));
        }
        s.attached = Some(attached);
        AttachGuard(self.clone())
    }

    fn detach(&self) {
        let workers = {
            let mut s = self.lock();
            s.attached = None;
            std::mem::take(&mut s.workers)
        };
        for w in workers {
            w.halt();
        }
        let stopped = tap().take();
        drop(stopped);
        for (st, _) in &self.lock().wanted {
            if let Ok(mut st) = st.lock() {
                st.phase = OutputPhase::Waiting;
                st.codec = None;
                st.added_ms = 0;
            }
        }
    }
}

/// Ends the further headphones' streams when the stream ends
pub struct AttachGuard(MultiOut);

impl Drop for AttachGuard {
    fn drop(&mut self) {
        self.0.detach();
    }
}

/// A TWS pair's settings at work: what each one plays, the shift
fn apply_pair(status: &Mutex<OutputStatus>, offset: &AtomicI32) {
    let Ok(mut st) = status.lock() else { return };
    let Some(pair) = st.tws else { return };
    let (primary, added) = pair.picks();
    st.pick = added;
    PRIMARY_PICK.set(primary);
    offset.store(pair.offset_us(), Ordering::Release);
    st.offset_ms = pair.offset_us() / 1000;
    tracing::info!(
        "more headphones: TWS pair: the stream's headphones {}, the other {}, shift {} us",
        primary.key(),
        added.key(),
        pair.shift_us
    );
}

fn spawn(a: Attached, addr: [u8; 6], status: Arc<Mutex<OutputStatus>>, offset: Arc<AtomicI32>) -> Worker {
    let stop = Arc::new(AtomicBool::new(false));
    let thread = {
        let stop = stop.clone();
        std::thread::Builder::new()
            .name("more-headphones".into())
            .spawn(move || run(&a, addr, &status, &offset, &stop))
            .map_err(|e| tracing::error!("more headphones: the thread did not start: {e}"))
            .ok()
    };
    Worker { addr, stop, thread }
}

/// Changes a headphone's state; the UI is told when it changed
fn set_phase(a: &Attached, status: &Mutex<OutputStatus>, f: impl FnOnce(&mut OutputStatus)) {
    let changed = status.lock().is_ok_and(|mut s| {
        let before = s.clone();
        f(&mut s);
        *s != before
    });
    if changed {
        let _ = a.events.send(crate::service::ServiceEvent::Outputs);
    }
}

/// One further headphone: connect, set up, play until it goes away or is
/// removed, and again
fn run(a: &Attached, addr: [u8; 6], status: &Mutex<OutputStatus>, offset: &Arc<AtomicI32>, stop: &AtomicBool) {
    let stopped = || stop.load(Ordering::Acquire);
    let pause = |d: Duration| {
        let until = Instant::now() + d;
        while Instant::now() < until && !stopped() {
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    let mut failures = 0u32;
    // Auto's budget: lowered once for good when the headphone keeps
    // dropping, back to Modest only with another codec chosen
    let mut budget = (Budget::Modest, None);
    while !stopped() {
        set_phase(a, status, |s| s.phase = OutputPhase::Connecting);
        // A TWS pair's second: its AVRCP kept (volume, buttons)
        let control = status.lock().is_ok_and(|s| s.tws.is_some());
        let out = match a.host.output_connect(addr, control) {
            Ok(o) => o,
            Err(f) => {
                if failures == 0 {
                    tracing::warn!("more headphones: a headphone did not connect ({f:?}), trying again");
                }
                failures += 1;
                set_phase(a, status, |s| s.phase = OutputPhase::Missing);
                pause(RETRY);
                continue;
            }
        };
        let slot = out.slot;
        let played = play(a, out, status, offset, stop, &mut budget);
        a.host.output_close(slot);
        let restart = matches!(played, Ok(End::Restart));
        set_phase(a, status, |s| {
            s.phase = if restart { OutputPhase::Connecting } else { OutputPhase::Missing };
            s.codec = None;
            s.added_ms = 0;
            s.volume = None;
            s.slot = None;
        });
        match played {
            Ok(_) => failures = 0,
            Err(e) => {
                failures += 1;
                tracing::warn!("more headphones: output {}: {e}", slot + 1);
            }
        }
        if stopped() {
            break;
        }
        if restart {
            tracing::info!("more headphones: output {} connecting again for its codec", slot + 1);
            pause(RESTART_PAUSE);
        } else {
            tracing::info!("more headphones: output {} went away, looking for it again", slot + 1);
            pause(RETRY);
        }
    }
    if let Ok(mut s) = status.lock() {
        s.phase = OutputPhase::Waiting;
    }
}

/// The two volumes of a TWS pair as last seen
#[derive(Default)]
struct Seen {
    primary: Option<u8>,
    added: Option<u8>,
}

/// A TWS pair's volumes: the second's shown; while linked, one that changed
/// (here, on the device or by Windows) sets the other
fn follow_volumes(
    a: &Attached,
    slot: usize,
    status: &Mutex<OutputStatus>,
    link: &bt_host::outputs::OutputLink,
    seen: &mut Seen,
) {
    let added = link.volume.filter(|_| link.avrcp);
    let primary = a.host.remote_volume();
    let linked = status.lock().is_ok_and(|s| s.tws.is_some_and(|p| p.linked));
    set_phase(a, status, |s| s.volume = added);
    if linked && let (Some(p), Some(v)) = (primary, added) {
        if seen.added.is_some_and(|was| was != v) && v != p {
            tracing::info!("more headphones: TWS pair: the second's volume {v}, the stream's follows");
            a.host.request_volume(v);
        } else if seen.primary.is_some_and(|was| was != p) && v != p {
            tracing::info!("more headphones: TWS pair: the stream's volume {p}, the second follows");
            a.host.output_set_volume(slot, p);
        } else if seen.added.is_none() && v != p {
            // Just joined: the second takes the stream's
            a.host.output_set_volume(slot, p);
        }
    }
    *seen = Seen { primary, added };
}

/// The codec a headphone is to play: a TWS pair's the stream's
/// (`primary`), else the one chosen (None: Auto)
fn wanted_codec(s: &OutputStatus, primary: CodecKind) -> Option<CodecKind> {
    if s.tws.is_some() { Some(primary) } else { s.choice }
}

/// How a connection ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// The headphones went away, or the worker stops
    Gone,
    /// Another codec: connect again at once
    Restart,
}

/// Sets up and plays one connection until it ends, the worker stops, or
/// its codec is to change (another one chosen, or Auto stepping down)
fn play(
    a: &Attached,
    out: bt_host::outputs::OutputStream,
    status: &Mutex<OutputStatus>,
    offset: &Arc<AtomicI32>,
    stop: &AtomicBool,
    budget: &mut (Budget, Option<CodecKind>),
) -> Result<End, String> {
    let slot = out.slot;
    let n = slot + 1;
    let codecs: Vec<CodecKind> = CodecKind::ALL
        .into_iter()
        .filter(|&k| k.available() && out.caps.has(k) && (a.req.developer_codecs || !k.developer_only()))
        .collect();
    let mut choice = None;
    set_phase(a, status, |s| {
        s.codecs = codecs.clone();
        choice = wanted_codec(s, a.codec);
    });
    if choice.is_some_and(|k| !codecs.contains(&k)) && status.lock().is_ok_and(|s| s.tws.is_some()) {
        tracing::warn!("more headphones: output {n} (TWS pair) does not list {}: Auto", a.codec.name());
    }
    if budget.1 != choice {
        *budget = (Budget::Modest, choice);
    }
    let pick = ExtraPick { choice, primary: Some(a.codec), budget: budget.0 };
    let (config, mut enc, auto_budget) =
        crate::stream::extra_codec(&a.host, &a.req, &out.caps, a.rate, a.channels, pick)?;
    let kind = config.kind;
    let mtu = a.host.output_configure(slot, &config).map_err(|e| format!("{} not configured: {e:?}", kind.name()))?;
    enc.mtu = mtu;
    let encoder = codec::create(kind, &enc).map_err(|e| format!("{} encoder: {e}", kind.name()))?;
    let bitrate = encoder.bitrate_kbps();
    if !a.host.output_start(slot) {
        return Err(format!("{} did not start", kind.name()));
    }
    let abr = encoder.abr_active() || encoder.queue_guard_active();
    // Stale audio dropped from its queue as from the stream's
    crate::stream::set_queue_max_wait(&out.stats, &enc.peer);
    let rate = enc.sample_rate;
    let channels = enc.channels;
    let picked = PickHandle::default();
    let mut pick_now = status.lock().map_or(Pick::Stereo, |s| s.pick);
    // A TWS pair plays as one device: the stream's EQ, crossfeed, Swap L/R
    // and mute for both (followed while it plays)
    let paired = status.lock().is_ok_and(|s| s.tws.is_some());
    // Silent at its own volume 0, as the stream's at theirs (issue #86)
    let zero = Arc::new(AtomicBool::new(false));
    let mute: Option<Box<dyn Fn() -> bool + Send>> = paired.then(|| {
        let zero = zero.clone();
        Box::new(move || zero.load(Ordering::Relaxed) || crate::mute_output::key_silenced())
            as Box<dyn Fn() -> bool + Send>
    });
    // A pair's second gets the whole capture and the stream's matrix
    let input_channels = if paired { a.capture_channels } else { channels };
    let mix = if paired { crate::matrix_mix::tws_for_stream(&crate::paths::config_dir()) } else { None };
    if paired {
        tracing::info!(
            "more headphones: output {n} (TWS pair): {input_channels} capture channel(s), matrix {}",
            if mix.is_some() { "on" } else { "off" }
        );
    }
    picked.set(pick_now);
    let (pipeline, input) = Pipeline::start(
        PipelineConfig {
            encoder,
            input: InputFormat { sample_rate: rate, channels: input_channels as u16, sample: SampleType::F32 },
            channels,
            mtu,
            abr,
            buffer: BufferPreset::Standard,
            hold: false,
            mute,
            media_eq: paired.then(crate::media_eq::handle),
            crossfeed: paired.then(crate::crossfeed::handle),
            swap: paired.then(crate::le_channels::handle),
            pick: Some(picked.clone()),
            mix,
            channel_mask: if paired { a.mask } else { 0 },
        },
        out.media,
        out.stats.clone(),
    );
    let codec = format!("{}, {} kHz", kind.name(), f64::from(rate) / 1000.0);
    tracing::info!(
        "more headphones: output {n} plays {codec}, {bitrate} kbps, {} capture -> {rate} Hz, ABR {abr}",
        if rate == a.rate { "same rate as the" } else { "resampled from the" }
    );
    tap_add(TapOut::new(slot, input, a.rate, rate, input_channels as usize, out.stats.clone(), offset.clone()));
    set_phase(a, status, |s| {
        s.slot = Some(slot);
        s.phase = OutputPhase::Playing;
        s.codec = Some(codec.clone());
        s.bitrate_kbps = bitrate;
    });
    let mut seen = Seen::default();
    // Packets made but none sent for a while: the connection is stuck (seen
    // after the stream's headphones' voice link): connect again
    let mut stuck = (out.stats.packets_sent.load(Ordering::Relaxed), out.stats.dropped(), Instant::now());
    let mut last_log = Instant::now();
    let mut watch = DropWatch::new(out.stats.packets_sent.load(Ordering::Relaxed), out.stats.dropped());
    let mut end = End::Gone;
    while !stop.load(Ordering::Acquire) {
        std::thread::sleep(Duration::from_millis(100));
        let link = a.host.output_link(slot);
        if !link.connected || !link.streaming {
            break;
        }
        zero.store(link.volume == Some(0), Ordering::Relaxed);
        let (sent, dropped) = (out.stats.packets_sent.load(Ordering::Relaxed), out.stats.dropped());
        if sent != stuck.0 || dropped == stuck.1 {
            stuck = (sent, dropped, Instant::now());
        } else if stuck.2.elapsed() >= STUCK {
            tracing::warn!("more headphones: output {n} sends nothing while its audio is dropped: connecting again");
            end = End::Restart;
            break;
        }
        if paired {
            follow_volumes(a, slot, status, &link, &mut seen);
        }
        if let Ok(p) = status.lock().map(|s| s.pick)
            && p != pick_now
        {
            pick_now = p;
            picked.set(p);
        }
        if status.lock().is_ok_and(|s| wanted_codec(&s, a.codec) != choice) {
            tracing::info!("more headphones: output {n}: another codec chosen");
            end = End::Restart;
            break;
        }
        let added = tap_added(slot);
        let live = out.stats.live_codec().map(|l| l.bitrate_kbps);
        set_phase(a, status, |s| {
            s.reported_ms = out.stats.sink_delay().map(|d| d.as_millis() as u32);
            s.added_ms = added;
            if let Some(k) = live {
                s.bitrate_kbps = k;
            }
        });
        if last_log.elapsed() >= WATCH_WINDOW {
            last_log = Instant::now();
            tracing::info!("more headphones: output {n}: {}", totals(&out.stats, added));
            let dropping = watch.window(out.stats.packets_sent.load(Ordering::Relaxed), out.stats.dropped());
            // Auto steps down once; a codec chosen stays
            if dropping && auto_budget == Some(Budget::Modest) {
                tracing::warn!(
                    "more headphones: output {n} keeps dropping packets, Auto steps down to a lower bit rate"
                );
                budget.0 = Budget::Low;
                end = End::Restart;
                break;
            }
        }
    }
    let added = tap_added(slot);
    tap_remove(slot);
    pipeline.stop();
    tracing::info!("more headphones: output {n} totals: codec {codec}, {}", totals(&out.stats, added));
    Ok(end)
}

fn totals(stats: &LinkStats, added: u32) -> String {
    format!(
        "{} packets sent, {} dropped, delay report {}, {added} ms added",
        stats.packets_sent.load(Ordering::Relaxed),
        stats.dropped(),
        stats.sink_delay().map_or("none".into(), |d| format!("{} ms", d.as_millis()))
    )
}

// ---------------------------------------------------------------------------
// Alignment
// ---------------------------------------------------------------------------

/// `us` of audio at `rate`, in frames
fn frames_in(rate: u32, us: u32) -> usize {
    (u64::from(rate) * u64::from(us) / 1_000_000) as usize
}

/// "12 ms", "12.3 ms"
fn ms_text(us: u32) -> String {
    if us.is_multiple_of(1000) { format!("{} ms", us / 1000) } else { format!("{:.1} ms", f64::from(us) / 1000.0) }
}

/// How much later each headphone gets the audio (us): the stream's
/// (`primary`, the delay it reports) and the further ones (`outs`: reported
/// delay, developer offset). One that reports nothing counts as 0. The
/// offset makes a headphone play that much later than the reports say;
/// the smallest addition is 0.
pub fn added_delays(primary: u32, outs: &[(u32, i32)]) -> (u32, Vec<u32>) {
    let latest = outs.iter().map(|&(r, _)| r).chain([primary]).max().unwrap_or(0) as i64;
    let raw: Vec<i64> = outs.iter().map(|&(r, off)| latest - r as i64 + off as i64).collect();
    let primary_raw = latest - primary as i64;
    let min = raw.iter().copied().chain([primary_raw]).min().unwrap_or(0);
    ((primary_raw - min) as u32, raw.iter().map(|&v| (v - min) as u32).collect())
}

/// A delay line of whole frames: holds `target` bytes, releases the rest.
/// A longer delay inserts silence where it changes (the output goes on), a
/// shorter one skips audio.
#[derive(Default)]
struct DelayLine {
    buf: VecDeque<u8>,
    target: usize,
}

impl DelayLine {
    fn set_target(&mut self, bytes: usize) {
        if bytes > self.target {
            self.buf.extend(std::iter::repeat_n(0u8, bytes - self.target));
        } else if bytes < self.target {
            let skip = (self.target - bytes).min(self.buf.len());
            self.buf.drain(..skip);
        }
        self.target = bytes;
    }

    /// Appends `data`; returns what is due now (empty while the delay fills)
    fn feed(&mut self, data: &[u8], out: &mut Vec<u8>) {
        self.buf.extend(data);
        out.clear();
        if self.buf.len() > self.target {
            let n = self.buf.len() - self.target;
            out.extend(self.buf.drain(..n));
        }
    }
}

/// The stream's own capture, delayed when a further headphone plays later
struct PrimaryLine {
    stats: Arc<LinkStats>,
    line: DelayLine,
    format: Option<Format>,
    /// us
    added_us: u32,
    scratch: Vec<u8>,
}

impl PrimaryLine {
    fn new(stats: Arc<LinkStats>) -> PrimaryLine {
        PrimaryLine { stats, line: DelayLine::default(), format: None, added_us: 0, scratch: Vec::new() }
    }
}

/// One further headphone's share of the capture: to float, its rate, its
/// delay, its encoder
struct TapOut {
    slot: usize,
    input: CaptureInput,
    channels: usize,
    from_rate: u32,
    to_rate: u32,
    /// Per channel, at 10 ms blocks, when the rates differ
    resamplers: Vec<dsp::resample::BlockResampler>,
    /// Float samples waiting for a whole block (interleaved)
    pending: Vec<f32>,
    line: DelayLine,
    stats: Arc<LinkStats>,
    /// The developer offset (us)
    offset: Arc<AtomicI32>,
    /// us
    added_us: u32,
    floats: Vec<f32>,
    bytes: Vec<u8>,
    due: Vec<u8>,
    /// One channel's block in and out of its resampler, and the block out
    /// interleaved again
    block_in: Vec<f32>,
    block_out: Vec<f32>,
    block_mixed: Vec<f32>,
}

impl TapOut {
    fn new(
        slot: usize,
        input: CaptureInput,
        from_rate: u32,
        to_rate: u32,
        channels: usize,
        stats: Arc<LinkStats>,
        offset: Arc<AtomicI32>,
    ) -> TapOut {
        let block = (from_rate / 100) as usize;
        let resamplers = if from_rate != to_rate && from_rate.is_multiple_of(100) && to_rate.is_multiple_of(100) {
            (0..channels).map(|_| dsp::resample::BlockResampler::new(from_rate, to_rate, block)).collect()
        } else {
            Vec::new()
        };
        if from_rate != to_rate && resamplers.is_empty() {
            tracing::warn!("more headphones: no resampler from {from_rate} to {to_rate} Hz");
        }
        TapOut {
            slot,
            input,
            channels,
            from_rate,
            to_rate,
            resamplers,
            pending: Vec::new(),
            line: DelayLine::default(),
            stats,
            offset,
            added_us: 0,
            floats: Vec::new(),
            bytes: Vec::new(),
            due: Vec::new(),
            block_in: Vec::new(),
            block_out: Vec::new(),
            block_mixed: Vec::new(),
        }
    }

    fn frame_bytes(&self) -> usize {
        self.channels * 4
    }

    fn set_added(&mut self, us: u32) {
        if us.abs_diff(self.added_us) >= 1000 || (us != self.added_us && us.is_multiple_of(1000)) {
            tracing::info!(
                "more headphones: output {} gets the audio {} later (was {})",
                self.slot + 1,
                ms_text(us),
                ms_text(self.added_us)
            );
        }
        self.added_us = us;
        self.line.set_target(frames_in(self.to_rate, us) * self.frame_bytes());
    }

    /// Captured audio (`format`), or `silence` frames of it
    fn feed(&mut self, data: &[u8], silence: usize, format: Format) {
        to_float(data, silence, format, self.channels, &mut self.floats);
        if self.resamplers.is_empty() {
            floats_to_bytes(&self.floats, &mut self.bytes);
        } else {
            self.pending.extend_from_slice(&self.floats);
            self.bytes.clear();
            let ch = self.channels;
            let block = (self.from_rate / 100) as usize;
            let out_len = self.resamplers[0].output_len();
            self.block_in.resize(block, 0.0);
            self.block_out.resize(out_len, 0.0);
            self.block_mixed.resize(out_len * ch, 0.0);
            while self.pending.len() >= block * ch {
                for (c, r) in self.resamplers.iter_mut().enumerate() {
                    for (i, v) in self.block_in.iter_mut().enumerate() {
                        *v = self.pending[i * ch + c];
                    }
                    r.process(&self.block_in, &mut self.block_out);
                    for (i, v) in self.block_out.iter().enumerate() {
                        self.block_mixed[i * ch + c] = *v;
                    }
                }
                self.pending.drain(..block * ch);
                for v in &self.block_mixed {
                    self.bytes.extend_from_slice(&v.to_le_bytes());
                }
            }
        }
        self.line.feed(&self.bytes, &mut self.due);
        if !self.due.is_empty() {
            self.input.push(&self.due);
        }
    }
}

/// `data` (or `silence` frames) of `format` as interleaved float with
/// `channels` channels: the first ones kept, mono doubled
fn to_float(data: &[u8], silence: usize, format: Format, channels: usize, out: &mut Vec<f32>) {
    out.clear();
    let in_ch = usize::from(format.channels).max(1);
    if silence > 0 {
        out.resize(silence * channels, 0.0);
        return;
    }
    let bps = format.sample_format.bytes_per_sample();
    for frame in data.chunks_exact(in_ch * bps) {
        for c in 0..channels {
            let s = &frame[c.min(in_ch - 1) * bps..][..bps];
            out.push(match format.sample_format {
                SampleFormat::F32 => f32::from_le_bytes([s[0], s[1], s[2], s[3]]),
                SampleFormat::I16 => f32::from(i16::from_le_bytes([s[0], s[1]])) / 32768.0,
                SampleFormat::I32 => i32::from_le_bytes([s[0], s[1], s[2], s[3]]) as f32 / 2_147_483_648.0,
            });
        }
    }
}

fn floats_to_bytes(f: &[f32], out: &mut Vec<u8>) {
    out.clear();
    for v in f {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

struct Tap {
    primary: PrimaryLine,
    outs: Vec<TapOut>,
    next_log: Instant,
}

impl Tap {
    /// Each one's added delay from the reports and offsets now
    fn align(&mut self) {
        let us = |s: &LinkStats| s.sink_delay().map_or(0, |d| d.as_micros() as u32);
        let reports: Vec<(u32, i32)> =
            self.outs.iter().map(|o| (us(&o.stats), o.offset.load(Ordering::Acquire))).collect();
        let (primary, outs) = added_delays(us(&self.primary.stats), &reports);
        for (o, d) in self.outs.iter_mut().zip(outs) {
            o.set_added(d);
        }
        if primary.abs_diff(self.primary.added_us) >= 1000
            || (primary != self.primary.added_us && primary.is_multiple_of(1000))
        {
            tracing::info!(
                "more headphones: the stream's headphones get the audio {} later (was {})",
                ms_text(primary),
                ms_text(self.primary.added_us)
            );
        }
        self.primary.added_us = primary;
        if let Some(f) = self.primary.format {
            self.primary.line.set_target(frames_in(f.sample_rate, primary) * f.bytes_per_frame());
        }
    }
}

static TAP: Mutex<Option<Tap>> = Mutex::new(None);

fn tap() -> MutexGuard<'static, Option<Tap>> {
    TAP.lock().unwrap_or_else(|e| e.into_inner())
}

fn tap_add(mut out: TapOut) {
    let mut t = tap();
    if let Some(t) = t.as_mut() {
        t.outs.retain(|o| o.slot != out.slot);
        // The delay it starts with: filled with silence, so it plays at once
        out.set_added(0);
        t.outs.push(out);
        t.align();
    }
}

fn tap_remove(slot: usize) {
    let removed = {
        let mut t = tap();
        let Some(t) = t.as_mut() else { return };
        let i = t.outs.iter().position(|o| o.slot == slot);
        let r = i.map(|i| t.outs.remove(i));
        t.align();
        r
    };
    drop(removed);
}

/// How much later a headphone gets the audio now (ms)
fn tap_added(slot: usize) -> u32 {
    tap().as_ref().and_then(|t| t.outs.iter().find(|o| o.slot == slot)).map_or(0, |o| o.added_us / 1000)
}

/// The stream's capture for its own encoder while further headphones are
/// added (`input`): delayed when one of them plays later. False when there
/// is nothing to do here (the caller pushes as always).
pub(crate) fn primary_audio(input: &mut CaptureInput, data: &[u8], silence: usize, format: Format) -> bool {
    let mut t = tap();
    let Some(t) = t.as_mut() else { return false };
    let p = &mut t.primary;
    if p.format != Some(format) {
        p.format = Some(format);
        p.line = DelayLine::default();
        p.line.set_target(frames_in(format.sample_rate, p.added_us) * format.bytes_per_frame());
    }
    if p.line.target == 0 && p.line.buf.is_empty() {
        return false;
    }
    if silence > 0 {
        p.scratch.clear();
        p.scratch.resize(silence * format.bytes_per_frame(), 0);
        let zeros = std::mem::take(&mut p.scratch);
        let mut due = Vec::new();
        p.line.feed(&zeros, &mut due);
        p.scratch = zeros;
        if !due.is_empty() {
            input.push(&due);
        }
    } else {
        let mut due = Vec::new();
        p.line.feed(data, &mut due);
        if !due.is_empty() {
            input.push(&due);
        }
    }
    true
}

/// The stream's capture: audio for the further headphones too
pub(crate) fn tap_audio(data: &[u8], silence: usize, format: Format) {
    let mut t = tap();
    let Some(t) = t.as_mut() else { return };
    if t.outs.is_empty() {
        return;
    }
    if t.next_log <= Instant::now() {
        // The reports change rarely: looked at every 200 ms
        t.next_log = Instant::now() + Duration::from_millis(200);
        t.align();
    }
    for o in &mut t.outs {
        o.feed(data, silence, format);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_headphones_that_play_sooner_get_the_audio_later() {
        // The stream's 150 ms, a further one 50 ms: that one 100 ms later
        assert_eq!(added_delays(150_000, &[(50_000, 0)]), (0, vec![100_000]));
        // A further one later than the stream's: the stream's delayed
        assert_eq!(added_delays(40_000, &[(200_000, 0), (100_000, 0)]), (160_000, vec![0, 100_000]));
        // No reports: nothing added
        assert_eq!(added_delays(0, &[(0, 0)]), (0, vec![0]));
        // An offset plays that one later...
        assert_eq!(added_delays(100_000, &[(100_000, 30_000)]), (0, vec![30_000]));
        // ...or sooner, the others then later, to a tenth of a millisecond
        assert_eq!(added_delays(100_000, &[(100_000, -300)]), (300, vec![0]));
    }

    #[test]
    fn a_tws_pair_plays_left_and_right_swapped_mono_and_shifted() {
        let m = MultiOut::default();
        let (one, two) = ([0, 0, 0, 0, 0, 1], [0, 0, 0, 0, 0, 2]);
        // Nothing added: the stream's headphones stay stereo
        m.set_pick([9; 6], Pick::Left);
        assert_eq!(m.primary_pick(), Pick::Stereo);
        m.add(one, "One".into(), true).unwrap();
        assert_eq!(m.add(two, "Two".into(), true), Err("tws"));
        assert_eq!((m.primary_pick(), m.status()[0].pick), (Pick::Left, Pick::Right));
        // Its channels are the pair's, not set one by one
        m.set_pick(one, Pick::Mono);
        m.set_pick([9; 6], Pick::Mono);
        assert_eq!((m.primary_pick(), m.status()[0].pick), (Pick::Left, Pick::Right));
        assert!(m.set_pair(Some(true), None, Some(2_500), None));
        assert_eq!((m.primary_pick(), m.status()[0].pick), (Pick::Right, Pick::Left));
        // Swapped: the one added is the left one, later
        let offset = |m: &MultiOut| m.lock().wanted[0].1.load(Ordering::Acquire);
        assert_eq!(offset(&m), 2_500);
        assert!(m.set_pair(Some(false), Some(true), Some(500_000), Some(false)));
        assert_eq!((m.primary_pick(), m.status()[0].pick), (Pick::Mono, Pick::Mono));
        assert_eq!(offset(&m), -MAX_SHIFT_US);
        // A shift is not an offset of its own
        assert!(!m.set_offset(one, 20));
        // Its codec is the stream's
        assert_eq!(wanted_codec(&m.status()[0], CodecKind::Aac), Some(CodecKind::Aac));
        m.add(two, "Two".into(), false).unwrap();
        m.remove(one);
        assert_eq!(m.primary_pick(), Pick::Stereo);
        assert!(!m.set_pair(Some(true), None, None, None));
        m.remove(two);
    }

    #[test]
    fn auto_takes_a_modest_codec_for_a_further_headphone() {
        let mut remote = RemoteCaps::default();
        remote.add_sbc(1);
        // LDAC and aptX HD listed: never taken by Auto here
        remote.add_vendor(2, &[0x2D, 0x01, 0, 0, 0xAA, 0x00, 0x3C, 0x07]);
        remote.add_vendor(3, &[0xD7, 0, 0, 0, 0x24, 0x00, 0x32, 0, 0, 0, 0]);
        assert_eq!(auto_codec(&remote, Some(CodecKind::Ldac), Budget::Modest), Some(CodecKind::Sbc));
        remote.add_vendor(4, &[0x4F, 0, 0, 0, 0x01, 0x00, 0x32]);
        let aptx = if CodecKind::Aptx.available() { CodecKind::Aptx } else { CodecKind::Sbc };
        assert_eq!(auto_codec(&remote, None, Budget::Modest), Some(aptx));
        // The stream's codec where it is a modest one, though aptX ranks higher
        assert_eq!(auto_codec(&remote, Some(CodecKind::Sbc), Budget::Modest), Some(CodecKind::Sbc));
        remote.add_aac(5);
        let aac = if CodecKind::Aac.available() { CodecKind::Aac } else { aptx };
        assert_eq!(auto_codec(&remote, Some(CodecKind::AptxHd), Budget::Modest), Some(aac));
        // A lower budget: no aptX
        let low = if CodecKind::Aac.available() { CodecKind::Aac } else { CodecKind::Sbc };
        assert_eq!(auto_codec(&remote, Some(CodecKind::Aptx), Budget::Low), Some(low));
        assert_eq!(auto_codec(&RemoteCaps::default(), None, Budget::Modest), None);
    }

    #[test]
    fn sustained_drops_step_down_after_three_windows() {
        let mut w = DropWatch::new(0, 0);
        // The first window holds the start: not counted
        assert!(!w.window(100, 50));
        // 20 of 120 dropped: bad; a clean window starts the count again
        assert!(!w.window(200, 70));
        assert!(!w.window(300, 70));
        assert!(!w.window(400, 90));
        assert!(!w.window(500, 110));
        assert!(w.window(600, 130));
        // Few drops, or under 2 %, do not count
        let mut w = DropWatch::new(0, 0);
        w.window(0, 0);
        for i in 1..=5 {
            assert!(!w.window(i * 1000, i * 9));
        }
        let mut w = DropWatch::new(0, 0);
        w.window(0, 0);
        for i in 1..=5 {
            assert!(!w.window(i * 1000, i * 15));
        }
    }

    #[test]
    fn a_delay_line_holds_its_target_and_changes_with_silence_or_a_skip() {
        let mut l = DelayLine::default();
        let mut out = Vec::new();
        l.set_target(4);
        l.feed(&[1, 2], &mut out);
        assert_eq!(out, [0, 0]);
        l.feed(&[3, 4], &mut out);
        assert_eq!(out, [0, 0]);
        l.feed(&[5, 6], &mut out);
        assert_eq!(out, [1, 2]);
        // Longer: silence where it changes, the audio goes on after it
        l.set_target(6);
        l.feed(&[7, 8], &mut out);
        assert_eq!(out, [3, 4]);
        l.feed(&[9, 10], &mut out);
        assert_eq!(out, [5, 6]);
        l.feed(&[11, 12], &mut out);
        assert_eq!(out, [0, 0]);
        // Shorter: skips the oldest (7 to 10)
        l.set_target(2);
        l.feed(&[13, 14], &mut out);
        assert_eq!(out, [11, 12]);
    }

    #[test]
    fn captured_audio_becomes_float_with_the_channels_asked_for() {
        let mut out = Vec::new();
        let f = Format { sample_rate: 48000, channels: 1, sample_format: SampleFormat::I16 };
        to_float(&i16::MIN.to_le_bytes(), 0, f, 2, &mut out);
        assert_eq!(out, [-1.0, -1.0]);
        let f = Format { sample_rate: 48000, channels: 4, sample_format: SampleFormat::F32 };
        let data: Vec<u8> = [0.5f32, -0.5, 0.1, 0.2].iter().flat_map(|v| v.to_le_bytes()).collect();
        to_float(&data, 0, f, 2, &mut out);
        assert_eq!(out, [0.5, -0.5]);
        to_float(&[], 3, f, 2, &mut out);
        assert_eq!(out, [0.0; 6]);
    }
}

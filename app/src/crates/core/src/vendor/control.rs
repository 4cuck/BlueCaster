//! Noise control, and each bud's battery, of earbuds whose maker's app sets
//! them over the earbuds' own RFCOMM control service. One session thread per
//! stream keeps that channel open for as long as the stream runs, as
//! [`super::apple`] does for AirPods over L2CAP.
//!
//! A vendor adds a [`Control`] to its [`super::Vendor`] entry: where its
//! channel is, and its [`Protocol`]. The protocol only turns bytes into
//! [`BudsStatus`] and listening modes into frames; this module owns the
//! thread, the channel and what reaches the rest of the app. A place may
//! also be a GATT service over Bluetooth LE ([`Place::Gatt`], see
//! [`super::gatt`]): the protocol gets its notifications as the channel's
//! data, each one whole.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bt_host::{BtHost, RfcommError, RfcommEvent};
use ipc::{BudsStatus, NoiseMode};

use super::channel::{Place, held, open_place, try_places};
use crate::service::ServiceEvent;

/// From the stream's start to the channel's open: the earbuds settle first
const OPEN_DELAY: Duration = Duration::from_secs(2);
/// Between tries to open the channel, after one, two, three and more failed
/// in a row (the maker's app may hold the service for a while): the last
/// one repeats for as long as the stream runs
const RETRY_GAPS: [Duration; 4] =
    [Duration::from_secs(3), Duration::from_secs(10), Duration::from_secs(30), Duration::from_secs(60)];
/// A channel open this long worked: the next try after it closes is the
/// first again
const STEADY: Duration = Duration::from_secs(60);
/// Opens that found no place to look at (the device's SDP records not
/// known yet) before a maker counts as not the earbuds'
const EMPTY_TRIES: u32 = 3;
/// From closing a channel where nothing of the protocol answers to opening
/// the next place, or the next maker's
const NEXT_PLACE_GAP: Duration = Duration::from_secs(1);
/// While a maker is probed: opens tried again after one that found the
/// place held, busy or silent (another app may hold the serial port for a
/// moment), and the wait before each, before the maker is given up
const PROBE_RETRIES: u32 = 3;
const PROBE_RETRY_GAP: Duration = Duration::from_secs(3);
/// A wait with nothing due
const IDLE: Duration = Duration::from_secs(3600);

/// How a vendor's earbuds are controlled ([`super::Vendor::control`])
pub struct Control {
    /// Where the control service is looked for, in order. May read the
    /// device's SDP records (it runs on the session's thread).
    pub places: fn(&BtHost, [u8; 6]) -> Vec<Place>,
    /// A fresh protocol state for one channel, given the places
    /// [`Control::places`] found (a model may be told by its service)
    pub protocol: fn(&[Place]) -> Box<dyn Protocol>,
}

/// What a protocol call asks of the session
#[derive(Default)]
pub struct Out {
    /// What the earbuds reported so far. `noise_modes` lists the modes
    /// offered (empty: no noise control); `noise` the mode in force.
    pub status: BudsStatus,
    frames: Vec<Vec<u8>>,
}

impl Out {
    /// Sends a frame, after the call returns, in the order of the calls
    pub fn send(&mut self, frame: Vec<u8>) {
        self.frames.push(frame);
    }

    /// The frames asked for so far, taken out (protocol tests)
    #[cfg(test)]
    pub(crate) fn take_sent(&mut self) -> Vec<Vec<u8>> {
        std::mem::take(&mut self.frames)
    }
}

/// A maker's control protocol, without I/O: the session calls it with what
/// comes in and sends what it asks for. Bytes may come in pieces of a frame
/// or several frames at once: the protocol buffers them itself.
pub trait Protocol: Send {
    /// For the log, as the vendor's name
    fn name(&self) -> &'static str;
    /// The channel opened at `place` (one of [`Control::places`]); called
    /// before [`Protocol::start`]
    fn opened(&mut self, _place: &Place) {}
    /// The adapter's own address, as the earbuds know this computer (some
    /// makers' multipoint setting names the host that stays); called before
    /// [`Protocol::start`] when the adapter has reported it
    fn local_address(&mut self, _addr: [u8; 6]) {}
    /// The channel is open: the first requests (identification, reads)
    fn start(&mut self, out: &mut Out);
    /// Bytes from the earbuds
    fn received(&mut self, data: &[u8], out: &mut Out);
    /// Asks for `mode`, one of `out.status.noise_modes`. Shows it in
    /// `out.status.noise` only once the earbuds confirm it (an answer or a
    /// read-back), or at once if they never answer writes.
    fn set_noise(&mut self, mode: NoiseMode, out: &mut Out);
    /// When [`Protocol::timer`] is due next (a resend, a read-back, an
    /// answer given up on); None: nothing due
    fn deadline(&self) -> Option<Instant> {
        None
    }
    /// Called at or after [`Protocol::deadline`]
    fn timer(&mut self, _now: Instant, _out: &mut Out) {}
    /// Chooses `preset`, an index into `out.status.eq.presets`; shown in
    /// `eq.preset` once the earbuds confirm it. Only called for a preset
    /// offered.
    fn set_eq_preset(&mut self, _preset: usize, _out: &mut Out) {}
    /// Sets the custom bands, one gain per band of `out.status.eq.bands`,
    /// within each band's range and on its step; shown in `eq.gains` (and
    /// `eq.preset` None) once the earbuds confirm them
    fn set_eq_gains(&mut self, _gains: &[i16], _out: &mut Out) {}
    /// Turns multipoint on or off; shown in `out.status.multipoint` once
    /// the earbuds confirm it. Only called while `multipoint` is Some.
    fn set_multipoint(&mut self, _on: bool, _out: &mut Out) {}
    /// Another app controls the earbuds over a channel of its own: bytes it
    /// sent them (`from_earbuds` false) or they sent it. Only watched:
    /// whatever is asked of `out.send` is dropped. Sets `out.status.noise`
    /// (and the batteries) from what the earbuds report, never from a
    /// request alone; frames it cannot place (another service, a protocol
    /// state it did not see) leave the status as it is.
    fn observe(&mut self, _data: &[u8], _from_earbuds: bool, _out: &mut Out) {}
    /// Nothing of this protocol answers on the channel (another service at
    /// that place, or no answer to what identifies the earbuds): the session
    /// closes the channel and tries the other places, each once; once none
    /// is left, the next maker whose earbuds these may be ([`Makers`])
    fn wrong_place(&self) -> bool {
        false
    }
    /// Called before [`Protocol::start`] when only this protocol's answer
    /// can tell whether the earbuds are its maker's ([`Pick::Probed`]): it
    /// sends its identification read alone and only a few times, and
    /// reports [`Protocol::wrong_place`] unless the answer is one only its
    /// maker's firmware gives. Nothing else goes out before that.
    fn probe(&mut self) {}
    /// The earbuds answered the identification as its maker's
    fn identified(&self) -> bool {
        false
    }
    /// Turns the earbuds' low latency mode on or off; shown in
    /// `out.status.low_latency` once the earbuds confirm it. Only called
    /// while `low_latency` is Some.
    fn set_low_latency(&mut self, _on: bool, _out: &mut Out) {}
}

/// The earbuds' state as another app's traffic with them shows it
/// ([`Protocol::observe`]), while that app controls them
pub struct Watcher {
    /// None: whose earbuds these are is not known, nothing is read
    protocol: Option<Box<dyn Protocol>>,
    out: Out,
}

impl Watcher {
    pub fn new(control: &'static Control, places: &[Place]) -> Watcher {
        Watcher { protocol: Some((control.protocol)(places)), out: Out::default() }
    }

    /// The watch of the maker `makers` tries now (`places` finds its
    /// places). While that maker is only probed and the earbuds have not
    /// answered its probe ([`Pick::Probed`]), the earbuds may be another
    /// maker's: the watch reads nothing (it still marks that another app
    /// controls them).
    pub fn of(makers: &Makers, places: impl FnOnce(&'static Control) -> Vec<Place>) -> Watcher {
        if makers.pick() == Pick::Probed {
            return Watcher { protocol: None, out: Out::default() };
        }
        let control = makers.control();
        Watcher::new(control, &places(control))
    }

    /// Bytes of the other app's channel; the status to show (nothing
    /// offered, the mode read only) once it learnt something
    pub fn feed(&mut self, data: &[u8], from_earbuds: bool) -> Option<BudsStatus> {
        let protocol = self.protocol.as_mut()?;
        protocol.observe(data, from_earbuds, &mut self.out);
        self.out.frames.clear();
        let mut status = self.out.status.clone();
        status.noise_modes.clear();
        status.read_only = status.noise.is_some() || status.multipoint.is_some() || status.eq.is_some();
        (status != BudsStatus::default()).then_some(status)
    }

    /// For the log; None: nothing is read
    pub fn name(&self) -> Option<&'static str> {
        self.protocol.as_ref().map(|p| p.name())
    }
}

/// A mode's shortcut key: `mode`, or Off while `mode` is in force already
/// (and the earbuds offer Off). None: `mode` is not offered.
pub fn toggled_noise_mode(modes: &[NoiseMode], now: Option<NoiseMode>, mode: NoiseMode) -> Option<NoiseMode> {
    if !modes.contains(&mode) {
        return None;
    }
    if now == Some(mode) && modes.contains(&NoiseMode::Off) { Some(NoiseMode::Off) } else { Some(mode) }
}

/// The Next mode key: the mode after `now` in `modes`, round; the first one
/// while `now` is unknown or not offered
pub fn next_noise_mode(modes: &[NoiseMode], now: Option<NoiseMode>) -> Option<NoiseMode> {
    let i = now.and_then(|n| modes.iter().position(|&m| m == n)).map_or(0, |i| i + 1);
    modes.get(i % modes.len().max(1)).copied()
}

/// What the service holds while a stream to earbuds with noise control
/// runs: AirPods' session or a [`Session`]
pub trait Earbuds: Send {
    /// Asks for a listening mode; false: not one the earbuds offer now
    fn set_noise(&self, mode: NoiseMode) -> bool;
    /// A mode's shortcut key: asks for `mode`, or for Off while `mode` is in
    /// force already. Returns the mode asked for; None: `mode` not offered now.
    fn toggle_noise(&self, mode: NoiseMode) -> Option<NoiseMode>;
    /// The Next mode key: asks for the mode after the one in force. Returns
    /// the mode asked for; None: no noise control now.
    fn cycle_noise(&self) -> Option<NoiseMode>;
    /// Chooses an equalizer preset; false: not one the earbuds offer now
    fn set_eq_preset(&self, _preset: usize) -> bool {
        false
    }
    /// Sets the custom equalizer bands; false: none offered, or not one
    /// gain per band
    fn set_eq_gains(&self, _gains: &[i16]) -> bool {
        false
    }
    /// Turns multipoint on or off; false: not offered now
    fn set_multipoint(&self, _on: bool) -> bool {
        false
    }
    /// Holds an RFCOMM channel to the earbuds, which another app's channel
    /// to the same service would clash with
    fn rfcomm(&self) -> bool {
        false
    }
    /// Turns low latency on or off over this channel; false: not offered
    /// now (the caller may then use a channel of its own)
    fn set_low_latency(&self, _on: bool) -> bool {
        false
    }
}

enum Msg {
    Channel(u32, RfcommEvent),
    Noise(NoiseMode),
    EqPreset(usize),
    EqGains(Vec<i16>),
    Multipoint(bool),
    Stop,
    LowLatency(bool),
}

/// The makers whose control a stream's earbuds may have, in the order
/// tried, and the one tried now; clones share which one that is. A maker
/// whose earbuds these are not (no service of theirs, or nothing of their
/// protocol answers at any of their places) hands over to the next, each
/// maker once per stream.
#[derive(Clone)]
pub struct Makers {
    /// (why tried, name for the log, control)
    list: Arc<[(Pick, &'static str, &'static Control)]>,
    at: Arc<AtomicUsize>,
    /// The maker tried now answered its probe: its earbuds for the stream
    found: Arc<AtomicBool>,
    /// Told the name of a maker whose probe the earbuds answered
    on_found: Option<Arc<dyn Fn(&'static str) + Send + Sync>>,
}

/// Why a maker's control is tried for the stream's earbuds
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Pick {
    /// Their Device ID or own service tells ([`super::Vendor::claim`])
    Claimed,
    /// Nothing tells, and only the answer to the maker's probe may
    /// ([`super::probe`]): tried after those claimed, before those Always
    /// names, with its probe only and briefly
    Probed,
    /// Only developer mode's Always says so
    Always,
    /// Nothing else tells: tried last, by the maker's LE advertisement only
    /// ([`super::probe::advertised`]); nothing opens without a match
    Advertised,
}

impl Makers {
    /// The makers (name for the log, control) in the order given, those
    /// [`Pick::Claimed`] first, then those [`Pick::Probed`]; None: no maker
    pub fn new(mut list: Vec<(Pick, &'static str, &'static Control)>) -> Option<Makers> {
        list.sort_by_key(|&(pick, ..)| pick);
        (!list.is_empty()).then(|| Makers {
            list: list.into(),
            at: Arc::new(AtomicUsize::new(0)),
            found: Arc::new(AtomicBool::new(false)),
            on_found: None,
        })
    }

    /// `f` is told the name of a maker whose probe the earbuds answered
    pub fn on_found(mut self, f: impl Fn(&'static str) + Send + Sync + 'static) -> Makers {
        self.on_found = Some(Arc::new(f));
        self
    }

    /// The makers' names in the order tried, for the log
    pub fn names(&self) -> Vec<&'static str> {
        self.list.iter().map(|&(_, name, _)| name).collect()
    }

    fn now(&self) -> (Pick, &'static str, &'static Control) {
        self.list[self.at.load(Ordering::Relaxed).min(self.list.len() - 1)]
    }

    /// The control of the maker tried now (or last)
    pub fn control(&self) -> &'static Control {
        self.now().2
    }

    /// The maker tried now, for the log
    pub fn name(&self) -> &'static str {
        self.now().1
    }

    /// Why the maker tried now is: [`Pick::Claimed`] once its probe was
    /// answered
    pub fn pick(&self) -> Pick {
        match self.now().0 {
            Pick::Probed if self.found.load(Ordering::Relaxed) => Pick::Claimed,
            pick => pick,
        }
    }

    /// The earbuds answered the probe of the maker tried now
    fn found(&self) {
        if !self.found.swap(true, Ordering::Relaxed)
            && let Some(f) = &self.on_found
        {
            f(self.name());
        }
    }

    /// Moves on to the next maker; false: none is left
    fn next(&self) -> bool {
        let at = self.at.load(Ordering::Relaxed);
        if at + 1 >= self.list.len() {
            return false;
        }
        self.found.store(false, Ordering::Relaxed);
        self.at.store(at + 1, Ordering::Relaxed);
        true
    }
}

/// The control channel's thread while a stream runs. Dropping it ends the
/// thread, which closes the channel.
pub struct Session {
    tx: Sender<Msg>,
    status: Arc<Mutex<Option<BudsStatus>>>,
    /// Disconnected once the thread ended (its channel closed)
    ended: Receiver<()>,
}

impl Session {
    /// Starts the thread for `device`, the device being streamed to, from
    /// the maker `makers` tries now. What it learns goes to `events` as
    /// [`ServiceEvent::Buds`].
    pub fn start(makers: Makers, host: Arc<BtHost>, device: [u8; 6], events: Sender<ServiceEvent>) -> Option<Session> {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(None));
        let thread_tx = tx.clone();
        let thread_status = status.clone();
        let (alive, ended) = mpsc::channel::<()>();
        let spawned = std::thread::Builder::new().name("earbuds-control".into()).spawn(move || {
            let _alive = alive;
            run(&makers, &host, device, &events, &rx, &thread_tx, &thread_status);
        });
        match spawned {
            Ok(_) => Some(Session { tx, status, ended }),
            Err(e) => {
                tracing::warn!("earbuds control: no thread ({e})");
                None
            }
        }
    }
}

impl Earbuds for Session {
    fn set_noise(&self, mode: NoiseMode) -> bool {
        let offered = self
            .status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .is_some_and(|s| s.noise_modes.contains(&mode));
        offered && self.tx.send(Msg::Noise(mode)).is_ok()
    }

    fn toggle_noise(&self, mode: NoiseMode) -> Option<NoiseMode> {
        let next = {
            let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            let s = status.as_ref()?;
            toggled_noise_mode(&s.noise_modes, s.noise, mode)?
        };
        self.tx.send(Msg::Noise(next)).ok()?;
        Some(next)
    }

    fn cycle_noise(&self) -> Option<NoiseMode> {
        let next = self.with_status(|s| next_noise_mode(&s.noise_modes, s.noise))?;
        self.tx.send(Msg::Noise(next)).ok()?;
        Some(next)
    }

    fn set_eq_preset(&self, preset: usize) -> bool {
        let offered = self.with_status(|s| s.eq.as_ref().is_some_and(|e| preset < e.presets.len()));
        offered && self.tx.send(Msg::EqPreset(preset)).is_ok()
    }

    fn set_eq_gains(&self, gains: &[i16]) -> bool {
        let Some(gains) = self.with_status(|s| s.eq.as_ref().and_then(|e| fit_gains(&e.bands, gains))) else {
            return false;
        };
        self.tx.send(Msg::EqGains(gains)).is_ok()
    }

    fn set_multipoint(&self, on: bool) -> bool {
        self.with_status(|s| s.multipoint.is_some()) && self.tx.send(Msg::Multipoint(on)).is_ok()
    }

    fn rfcomm(&self) -> bool {
        true
    }

    fn set_low_latency(&self, on: bool) -> bool {
        self.with_status(|s| s.low_latency.is_some()) && self.tx.send(Msg::LowLatency(on)).is_ok()
    }
}

impl Session {
    /// `f` of the status shown now; false/None while there is none
    fn with_status<T: Default>(&self, f: impl FnOnce(&BudsStatus) -> T) -> T {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(f).unwrap_or_default()
    }
}

/// `gains` within each band's range and on its step (tenths of a dB);
/// None: not one gain per band, or no bands
pub fn fit_gains(bands: &[ipc::EqBand], gains: &[i16]) -> Option<Vec<i16>> {
    if bands.is_empty() || bands.len() != gains.len() {
        return None;
    }
    Some(
        bands
            .iter()
            .zip(gains)
            .map(|(b, &g)| {
                let g = g.clamp(b.min, b.max.max(b.min));
                if b.step > 0 {
                    let steps = ((g - b.min) as f32 / b.step as f32).round() as i16;
                    (b.min + steps * b.step).min(b.max)
                } else {
                    g
                }
            })
            .collect(),
    )
}

/// How long dropping a session waits for its channel to close
const STOP_WAIT: Duration = Duration::from_secs(1);

impl Drop for Session {
    /// Ends the thread and waits (a moment at most) until its channel is
    /// closed: another app may open the same service right after
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Stop);
        let _ = self.ended.recv_timeout(STOP_WAIT);
    }
}

/// One maker's places during a stream: which are left to open, and how the
/// opens went. Each open tries the places left in order (an SDP query that
/// failed or was busy, or no answer, goes on to the next one); a place
/// someone else holds ends that open, and the next one starts at the first
/// place left again.
#[derive(Default)]
struct Tries {
    /// Per place: the device lists no such service, or nothing of the
    /// protocol answered there
    gone: Vec<bool>,
    /// The place open now, or opened last
    at: usize,
    /// Opens in a row that gave no channel, or one that closed soon
    failures: u32,
    /// Opens that found no place to look at
    empty: u32,
    /// The maker is tried by its probe only ([`Pick::Probed`]): one walk
    /// over the places, no waits for a channel that would not open
    probing: bool,
    /// While probing: opens tried again after one that gave no channel
    probe_retries: u32,
}

impl Tries {
    /// While probing, an open that gave no channel with `error`: the wait
    /// before trying again when the place was held, busy or silent, a few
    /// times only ([`PROBE_RETRIES`]); None: the maker is given up. Never
    /// the long waits of [`Tries::failed`].
    fn probe_retry(&mut self, error: Option<RfcommError>) -> Option<Duration> {
        let worth = matches!(error, Some(RfcommError::Busy | RfcommError::Refused(_) | RfcommError::NoAnswer));
        if !worth || self.probe_retries >= PROBE_RETRIES {
            return None;
        }
        self.probe_retries += 1;
        Some(PROBE_RETRY_GAP)
    }

    /// The maker's places were found: `count` of them
    fn found(&mut self, count: usize) {
        self.gone = vec![false; count];
        self.empty += u32::from(count == 0);
    }

    /// Whether an open passes over the place
    fn skip(&self, place: usize) -> bool {
        self.gone.get(place).copied().unwrap_or(false)
    }

    /// An open found no such service at these places
    fn missing(&mut self, places: &[usize]) {
        for &i in places {
            if let Some(g) = self.gone.get_mut(i) {
                *g = true;
            }
        }
    }

    fn opened(&mut self, at: usize) {
        self.at = at;
    }

    /// Nothing of the protocol answered at the place open: it is not tried
    /// again
    fn wrong_place(&mut self) {
        self.missing(&[self.at]);
    }

    /// No place is left (or none was ever found): the earbuds are not the
    /// maker's
    fn exhausted(&self) -> bool {
        if self.gone.is_empty() {
            self.empty >= if self.probing { 1 } else { EMPTY_TRIES }
        } else {
            self.gone.iter().all(|&g| g)
        }
    }

    /// An open failed, or its channel closed soon: the wait before the next
    fn failed(&mut self) -> Duration {
        self.failures += 1;
        retry_gap(self.failures)
    }

    /// A channel stayed open a while: the next failure is the first again
    fn steady(&mut self) {
        self.failures = 0;
    }

    /// Whether opens and closes go to the log: not while tries go on in
    /// vain ([`logged`])
    fn loud(&self) -> bool {
        self.failures == 0 || logged(self.failures)
    }
}

/// The wait after `failures` failed tries in a row ([`RETRY_GAPS`])
fn retry_gap(failures: u32) -> Duration {
    RETRY_GAPS[(failures.max(1) as usize - 1).min(RETRY_GAPS.len() - 1)]
}

/// Whether the `n`-th failure in a row goes to the log: the first, then
/// every tenth (with the last gap, one line about every ten minutes)
fn logged(n: u32) -> bool {
    n == 1 || n.is_multiple_of(10)
}

/// The places of the maker tried now, found once a stream: found again
/// while there are none (the device's SDP records may not have been known
/// at the last try)
fn places_now<'a>(places: &'a mut Vec<Place>, tries: &mut Tries, find: impl FnOnce() -> Vec<Place>) -> &'a [Place] {
    if places.is_empty() {
        *places = find();
        tries.found(places.len());
    }
    places
}

/// Why an open gave no channel, for the log
fn no_channel_text(error: Option<RfcommError>) -> String {
    match error {
        Some(e) if held(e) => format!("{e:?}, another device or app holds it"),
        Some(e) => format!("{e:?}"),
        None => "no control service found yet".into(),
    }
}

/// Sends what a protocol call asked for; false: a send failed
fn flush(host: &BtHost, id: u32, out: &mut Out) -> bool {
    std::mem::take(&mut out.frames).into_iter().all(|frame| super::channel::send(host, id, frame))
}

fn run(
    makers: &Makers,
    host: &Arc<BtHost>,
    device: [u8; 6],
    events: &Sender<ServiceEvent>,
    rx: &Receiver<Msg>,
    tx: &Sender<Msg>,
    shared: &Mutex<Option<BudsStatus>>,
) {
    // Waits before it opens: the earbuds settle once the stream started
    let mut next_open = Some(Instant::now() + OPEN_DELAY);
    let mut tries = Tries::default();
    let mut channel: Option<u32> = None;
    let mut opened_at = Instant::now();
    let mut protocol: Option<Box<dyn Protocol>> = None;
    let mut out = Out::default();
    let mut name = makers.name();
    let mut places: Vec<Place> = Vec::new();
    let mut sent: Option<BudsStatus> = None;
    let publish = |status: Option<BudsStatus>, sent: &mut Option<BudsStatus>| {
        // Nothing learnt yet: nothing shown
        let status = status.filter(|s| *s != BudsStatus::default());
        if *sent != status {
            *shared.lock().unwrap_or_else(|e| e.into_inner()) = status.clone();
            let _ = events.send(ServiceEvent::Buds(status.clone()));
            *sent = status;
        }
    };

    let reason = loop {
        let now = Instant::now();
        if makers.pick() == Pick::Probed && protocol.as_ref().is_some_and(|p| p.identified()) {
            tracing::info!("{name}: the earbuds answered its probe as theirs");
            makers.found();
            tries.probing = false;
        }
        let probing = makers.pick() == Pick::Probed;
        // Why the earbuds are not the maker tried now's
        let mut not_theirs: Option<&str> = None;
        if channel.is_none()
            && let Some(at) = next_open
            && now >= at
        {
            next_open = None;
            let control = makers.control();
            tries.probing = probing;
            let places = places_now(&mut places, &mut tries, || {
                if probing {
                    super::probe::places_of(makers.name(), host, device)
                } else {
                    (control.places)(host, device)
                }
            });
            let mut fresh = (control.protocol)(places);
            if probing {
                fresh.probe();
            }
            name = fresh.name();
            let sink = || -> bt_host::RfcommSink {
                let tx = tx.clone();
                Box::new(move |id, e| tx.send(Msg::Channel(id, e)).is_ok())
            };
            let tried = try_places(
                places,
                |i| tries.skip(i),
                true,
                |p| match p {
                    Place::Gatt(g) => super::gatt::open(host, device, g, sink()),
                    Place::GattAdvertised(a) => super::gatt::open_advertised(host, device, a, sink()),
                    _ => open_place(host, device, p, sink()),
                },
            );
            tries.missing(&tried.missing);
            match tried.opened {
                Some((at, id)) => {
                    tries.opened(at);
                    if tries.loud() {
                        tracing::info!("{name}: control channel open for noise control ({:?})", places[at]);
                    }
                    out = Out::default();
                    fresh.opened(&places[at]);
                    if let Some(a) = host.local_address().as_deref().and_then(bt_host::parse_addr) {
                        fresh.local_address(a);
                    }
                    fresh.start(&mut out);
                    opened_at = Instant::now();
                    if flush(host, id, &mut out) {
                        channel = Some(id);
                        protocol = Some(fresh);
                    } else {
                        if tries.loud() {
                            tracing::info!("{name}: control channel lost at once");
                        }
                        channel = Some(id);
                        next_open = lost(host, &mut channel, &mut protocol, &mut tries, opened_at, probing);
                    }
                }
                None if tries.exhausted() => {
                    not_theirs = Some(match (probing, places.is_empty()) {
                        (true, true) => "no serial port to probe",
                        (true, false) => "no answer of theirs to the probe",
                        (false, true) => "no place to look for the control service",
                        (false, false) => "no control service of theirs on the earbuds",
                    })
                }
                // Probed: a few short waits for a place held, busy or
                // silent for a moment, never the long ones
                None if probing => match tries.probe_retry(tried.error) {
                    Some(gap) => {
                        tracing::info!(
                            "{name}: no channel open for the probe ({}), trying again in {} s",
                            no_channel_text(tried.error),
                            gap.as_secs()
                        );
                        next_open = Some(Instant::now() + gap);
                    }
                    None => not_theirs = Some("no channel open for the probe"),
                },
                None => {
                    let gap = tries.failed();
                    let n = tries.failures;
                    let why = no_channel_text(tried.error);
                    if n == 1 {
                        tracing::info!("{name}: no control channel ({why}), the earbuds' mode stays as it is for now");
                    } else if logged(n) {
                        tracing::info!(
                            "{name}: still no control channel after {n} tries ({why}), trying again every {} s",
                            gap.as_secs()
                        );
                    }
                    next_open = Some(Instant::now() + gap);
                }
            }
        }
        if let (Some(id), Some(p)) = (channel, protocol.as_mut())
            && p.deadline().is_some_and(|d| d <= Instant::now())
        {
            p.timer(Instant::now(), &mut out);
            if flush(host, id, &mut out) {
                publish(Some(out.status.clone()), &mut sent);
            } else {
                tracing::info!("{name}: send failed, closing the control channel");
                publish(None, &mut sent);
                next_open = lost(host, &mut channel, &mut protocol, &mut tries, opened_at, probing);
            }
        }
        if let (Some(id), Some(p)) = (channel, protocol.as_ref())
            && p.wrong_place()
        {
            super::channel::close(host, id);
            channel = None;
            protocol = None;
            publish(None, &mut sent);
            tries.wrong_place();
            if tries.exhausted() {
                not_theirs = Some(if probing {
                    "no answer of theirs to the probe"
                } else {
                    "nothing of their protocol answers at any place"
                });
            } else {
                tracing::info!("{name}: nothing answers at this place, trying the next one");
                next_open = Some(Instant::now() + NEXT_PLACE_GAP);
            }
        }
        if let Some(why) = not_theirs {
            if !makers.next() {
                break why;
            }
            tracing::info!("{name}: {why}, trying {} instead", makers.name());
            name = makers.name();
            tries = Tries::default();
            places.clear();
            next_open = Some(Instant::now() + NEXT_PLACE_GAP);
        }

        let wake = [next_open.filter(|_| channel.is_none()), protocol.as_ref().and_then(|p| p.deadline())]
            .into_iter()
            .flatten()
            .min();
        let wait = wake.map_or(IDLE, |t| t.saturating_duration_since(Instant::now()));
        let msg = match rx.recv_timeout(wait) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break "the service let it go",
        };
        match msg {
            Msg::Stop => break "the stream ended, or another app took the earbuds over",
            Msg::Noise(_) | Msg::EqPreset(_) | Msg::EqGains(_) | Msg::Multipoint(_) | Msg::LowLatency(_) => {
                let (Some(id), Some(p)) = (channel, protocol.as_mut()) else {
                    tracing::info!("{name}: a setting not sent, no control channel");
                    continue;
                };
                match msg {
                    Msg::Noise(mode) => {
                        tracing::info!("{name}: asking for {mode:?}");
                        p.set_noise(mode, &mut out);
                    }
                    Msg::EqPreset(i) => {
                        tracing::info!("{name}: asking for equalizer preset {i}");
                        p.set_eq_preset(i, &mut out);
                    }
                    Msg::EqGains(gains) => {
                        tracing::info!("{name}: asking for custom equalizer bands ({} bands)", gains.len());
                        p.set_eq_gains(&gains, &mut out);
                    }
                    Msg::Multipoint(on) => {
                        tracing::info!("{name}: asking for multipoint {}", if on { "on" } else { "off" });
                        p.set_multipoint(on, &mut out);
                    }
                    Msg::LowLatency(on) => {
                        tracing::info!("{name}: asking for low latency {}", if on { "on" } else { "off" });
                        p.set_low_latency(on, &mut out);
                    }
                    _ => {}
                }
                if !flush(host, id, &mut out) {
                    tracing::info!("{name}: a setting not sent");
                }
                publish(Some(out.status.clone()), &mut sent);
            }
            Msg::Channel(id, RfcommEvent::Data(data)) if channel == Some(id) => {
                if let Some(p) = protocol.as_mut() {
                    p.received(&data, &mut out);
                    if !flush(host, id, &mut out) {
                        tracing::info!("{name}: send failed");
                    }
                    publish(Some(out.status.clone()), &mut sent);
                }
            }
            Msg::Channel(id, RfcommEvent::Closed(reason)) if channel == Some(id) => {
                if tries.loud() || opened_at.elapsed() >= STEADY {
                    tracing::info!("{name}: control channel closed ({reason:?})");
                }
                // Closed already: nothing to close
                channel = None;
                publish(None, &mut sent);
                next_open = lost(host, &mut channel, &mut protocol, &mut tries, opened_at, probing);
            }
            // Of a channel closed already
            Msg::Channel(..) => {}
        }
    };
    if let Some(id) = channel {
        super::channel::close(host, id);
    }
    publish(None, &mut sent);
    tracing::info!("{name}: noise control ended ({reason})");
}

/// A channel that closed or failed: closed if still open, and the time of
/// the next open, after the wait the failures so far give (a channel open
/// since `opened_at` a while counts as none). While `probing`, before the
/// earbuds answered the probe: that place is done, the next one follows.
fn lost(
    host: &BtHost,
    channel: &mut Option<u32>,
    protocol: &mut Option<Box<dyn Protocol>>,
    tries: &mut Tries,
    opened_at: Instant,
    probing: bool,
) -> Option<Instant> {
    if let Some(id) = channel.take() {
        super::channel::close(host, id);
    }
    *protocol = None;
    if probing {
        tries.wrong_place();
        return Some(Instant::now() + NEXT_PLACE_GAP);
    }
    if opened_at.elapsed() >= STEADY {
        tries.steady();
    }
    Some(Instant::now() + tries.failed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_mode_key_turns_its_mode_on_and_off() {
        use NoiseMode::{Adaptive, NoiseCancellation as Anc, Off, Transparency};
        let modes = [Off, Anc, Transparency];
        assert_eq!(toggled_noise_mode(&modes, Some(Off), Anc), Some(Anc));
        assert_eq!(toggled_noise_mode(&modes, Some(Anc), Anc), Some(Off));
        assert_eq!(toggled_noise_mode(&modes, Some(Anc), Transparency), Some(Transparency));
        assert_eq!(toggled_noise_mode(&modes, None, Transparency), Some(Transparency));
        assert_eq!(toggled_noise_mode(&modes, Some(Off), Adaptive), None);
        // No Off offered: the key keeps its mode
        assert_eq!(toggled_noise_mode(&[Anc, Transparency], Some(Anc), Anc), Some(Anc));
    }

    struct Silent;

    impl Protocol for Silent {
        fn name(&self) -> &'static str {
            "test"
        }
        fn start(&mut self, _: &mut Out) {}
        fn received(&mut self, _: &[u8], _: &mut Out) {}
        fn set_noise(&mut self, _: NoiseMode, _: &mut Out) {}
    }

    static A: Control = Control { places: |_, _| Vec::new(), protocol: |_| Box::new(Silent) };
    static B: Control = Control { places: |_, _| vec![Place::Channel(1)], protocol: |_| Box::new(Silent) };
    static C: Control = Control { places: |_, _| vec![Place::Channel(2)], protocol: |_| Box::new(Silent) };

    #[test]
    fn makers_their_earbuds_tell_come_before_those_only_always_names() {
        // In the order of VENDORS: an Always one first, then one by its
        // Device ID, another Always one
        let m = Makers::new(vec![(Pick::Always, "A", &A), (Pick::Claimed, "B", &B), (Pick::Always, "C", &C)]).unwrap();
        let shared = m.clone();
        assert_eq!(m.name(), "B");
        assert!(std::ptr::eq(m.control(), &B));
        // Each once, then none left: the last stays the one shown
        assert!(m.next());
        assert_eq!(shared.name(), "A");
        assert!(m.next());
        assert_eq!(m.name(), "C");
        assert!(!m.next());
        assert!(!m.next());
        assert!(std::ptr::eq(shared.control(), &C));
        assert!(Makers::new(Vec::new()).is_none());
    }

    #[test]
    fn probed_makers_come_after_claimed_ones_and_before_always() {
        let m = Makers::new(vec![
            (Pick::Always, "A", &A),
            (Pick::Probed, "P1", &B),
            (Pick::Claimed, "C", &C),
            (Pick::Probed, "P2", &B),
        ])
        .unwrap();
        assert_eq!(m.names(), ["C", "P1", "P2", "A"]);
        assert_eq!(m.pick(), Pick::Claimed);
        assert!(m.next());
        assert_eq!(m.pick(), Pick::Probed);
        // A maker found by its advertisement only: after every other
        let m =
            Makers::new(vec![(Pick::Advertised, "Q", &A), (Pick::Always, "A", &A), (Pick::Probed, "P", &B)]).unwrap();
        assert_eq!(m.names(), ["P", "A", "Q"]);
        // A probe that identified the earbuds keeps them: the last one is
        // not reached
        m.found();
        assert_eq!((m.name(), m.pick()), ("P", Pick::Claimed));
    }

    #[test]
    fn a_maker_whose_probe_is_answered_counts_as_claimed() {
        let told = Arc::new(Mutex::new(Vec::new()));
        let t = told.clone();
        let m = Makers::new(vec![(Pick::Probed, "P1", &B), (Pick::Probed, "P2", &C)])
            .unwrap()
            .on_found(move |name| t.lock().unwrap().push(name));
        let shared = m.clone();
        assert_eq!(m.pick(), Pick::Probed);
        assert!(m.next());
        m.found();
        m.found();
        // Told once; a session started again (another app gone) keeps it
        assert_eq!(*told.lock().unwrap(), ["P2"]);
        assert_eq!(shared.pick(), Pick::Claimed);
        assert_eq!(shared.name(), "P2");
    }

    #[test]
    fn a_probed_maker_walks_its_places_once() {
        // No place to look at: given up at once, not after three opens
        let mut t = Tries { probing: true, ..Tries::default() };
        t.found(0);
        assert!(t.exhausted());
        // Two places, both without an answer to the probe
        let mut t = Tries { probing: true, ..Tries::default() };
        t.found(2);
        t.opened(0);
        t.wrong_place();
        assert!(!t.exhausted());
        t.opened(1);
        t.wrong_place();
        assert!(t.exhausted());
    }

    #[test]
    fn a_probe_waits_a_little_for_a_place_held_busy_or_silent() {
        for error in [RfcommError::Busy, RfcommError::Refused(0x0D), RfcommError::NoAnswer] {
            let mut t = Tries { probing: true, ..Tries::default() };
            t.found(1);
            // A few short waits, then the maker is given up
            for _ in 0..PROBE_RETRIES {
                assert_eq!(t.probe_retry(Some(error)), Some(PROBE_RETRY_GAP), "{error:?}");
            }
            assert_eq!(t.probe_retry(Some(error)), None, "{error:?}");
            // Never the long schedule of a maker that is not probed
            assert_eq!(t.failures, 0);
            assert!(!t.exhausted());
        }
        // No link, or no place found at all: given up at once
        let mut t = Tries { probing: true, ..Tries::default() };
        assert_eq!(t.probe_retry(Some(RfcommError::NotConnected)), None);
        assert_eq!(t.probe_retry(None), None);
        // The next maker starts with its own waits
        let mut t = Tries { probing: true, probe_retries: PROBE_RETRIES, ..Tries::default() };
        assert_eq!(t.probe_retry(Some(RfcommError::Busy)), None);
        t = Tries::default();
        assert!(t.probe_retry(Some(RfcommError::Busy)).is_some());
    }

    /// A protocol whose watch shows Off for any bytes
    struct Reads;

    impl Protocol for Reads {
        fn name(&self) -> &'static str {
            "reads"
        }
        fn start(&mut self, _: &mut Out) {}
        fn received(&mut self, _: &[u8], _: &mut Out) {}
        fn set_noise(&mut self, _: NoiseMode, _: &mut Out) {}
        fn observe(&mut self, _: &[u8], _: bool, out: &mut Out) {
            out.status.noise = Some(NoiseMode::Off);
        }
    }

    static R: Control = Control { places: |_, _| Vec::new(), protocol: |_| Box::new(Reads) };

    #[test]
    fn another_apps_traffic_is_read_only_for_a_maker_the_earbuds_are_known_to_be() {
        let off = Some(BudsStatus { noise: Some(NoiseMode::Off), read_only: true, ..Default::default() });
        // Only probed, not answered: the earbuds may be another maker's
        let m = Makers::new(vec![(Pick::Probed, "P", &R)]).unwrap();
        let mut w = Watcher::of(&m, |_| unreachable!("no places asked for"));
        assert_eq!(w.name(), None);
        assert_eq!(w.feed(&[1, 2, 3], true), None);
        // Its probe answered: read
        m.found();
        let mut w = Watcher::of(&m, |_| Vec::new());
        assert_eq!(w.name(), Some("reads"));
        assert_eq!(w.feed(&[1, 2, 3], true), off);
        // Claimed, or Always: read
        for pick in [Pick::Claimed, Pick::Always] {
            let m = Makers::new(vec![(pick, "C", &R)]).unwrap();
            assert_eq!(Watcher::of(&m, |_| Vec::new()).feed(&[1], true), off, "{pick:?}");
        }
    }

    /// A probe of `control` at one place, answered with `answer` once its
    /// first frame went out: whether identified, whether given up, and the
    /// frames sent
    fn probed(control: &'static Control, answer: &[u8]) -> (bool, bool, Vec<Vec<u8>>) {
        let mut p = (control.protocol)(&[Place::Channel(11)]);
        p.probe();
        let mut out = Out::default();
        p.start(&mut out);
        let mut sent = out.take_sent();
        while sent.is_empty() {
            let t = p.deadline().unwrap();
            p.timer(t, &mut out);
            sent.extend(out.take_sent());
        }
        p.received(answer, &mut out);
        sent.extend(out.take_sent());
        (p.identified(), p.wrong_place(), sent)
    }

    fn firmware(text: &str) -> Vec<u8> {
        let mut p = vec![0xFF, 0x03, 0x00, (text.len() + 1) as u8, 0x00, 0x0A, 0x83, 0x09, 0x00];
        p.extend(text.as_bytes());
        p
    }

    #[test]
    fn soundpeats_and_earfun_each_get_their_turn_whichever_goes_first() {
        let soundpeats = &super::super::soundpeats::CONTROL;
        let earfun = &super::super::earfun::CONTROL;
        let read = vec![0xFF, 0x04, 0x00, 0x00, 0x00, 0x0A, 0x03, 0x09];
        for (first, second, answer) in [
            (("SoundPEATS", soundpeats), ("EarFun", earfun), firmware("TW600-3091_20250919_v0.4.1")),
            (("EarFun", earfun), ("SoundPEATS", soundpeats), firmware("S27_20260811_v0.2.5")),
        ] {
            let m = Makers::new(vec![(Pick::Probed, first.0, first.1), (Pick::Probed, second.0, second.1)]).unwrap();
            // The first gets the other's answer: its firmware read only,
            // then the next maker
            let (identified, given_up, sent) = probed(m.control(), &answer);
            assert!(!identified && given_up, "{}", first.0);
            assert_eq!(sent, std::slice::from_ref(&read), "{}", first.0);
            assert!(m.next());
            // The second takes it, and goes on with its own reads
            let (identified, given_up, sent) = probed(m.control(), &answer);
            assert!(identified && !given_up, "{}", second.0);
            assert_eq!(sent[0], read, "{}", second.0);
            assert_eq!(m.name(), second.0);
        }
    }

    #[test]
    fn places_where_nothing_answers_or_no_service_is_are_tried_no_more() {
        let mut t = Tries::default();
        t.found(3);
        // The second place lists no service, the first opens: nothing of the
        // protocol there
        t.missing(&[1]);
        t.opened(0);
        t.wrong_place();
        assert!(t.skip(0) && t.skip(1) && !t.skip(2));
        assert!(!t.exhausted());
        // The third opens; nothing there either: the maker's earbuds are not
        // these
        t.opened(2);
        t.wrong_place();
        assert!(t.exhausted());
        // A place with no service at all
        let mut t = Tries::default();
        t.found(1);
        t.missing(&[0]);
        assert!(t.exhausted());
    }

    #[test]
    fn failed_opens_wait_longer_and_longer_and_log_now_and_then() {
        let mut t = Tries::default();
        let gaps: Vec<u64> = (0..6).map(|_| t.failed().as_secs()).collect();
        assert_eq!(gaps, [3, 10, 30, 60, 60, 60]);
        // Never more than a minute, however long the stream runs
        assert_eq!(retry_gap(10_000), Duration::from_secs(60));
        // A channel that worked a while: from the start again
        t.steady();
        assert_eq!(t.failed(), Duration::from_secs(3));
        // The first failure and every tenth go to the log
        let logged_ones: Vec<u32> = (1..=30).filter(|&n| logged(n)).collect();
        assert_eq!(logged_ones, [1, 10, 20, 30]);
        let mut t = Tries::default();
        assert!(t.loud());
        t.failed();
        assert!(t.loud());
        t.failed();
        assert!(!t.loud());
    }

    #[test]
    fn places_are_found_again_while_there_are_none() {
        let mut places = Vec::new();
        let mut t = Tries::default();
        let mut finds = 0;
        // The SDP records not known yet: nothing found, nothing kept
        for _ in 0..2 {
            assert!(
                places_now(&mut places, &mut t, || {
                    finds += 1;
                    Vec::new()
                })
                .is_empty()
            );
        }
        assert!(!t.exhausted());
        assert_eq!(places_now(&mut places, &mut t, || vec![Place::Channel(4)]).len(), 1);
        // Found: kept for the stream
        places_now(&mut places, &mut t, || unreachable!());
        assert_eq!(finds, 2);
        assert!(!t.exhausted());
        // None found, try after try: the maker's earbuds are not these
        let mut places = Vec::new();
        let mut t = Tries::default();
        for _ in 0..EMPTY_TRIES {
            assert!(!t.exhausted());
            places_now(&mut places, &mut t, Vec::new);
        }
        assert!(t.exhausted());
    }

    #[test]
    fn next_mode_goes_round() {
        use NoiseMode::{NoiseCancellation as Anc, Off, Transparency};
        let modes = [Off, Anc, Transparency];
        assert_eq!(next_noise_mode(&modes, Some(Off)), Some(Anc));
        assert_eq!(next_noise_mode(&modes, Some(Transparency)), Some(Off));
        assert_eq!(next_noise_mode(&modes, None), Some(Off));
        assert_eq!(next_noise_mode(&[], Some(Off)), None);
    }
}

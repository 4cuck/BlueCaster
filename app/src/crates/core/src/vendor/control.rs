//! Noise control, and each bud's battery, of earbuds whose maker's app sets
//! them over the earbuds' own RFCOMM control service. One session thread per
//! stream keeps that channel open for as long as the stream runs, as
//! [`super::apple`] does for AirPods over L2CAP.
//!
//! A vendor adds a [`Control`] to its [`super::Vendor`] entry: where its
//! channel is, and its [`Protocol`]. The protocol only turns bytes into
//! [`BudsStatus`] and listening modes into frames; this module owns the
//! thread, the channel and what reaches the rest of the app.

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use bt_host::{BtHost, RfcommEvent};
use ipc::{BudsStatus, NoiseMode};

use super::channel::{Place, open_id};
use crate::service::ServiceEvent;

/// From the stream's start to the channel's open: the earbuds settle first
const OPEN_DELAY: Duration = Duration::from_secs(2);
/// Between tries to open the channel
const RETRY_GAP: Duration = Duration::from_secs(3);
const MAX_OPENS: u32 = 3;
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
    /// Another app controls the earbuds over a channel of its own: bytes it
    /// sent them (`from_earbuds` false) or they sent it. Only watched:
    /// whatever is asked of `out.send` is dropped. Sets `out.status.noise`
    /// (and the batteries) from what the earbuds report, never from a
    /// request alone; frames it cannot place (another service, a protocol
    /// state it did not see) leave the status as it is.
    fn observe(&mut self, _data: &[u8], _from_earbuds: bool, _out: &mut Out) {}
}

/// The earbuds' state as another app's traffic with them shows it
/// ([`Protocol::observe`]), while that app controls them
pub struct Watcher {
    protocol: Box<dyn Protocol>,
    out: Out,
}

impl Watcher {
    pub fn new(control: &'static Control, places: &[Place]) -> Watcher {
        Watcher { protocol: (control.protocol)(places), out: Out::default() }
    }

    /// Bytes of the other app's channel; the status to show (nothing
    /// offered, the mode read only) once it learnt something
    pub fn feed(&mut self, data: &[u8], from_earbuds: bool) -> Option<BudsStatus> {
        self.protocol.observe(data, from_earbuds, &mut self.out);
        self.out.frames.clear();
        let mut status = self.out.status.clone();
        status.noise_modes.clear();
        status.noise_read_only = status.noise.is_some();
        (status != BudsStatus::default()).then_some(status)
    }

    /// For the log
    pub fn name(&self) -> &'static str {
        self.protocol.name()
    }
}

/// The mode after `now` in `modes`, round; the first one while `now` is
/// unknown or not offered
pub fn next_noise_mode(modes: &[NoiseMode], now: Option<NoiseMode>) -> Option<NoiseMode> {
    let i = now.and_then(|n| modes.iter().position(|&m| m == n)).map_or(0, |i| i + 1);
    modes.get(i % modes.len().max(1)).copied()
}

/// What the service holds while a stream to earbuds with noise control
/// runs: AirPods' session or a [`Session`]
pub trait Earbuds: Send {
    /// Asks for a listening mode; false: not one the earbuds offer now
    fn set_noise(&self, mode: NoiseMode) -> bool;
    /// Asks for the listening mode after the one in force (a shortcut key);
    /// None: no noise control now
    fn cycle_noise(&self) -> Option<NoiseMode>;
    /// Holds an RFCOMM channel to the earbuds, which another app's channel
    /// to the same service would clash with
    fn rfcomm(&self) -> bool {
        false
    }
}

enum Msg {
    Channel(u32, RfcommEvent),
    Noise(NoiseMode),
    Stop,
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
    /// Starts the thread for `device`, the device being streamed to. What
    /// it learns goes to `events` as [`ServiceEvent::Buds`].
    pub fn start(
        control: &'static Control,
        host: Arc<BtHost>,
        device: [u8; 6],
        events: Sender<ServiceEvent>,
    ) -> Option<Session> {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(None));
        let thread_tx = tx.clone();
        let thread_status = status.clone();
        let (alive, ended) = mpsc::channel::<()>();
        let spawned = std::thread::Builder::new().name("earbuds-control".into()).spawn(move || {
            let _alive = alive;
            run(control, &host, device, &events, &rx, &thread_tx, &thread_status);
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

    fn cycle_noise(&self) -> Option<NoiseMode> {
        let next = {
            let status = self.status.lock().unwrap_or_else(|e| e.into_inner());
            let s = status.as_ref()?;
            next_noise_mode(&s.noise_modes, s.noise)?
        };
        self.tx.send(Msg::Noise(next)).ok()?;
        Some(next)
    }

    fn rfcomm(&self) -> bool {
        true
    }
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

/// Sends what a protocol call asked for; false: a send failed
fn flush(host: &BtHost, id: u32, out: &mut Out) -> bool {
    std::mem::take(&mut out.frames).into_iter().all(|frame| host.rfcomm_send(id, frame).wait().is_ok())
}

fn run(
    control: &'static Control,
    host: &BtHost,
    device: [u8; 6],
    events: &Sender<ServiceEvent>,
    rx: &Receiver<Msg>,
    tx: &Sender<Msg>,
    shared: &Mutex<Option<BudsStatus>>,
) {
    // Waits before it opens: the earbuds settle once the stream started
    let mut next_open = Some(Instant::now() + OPEN_DELAY);
    let mut opens = 0u32;
    let mut channel: Option<u32> = None;
    let mut protocol: Option<Box<dyn Protocol>> = None;
    let mut out = Out::default();
    let mut name = "earbuds control";
    let mut places: Option<Vec<Place>> = None;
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

    loop {
        let now = Instant::now();
        if channel.is_none()
            && let Some(at) = next_open
            && now >= at
        {
            opens += 1;
            next_open = None;
            let places = places.get_or_insert_with(|| (control.places)(host, device));
            let mut fresh = (control.protocol)(places);
            name = fresh.name();
            let sink = || -> bt_host::RfcommSink {
                let tx = tx.clone();
                Box::new(move |id, e| tx.send(Msg::Channel(id, e)).is_ok())
            };
            match open_id(host, device, name, places, true, sink) {
                Some(id) => {
                    tracing::info!("{name}: control channel open for noise control");
                    out = Out::default();
                    fresh.start(&mut out);
                    if flush(host, id, &mut out) {
                        channel = Some(id);
                        protocol = Some(fresh);
                    } else {
                        tracing::info!("{name}: control channel lost at once");
                        let _ = host.rfcomm_close(id).wait();
                        if opens < MAX_OPENS {
                            next_open = Some(Instant::now() + RETRY_GAP);
                        }
                    }
                }
                None if opens < MAX_OPENS => next_open = Some(Instant::now() + RETRY_GAP),
                None => break,
            }
        }
        if let (Some(id), Some(p)) = (channel, protocol.as_mut())
            && p.deadline().is_some_and(|d| d <= Instant::now())
        {
            p.timer(Instant::now(), &mut out);
            if !flush(host, id, &mut out) {
                tracing::info!("{name}: send failed, control ended");
                break;
            }
            publish(Some(out.status.clone()), &mut sent);
        }

        let wake = [next_open.filter(|_| channel.is_none()), protocol.as_ref().and_then(|p| p.deadline())]
            .into_iter()
            .flatten()
            .min();
        let wait = wake.map_or(IDLE, |t| t.saturating_duration_since(Instant::now()));
        let msg = match rx.recv_timeout(wait) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        match msg {
            Msg::Stop => break,
            Msg::Noise(mode) => match (channel, protocol.as_mut()) {
                (Some(id), Some(p)) => {
                    tracing::info!("{name}: asking for {mode:?}");
                    p.set_noise(mode, &mut out);
                    if !flush(host, id, &mut out) {
                        tracing::info!("{name}: {mode:?} not sent");
                    }
                    publish(Some(out.status.clone()), &mut sent);
                }
                _ => tracing::info!("{name}: {mode:?} not sent, no control channel"),
            },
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
                tracing::info!("{name}: control channel closed ({reason:?})");
                channel = None;
                protocol = None;
                publish(None, &mut sent);
                if opens < MAX_OPENS {
                    next_open = Some(Instant::now() + RETRY_GAP);
                } else {
                    break;
                }
            }
            // Of a channel closed already
            Msg::Channel(..) => {}
        }
    }
    if let Some(id) = channel {
        let _ = host.rfcomm_close(id).wait();
    }
    publish(None, &mut sent);
    tracing::info!("{name}: noise control ended");
}

#[cfg(test)]
mod tests {
    use super::*;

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

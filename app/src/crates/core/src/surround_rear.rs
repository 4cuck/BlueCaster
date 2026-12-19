//! 5.1 on two adapters (developer mode, layout `single_5_1_pair`): the
//! BT600 takes no BIG of six BIS, so the rear and the subwoofer go out as a
//! broadcast of their own ("<name> Rear", [`SingleMode::SurroundRear`]) on
//! the second adapter, from the assistants' process there
//! ([`crate::assist_child`]), and the core sends the front ("<name> Front",
//! [`SingleMode::SurroundFront`]) on its own once the rear is up.
//!
//! The rear's process captures the same source and mixes it with the same
//! settings as the core (the matrix mixer's six outputs, of which it sends
//! the rear and the subwoofer): the core tells it the mixer and the
//! broadcast's volume as they change. Each adapter's assistants tell their
//! own receivers.
//!
//! [`SingleMode::SurroundRear`]: le_audio::broadcast::SingleMode::SurroundRear
//! [`SingleMode::SurroundFront`]: le_audio::broadcast::SingleMode::SurroundFront

use std::sync::Mutex;
use std::time::{Duration, Instant};

use bt_host::BtHost;
use le_audio::broadcast::{self, BroadcastConfig, BroadcastLayout};
use serde::{Deserialize, Serialize};

use crate::le_stream::{LeAudioPath, LeAudioTo, le_silence_set};
use crate::matrix_mix::{self, Target};
use crate::stream::SourceRequest;

/// How long the core waits for the rear before it sends the front: the
/// second adapter's stack comes first (a firmware download, then up to
/// its process's own wait)
pub const REAR_WAIT: Duration = Duration::from_secs(90);
/// How long the rear's stack may take to have LE ready
const LE_READY_WAIT: Duration = Duration::from_secs(20);

/// The rear as the core sees it
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RearState {
    /// Asked of the second adapter's process, not up yet
    Starting,
    Up,
    /// It did not start, or it ended: why
    Failed(String),
}

/// The rear of the broadcast running, and the number of its start (a
/// process of a broadcast before may still be ending); None: no rear apart
/// (one adapter, or no 5.1 on two)
static REAR: Mutex<(u64, Option<RearState>)> = Mutex::new((0, None));

pub fn rear_state() -> Option<RearState> {
    REAR.lock().unwrap_or_else(|e| e.into_inner()).1.clone()
}

/// A broadcast starts with its rear on the second adapter (before its
/// session starts, which waits for it), or without one. Returns the
/// number of this start, for [`crate::assist_child::start_rear`].
pub fn expect_rear(on: bool) -> u64 {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let mut rear = REAR.lock().unwrap_or_else(|e| e.into_inner());
    rear.0 += 1;
    rear.1 = on.then_some(RearState::Starting);
    rear.0
}

/// The second adapter's process of start `start` says how the rear is;
/// nothing once another start came or no rear is expected
pub(crate) fn set_rear(start: u64, state: RearState) {
    let mut guard = REAR.lock().unwrap_or_else(|e| e.into_inner());
    let current = guard.0 == start;
    let rear = &mut guard.1;
    if current && rear.is_some() {
        match &state {
            RearState::Up => tracing::info!("Auracast: the rear (5.1) is on the second adapter"),
            RearState::Failed(why) => tracing::warn!("Auracast: the rear (5.1) on the second adapter: {why}"),
            RearState::Starting => {}
        }
        *rear = Some(state);
    }
}

/// The rear's configuration asked for while it runs (another quality or
/// latency), for its process; None: as it started
static WANTED: Mutex<Option<WireConfig>> = Mutex::new(None);

/// The running rear is to take `config` (the rear half of the new
/// configuration)
pub(crate) fn want_rear(config: &BroadcastConfig) {
    *WANTED.lock().unwrap_or_else(|e| e.into_inner()) = Some(WireConfig::new(config));
}

pub(crate) fn wanted_rear() -> Option<WireConfig> {
    WANTED.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The process of start `start` ended: a rear starting or up is gone
pub(crate) fn rear_ended(start: u64) {
    let mut rear = REAR.lock().unwrap_or_else(|e| e.into_inner());
    if rear.0 == start && matches!(rear.1, Some(RearState::Starting | RearState::Up)) {
        rear.1 = Some(RearState::Failed("the second adapter's process ended".into()));
    }
}

/// What this adapter broadcasts of `config`: with the rear apart, the
/// front once the rear is up (waits for it, at most [`REAR_WAIT`], while
/// `stopped` says no); `config` as it is otherwise. Err: the rear did not
/// come up (why).
pub fn own_part(config: &BroadcastConfig, stopped: &dyn Fn() -> bool) -> Result<BroadcastConfig, String> {
    let Some(front) = config.half(1) else { return Ok(config.clone()) };
    let one = || one_stream(config);
    if rear_state().is_none() {
        return Ok(one());
    }
    let until = Instant::now() + REAR_WAIT;
    loop {
        match rear_state() {
            None => return Ok(one()),
            Some(RearState::Up) => return Ok(front),
            Some(RearState::Failed(why)) => return Err(format!("the rear on the second adapter: {why}")),
            Some(RearState::Starting) => {}
        }
        if stopped() {
            return Ok(front);
        }
        if Instant::now() > until {
            return Err("the rear on the second adapter did not start in time".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// `config` sent whole from one adapter: one audio stream feeds both
/// halves, so the rear takes the front's sample rate
pub fn one_stream(config: &BroadcastConfig) -> BroadcastConfig {
    let mut c = config.clone();
    if c.rear_preset.as_ref().is_some_and(|r| r.sampling_hz != c.preset.sampling_hz) {
        tracing::warn!("Auracast: 5.1 on one adapter: the rear at the front's sample rate");
        c.rear_preset = None;
    }
    c
}

/// The rear's configuration on the pipe ([`BroadcastConfig`] of its half)
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WireConfig {
    name: String,
    code: Option<[u8; 16]>,
    preset: String,
    presentation_delay_us: u32,
    max_transport_latency_ms: u16,
    rtn: u8,
    layout: String,
    broadcast_id: u32,
}

impl WireConfig {
    fn new(c: &BroadcastConfig) -> WireConfig {
        WireConfig {
            name: c.name.clone(),
            code: c.code,
            preset: c.preset.name.clone(),
            presentation_delay_us: c.preset.presentation_delay_us,
            max_transport_latency_ms: c.preset.max_transport_latency_ms,
            rtn: c.preset.rtn,
            layout: c.layout.as_str(),
            broadcast_id: c.broadcast_id,
        }
    }

    fn config(&self) -> Result<BroadcastConfig, String> {
        let mut preset =
            broadcast::find_preset(&self.preset).ok_or_else(|| format!("no configuration \"{}\"", self.preset))?;
        preset.presentation_delay_us = self.presentation_delay_us;
        preset.max_transport_latency_ms = self.max_transport_latency_ms;
        preset.rtn = self.rtn;
        let layout = BroadcastLayout::parse(&self.layout).ok_or_else(|| format!("no layout \"{}\"", self.layout))?;
        Ok(BroadcastConfig {
            name: self.name.clone(),
            code: self.code,
            preset,
            rear_preset: None,
            layout,
            broadcast_id: self.broadcast_id,
        })
    }
}

/// The source on the pipe: those the rear's process can capture itself
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum WireSource {
    SystemLoopback,
    RenderDevice { id: String, name: String },
    InputDevice { id: String, name: String },
    TestTone,
}

impl WireSource {
    /// None: one the core alone has (what the A2DP sink tool or the PC
    /// link receive) or that a broadcast takes not at all
    fn new(s: &SourceRequest) -> Option<WireSource> {
        Some(match s {
            SourceRequest::SystemLoopback => WireSource::SystemLoopback,
            SourceRequest::VirtualDevice { id, name, .. } | SourceRequest::OutputDevice { id, name, .. } => {
                WireSource::RenderDevice { id: id.clone(), name: name.clone() }
            }
            SourceRequest::InputDevice { id, name } => WireSource::InputDevice { id: id.clone(), name: name.clone() },
            SourceRequest::TestTone => WireSource::TestTone,
            SourceRequest::Application { .. } | SourceRequest::Received | SourceRequest::PcLink => return None,
        })
    }

    /// As a request (the default device is the core's to switch, not this
    /// process's)
    fn request(&self) -> SourceRequest {
        match self {
            WireSource::SystemLoopback => SourceRequest::SystemLoopback,
            WireSource::RenderDevice { id, name } => {
                SourceRequest::OutputDevice { id: id.clone(), name: name.clone(), auto_switch: false }
            }
            WireSource::InputDevice { id, name } => SourceRequest::InputDevice { id: id.clone(), name: name.clone() },
            WireSource::TestTone => SourceRequest::TestTone,
        }
    }
}

/// What the rear's process is asked to broadcast
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WireRear {
    config: WireConfig,
    source: WireSource,
}

impl WireRear {
    /// The second adapter's assistants tell all the receivers (5.1 as 1.1
    /// + 4.0), not only those of its broadcast
    pub fn serves_all(&self) -> bool {
        BroadcastLayout::parse(&self.config.layout)
            == Some(BroadcastLayout::Single(broadcast::SingleMode::SurroundLowCenter))
    }

    /// The rear of `config` (a layout of [`le_audio::broadcast::SingleMode::halves`])
    /// from `source`. Err: why it cannot go on the second adapter.
    pub fn new(config: &BroadcastConfig, source: &SourceRequest) -> Result<WireRear, String> {
        let rear = config.half(0).ok_or("not a layout of two broadcasts")?;
        let source = WireSource::new(source).ok_or_else(|| format!("the source {source} is the core's alone"))?;
        Ok(WireRear { config: WireConfig::new(&rear), source })
    }
}

/// The core's mixer and volume as they are now, for the rear
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WireSound {
    mix: ipc::AuracastMix,
    gain: f32,
}

impl WireSound {
    pub(crate) fn now() -> WireSound {
        WireSound {
            mix: matrix_mix::to_ipc(&matrix_mix::handle(Target::Auracast).get()),
            gain: crate::broadcast_volume::gain().get(),
        }
    }
}

/// The rear broadcasting in this process (the second adapter's)
pub(crate) struct RearRun {
    audio: LeAudioPath,
    rear: WireRear,
    started: bt_host::LeStreamStarted,
    /// The end was told
    ended: bool,
}

impl RearRun {
    /// Starts the rear on `host`, with the core's sound as `sound` says
    pub(crate) fn start(host: &BtHost, rear: &WireRear, sound: Option<&WireSound>) -> Result<RearRun, String> {
        let config = rear.config.config()?;
        if let Some(s) = sound {
            RearRun::hear(s);
        }
        let until = Instant::now() + LE_READY_WAIT;
        while !host.le_ready() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        tracing::info!("Auracast: the rear \"{}\" ({}) on this adapter", config.name, config.preset.name);
        matrix_mix::handle(Target::Auracast).set_half(true);
        let started = host.le_start_broadcast(config, &le_silence_set)?;
        let audio = RearRun::capture(host, rear, &started).inspect_err(|_| host.le_stop_broadcast())?;
        Ok(RearRun { audio, rear: rear.clone(), started, ended: false })
    }

    fn capture(host: &BtHost, rear: &WireRear, started: &bt_host::LeStreamStarted) -> Result<LeAudioPath, String> {
        LeAudioPath::start(
            &rear.source.request(),
            started,
            host.stats().clone(),
            LeAudioTo::Broadcast,
            Some(matrix_mix::handle(Target::Auracast)),
            Some(crate::broadcast_volume::gain()),
            None,
        )
        .map_err(|e| format!("audio capture: {e}"))
    }

    /// Another configuration asked for (quality, latency), as the core's
    /// own broadcast takes it: the BIG set up again, the capture started
    /// again. Err: the rear ended (why).
    pub(crate) fn reconfigure(&mut self, host: &BtHost, wanted: &WireConfig) -> Result<(), String> {
        if *wanted == self.rear.config || self.ended {
            return Ok(());
        }
        let config = wanted.config()?;
        tracing::info!("Auracast: the rear {} -> {}", self.rear.config.preset, config.preset.name);
        self.rear.config = wanted.clone();
        self.audio.stop_now();
        match host.le_reconfigure_broadcast(config, &le_silence_set) {
            Ok(s) => self.started = s,
            Err(bt_host::LeReconfigureError::Refused(e)) => {
                tracing::warn!("Auracast: the rear keeps its configuration: {e}");
            }
            Err(bt_host::LeReconfigureError::Failed(e)) => {
                self.ended = true;
                return Err(e);
            }
        }
        match RearRun::capture(host, &self.rear, &self.started) {
            Ok(a) => {
                self.audio = a;
                Ok(())
            }
            Err(e) => {
                self.ended = true;
                Err(e)
            }
        }
    }

    /// The core's mixer and volume, from now on
    pub(crate) fn hear(sound: &WireSound) {
        matrix_mix::handle(Target::Auracast).set(matrix_mix::settings(&sound.mix));
        crate::broadcast_volume::gain().set(sound.gain);
    }

    /// The broadcast ended under it (the adapter ended it, or went away):
    /// Some(why) once
    pub(crate) fn ended(&mut self, host: &BtHost) -> Option<String> {
        if self.ended {
            return None;
        }
        let why = if host.stalled() {
            "the adapter stopped working"
        } else if host.le_stream_lost() {
            "the adapter ended the broadcast"
        } else {
            return None;
        };
        self.ended = true;
        Some(why.into())
    }

    pub(crate) fn stop(self, host: &BtHost) {
        self.audio.stop();
        if !host.stalled() {
            host.le_stop_broadcast();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use le_audio::broadcast::SingleMode;

    #[test]
    fn the_rear_crosses_the_pipe_whole() {
        let le = bt_host::LeRequest {
            preset: Some("32_2_2".into()),
            broadcast: Some(bt_host::LeBroadcast {
                name: "Room".into(),
                layout: BroadcastLayout::Single(SingleMode::SurroundPair),
                latency: broadcast::BroadcastLatency::Low,
                ..Default::default()
            }),
            ..Default::default()
        };
        let whole = crate::le_stream::broadcast_config(&le).unwrap();
        let rear = whole.half(0).unwrap();
        let wire = WireConfig::new(&rear);
        let back: WireConfig = serde_json::from_str(&serde_json::to_string(&wire).unwrap()).unwrap();
        assert_eq!(back.config().unwrap(), rear);
        assert_eq!(rear.layout, BroadcastLayout::Single(SingleMode::SurroundRear));
    }

    #[test]
    fn the_core_waits_for_the_rear_and_sends_the_front() {
        let le = bt_host::LeRequest {
            broadcast: Some(bt_host::LeBroadcast {
                name: "Room".into(),
                layout: BroadcastLayout::Single(SingleMode::SurroundPair),
                ..Default::default()
            }),
            ..Default::default()
        };
        let whole = crate::le_stream::broadcast_config(&le).unwrap();
        let never = || false;
        // One adapter: both
        expect_rear(false);
        assert_eq!(own_part(&whole, &never), Ok(whole.clone()));
        // The rear up: the front alone
        let start = expect_rear(true);
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            // The process of a broadcast before is not heard
            rear_ended(start - 1);
            set_rear(start, RearState::Up);
        });
        assert_eq!(own_part(&whole, &never), Ok(whole.half(1).unwrap()));
        t.join().unwrap();
        // It ended: not started
        rear_ended(start);
        assert!(own_part(&whole, &never).is_err());
        expect_rear(false);
        // A source of the core alone stays there
        assert_eq!(WireSource::new(&SourceRequest::Received), None);
        assert_eq!(WireSource::new(&SourceRequest::SystemLoopback).unwrap().request(), SourceRequest::SystemLoopback);
    }
}

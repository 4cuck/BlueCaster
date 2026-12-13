//! Developer A/B of the Game Mode (vendor codec) encoder: game_codec.json in
//! the configuration folder, read again whenever it changes (checked every
//! second), so a running stream switches within a second, no reconnect.
//!
//! ```json
//! { "quantiser": "floor", "filters": "fitted" }
//! ```
//!
//! "quantiser": "nearest" (default) or "floor" (the earlier one, half a step
//! low on average on real headphones); "filters": "measured" (default) or
//! "fitted" (the earlier joint-stereo analysis filters). No file, or a field
//! left out: the default.
//!
//! The headset's game codec microphone, planned next to Game Mode with the
//! headset microphone on (16 kHz, the sink's SDU interval; both forms, 5 ms
//! next to joint stereo and 6.25 ms next to the earbuds' form, decoded to
//! the microphone's output): on by default, "microphone": false leaves it
//! out (the stream then falls back to LC3 with the microphone);
//! "mic_dump": true (or "microphone": true, as before) records its SDUs
//! raw into the logs folder (game-mic-*.bin); "mic_octets": octets per SDU
//! (default 50 at 6.25 ms, 40 at 5 ms).
//!
//! For every LE Audio codec, to find out how far apart the earbuds of a
//! headset play: "mic_own_cis": true puts the microphone on a CIS of its own
//! instead of one with playback (from the next stream on); "left_delay_ms" /
//! "right_delay_ms": that channel later by so much (0 to 60, at once). The
//! file is read while Game Mode is turned on in developer mode, and these
//! three count only then ([`set_in_force`]).

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};
use std::time::{Duration, SystemTime};

use serde::Deserialize;

#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Tuning {
    quantiser: Option<String>,
    filters: Option<String>,
    microphone: Option<bool>,
    mic_dump: bool,
    mic_octets: u16,
    mic_own_cis: bool,
    left_delay_ms: f32,
    right_delay_ms: f32,
}

/// The file in the configuration folder (logged by this name only: the
/// folder's path has the Windows user name in it)
const FILE: &str = "game_codec.json";

/// The file's earbud settings (own microphone CIS, left and right delay in
/// us), applied while [`IN_FORCE`]
static EARBUDS: Mutex<(bool, u32, u32)> = Mutex::new((false, 0, 0));

/// Developer mode with Game Mode turned on: the file counts
static IN_FORCE: AtomicBool = AtomicBool::new(false);

/// The file's earbud settings count (developer mode with Game Mode on) or
/// not: outside it every LE Audio stream plays as without the file
pub fn set_in_force(on: bool) {
    IN_FORCE.store(on, Ordering::Release);
    apply_earbuds();
}

fn apply_earbuds() {
    let (own_cis, left, right) = if IN_FORCE.load(Ordering::Acquire) {
        *EARBUDS.lock().unwrap_or_else(|e| e.into_inner())
    } else {
        (false, 0, 0)
    };
    le_audio::plan::set_own_mic_cis(own_cis);
    pipeline::le::set_side_delay(left, right);
}

/// Starts watching game_codec.json (once per process)
pub fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let spawned = std::thread::Builder::new().name("game-codec-tuning".into()).spawn(watch);
        if let Err(e) = spawned {
            tracing::warn!("Game Mode encoder tuning: no watcher ({e})");
        }
    });
}

fn watch() {
    let path = crate::paths::config_dir().join(FILE);
    tracing::debug!("Game Mode encoder tuning: watching {FILE} in the configuration folder");
    let mut seen: Option<Option<SystemTime>> = None;
    loop {
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if seen != Some(stamp) {
            // the first look without a file changes nothing and logs nothing
            if seen.is_some() || stamp.is_some() {
                apply(&path, stamp.is_some());
            }
            seen = Some(stamp);
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn apply(path: &Path, exists: bool) {
    let tuning = if exists {
        match std::fs::read_to_string(path).map_err(|e| e.to_string()).and_then(|s| {
            // a file being saved can be empty for a moment: the defaults
            if s.trim().is_empty() {
                Ok(Tuning::default())
            } else {
                serde_json::from_str(&s).map_err(|e| e.to_string())
            }
        }) {
            Ok(t) => t,
            Err(e) => {
                tracing::warn!("Game Mode encoder tuning: {FILE} not read ({e}); the defaults");
                Tuning::default()
            }
        }
    } else {
        Tuning::default()
    };
    let pick = |value: &Option<String>, default: &'static str, other: &'static str| -> &'static str {
        match value.as_deref().map(str::trim) {
            None => default,
            Some(v) if v.eq_ignore_ascii_case(default) => default,
            Some(v) if v.eq_ignore_ascii_case(other) => other,
            Some(v) => {
                tracing::warn!("Game Mode encoder tuning: {v:?} is neither {default:?} nor {other:?}; {default:?}");
                default
            }
        }
    };
    let quantiser = pick(&tuning.quantiser, "nearest", "floor");
    let filters = pick(&tuning.filters, "measured", "fitted");
    pipeline::set_game_tuning(quantiser == "floor", filters == "fitted");
    tracing::info!("Game Mode encoder: quantiser {quantiser}, filters {filters} (game_codec.json)");
    // NaN and negative values: 0
    let us = |ms: f32| (ms.max(0.0) * 1000.0) as u32;
    *EARBUDS.lock().unwrap_or_else(|e| e.into_inner()) =
        (tuning.mic_own_cis, us(tuning.left_delay_ms), us(tuning.right_delay_ms));
    apply_earbuds();
    tracing::info!(
        "LE Audio: microphone on a CIS of its own {}, left {} ms and right {} ms later (game_codec.json)",
        tuning.mic_own_cis,
        tuning.left_delay_ms,
        tuning.right_delay_ms
    );
    let mic = tuning.microphone != Some(false);
    let dump = mic && (tuning.mic_dump || tuning.microphone == Some(true));
    bt_host::set_game_mic(mic, tuning.mic_octets);
    pipeline::le_rx::set_game_mic_dump(dump.then(|| crate::paths::log_dir(&crate::paths::config_dir())));
    tracing::info!(
        "Game Mode microphone: {}, {} octets{} (game_codec.json)",
        if mic { "on" } else { "off" },
        if tuning.mic_octets == 0 { "the presets'".to_string() } else { tuning.mic_octets.to_string() },
        if dump { ", raw SDUs to the logs folder" } else { "" }
    );
}

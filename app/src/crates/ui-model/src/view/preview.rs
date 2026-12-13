//! Developer > Debug > UI's "Show unsupported features": the state as if the
//! adapter and the devices supported everything, so that the parts of the
//! screens that only show with support can be looked at without the
//! hardware. What the adapter or a device is asked about changes, and a
//! saved classic device without an LE Audio entry gets one with a profile
//! of its own, so the LE Audio screens have something to show. Neither
//! exists in the core: a press on such a part still goes to the core, which
//! answers as the real hardware and its own profiles let it. No setting
//! changes.
//!
//! [`crate::store::Store`] applies it to every state it takes while the
//! switch is on.

use ipc::{AdapterState, BudBattery, BudsStatus, CodecDeviceCaps, Device, EarState, NoiseMode, Snapshot};
use ipc::{StreamState, StreamStatus, buds_level};

use crate::codecs::{CODECS, sample_rates};
use crate::le_presets;
use crate::profile::{default_profile_name, new_profile, twin_of};

/// The call codecs a hands-free connection can list
const VOICE_CODECS: [&str; 3] = ["cvsd", "msbc", "lc3_swb"];

/// The listening modes of earbuds with noise control
const NOISE_MODES: [NoiseMode; 4] =
    [NoiseMode::Off, NoiseMode::NoiseCancellation, NoiseMode::Transparency, NoiseMode::Adaptive];

/// Rewrites `snap` as if everything were supported. Doing it again changes
/// nothing more.
pub fn assume_supported(snap: &mut Snapshot) {
    adapter(&mut snap.adapter);
    le_sides(snap);
    snap.devices.iter_mut().for_each(device);
    stream(&mut snap.stream);
}

/// Every adapter has LE Audio's isochronous channels
fn adapter(a: &mut AdapterState) {
    a.le_audio = Some(true);
    for info in &mut a.adapters {
        info.le_audio = Some(true);
    }
}

/// Every saved classic audio device has an LE Audio entry right after it,
/// and that entry a profile: the classic one's with LE Audio's name
fn le_sides(snap: &mut Snapshot) {
    let lone = |devices: &[Device], d: &Device| {
        d.saved && d.audio && !d.le_audio && !d.hearing_aid && twin_of(devices, &d.address, false).is_none()
    };
    let mut i = 0;
    while i < snap.devices.len() {
        if lone(&snap.devices, &snap.devices[i]) {
            let d = &snap.devices[i];
            let le = Device {
                le_audio: true,
                rssi: None,
                codecs: Vec::new(),
                sbc: None,
                codec_caps: Vec::new(),
                codecs_on_request: Vec::new(),
                codecs_assumed: Vec::new(),
                ..d.clone()
            };
            snap.devices.insert(i + 1, le);
            i += 1;
        }
        i += 1;
    }
    for d in snap.devices.iter().filter(|d| d.saved && d.le_audio && !d.hearing_aid) {
        let same = |p: &&ipc::Profile| p.device_address.eq_ignore_ascii_case(&d.address);
        if snap.profiles.iter().filter(same).any(|p| p.le_audio) {
            continue;
        }
        let name = default_profile_name(&d.name, &d.address, true, "");
        if snap.profiles.iter().any(|p| p.name == name) {
            continue;
        }
        let base = snap.profiles.iter().find(same).cloned().unwrap_or_else(new_profile);
        snap.profiles.push(ipc::Profile {
            name,
            device_address: d.address.clone(),
            device_name: d.name.clone(),
            le_audio: true,
            hearing_aid: false,
            ..base
        });
    }
}

/// A classic entry offers every codec with all of its settings, an LE
/// Audio entry every preset
fn device(d: &mut Device) {
    if d.hearing_aid {
        return;
    }
    if d.le_audio {
        let (sinks, mics) = le_presets::all();
        d.le_presets = sinks.into_iter().map(str::to_owned).collect();
        d.le_mic_presets = mics.into_iter().map(str::to_owned).collect();
        return;
    }
    d.codecs = CODECS.iter().map(|c| c.id).filter(|id| *id != "auto").map(str::to_owned).collect();
    d.codecs_on_request.clear();
    d.codecs_assumed.clear();
    // No list: nothing is left out. aptX Adaptive's 96 kHz is the one
    // setting offered only when listed
    d.sbc = None;
    d.codec_caps = vec![CodecDeviceCaps {
        codec: "aptxad".into(),
        sample_rates: sample_rates("aptxad").into_iter().filter(|&r| r > 0).collect(),
        bit_depths: Vec::new(),
        max_bitrate: 0,
        lhdcv5_low_latency: false,
    }];
}

/// The headphones in use list every call codec and, while they play,
/// report their battery, both buds, the case and noise control. Values
/// they do report stay.
fn stream(s: &mut StreamStatus) {
    if s.state == StreamState::Idle {
        return;
    }
    s.voice_codecs = VOICE_CODECS.iter().map(|c| (*c).to_owned()).collect();
    if s.state != StreamState::Streaming {
        return;
    }
    let bud = |percent| Some(BudBattery { percent, charging: false });
    let buds = s.buds.get_or_insert_with(|| BudsStatus {
        left: bud(80),
        right: bud(70),
        case: Some(BudBattery { percent: 60, charging: true }),
        ear: vec![EarState::InEar, EarState::InEar],
        ..BudsStatus::default()
    });
    buds.noise_modes = NOISE_MODES.to_vec();
    buds.noise.get_or_insert(NoiseMode::Off);
    s.battery_refused = false;
    if s.battery.is_none() {
        s.battery = buds_level(buds).or(Some(80));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::codecs::{CodecSupport, codec_support, low_latency_offered, offered_sample_rates};
    use crate::view::adapter::le_audio_toggle_shown;
    use crate::view::stream::{bud_parts, noise_choices, shows_battery};

    fn snapshot() -> Snapshot {
        serde_json::from_value(json!({
            "adapter": {"status": "ready", "le_audio": false, "adapters": [{
                "instance_id": "USB\\VID_2357&PID_0604\\1", "vid": 0x2357, "pid": 0x0604,
                "display_name": "RTL8761BU", "device_name": "", "vendor": "Realtek", "driver": "winusb",
                "driver_service": "WinUSB", "realtek_chip": "RTL8761BU", "firmware_present": true,
                "firmware_files": [], "le_audio": false
            }]},
            "devices": [
                {"address": "AA:BB:CC:DD:EE:FF", "name": "Classic", "saved": true, "audio": true,
                 "codecs": ["sbc", "aac"], "codecs_on_request": ["ldac"],
                 "sbc": {"sample_rates": [44100], "channel_modes": ["joint_stereo"], "blocks": [16],
                         "subbands": [8], "allocations": ["loudness"], "min_bitpool": 2, "max_bitpool": 35},
                 "codec_caps": [{"codec": "lhdcv5", "sample_rates": [48000], "bit_depths": [16], "max_bitrate": 0}]},
                {"address": "AA:BB:CC:DD:EE:FF", "name": "LE", "saved": true, "audio": true, "le_audio": true,
                 "le_presets": ["48_2_2"], "le_mic_presets": ["16_2_1"]},
                {"address": "11:22:33:44:55:66", "name": "Aid", "saved": true, "audio": true, "le_audio": true,
                 "hearing_aid": true}
            ],
            "scanning": false,
            "stream": {"state": "streaming", "message": {"key": "status.streaming", "args": []}},
            "profiles": [],
            "active_profile": null,
            "settings": {
                "language": "en", "theme": "system", "start_with_windows": false, "start_minimized": false,
                "minimize_to_tray": false, "check_updates_on_startup": false, "include_prereleases": false,
                "media_keys": false, "developer_mode": true, "bt_chip_pid": 0, "bt_chip_fw_stem": "",
                "afh": "auto", "remote_sink": "auto"
            },
            "update": {"checking": false, "current_version": "3.0.6"},
            "config_dir": ""
        }))
        .unwrap()
    }

    #[test]
    fn the_adapter_has_le_audio() {
        let mut snap = snapshot();
        assert!(!le_audio_toggle_shown(&snap.adapter));
        assume_supported(&mut snap);
        assert_eq!(snap.adapter.le_audio, Some(true));
        assert!(le_audio_toggle_shown(&snap.adapter));
    }

    #[test]
    fn a_classic_device_offers_every_codec_and_setting() {
        let mut snap = snapshot();
        assume_supported(&mut snap);
        let d = &snap.devices[0];
        for spec in CODECS {
            assert_eq!(codec_support::<_, &str>(spec.id, &d.codecs, &[]), CodecSupport::Offered, "{}", spec.id);
        }
        assert_eq!(d.sbc, None);
        let caps = |codec: &str| crate::codecs::caps_of(&d.codec_caps, codec);
        assert!(offered_sample_rates("aptxad", caps("aptxad")).contains(&96000));
        assert_eq!(offered_sample_rates("lhdcv5", caps("lhdcv5")), sample_rates("lhdcv5"));
        assert!(low_latency_offered("lhdcv5", caps("lhdcv5")));
    }

    #[test]
    fn an_le_audio_device_offers_every_preset_and_a_hearing_aid_stays() {
        let mut snap = snapshot();
        let aid = snap.devices[2].clone();
        assume_supported(&mut snap);
        let (sinks, mics, known) = le_presets::choices(&snap.devices[1]);
        assert!(known);
        assert_eq!((sinks, mics), le_presets::all());
        assert_eq!(snap.devices[2], aid);
    }

    #[test]
    fn a_saved_classic_device_gets_an_le_audio_entry_with_a_profile() {
        let mut snap = snapshot();
        // The LE Audio entry of the first device goes; one found only and
        // one not for audio stay as they are
        snap.devices.remove(1);
        let mut found = snap.devices[0].clone();
        found.address = "22:22:22:22:22:22".into();
        found.saved = false;
        let mut other = found.clone();
        other.address = "33:33:33:33:33:33".into();
        other.saved = true;
        other.audio = false;
        snap.devices.extend([found, other]);
        let mut classic = new_profile();
        classic.name = "Classic".into();
        classic.device_address = "aa:bb:cc:dd:ee:ff".into();
        classic.volume_sync = "avrcp".into();
        snap.profiles.push(classic);
        snap.settings.le_mode = "both".into();

        assume_supported(&mut snap);
        assert_eq!(snap.devices.len(), 5);
        let le = &snap.devices[1];
        assert!(le.le_audio && le.saved && le.codecs.is_empty());
        assert_eq!((le.address.as_str(), le.name.as_str()), ("AA:BB:CC:DD:EE:FF", "Classic"));
        assert!(!le.le_presets.is_empty());
        let p = snap.profiles.iter().find(|p| p.le_audio).unwrap();
        assert_eq!((p.name.as_str(), p.volume_sync.as_str()), ("Classic LE Audio", "avrcp"));
        assert_eq!(snap.profiles.len(), 2);
        // Codecs shows both sides, each with its profile
        let entries = crate::profile::codecs_entries(&snap);
        let sides: Vec<_> = entries.iter().filter(|e| e.address == "AA:BB:CC:DD:EE:FF").collect();
        assert_eq!(sides.iter().map(|e| e.le_audio).collect::<Vec<_>>(), [false, true]);
        assert!(sides.iter().all(|e| e.profile.is_some()));

        let once = snap.clone();
        assume_supported(&mut snap);
        assert_eq!(snap, once);
    }

    #[test]
    fn a_stream_shows_its_battery_buds_and_noise_control() {
        let mut snap = snapshot();
        assert!(!shows_battery(&snap.stream));
        assume_supported(&mut snap);
        let s = &snap.stream;
        assert_eq!(s.voice_codecs, VOICE_CODECS);
        assert_eq!(s.battery, Some(70));
        assert_eq!(bud_parts(s).len(), 3);
        let (choices, chosen) = noise_choices(s);
        assert_eq!(choices.len(), 4);
        assert_eq!(chosen, Some(NoiseMode::Off));
    }

    #[test]
    fn what_the_headphones_report_stays() {
        let mut snap = snapshot();
        snap.stream.battery = Some(15);
        snap.stream.buds = Some(BudsStatus {
            left: Some(BudBattery { percent: 15, charging: false }),
            noise: Some(NoiseMode::Transparency),
            noise_modes: vec![NoiseMode::Off, NoiseMode::Transparency],
            ..BudsStatus::default()
        });
        assume_supported(&mut snap);
        let buds = snap.stream.buds.as_ref().unwrap();
        assert_eq!(snap.stream.battery, Some(15));
        assert_eq!((buds.left.map(|b| b.percent), buds.right), (Some(15), None));
        assert_eq!(buds.noise, Some(NoiseMode::Transparency));
        assert_eq!(buds.noise_modes.len(), 4);
    }

    #[test]
    fn an_idle_stream_stays_and_a_second_pass_changes_nothing() {
        let mut snap = snapshot();
        snap.stream.state = StreamState::Idle;
        let idle = snap.stream.clone();
        assume_supported(&mut snap);
        assert_eq!(snap.stream, idle);
        snap.stream.state = StreamState::Streaming;
        assume_supported(&mut snap);
        let once = snap.clone();
        assume_supported(&mut snap);
        assert_eq!(snap, once);
    }
}

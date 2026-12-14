//! Developer > Measurements: the headset microphone turned on for a
//! measurement (measure.mic_open). The switch is for the measurement, not a
//! setting of the profile: the profile's own mode and mute are kept in
//! measure_mic.json and put back when the switch turns the microphone off,
//! when the tab closes, at Exit, and at the next start when the core ended
//! without Exit.

use std::path::Path;

use bt_host::HeadsetMic;
use serde::{Deserialize, Serialize};

use crate::profiles::{self, Profile};

/// A profile's headset microphone settings from before the switch's On
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    pub profile: String,
    pub headset_mic: String,
    pub mic_muted: bool,
}

/// As the switch's On leaves a profile: mode On, not muted
pub fn is_on(headset_mic: &str, mic_muted: bool) -> bool {
    !mic_muted && HeadsetMic::parse(headset_mic) == HeadsetMic::On
}

/// The settings to keep when the switch turns on profile `name`'s
/// microphone, which has `headset_mic` and `mic_muted` now. `kept`: those
/// kept by an earlier On; they stay while the profile is still on. Nothing
/// to keep when the profile was on already.
pub fn kept_for_on(name: &str, headset_mic: &str, mic_muted: bool, kept: Option<Kept>) -> Option<Kept> {
    if is_on(headset_mic, mic_muted) {
        kept.filter(|k| k.profile == name)
    } else {
        Some(Kept { profile: name.to_owned(), headset_mic: headset_mic.to_owned(), mic_muted })
    }
}

/// Whether profile `name` gets `kept` back: it is the profile kept, and it
/// is still as the switch's On left it. A profile changed since (set on
/// another screen, or the On failed) stays as the user set it.
pub fn puts_back(kept: &Kept, name: &str, headset_mic: &str, mic_muted: bool) -> bool {
    kept.profile == name && is_on(headset_mic, mic_muted)
}

/// The settings kept in `config`
pub fn read(config: &Path) -> Option<Kept> {
    let path = crate::paths::measure_mic_file(config);
    let text = std::fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).inspect_err(|e| tracing::warn!("measurements: {} not read ({e})", path.display())).ok()
}

/// Keep `kept` in `config` (None: the file removed)
pub fn write(config: &Path, kept: Option<&Kept>) -> std::io::Result<()> {
    let path = crate::paths::measure_mic_file(config);
    match kept {
        Some(k) => std::fs::write(&path, serde_json::to_string(k).map_err(std::io::Error::other)?),
        None => match std::fs::remove_file(&path) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        },
    }
}

/// The settings kept in `config` put back in profiles.json, while no
/// stream runs (at start and at Exit), and the file removed -> the
/// profiles saved, None when none changed
pub fn put_back_saved(config: &Path) -> Option<Vec<Profile>> {
    let kept = read(config)?;
    if let Err(e) = write(config, None) {
        tracing::warn!("measurements: the kept microphone settings were not removed: {e}");
    }
    let mut list = profiles::load(config);
    let p = list.iter_mut().find(|p| puts_back(&kept, &p.name, &p.headset_mic, p.mic_muted))?;
    put_back(p, &kept);
    match profiles::save(config, &list) {
        Ok(()) => {
            tracing::info!("measurements: the headset microphone settings were put back");
            Some(list)
        }
        Err(e) => {
            tracing::warn!("measurements: the headset microphone settings were not put back: {e}");
            None
        }
    }
}

fn put_back(p: &mut Profile, kept: &Kept) {
    p.headset_mic = kept.headset_mic.clone();
    p.mic_muted = kept.mic_muted;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kept(headset_mic: &str, mic_muted: bool) -> Kept {
        Kept { profile: "WH".into(), headset_mic: headset_mic.into(), mic_muted }
    }

    #[test]
    fn on_keeps_the_profiles_own_settings() {
        // Auto, Off and a muted profile get their own settings back
        for (mode, muted) in [("auto", false), ("auto", true), ("off", false), ("on", true)] {
            assert_eq!(kept_for_on("WH", mode, muted, None), Some(kept(mode, muted)));
        }
        // A profile that was on already has nothing to put back
        assert_eq!(kept_for_on("WH", "on", false, None), None);
    }

    #[test]
    fn a_second_on_keeps_the_first_settings() {
        // On again while the profile is still on (the microphone closed in
        // between): the settings from before the first On stay
        assert_eq!(kept_for_on("WH", "on", false, Some(kept("off", false))), Some(kept("off", false)));
        // The profile changed since (set elsewhere, or the first On failed):
        // its settings now are the ones to keep
        assert_eq!(kept_for_on("WH", "auto", true, Some(kept("off", false))), Some(kept("auto", true)));
    }

    #[test]
    fn only_a_profile_still_on_gets_its_settings_back() {
        let k = kept("auto", true);
        assert!(puts_back(&k, "WH", "on", false));
        // Changed since the On, or another profile
        assert!(!puts_back(&k, "WH", "auto", false));
        assert!(!puts_back(&k, "WH", "on", true));
        assert!(!puts_back(&k, "Other", "on", false));
    }

    #[test]
    fn the_file_puts_back_at_start() {
        let dir = std::env::temp_dir().join(format!("bc-measure-mic-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = Profile {
            name: "WH".into(),
            device_address: "00:11:22:33:44:55".into(),
            headset_mic: "on".into(),
            ..Profile::default()
        };
        profiles::save(&dir, &[p]).unwrap();
        write(&dir, Some(&kept("off", false))).unwrap();
        let list = put_back_saved(&dir).unwrap();
        assert_eq!((list[0].headset_mic.as_str(), list[0].mic_muted), ("off", false));
        assert_eq!(profiles::load(&dir)[0].headset_mic, "off");
        // Once: the file is gone
        assert!(read(&dir).is_none() && put_back_saved(&dir).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

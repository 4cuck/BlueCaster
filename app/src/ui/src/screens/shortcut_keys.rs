//! Settings > Shortcut keys (issue #867): what each row says, and the key a
//! press records. The rows themselves are Settings::shortcuts.

use std::collections::BTreeMap;

use gpui_kit::Keystroke;
use ipc::{HotkeyAction, StreamStatus};
use ui_model::i18n::t;

/// The row's label (translated)
pub fn action_label(action: HotkeyAction) -> String {
    t(match action {
        HotkeyAction::ConnectToggle => "ui.settings.key_connect_toggle",
        HotkeyAction::NextDevice => "ui.settings.key_next_device",
        HotkeyAction::MicMute => "ui.settings.key_mic_mute",
        HotkeyAction::Resync => "ui.settings.resync_key",
        HotkeyAction::NoiseCancellation => "ui.home.noise_cancellation",
        HotkeyAction::NoiseTransparency => "ui.home.noise_transparency",
        HotkeyAction::NoiseAdaptive => "ui.home.noise_adaptive",
        HotkeyAction::NoiseCycle => "ui.settings.key_noise_cycle",
        HotkeyAction::NoiseOff => "ui.home.noise_off",
    })
}

/// The noise control rows show only where their keys can work: in
/// developer mode, while the earbuds connected have noise control (another
/// app's included), or once one of the rows has a shortcut to remove
pub fn noise_keys_shown(developer_mode: bool, keys: &BTreeMap<String, String>, stream: &StreamStatus) -> bool {
    developer_mode
        || stream.buds.as_ref().is_some_and(|b| !b.noise_modes.is_empty() || (b.read_only && b.noise.is_some()))
        || HotkeyAction::ALL
            .into_iter()
            .any(|a| a.is_noise() && keys.get(a.as_str()).is_some_and(|k| !k.trim().is_empty()))
}

/// "ctrl+alt+pageup" as shown: "Ctrl+Alt+Page Up"
pub fn key_label(spec: &str) -> String {
    spec.split('+')
        .map(|p| match p.trim().to_ascii_lowercase().as_str() {
            "ctrl" | "control" => "Ctrl".to_owned(),
            "alt" => "Alt".to_owned(),
            "shift" => "Shift".to_owned(),
            "win" => "Win".to_owned(),
            "pageup" => "Page Up".to_owned(),
            "pagedown" => "Page Down".to_owned(),
            key if key.len() == 1 => key.to_ascii_uppercase(),
            key if key.starts_with('f') && key[1..].parse::<u8>().is_ok() => key.to_ascii_uppercase(),
            // space, home, end, insert, delete, up, down, left, right
            key => {
                let mut c = key.chars();
                c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
            }
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// The shortcut a key press records, as saved ("ctrl+alt+r"); None for a
/// press that is not one (no modifier, a key it cannot use)
pub fn spec_of(k: &Keystroke) -> Option<String> {
    let m = &k.modifiers;
    let key = k.key.to_ascii_lowercase();
    if !win_sys::hotkey::is_key_name(&key) {
        return None;
    }
    let parts = [(m.control, "ctrl"), (m.alt, "alt"), (m.shift, "shift"), (m.platform, "win")];
    let mut spec: Vec<&str> = parts.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
    spec.push(&key);
    win_sys::hotkey::normalize(&spec.join("+"))
}

/// The action before `action` in [`HotkeyAction::ALL`] that has the same key
/// in `keys` (Settings.hotkeys): that one keeps it
pub fn earlier_with_same_key(
    keys: &std::collections::BTreeMap<String, String>,
    action: HotkeyAction,
) -> Option<HotkeyAction> {
    let norm = |a: HotkeyAction| keys.get(a.as_str()).and_then(|s| win_sys::hotkey::normalize(s));
    let mine = norm(action)?;
    HotkeyAction::ALL.into_iter().take_while(|&a| a != action).find(|&a| norm(a).as_deref() == Some(&mine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_read_as_windows_writes_them() {
        assert_eq!(key_label("ctrl+alt+r"), "Ctrl+Alt+R");
        assert_eq!(key_label("alt+win+pagedown"), "Alt+Win+Page Down");
        assert_eq!(key_label("ctrl+shift+f12"), "Ctrl+Shift+F12");
        assert_eq!(key_label("ctrl+space"), "Ctrl+Space");
        assert_eq!(key_label("alt+win+1"), "Alt+Win+1");
    }

    #[test]
    fn a_press_records_a_key_with_a_modifier() {
        fn press(s: &'static str) -> Option<String> {
            spec_of(&Keystroke::parse(s).unwrap())
        }
        assert_eq!(press("ctrl-alt-r").as_deref(), Some("ctrl+alt+r"));
        assert_eq!(press("shift-ctrl-f9").as_deref(), Some("ctrl+shift+f9"));
        assert_eq!(press("ctrl-pageup").as_deref(), Some("ctrl+pageup"));
        assert_eq!(press("r"), None);
        assert_eq!(press("ctrl-tab"), None);
    }

    #[test]
    fn the_first_action_with_a_key_keeps_it() {
        let keys = [("noise_cancellation", "win+alt+n"), ("noise_transparency", "Alt+Win+N"), ("resync", "ctrl+alt+r")]
            .iter()
            .map(|(a, k)| ((*a).to_owned(), (*k).to_owned()))
            .collect();
        assert_eq!(
            earlier_with_same_key(&keys, HotkeyAction::NoiseTransparency),
            Some(HotkeyAction::NoiseCancellation)
        );
        assert_eq!(earlier_with_same_key(&keys, HotkeyAction::NoiseCancellation), None);
        assert_eq!(earlier_with_same_key(&keys, HotkeyAction::MicMute), None);
    }

    #[test]
    fn the_noise_rows_show_only_where_they_can_work() {
        use ipc::{BudsStatus, NoiseMode};
        let none = BTreeMap::new();
        let idle = StreamStatus::default();
        assert!(!noise_keys_shown(false, &none, &idle));
        assert!(noise_keys_shown(true, &none, &idle));
        // A key set earlier stays in reach, to be removed
        let off_key: BTreeMap<String, String> = [("noise_off".to_owned(), "win+alt+0".to_owned())].into();
        assert!(noise_keys_shown(false, &off_key, &idle));
        let other_key: BTreeMap<String, String> = [("resync".to_owned(), "ctrl+alt+r".to_owned())].into();
        assert!(!noise_keys_shown(false, &other_key, &idle));
        // Earbuds with noise control, or another app controlling it
        let buds = |b: BudsStatus| StreamStatus { buds: Some(b), ..StreamStatus::default() };
        let offered =
            buds(BudsStatus { noise_modes: vec![NoiseMode::Off, NoiseMode::NoiseCancellation], ..Default::default() });
        assert!(noise_keys_shown(false, &none, &offered));
        let read_only = buds(BudsStatus { noise: Some(NoiseMode::Off), read_only: true, ..Default::default() });
        assert!(noise_keys_shown(false, &none, &read_only));
        assert!(!noise_keys_shown(false, &none, &buds(BudsStatus::default())));
    }
}

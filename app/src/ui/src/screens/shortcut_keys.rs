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
            "nummultiply" => "Num *".to_owned(),
            "numadd" => "Num +".to_owned(),
            "numsubtract" => "Num -".to_owned(),
            "numdecimal" => "Num .".to_owned(),
            "numdivide" => "Num /".to_owned(),
            key if key.len() == 4 && key.starts_with("num") => format!("Num {}", &key[3..]),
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
/// press that is not one (no modifier, a key it cannot use). Called while
/// the key-down is handled, so the keyboard state is that of the press.
pub fn spec_of(k: &Keystroke) -> Option<String> {
    spec_with(k, win_sys::hotkey::key_down)
}

/// [`spec_of`] with `is_down` telling which virtual keys are held. The
/// keystroke names a numpad digit like the digit above the letters ("1"),
/// so the held VK_NUMPAD* key tells them apart: "num1" fires for the numpad
/// key only. With Num Lock off, Windows sends the navigation key ("end"),
/// recorded as such: it fires for both End keys.
fn spec_with(k: &Keystroke, is_down: impl Fn(u32) -> bool) -> Option<String> {
    let m = &k.modifiers;
    let typed = k.key.to_ascii_lowercase();
    // With Shift held, the keyboard's numpad digits arrive as the navigation
    // key without Shift (Shift + Num 1 is End), recorded as such. Shift with
    // VK_NUMPAD1 itself comes only from software (a macro pad), and
    // RegisterHotKey fires for it as recorded.
    let mut shift = m.shift;
    let key = match win_sys::hotkey::numpad_key(&typed, &is_down) {
        // Alt + a numpad digit types an Alt code (Alt+0233) in every app
        Some(num) if alt_only(m) && win_sys::hotkey::is_numpad_digit(num) => return None,
        Some(num) => num.to_owned(),
        None if win_sys::hotkey::is_key_name(&typed) => typed,
        // GPUI names a digit or letter key by the character it types: "!"
        // for Shift+1 (with Shift taken off), "&" for 1 on AZERTY, "ф" for
        // A on a Cyrillic layout. The key held tells which one it is.
        None => {
            let key = held_digit_or_letter(&is_down)?;
            shift = shift || is_down(VK_SHIFT);
            key
        }
    };
    // Shift alone with a digit or letter would take a character from typing
    if !(m.control || m.alt || m.platform) && key.len() == 1 {
        return None;
    }
    let parts = [(m.control, "ctrl"), (m.alt, "alt"), (shift, "shift"), (m.platform, "win")];
    let mut spec: Vec<&str> = parts.iter().filter(|(on, _)| *on).map(|(_, name)| *name).collect();
    spec.push(&key);
    win_sys::hotkey::normalize(&spec.join("+"))
}

/// VK_SHIFT
const VK_SHIFT: u32 = 0x10;

/// The one top-row digit (VK_0..VK_9) or letter (VK_A..VK_Z) held, by its
/// name ("1", "a"); None when none or several are held
fn held_digit_or_letter(is_down: impl Fn(u32) -> bool) -> Option<String> {
    let mut held = (0x30..=0x39u32).chain(0x41..=0x5A).filter(|&vk| is_down(vk));
    let vk = held.next()?;
    if held.next().is_some() {
        return None;
    }
    char::from_u32(vk).map(|c| c.to_ascii_lowercase().to_string())
}

/// Alt without Ctrl, Shift or Win
fn alt_only(m: &gpui_kit::Modifiers) -> bool {
    m.alt && !(m.control || m.shift || m.platform)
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
        assert_eq!(key_label("alt+win+num1"), "Alt+Win+Num 1");
        assert_eq!(key_label("ctrl+alt+num0"), "Ctrl+Alt+Num 0");
        assert_eq!(key_label("ctrl+numadd"), "Ctrl+Num +");
        assert_eq!(key_label("ctrl+numsubtract"), "Ctrl+Num -");
        assert_eq!(key_label("ctrl+nummultiply"), "Ctrl+Num *");
        assert_eq!(key_label("ctrl+numdivide"), "Ctrl+Num /");
        assert_eq!(key_label("ctrl+numdecimal"), "Ctrl+Num .");
        assert_eq!(key_label("ctrl+alt+end"), "Ctrl+Alt+End");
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

    /// A press as GPUI reports it on Windows, with the virtual keys held
    fn press_with(s: &'static str, held: &'static [u32]) -> Option<String> {
        spec_with(&Keystroke::parse(s).unwrap(), |vk| held.contains(&vk))
    }

    #[test]
    fn a_numpad_digit_records_the_numpad_key() {
        // Num Lock on: GPUI names VK_NUMPAD1 "1", like the top row
        assert_eq!(press_with("ctrl-alt-1", &[0x61]).as_deref(), Some("ctrl+alt+num1"));
        assert_eq!(press_with("win-alt-0", &[0x60]).as_deref(), Some("alt+win+num0"));
        assert_eq!(press_with("ctrl-alt-9", &[0x69]).as_deref(), Some("ctrl+alt+num9"));
        // The top-row 1 stays "1"
        assert_eq!(press_with("ctrl-alt-1", &[0x31]).as_deref(), Some("ctrl+alt+1"));
        assert_eq!(press_with("ctrl-alt-1", &[]).as_deref(), Some("ctrl+alt+1"));
        // Without a modifier: nothing, as for any key
        assert_eq!(press_with("1", &[0x61]), None);
    }

    #[test]
    fn numlock_off_records_the_navigation_key() {
        // Windows sends VK_END for numpad 1 and VK_DELETE for the decimal key
        assert_eq!(press_with("ctrl-alt-end", &[0x23]).as_deref(), Some("ctrl+alt+end"));
        assert_eq!(press_with("ctrl-alt-delete", &[0x2E]).as_deref(), Some("ctrl+alt+delete"));
        assert_eq!(press_with("ctrl-alt-up", &[0x26]).as_deref(), Some("ctrl+alt+up"));
    }

    #[test]
    fn numpad_operators_record_their_own_names() {
        assert_eq!(press_with("ctrl-alt-+", &[0x6B]).as_deref(), Some("ctrl+alt+numadd"));
        assert_eq!(press_with("ctrl-alt--", &[0x6D]).as_deref(), Some("ctrl+alt+numsubtract"));
        assert_eq!(press_with("ctrl-alt-*", &[0x6A]).as_deref(), Some("ctrl+alt+nummultiply"));
        assert_eq!(press_with("ctrl-alt-/", &[0x6F]).as_deref(), Some("ctrl+alt+numdivide"));
        assert_eq!(press_with("ctrl-alt-.", &[0x6E]).as_deref(), Some("ctrl+alt+numdecimal"));
        assert_eq!(press_with("ctrl-alt-,", &[0x6E]).as_deref(), Some("ctrl+alt+numdecimal"));
        // Shift does not change these keys, so it may be part of the shortcut
        assert_eq!(press_with("ctrl-shift-+", &[0x6B]).as_deref(), Some("ctrl+shift+numadd"));
        // The same characters from the main keyboard are no keys to record
        for s in ["ctrl-alt-+", "ctrl-alt--", "ctrl-alt-*", "ctrl-alt-/", "ctrl-alt-."] {
            assert_eq!(press_with(s, &[]), None, "{s}");
        }
    }

    #[test]
    fn shift_with_a_numpad_digit() {
        // The keyboard: Windows turns Shift + Num 1 into End without Shift
        assert_eq!(press_with("ctrl-end", &[0x23]).as_deref(), Some("ctrl+end"));
        // Software that sends VK_NUMPAD1 with Shift: fires as recorded
        assert_eq!(press_with("ctrl-shift-1", &[0x61]).as_deref(), Some("ctrl+shift+num1"));
        assert_eq!(press_with("ctrl-shift-.", &[0x6E]).as_deref(), Some("ctrl+shift+numdecimal"));
    }

    #[test]
    fn alt_alone_with_a_numpad_digit_is_not_recorded() {
        // Alt codes (Alt+0233) stay with the apps
        assert_eq!(press_with("alt-1", &[0x61]), None);
        assert_eq!(press_with("alt-0", &[0x60]), None);
        // Other modifiers with Alt, the top row, the operators: allowed
        assert_eq!(press_with("ctrl-alt-1", &[0x61]).as_deref(), Some("ctrl+alt+num1"));
        assert_eq!(press_with("win-alt-1", &[0x61]).as_deref(), Some("alt+win+num1"));
        assert_eq!(press_with("alt-1", &[0x31]).as_deref(), Some("alt+1"));
        assert_eq!(press_with("alt-+", &[0x6B]).as_deref(), Some("alt+numadd"));
        assert_eq!(press_with("alt-.", &[0x6E]).as_deref(), Some("alt+numdecimal"));
    }

    #[test]
    fn shift_with_a_top_row_digit_records_the_digit() {
        // GPUI reports Shift+1 as "!" without Shift (UK Shift+3: "£")
        assert_eq!(press_with("ctrl-!", &[0x31, 0x10]).as_deref(), Some("ctrl+shift+1"));
        assert_eq!(press_with("alt-£", &[0x33, 0x10]).as_deref(), Some("alt+shift+3"));
        assert_eq!(press_with("ctrl-alt-)", &[0x30, 0x10]).as_deref(), Some("ctrl+alt+shift+0"));
        // Shift alone with a digit or letter types a character: not recorded
        assert_eq!(press_with("!", &[0x31, 0x10]), None);
        assert_eq!(press_with("shift-a", &[0x41, 0x10]), None);
        assert_eq!(press_with("shift-f9", &[0x78, 0x10]).as_deref(), Some("shift+f9"));
    }

    #[test]
    fn other_layouts_record_the_key_held() {
        // AZERTY: the top-row 1 types "&"
        assert_eq!(press_with("ctrl-alt-&", &[0x31]).as_deref(), Some("ctrl+alt+1"));
        // A Cyrillic layout: A types "ф"
        assert_eq!(press_with("ctrl-alt-ф", &[0x41]).as_deref(), Some("ctrl+alt+a"));
        // A character from some other key: nothing
        assert_eq!(press_with("ctrl-alt-&", &[]), None);
        assert_eq!(press_with("ctrl-alt-&", &[0x31, 0x32]), None);
    }

    #[test]
    fn the_top_row_wins_over_a_numpad_key_held_down() {
        assert_eq!(press_with("ctrl-alt-1", &[0x61, 0x31]).as_deref(), Some("ctrl+alt+1"));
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

//! Settings > Shortcut keys (issue #867): a system-wide key for each action
//! of [`ipc::HotkeyAction`] the user gave one, held by the resident
//! process. The actions themselves are CoreState::hotkey_pressed.

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use ipc::HotkeyAction;

/// What a key press runs, on the key's own thread
pub type OnPress = Arc<dyn Fn(HotkeyAction) + Send + Sync>;

/// The keys registered now: action -> (its key, the registration)
static HELD: Mutex<BTreeMap<HotkeyAction, (String, win_sys::hotkey::Hotkey)>> = Mutex::new(BTreeMap::new());

/// The key each action should have: `keys` (Settings.hotkeys) written one
/// way, in [`HotkeyAction::ALL`]'s order. An action whose key an action
/// before it has already is in the second list; a name this version does not
/// know, or a text that is not a key, is left out.
fn wanted(keys: &BTreeMap<String, String>) -> (Vec<(HotkeyAction, String)>, Vec<HotkeyAction>) {
    let mut out: Vec<(HotkeyAction, String)> = Vec::new();
    let mut taken = Vec::new();
    for action in HotkeyAction::ALL {
        let Some(spec) = keys.get(action.as_str()).filter(|s| !s.is_empty()) else { continue };
        let Some(spec) = win_sys::hotkey::normalize(spec) else {
            tracing::warn!("shortcut key for {}: {spec:?} is not a key", action.as_str());
            continue;
        };
        if out.iter().any(|(_, s)| *s == spec) {
            taken.push(action);
        } else {
            out.push((action, spec));
        }
    }
    (out, taken)
}

/// Registers the keys saved (`keys`: Settings.hotkeys); a key that did not
/// change stays registered. Returns the names of the actions whose key is
/// not in force: another program holds it, or an action before it has it.
pub fn apply(keys: &BTreeMap<String, String>, on_press: &OnPress) -> Vec<String> {
    let (wanted, mut failed) = wanted(keys);
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    // Changed or removed keys go first: another action may take one of them
    held.retain(|action, (spec, _)| wanted.iter().any(|(a, s)| a == action && s == spec));
    for (action, spec) in wanted {
        if held.contains_key(&action) {
            continue;
        }
        let on_press = on_press.clone();
        match win_sys::hotkey::Hotkey::register(&spec, move || on_press(action)) {
            Ok(key) => {
                tracing::info!("shortcut key for {}: {spec}", action.as_str());
                held.insert(action, (spec, key));
            }
            Err(e) => {
                tracing::warn!("shortcut key for {}: {spec}: {e}", action.as_str());
                failed.push(action);
            }
        }
    }
    if held.is_empty() {
        tracing::info!("shortcut keys: none");
    }
    failed.sort();
    failed.into_iter().map(|a| a.as_str().to_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs.iter().map(|(a, k)| ((*a).to_owned(), (*k).to_owned())).collect()
    }

    #[test]
    fn a_key_two_actions_share_stays_with_the_first() {
        let (want, taken) = wanted(&keys(&[
            ("noise_cancellation", "Alt+Win+N"),
            ("resync", "ctrl+alt+r"),
            ("noise_transparency", "win+alt+n"),
            ("mic_mute", ""),
            ("from_a_newer_version", "ctrl+alt+x"),
            ("next_device", "ctrl+tab"),
        ]));
        assert_eq!(
            want,
            [
                (HotkeyAction::Resync, "ctrl+alt+r".to_owned()),
                (HotkeyAction::NoiseCancellation, "alt+win+n".to_owned())
            ]
        );
        assert_eq!(taken, [HotkeyAction::NoiseTransparency]);
    }
}

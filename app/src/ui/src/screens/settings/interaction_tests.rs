//! Settings > Keyboard shortcuts (issue #867): a row's button records the
//! next shortcut pressed; Esc and keys that are no shortcut change nothing;
//! the remove button clears the row. The noise control rows show only where
//! they can work. Settings' tabs: the update notice opens Updates, another
//! tab ends a recording.

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, TestAppContext};
use serde_json::{Value, json};

use super::*;
use crate::testing::{Harness, click_at, snapshot};

/// Settings on Shortcuts, in developer mode (every row shows)
fn open(cx: &mut TestAppContext, hotkeys: Value) -> (Harness, AnyWindowHandle, Entity<Settings>) {
    open_with(cx, hotkeys, true, None)
}

fn open_with(
    cx: &mut TestAppContext,
    hotkeys: Value,
    developer_mode: bool,
    buds: Option<Value>,
) -> (Harness, AnyWindowHandle, Entity<Settings>) {
    let mut s = snapshot();
    s["settings"]["hotkeys"] = hotkeys;
    s["settings"]["developer_mode"] = developer_mode.into();
    if let Some(buds) = buds {
        s["stream"]["buds"] = buds;
    }
    let mut h = Harness::start(cx, s);
    let (w, view) = h.open_sized(cx, (1000., 2400.), |window, cx| cx.new(|cx| Settings::new(window, cx)));
    select(&mut h, cx, &view, Tab::Shortcuts);
    (h, w, view)
}

fn select(h: &mut Harness, cx: &mut TestAppContext, view: &Entity<Settings>, tab: Tab) {
    cx.update(|cx| view.update(cx, |v, cx| v.select_tab(tab, cx)));
    h.settle(cx);
}

fn tab(view: &Entity<Settings>, cx: &TestAppContext) -> Tab {
    cx.read(|cx| view.read(cx).tab)
}

fn click(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, id: &str) {
    let at = h.on(cx, w, |window, _| window.find(SharedString::from(id.to_owned())).bounds().center());
    h.on(cx, w, |window, cx| click_at(window, at, cx));
}

fn saved_keys(h: &Harness) -> Value {
    h.calls("settings.set").last().map(|p| p["settings"]["hotkeys"].clone()).expect("settings were saved")
}

fn recording(view: &Entity<Settings>, cx: &TestAppContext) -> Option<HotkeyAction> {
    cx.read(|cx| view.read(cx).recording)
}

fn shows(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, id: &str) -> bool {
    h.on(cx, w, |window, _| window.try_find(SharedString::from(id.to_owned())).is_some())
}

#[gpui_kit::test]
fn developer_mode_shows_every_noise_row(cx: &mut TestAppContext) {
    let (mut h, w, _view) = open(cx, json!({}));
    for id in ["key-noise_cancellation", "key-noise_cycle", "key-noise_off"] {
        assert!(shows(&mut h, cx, w, id), "{id}");
    }
}

#[gpui_kit::test]
fn no_noise_rows_without_noise_control(cx: &mut TestAppContext) {
    let (mut h, w, _view) = open_with(cx, json!({"resync": "ctrl+alt+r"}), false, None);
    assert!(shows(&mut h, cx, w, "key-resync"));
    assert!(!shows(&mut h, cx, w, "key-noise_cancellation"));
    assert!(!shows(&mut h, cx, w, "key-noise_off"));
}

#[gpui_kit::test]
fn a_noise_key_set_earlier_keeps_the_rows(cx: &mut TestAppContext) {
    let (mut h, w, _view) = open_with(cx, json!({"noise_cycle": "win+alt+n"}), false, None);
    click(&mut h, cx, w, "key-clear-noise_cycle");
    assert_eq!(saved_keys(&h), json!({}));
}

#[gpui_kit::test]
fn earbuds_with_noise_control_show_the_rows(cx: &mut TestAppContext) {
    let buds = json!({"noise_modes": ["off", "noise_cancellation"], "charging": false});
    let (mut h, w, _view) = open_with(cx, json!({}), false, Some(buds));
    assert!(shows(&mut h, cx, w, "key-noise_off"));
}

#[gpui_kit::test]
fn a_row_records_the_shortcut_pressed(cx: &mut TestAppContext) {
    let (mut h, w, view) = open(cx, json!({"resync": "ctrl+alt+r"}));
    click(&mut h, cx, w, "key-noise_cancellation");
    assert_eq!(recording(&view, cx), Some(HotkeyAction::NoiseCancellation));
    // No modifier, or a key a shortcut cannot end with: still waiting
    h.key(cx, w, "n");
    h.key(cx, w, "ctrl-tab");
    assert_eq!(recording(&view, cx), Some(HotkeyAction::NoiseCancellation));
    assert!(h.calls("settings.set").is_empty());
    h.key(cx, w, "shift-alt-n");
    assert_eq!(recording(&view, cx), None);
    assert_eq!(saved_keys(&h), json!({"resync": "ctrl+alt+r", "noise_cancellation": "alt+shift+n"}));
}

/// The press comes from the test, not the keyboard: no VK_NUMPAD* key is
/// held, so a digit is the one above the letters and a "+" no key at all
/// (the numpad's own keys: shortcut_keys' tests)
#[gpui_kit::test]
fn a_digit_from_the_main_keyboard_stays_a_digit(cx: &mut TestAppContext) {
    let (mut h, w, view) = open(cx, json!({"resync": "ctrl+alt+num1"}));
    click(&mut h, cx, w, "key-mic_mute");
    h.key(cx, w, "ctrl-alt-+");
    h.key(cx, w, "ctrl-alt--");
    assert_eq!(recording(&view, cx), Some(HotkeyAction::MicMute));
    h.key(cx, w, "ctrl-alt-1");
    assert_eq!(recording(&view, cx), None);
    assert_eq!(saved_keys(&h), json!({"resync": "ctrl+alt+num1", "mic_mute": "ctrl+alt+1"}));
}

#[gpui_kit::test]
fn esc_leaves_the_shortcut_as_it_was(cx: &mut TestAppContext) {
    let (mut h, w, view) = open(cx, json!({"mic_mute": "ctrl+alt+m"}));
    click(&mut h, cx, w, "key-mic_mute");
    h.key(cx, w, "escape");
    assert_eq!(recording(&view, cx), None);
    assert!(h.calls("settings.set").is_empty());
    // A second click on the row that records stops it too
    click(&mut h, cx, w, "key-mic_mute");
    click(&mut h, cx, w, "key-mic_mute");
    assert_eq!(recording(&view, cx), None);
}

#[gpui_kit::test]
fn the_remove_button_clears_the_row(cx: &mut TestAppContext) {
    let (mut h, w, _view) = open(cx, json!({"resync": "ctrl+alt+r", "noise_adaptive": "win+alt+3"}));
    click(&mut h, cx, w, "key-clear-noise_adaptive");
    assert_eq!(saved_keys(&h), json!({"resync": "ctrl+alt+r"}));
}

#[gpui_kit::test]
fn another_tab_ends_the_recording(cx: &mut TestAppContext) {
    let (mut h, w, view) = open(cx, json!({}));
    click(&mut h, cx, w, "key-resync");
    assert_eq!(recording(&view, cx), Some(HotkeyAction::Resync));
    select(&mut h, cx, &view, Tab::General);
    assert_eq!(recording(&view, cx), None);
}

#[gpui_kit::test]
fn the_update_notice_opens_the_updates_tab(cx: &mut TestAppContext) {
    let mut h = Harness::start(cx, snapshot());
    let (_, view) = h.open_sized(cx, (1000., 1400.), |window, cx| cx.new(|cx| Settings::new(window, cx)));
    h.settle(cx);
    assert_eq!(tab(&view, cx), Tab::General);
    // Asked for while Settings shows
    cx.update(app::update_settings);
    h.settle(cx);
    assert_eq!(tab(&view, cx), Tab::Updates);
}

#[gpui_kit::test]
fn the_update_notice_opens_the_updates_tab_of_a_new_settings(cx: &mut TestAppContext) {
    let mut h = Harness::start(cx, snapshot());
    cx.update(app::update_settings);
    let (_, view) = h.open_sized(cx, (1000., 1400.), |window, cx| cx.new(|cx| Settings::new(window, cx)));
    h.settle(cx);
    assert_eq!(tab(&view, cx), Tab::Updates);
}

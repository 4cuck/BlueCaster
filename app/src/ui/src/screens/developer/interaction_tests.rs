//! Developer's typed fields: digits only where a number goes, held to their
//! range and shown as saved once left or Enter is pressed, the MediaTek
//! commands' hex in capitals, an empty field back to Auto (the old UI's
//! Developer.test.tsx is the spec).

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{AnyWindowHandle, TestAppContext};
use serde_json::json;

use super::*;
use crate::testing::{Harness, snapshot};

fn open(cx: &mut TestAppContext) -> (Harness, AnyWindowHandle, Entity<Developer>) {
    let mut s = snapshot();
    s["settings"]["developer_mode"] = json!(true);
    let mut h = Harness::start(cx, s);
    let (w, dev) = h.open_sized(cx, (1000., 1400.), |window, cx| cx.new(|cx| Developer::new(window, cx)));
    (h, w, dev)
}

/// Shows a tab: only the fields on screen take typing
fn tab(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, d: &Entity<Developer>, tab: Tab) {
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tab(tab, window, cx)));
}

/// Types `text` over field `n`
fn type_into(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, d: &Entity<Developer>, n: Num, text: &str) {
    let input = cx.read(|cx| d.read(cx).input(n).clone());
    h.on(cx, w, |window, cx| {
        input.update(cx, |s, cx| s.focus(window, cx));
        window.press("ctrl-a", cx);
        window.press("backspace", cx);
        window.input(text, cx);
    });
}

/// Shows Stream > LE Audio
fn le_audio(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, d: &Entity<Developer>) {
    tab(h, cx, w, d, Tab::Stream);
    h.on(cx, w, |_, cx| {
        d.update(cx, |d, cx| {
            d.stream_part = StreamPart::LeAudio;
            cx.notify();
        })
    });
}

fn shown(d: &Entity<Developer>, cx: &TestAppContext, n: Num) -> String {
    cx.read(|cx| d.read(cx).input(n).read(cx).value().to_string())
}

fn settings(h: &Harness) -> serde_json::Value {
    h.calls("settings.set").last().map(|p| p["settings"].clone()).expect("settings were saved")
}

#[gpui_kit::test]
fn numbers_take_digits_only_and_are_held_to_their_range(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    tab(&mut h, cx, w, &d, Tab::Stream);
    type_into(&mut h, cx, w, &d, Num::QueueWait, "9x9-9.9");
    assert_eq!(shown(&d, cx, Num::QueueWait), "9999");
    assert!(h.calls("settings.set").is_empty(), "saved while typing");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_overrides"]["queue_max_wait_ms"], 2000);
    assert_eq!(shown(&d, cx, Num::QueueWait), "2000");
    // Raised to its least, empty = the default
    type_into(&mut h, cx, w, &d, Num::QueueWait, "5");
    h.on(cx, w, |window, cx| window.press("tab", cx));
    assert_eq!(settings(&h)["dev_overrides"]["queue_max_wait_ms"], 50);
    assert_eq!(shown(&d, cx, Num::QueueWait), "50");
    type_into(&mut h, cx, w, &d, Num::QueueWait, "");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_overrides"]["queue_max_wait_ms"], 0);
}

#[gpui_kit::test]
fn the_mediatek_fields_and_le_audio_values(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    tab(&mut h, cx, w, &d, Tab::Adapter);
    type_into(&mut h, cx, w, &d, Num::MtkPad, "99999");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["mtk_iso_pad"], 4096);
    type_into(&mut h, cx, w, &d, Num::MtkCommand, " fc00 01 ");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["mtk_command"], "FC00 01");
    assert_eq!(shown(&d, cx, Num::MtkCommand), "FC00 01");
    type_into(&mut h, cx, w, &d, Num::MtkRegister, " 40 01 0000abcd 00000001 ");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["mtk_register"], "40 01 0000ABCD 00000001");
    le_audio(&mut h, cx, w, &d);
    type_into(&mut h, cx, w, &d, Num::LeLatencyPToC, "100");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["le_latency_p_to_c_ms"], 100);
    // RTN 0 is a value of its own, empty is Auto
    type_into(&mut h, cx, w, &d, Num::LeRtnPToC, "0");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["le_rtn_p_to_c"], 0);
    type_into(&mut h, cx, w, &d, Num::LeRtnPToC, "");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["le_rtn_p_to_c"], serde_json::Value::Null);
    // The jitter buffer's margin: 0 is a value of its own, at most 7, empty is the core's 3
    type_into(&mut h, cx, w, &d, Num::LeBufferMargin, "0");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["le_buffer_margin"], 0);
    type_into(&mut h, cx, w, &d, Num::LeBufferMargin, "9");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["le_buffer_margin"], 7);
    assert_eq!(shown(&d, cx, Num::LeBufferMargin), "7");
    type_into(&mut h, cx, w, &d, Num::LeBufferMargin, "");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_debug"]["le_buffer_margin"], serde_json::Value::Null);
    tab(&mut h, cx, w, &d, Tab::Logging);
    type_into(&mut h, cx, w, &d, Num::KeepDays, "1000");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_log"]["keep_days"], 365);
    assert_eq!(shown(&d, cx, Num::KeepDays), "365");
}

#[gpui_kit::test]
fn fast_realign_defaults_on_and_can_be_turned_off(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    le_audio(&mut h, cx, w, &d);

    assert!(cx.read(|cx| d.read(cx).settings(cx).unwrap().le_fast_realign));
    assert!(shows(&mut h, cx, w, "lc3-fast-realign"));
    h.on(cx, w, |window, cx| window.click("lc3-fast-realign", cx));
    h.settle(cx);
    assert_eq!(settings(&h)["le_fast_realign"], false);
}

#[gpui_kit::test]
fn the_log_note_is_held_to_200_characters(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    tab(&mut h, cx, w, &d, Tab::Logging);
    let note = cx.read(|cx| d.read(cx).note.clone());
    h.on(cx, w, |window, cx| {
        note.update(cx, |s, cx| s.focus(window, cx));
        window.input(&"m".repeat(210), cx);
    });
    assert_eq!(cx.read(|cx| note.read(cx).value().chars().count()), 200);
}

#[gpui_kit::test]
fn the_tws_tab_reads_the_earbuds_mixer_while_it_is_shown(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    assert!(!h.methods().iter().any(|m| m == "tws.mix"));
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tool(Some(Tool::Tws), window, cx)));
    // Chosen, but not shown before Tools is
    assert!(cx.read(|cx| d.read(cx).tws.is_none()));
    tab(&mut h, cx, w, &d, Tab::Tools);
    h.settle(cx);
    assert!(h.methods().iter().any(|m| m == "tws.mix"));
    assert!(cx.read(|cx| d.read(cx).tws.is_some()));
    tab(&mut h, cx, w, &d, Tab::Features);
    assert!(cx.read(|cx| d.read(cx).tws.is_none()));
}

#[gpui_kit::test]
fn a_tool_turned_off_in_features_leaves_tools(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tool(Some(Tool::Tws), window, cx)));
    tab(&mut h, cx, w, &d, Tab::Tools);
    h.settle(cx);
    assert!(cx.read(|cx| d.read(cx).tws.is_some()));
    // TWS turned off: Tools shows its first tool, and TWS is gone
    h.edit(cx, |s| s["settings"]["dev_features"]["tws"] = json!(false));
    assert_eq!(cx.read(|cx| d.read(cx).shown_tool(cx)), Some(Tool::Hid));
    assert!(cx.read(|cx| d.read(cx).tws.is_none()));
}

#[gpui_kit::test]
fn the_pc_audio_link_has_its_switch_and_its_tool_only_while_on(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    // Its switch with the other tools' on Tools
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tool(None, window, cx)));
    tab(&mut h, cx, w, &d, Tab::Tools);
    assert!(shows(&mut h, cx, w, "dev-feature-pc-link"));
    h.on(cx, w, |window, cx| window.click("dev-feature-pc-link", cx));
    h.settle(cx);
    assert_eq!(settings(&h)["dev_features"]["pc_link"], false);
    // Off: no tool of its own
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tool(Some(Tool::PcLink), window, cx)));
    assert!(cx.read(|cx| d.read(cx).pc_link.is_none()));
    assert_ne!(cx.read(|cx| d.read(cx).shown_tool(cx)), Some(Tool::PcLink));
    // On: its tool shows while chosen
    h.edit(cx, |s| s["settings"]["dev_features"]["pc_link"] = json!(true));
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tool(Some(Tool::PcLink), window, cx)));
    assert_eq!(cx.read(|cx| d.read(cx).shown_tool(cx)), Some(Tool::PcLink));
    assert!(cx.read(|cx| d.read(cx).pc_link.is_some()));
    assert!(!shows(&mut h, cx, w, "pc-link-host"), "off: no address");
    h.edit(cx, |s| s["settings"]["pc_link"] = json!({"role": "send", "host": "", "port": 51210}));
    assert!(shows(&mut h, cx, w, "pc-link-host") && shows(&mut h, cx, w, "pc-link-port"));
    // Developer mode off: no tools at all
    h.edit(cx, |s| s["settings"]["developer_mode"] = json!(false));
    assert!(!ui_model::view::developer::feature(&cx.read(|cx| d.read(cx).settings(cx)).unwrap(), |f| f.pc_link));
}

/// Types `text` into the search
fn search(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, d: &Entity<Developer>, text: &str) {
    let input = cx.read(|cx| d.read(cx).search.clone());
    h.on(cx, w, |window, cx| {
        input.update(cx, |s, cx| s.focus(window, cx));
        window.press("ctrl-a", cx);
        window.press("backspace", cx);
        window.input(text, cx);
    });
}

/// Whether the last frame has an element with `id`
fn shows(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, id: &str) -> bool {
    let id = SharedString::from(id.to_owned());
    h.on(cx, w, |window, _| window.try_find(id).is_some())
}

#[gpui_kit::test]
fn the_search_shows_a_line_of_another_tab_that_works_in_place(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    assert!(shows(&mut h, cx, w, "dev-feature-crossfeed") && shows(&mut h, cx, w, "dev-reset-all"));
    assert!(!shows(&mut h, cx, w, "dev-keep-bitrate"), "a line of Stream");
    // Two words, in another case, found in Stream's line; the tabs go
    search(&mut h, cx, w, &d, "SLOW bit");
    assert!(shows(&mut h, cx, w, "dev-keep-bitrate"));
    assert!(!shows(&mut h, cx, w, "dev-reset-all") && !shows(&mut h, cx, w, "dev-feature-crossfeed"));
    // The switch is the setting's own
    h.on(cx, w, |window, cx| window.click("dev-keep-bitrate", cx));
    assert_eq!(settings(&h)["dev_overrides"]["keep_bitrate_on_slow_link"], true);
    assert_eq!(cx.read(|cx| d.read(cx).tab), Tab::Features, "the tab stays");
    // Esc in the search empties it: the tab that was open shows again
    let input = cx.read(|cx| d.read(cx).search.clone());
    h.on(cx, w, |window, cx| {
        input.update(cx, |s, cx| s.focus(window, cx));
        window.press("escape", cx);
    });
    assert_eq!(cx.read(|cx| d.read(cx).search.read(cx).value().to_string()), "");
    assert!(shows(&mut h, cx, w, "dev-feature-crossfeed") && shows(&mut h, cx, w, "dev-reset-all"));
    assert!(!shows(&mut h, cx, w, "dev-keep-bitrate"));
}

#[gpui_kit::test]
fn the_search_reads_section_titles_and_finds_fields_vendors_and_nothing(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    h.edit(cx, |s| {
        s["vendors"] = json!([{"id": "oppo", "name": "OPPO", "options": ["every_connection"]}]);
    });
    tab(&mut h, cx, w, &d, Tab::Logging);
    // A section's title finds its every line: Adapters' MediaTek
    search(&mut h, cx, w, &d, "mediatek");
    for id in ["dev-mtk-iso-bulk", "dev-mtk-command-before-reset"] {
        assert!(shows(&mut h, cx, w, id), "{id}");
    }
    assert!(!shows(&mut h, cx, w, "dev-le-realign"), "LE Audio is on Stream");
    // A field found works in place
    search(&mut h, cx, w, &d, "send queue");
    type_into(&mut h, cx, w, &d, Num::QueueWait, "300");
    h.on(cx, w, |window, cx| window.press("enter", cx));
    assert_eq!(settings(&h)["dev_overrides"]["queue_max_wait_ms"], 300);
    // A vendor by its name: its mode and options
    search(&mut h, cx, w, &d, "oppo");
    assert!(shows(&mut h, cx, w, "dev-vendor-oppo") && shows(&mut h, cx, w, "dev-vendor-oppo-every_connection"));
    h.on(cx, w, |window, cx| window.click("dev-vendor-oppo-every_connection", cx));
    assert_eq!(settings(&h)["dev_vendors"]["oppo"]["options"], json!(["every_connection"]));
    // Nothing found: no lines, not the tab's either
    search(&mut h, cx, w, &d, "zzzz");
    assert!(!shows(&mut h, cx, w, "dev-log-health") && !shows(&mut h, cx, w, "dev-vendor-oppo"));
    assert_eq!(cx.read(|cx| d.read(cx).search_words(cx)), ["zzzz"]);
    // Emptied: Logging, as it was
    search(&mut h, cx, w, &d, "");
    assert!(shows(&mut h, cx, w, "dev-log-health") && !shows(&mut h, cx, w, "dev-vendor-oppo"));
}

#[gpui_kit::test]
fn showing_unsupported_features_is_on_debug(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    tab(&mut h, cx, w, &d, Tab::Debug);
    assert!(shows(&mut h, cx, w, "dev-assume-supported") && !shows(&mut h, cx, w, "dev-mtk-iso-bulk"));
    h.on(cx, w, |window, cx| window.click("dev-assume-supported", cx));
    h.settle(cx);
    assert!(cx.read(|cx| app::core(cx).read(cx).store.assume_supported()));
    // Off again: the choice is kept for the whole process, other tests read it
    h.on(cx, w, |window, cx| window.click("dev-assume-supported", cx));
    h.settle(cx);
    assert!(!cx.read(|cx| app::core(cx).read(cx).store.assume_supported()));
}

#[gpui_kit::test]
fn showing_unsupported_features_rewrites_the_state_and_off_reads_the_cores_again(cx: &mut TestAppContext) {
    let (mut h, _, _) = open(cx);
    let le_audio = |cx: &TestAppContext| cx.read(|cx| app::core(cx).read(cx).snap().unwrap().adapter.le_audio);
    let before = le_audio(cx);
    assert_ne!(before, Some(true));
    let asked = h.calls("state.snapshot").len();
    cx.update(|cx| app::core(cx).update(cx, |core, cx| core.assume_supported(true, cx)));
    h.settle(cx);
    assert_eq!(le_audio(cx), Some(true));
    assert_eq!(h.calls("state.snapshot").len(), asked);
    cx.update(|cx| app::core(cx).update(cx, |core, cx| core.assume_supported(false, cx)));
    h.settle(cx);
    assert_eq!(h.calls("state.snapshot").len(), asked + 1);
    assert_eq!(le_audio(cx), before);
}

#[gpui_kit::test]
fn the_tools_page_offers_its_switches_with_no_tool_on(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    h.edit(cx, |s| {
        s["settings"]["dev_features"] = json!({});
        s["settings"]["hid_host"] = json!(false);
    });
    h.on(cx, w, |window, cx| d.update(cx, |d, cx| d.select_tab(Tab::Tools, window, cx)));
    assert_eq!(cx.read(|cx| d.read(cx).shown_tool(cx)), None);
    assert!(shows(&mut h, cx, w, "dev-feature-tws"));
    h.on(cx, w, |window, cx| window.click("dev-feature-tws", cx));
    assert_eq!(settings(&h)["dev_features"]["tws"], true);
}

#[gpui_kit::test]
fn each_topic_has_its_tab(cx: &mut TestAppContext) {
    let (mut h, w, d) = open(cx);
    // Features: every group at once
    for id in ["dev-feature-crossfeed", "dev-feature-tray-battery", "dev-include-alphas"] {
        assert!(shows(&mut h, cx, w, id), "{id}");
    }
    tab(&mut h, cx, w, &d, Tab::Stream);
    assert!(shows(&mut h, cx, w, "dev-feature-developer-codecs") && !shows(&mut h, cx, w, "dev-packet-dump"));
    tab(&mut h, cx, w, &d, Tab::Adapter);
    for id in ["dev-feature-realtek-package-patch", "dev-adapter-filter", "dev-mtk-iso-bulk"] {
        assert!(shows(&mut h, cx, w, id), "{id}");
    }
    tab(&mut h, cx, w, &d, Tab::Logging);
    assert!(shows(&mut h, cx, w, "dev-packet-dump"));
    tab(&mut h, cx, w, &d, Tab::Debug);
    for id in ["dev-assume-supported", "dev-feature-services", "dev-feature-pairing-keys", "dev-keys-compare"] {
        assert!(shows(&mut h, cx, w, id), "{id}");
    }
}

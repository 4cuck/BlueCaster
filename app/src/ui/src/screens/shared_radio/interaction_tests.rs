//! Share with Windows: the scan, typed addresses, the switch and removal

use gpui_kit::test::TestWindowExt as _;
use gpui_kit::{SharedString, TestAppContext};
use serde_json::json;

use super::*;
use crate::testing::{Harness, snapshot};

/// Share with Windows (experimental), in developer mode on a WinUSB adapter:
/// a scan lists what it found, Add puts a peripheral on the list (not one
/// whose address changes), a typed address is added with Enter, the switch
/// turns sharing on with the adapter, and a peripheral is removed again.
/// Without developer mode the section is gone.
#[gpui_kit::test]
fn peripherals_to_share_are_found_typed_and_removed(cx: &mut TestAppContext) {
    use crate::testing::Answer;
    let mut s = snapshot();
    s["settings"]["developer_mode"] = json!(true);
    s["settings"]["dev_features"]["peripherals"] = json!(true);
    s["adapter"]["adapters"] = json!([{
        "instance_id": "USB\\VID_8087&PID_0033\\1", "vid": 0x8087, "pid": 0x0033, "display_name": "AX210",
        "device_name": "", "vendor": "Intel", "driver": "winusb", "driver_service": "WinUSB", "firmware_files": []
    }]);
    let mut h = Harness::start(cx, s);
    let (w, a) = h.open_sized(cx, (1000., 2400.), |window, cx| cx.new(|cx| SharedRadio::new(window, cx)));
    let saved = |h: &Harness| h.calls("settings.set").last().map(|p| p["settings"].clone()).expect("saved");
    let peers = |h: &Harness| saved(h)["shared_radio_peers"].clone();
    let id = |s: &str| SharedString::from(s.to_owned());

    // The scan: busy until it answers, then its peripherals
    h.answer("shared_radio.scan", Answer::Hold);
    h.on(cx, w, |window, cx| window.click("shared-scan", cx));
    assert_eq!(h.calls("shared_radio.scan"), [json!({"seconds": 8})]);
    assert!(cx.read(|cx| a.read(cx).shared_scanning));
    let found = json!([
        {"address": "AC:8E:BD:28:83:A3", "name": "Xbox Wireless Controller", "rssi": -52, "appearance": 964,
         "random": false, "connectable": true},
        {"address": "5A:01:02:03:04:05", "name": "", "rssi": -80, "appearance": 0, "random": true, "connectable": true},
        {"address": "11:22:33:44:55:66", "name": "", "rssi": -90, "appearance": 0, "random": false, "connectable": false}
    ]);
    h.release(cx, "shared_radio.scan", Ok(found));
    assert!(!cx.read(|cx| a.read(cx).shared_scanning));
    assert_eq!(cx.read(|cx| a.read(cx).shared_found.as_ref().map(Vec::len)), Some(2));
    // A changing address cannot be added
    assert_eq!(h.on(cx, w, |window, _| window.find(id("shared-add-5A:01:02:03:04:05")).disabled()), Some(true));
    h.on(cx, w, |window, cx| window.click(id("shared-add-AC:8E:BD:28:83:A3"), cx));
    assert_eq!(peers(&h), json!([{"address": "AC:8E:BD:28:83:A3", "name": "Xbox Wireless Controller"}]));
    assert_eq!(saved(&h)["shared_radio_adapter"], json!("8087:0033"));
    // Listed: Added, and not again
    assert_eq!(h.on(cx, w, |window, _| window.find(id("shared-add-AC:8E:BD:28:83:A3")).disabled()), Some(true));

    // A typed address, with Enter; the box is emptied
    let input = cx.read(|cx| a.read(cx).shared_input.clone());
    h.on(cx, w, |window, cx| input.update(cx, |s, cx| s.focus(window, cx)));
    h.type_text(cx, w, "f3:11:22:33:44:55");
    h.key(cx, w, "enter");
    assert_eq!(peers(&h)[1], json!({"address": "F3:11:22:33:44:55", "name": ""}));
    assert_eq!(cx.read(|cx| input.read(cx).value().to_string()), "");

    // On, with the adapter
    h.on(cx, w, |window, cx| window.click("shared-radio", cx));
    assert_eq!(
        (&saved(&h)["shared_radio_enabled"], &saved(&h)["shared_radio_adapter"]),
        (&json!(true), &json!("8087:0033"))
    );

    // Removed
    h.on(cx, w, |window, cx| window.click(id("shared-remove-AC:8E:BD:28:83:A3"), cx));
    assert_eq!(peers(&h), json!([{"address": "F3:11:22:33:44:55", "name": ""}]));

    // Developer mode off: the section is gone, the list kept
    h.edit(cx, |s| s["settings"]["developer_mode"] = json!(false));
    assert!(h.on(cx, w, |window, _| window.try_find("shared-radio").is_none()));

    // Developer mode without Features > Peripherals (the tool shown for
    // keyboards and mice alone): the core does not share, so no switch
    h.edit(cx, |s| {
        s["settings"]["developer_mode"] = json!(true);
        s["settings"]["dev_features"]["peripherals"] = json!(false);
        s["settings"]["hid_host"] = json!(true);
    });
    assert!(h.on(cx, w, |window, _| window.try_find("shared-radio").is_none()));
    h.edit(cx, |s| s["settings"]["dev_features"]["peripherals"] = json!(true));
    assert!(h.on(cx, w, |window, _| window.try_find("shared-radio").is_some()));
}

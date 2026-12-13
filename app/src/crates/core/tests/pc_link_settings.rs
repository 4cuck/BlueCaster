//! PC audio link from settings written before pairing existed (the first
//! stage: a `pc_link` object with only role, host and port), and from
//! settings without `pc_link`: they load, the send role shows that it is not
//! paired, and the key file is made only while the link is in force. Run as
//! the service does at its start: the store set, then the settings applied.

use std::path::{Path, PathBuf};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use bluecaster_core::pc_link::{FileOwner, PcLink};
use bluecaster_core::settings::Settings;

fn folder(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("bluecaster-pc-link-settings-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The link as the service starts it on `dir`'s settings, and its state
/// after a moment (None: not in force)
fn start(dir: &Path, json: &str) -> (PcLink, Option<ipc::PcLinkState>) {
    // On loopback only: no firewall prompt for the test build
    lan_audio::set_loopback_only();
    std::fs::write(dir.join("settings.json"), json).unwrap();
    let link = PcLink::default();
    let (tx, _rx) = mpsc::channel();
    link.set_store(dir, Arc::new(FileOwner::new(dir, |_| {})));
    let settings = Settings::load(dir);
    link.apply(link.config(&settings), &tx);
    let until = Instant::now() + Duration::from_secs(2);
    let mut state = link.status();
    while state.as_ref().is_none_or(|s| s.error.is_none()) && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
        state = link.status();
    }
    (link, state)
}

const STAGE1: &str = r#""pc_link": {"role": "send", "host": "127.0.0.1", "port": 52250}"#;

#[test]
fn first_stage_settings_load_and_the_send_role_is_not_paired() {
    let dir = folder("stage1-on");
    let json =
        format!(r#"{{"schema_version": 10, "debug_mode": true, "dev_features": {{"pc_link": true}}, {STAGE1}}}"#);
    let (link, state) = start(&dir, &json);
    let s = Settings::load(&dir).pc_link;
    assert_eq!((s.role.as_str(), s.host.as_str(), s.port), ("send", "127.0.0.1", 52250));
    assert!(s.paired.is_empty() && s.send_to.is_empty() && !s.mic && s.mic_output.is_empty());
    let state = state.expect("in force");
    assert_eq!(state.role, "send");
    assert_eq!(state.error.map(|e| e.key).as_deref(), Some("error.pc_link_not_paired"));
    assert_eq!((state.packets, state.answered), (0, false));
    link.stop();
    // In force: this installation's id is kept (the key file exists)
    assert!(bluecaster_core::paths::pc_link_keys_file(&dir).exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn first_stage_settings_without_the_feature_make_no_key_file() {
    for (name, flags) in [
        ("stage1-feature-off", r#""debug_mode": true, "dev_features": {"pc_link": false}"#),
        ("stage1-no-developer-mode", r#""debug_mode": false, "dev_features": {"pc_link": true}"#),
    ] {
        let dir = folder(name);
        let (link, state) = start(&dir, &format!(r#"{{"schema_version": 10, {flags}, {STAGE1}}}"#));
        assert!(state.is_none(), "{name}: {state:?}");
        assert_eq!(Settings::load(&dir).pc_link.role, "send", "{name}: the role is kept");
        link.stop();
        assert!(!bluecaster_core::paths::pc_link_keys_file(&dir).exists(), "{name}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[test]
fn settings_without_pc_link_load_with_the_link_off() {
    for (name, flags) in [
        ("none-feature-on", r#""debug_mode": true, "dev_features": {"pc_link": true}"#),
        ("none-feature-off", r#""debug_mode": false"#),
    ] {
        let dir = folder(name);
        let (link, state) = start(&dir, &format!(r#"{{"schema_version": 10, {flags}}}"#));
        let s = Settings::load(&dir).pc_link;
        assert_eq!((s.role.as_str(), s.port), ("off", ipc::PC_LINK_PORT), "{name}");
        assert!(state.is_none(), "{name}: {state:?}");
        link.stop();
        assert!(!bluecaster_core::paths::pc_link_keys_file(&dir).exists(), "{name}");
        let _ = std::fs::remove_dir_all(dir);
    }
}

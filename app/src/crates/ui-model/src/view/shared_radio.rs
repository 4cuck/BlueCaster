//! Adapter > Share with Windows (experimental) and Diagnostics > Sharing:
//! when sharing is on and shown, what its banner says, the adapters and
//! peripherals it may use, and the Sharing tab's figures and history. The
//! window draws them (app/src/ui: screens/adapter.rs and
//! screens/diagnostics/sharing_panel.rs).

use ipc::{
    AdapterInfo, DriverKind, NearbyLeDevice, Settings, SharedRadioLink, SharedRadioPeer, SharedRadioStatus,
    SharedRadioTransit,
};

use crate::format::parse_address;
use crate::i18n::{js_number, t};
use crate::linkstats::format_bytes;
use crate::series::{js_round, to_fixed};
use crate::t;
use crate::view::adapter::adapter_name;
use crate::view::diagnostics::DASH;

/// The shared radio's list holds at most this many (core settings.rs
/// SHARED_RADIO_MAX_PEERS); Windows connects up to three at a time
pub const SHARED_RADIO_MAX_PEERS: usize = 8;

/// How long the Adapter screen's scan listens
pub const SHARED_SCAN_SECONDS: u32 = 8;

/// The Sharing tab's chart: two minutes of the core's reports (one a second),
/// joined across up to three seconds so 1 Hz reports (~1010 ms) stay one line
pub const HISTORY: usize = 120;
pub const HISTORY_MS: f64 = HISTORY as f64 * 1000.0;
pub const SHARING_GAP_MS: f64 = 3000.0;

/// Sharing runs, or starts with the next classic connection: developer
/// mode, sharing on and peripherals listed
pub fn sharing_on(s: &Settings) -> bool {
    s.developer_mode
        && s.dev_features.peripherals
        && s.shared_radio_enabled
        && !s.shared_radio_adapter.is_empty()
        && !s.shared_radio_peers.is_empty()
}

/// The shared radio transport is currently running (not stopped)
pub fn sharing_running(status: Option<&SharedRadioStatus>) -> bool {
    status.is_some_and(|r| r.state != "stopped")
}

/// Diagnostics > Sharing (and the live banner): shown in developer mode
/// whenever sharing is enabled OR a shared session is still running (turning
/// the switch off applies on the next connection, so live stats stay until it
/// actually stops)
pub fn sharing_tab_shown(s: &Settings, status: Option<&SharedRadioStatus>) -> bool {
    s.developer_mode && s.dev_features.peripherals && (sharing_on(s) || sharing_running(status))
}

/// Share with Windows is offered: developer mode with Features >
/// Peripherals on, as the core applies it (Settings::shared_radio). Not
/// while only keyboards and mice from before Peripherals existed keep the
/// tool reachable: a switch turned on there would not be in force
pub fn shared_radio_offered(s: &Settings) -> bool {
    s.developer_mode && s.dev_features.peripherals
}

/// Share with Windows (experimental): set up while it is offered
/// ([`shared_radio_offered`]), on a WinUSB adapter, and hidden without it
/// (the settings stay, sharing is off)
pub fn shared_radio_shown(offered: bool, winusb: bool, peers: usize) -> bool {
    offered && (winusb || peers > 0)
}

/// A random address that changes (resolvable or non-resolvable private:
/// not the 11 of a static one in its top bits): the broker cannot follow it
pub fn changing_address(d: &NearbyLeDevice) -> bool {
    d.random && d.address.get(..2).and_then(|b| u8::from_str_radix(b, 16).ok()).is_none_or(|b| b >> 6 != 3)
}

/// A listed peripheral's name, else its address
pub fn peer_label(peers: &[SharedRadioPeer], address: &str) -> String {
    peers
        .iter()
        .find(|p| p.address.eq_ignore_ascii_case(address))
        .map(|p| p.name.trim())
        .filter(|n| !n.is_empty())
        .unwrap_or(address)
        .to_owned()
}

/// What the core last reported of a listed peripheral
pub fn link_for<'a>(status: Option<&'a SharedRadioStatus>, address: &str) -> Option<&'a SharedRadioLink> {
    status?.peers.iter().find(|l| l.address.eq_ignore_ascii_case(address))
}

/// The colour of the shared radio's banner
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerTone {
    Info,
    Warn,
    Error,
    Good,
}

/// The shared radio's banner: where sharing is
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SharedRadioBanner {
    pub tone: BannerTone,
    pub title: String,
    pub text: Option<String>,
}

/// What the shared radio's banner says: none while sharing is off and stopped
pub fn shared_radio_banner(s: &Settings, status: Option<&SharedRadioStatus>) -> Option<SharedRadioBanner> {
    if !sharing_tab_shown(s, status) {
        return None;
    }
    let banner = |tone, title: &str, text: Option<String>| SharedRadioBanner { tone, title: t(title), text };
    Some(match status.map(|r| r.state.as_str()) {
        Some("starting") => banner(BannerTone::Info, "ui.adapter.shared_state_starting", None),
        Some("waiting") => {
            banner(BannerTone::Warn, "ui.adapter.shared_state_waiting", Some(t("ui.adapter.shared_waiting")))
        }
        Some("attached") => {
            banner(BannerTone::Good, "ui.adapter.shared_state_attached", Some(t("ui.adapter.shared_attached")))
        }
        Some("connected") => {
            let connected: Vec<String> = status
                .map(|r| r.peers.as_slice())
                .unwrap_or_default()
                .iter()
                .filter(|l| l.connected)
                .map(|l| peer_label(&s.shared_radio_peers, &l.address))
                .collect();
            let text = t!("ui.adapter.shared_connected", connected.join(&t("radio.separator")));
            banner(BannerTone::Good, "ui.adapter.shared_state_connected", Some(text))
        }
        _ => match status.and_then(|r| r.error.as_deref()).filter(|e| !e.is_empty()) {
            Some(error) => banner(BannerTone::Error, "ui.adapter.shared_state_failed", Some(error.to_owned())),
            None if s.hid_host => {
                banner(BannerTone::Warn, "ui.adapter.shared_state_blocked", Some(t("ui.adapter.shared_blocked_hid")))
            }
            None => banner(BannerTone::Info, "ui.adapter.shared_state_idle", Some(t("ui.adapter.shared_idle"))),
        },
    })
}

// ---- Adapter > Share with Windows: the adapter -------------------------------

/// An adapter the shared radio may open: its USB IDs ("8087:0033", what
/// Settings::shared_radio_adapter holds) and its name
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdapterChoice {
    pub value: String,
    pub label: String,
}

/// The adapters the shared radio may open, as it names them: Intel's on
/// WinUSB. The shared transport loads no other vendor's firmware (bt-host
/// runs only the Intel loader before it), and no other chip was tested.
pub fn adapter_choices(list: &[AdapterInfo]) -> Vec<AdapterChoice> {
    list.iter()
        .filter(|a| a.driver == DriverKind::Winusb && a.vendor == "Intel")
        .map(|a| AdapterChoice { value: format!("{:04X}:{:04X}", a.vid, a.pid), label: adapter_name(a) })
        .collect()
}

/// The adapter the shared radio opens: the saved one, else the first on
/// WinUSB ("" without one)
pub fn selected_adapter(s: &Settings, choices: &[AdapterChoice]) -> String {
    let saved = s.shared_radio_adapter.trim();
    if saved.is_empty() { choices.first().map(|c| c.value.clone()).unwrap_or_default() } else { saved.to_owned() }
}

/// The shared radio opens the adapter by its USB IDs: they must name one
/// adapter on WinUSB
pub fn adapter_ok(choices: &[AdapterChoice], selected: &str) -> bool {
    choices.iter().filter(|c| c.value.eq_ignore_ascii_case(selected)).count() == 1
}

/// The adapter list without repeated USB IDs (a select needs each value
/// once; two adapters with the same IDs cannot be told apart anyway)
pub fn unique_choices(choices: &[AdapterChoice]) -> Vec<AdapterChoice> {
    let mut out: Vec<AdapterChoice> = Vec::new();
    for c in choices {
        if !out.iter().any(|o| o.value == c.value) {
            out.push(c.clone());
        }
    }
    out
}

// ---- Adapter > Share with Windows: the peripherals ---------------------------

/// The list has this address (any case)
pub fn is_listed(peers: &[SharedRadioPeer], address: &str) -> bool {
    peers.iter().any(|p| p.address.eq_ignore_ascii_case(address.trim()))
}

/// The list cannot take another one
pub fn peers_full(peers: &[SharedRadioPeer]) -> bool {
    peers.len() >= SHARED_RADIO_MAX_PEERS
}

/// "Peripherals (2 of 8)"
pub fn peers_heading(peers: &[SharedRadioPeer]) -> String {
    t!("ui.adapter.shared_peers", peers.len(), SHARED_RADIO_MAX_PEERS)
}

/// The list with this peripheral added at its end: None when it is not an
/// address, or already listed, or the list is full
pub fn with_peer(peers: &[SharedRadioPeer], address: &str, name: &str) -> Option<Vec<SharedRadioPeer>> {
    let address = parse_address(address)?;
    if is_listed(peers, &address) || peers_full(peers) {
        return None;
    }
    let mut next = peers.to_vec();
    next.push(SharedRadioPeer { address, name: name.trim().to_owned() });
    Some(next)
}

/// The list without this peripheral
pub fn without_peer(peers: &[SharedRadioPeer], address: &str) -> Vec<SharedRadioPeer> {
    peers.iter().filter(|p| !p.address.eq_ignore_ascii_case(address)).cloned().collect()
}

/// A typed address can be added: a BLE address not listed yet, with room
pub fn can_add_typed(peers: &[SharedRadioPeer], typed: &str) -> bool {
    with_peer(peers, typed, "").is_some()
}

/// A listed peripheral's title: its name, else its address
pub fn peer_title(p: &SharedRadioPeer) -> String {
    let name = p.name.trim();
    if name.is_empty() { p.address.clone() } else { name.to_owned() }
}

/// The line under a listed peripheral: its address (when its name is the
/// title) and whether it is connected to Windows
pub fn peer_line(p: &SharedRadioPeer, link: Option<&SharedRadioLink>) -> String {
    let state = if link.is_some_and(|l| l.connected) {
        t("ui.adapter.shared_peer_connected")
    } else {
        t("ui.adapter.shared_peer_idle")
    };
    if p.name.trim().is_empty() { state } else { format!("{} \u{b7} {state}", p.address) }
}

/// The scan's advertisers worth listing: connectable, or named
pub fn listed_nearby(found: Vec<NearbyLeDevice>) -> Vec<NearbyLeDevice> {
    found.into_iter().filter(|d| d.connectable || !d.name.trim().is_empty()).collect()
}

/// A found advertiser can be added: connectable, its address stays, not
/// listed yet, with room
pub fn can_add_found(peers: &[SharedRadioPeer], d: &NearbyLeDevice) -> bool {
    d.connectable && !changing_address(d) && !is_listed(peers, &d.address) && !peers_full(peers)
}

/// A found advertiser's title: its name, else "Unnamed"
pub fn found_title(d: &NearbyLeDevice) -> String {
    let name = d.name.trim();
    if name.is_empty() { t("ui.adapter.shared_unnamed") } else { name.to_owned() }
}

/// The line under a found advertiser: "AA:BB:… · -52 dBm", and why it
/// cannot be shared when its address changes
pub fn found_line(d: &NearbyLeDevice) -> String {
    let line = format!("{} \u{b7} {} dBm", d.address, d.rssi);
    if changing_address(d) { format!("{line} \u{b7} {}", t("ui.adapter.shared_private")) } else { line }
}

// ---- Diagnostics > Sharing: the figures --------------------------------------

/// `toFixed(digits)` without its trailing zeros, as JavaScript's
/// `Number(x.toFixed(digits))` writes it
fn short_fixed(x: f64, digits: usize) -> String {
    let s = to_fixed(x, digits);
    if s.contains('.') { s.trim_end_matches('0').trim_end_matches('.').to_owned() } else { s }
}

/// A connection interval (1.25 ms units) in milliseconds
pub fn interval_text(units: Option<u32>) -> String {
    units.map_or_else(|| DASH.to_owned(), |u| format!("{} ms", short_fixed(f64::from(u) * 1.25, 2)))
}

/// The peripheral latency (connection events)
pub fn latency_text(events: Option<u32>) -> String {
    events.map_or_else(|| DASH.to_owned(), |e| e.to_string())
}

/// A supervision timeout (10 ms units) in seconds
pub fn timeout_text(units: Option<u32>) -> String {
    units.map_or_else(|| DASH.to_owned(), |u| format!("{} s", short_fixed(f64::from(u) * 10.0 / 1000.0, 2)))
}

/// A link's RSSI in dBm
pub fn rssi_text(rssi: Option<i32>) -> String {
    rssi.map_or_else(|| DASH.to_owned(), |r| format!("{r} dBm"))
}

/// How long a peripheral has been connected: "42 s", "3 min 5 s"
pub fn uptime_text(seconds: u32) -> String {
    let m = seconds / 60;
    if m > 0 { format!("{m} min {} s", seconds % 60) } else { format!("{seconds} s") }
}

/// A peripheral's state: connected (for how long) or not
pub fn link_state_text(link: Option<&SharedRadioLink>) -> String {
    match link.filter(|l| l.connected) {
        Some(l) => t!("ui.diag.sh_connected", uptime_text(l.seconds)),
        None => t("ui.diag.sh_not_connected"),
    }
}

/// When a peripheral that is not connected advertised last
pub fn seen_text(link: Option<&SharedRadioLink>) -> String {
    match link.and_then(|l| l.seen) {
        Some(s) => t!("ui.diag.sh_seen_value", s),
        None => t("ui.diag.sh_never"),
    }
}

/// "12 packets, 1.2 KB (3/s)": a link's ACL one way
pub fn traffic_text(packets: u32, bytes: u32, per_second: f64) -> String {
    t!("ui.diag.sh_traffic_value", packets, format_bytes(u64::from(bytes)), js_round(per_second))
}

/// "median 180 µs, p99 900 µs (52 packets)"
pub fn transit_text(transit: Option<&SharedRadioTransit>) -> String {
    match transit {
        Some(tr) => t!("ui.diag.sh_transit_value", tr.median_us, tr.p99_us, tr.packets),
        None => DASH.to_owned(),
    }
}

/// The transit chart's values: microseconds, milliseconds from 1 ms on
pub fn transit_axis(us: f64) -> String {
    if us >= 1000.0 {
        format!("{} ms", short_fixed(us / 1000.0, 1))
    } else {
        format!("{} \u{b5}s", js_number(js_round(us)))
    }
}

// ---- Diagnostics > Sharing: the history --------------------------------------

/// One report's 99th percentiles (µs) for the chart; None: no packet went
/// through in that second
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitSample {
    /// ms since the Unix epoch
    pub time: f64,
    pub audio: Option<f64>,
    pub guest: Option<f64>,
}

/// A connected peripheral's packets a second, each way
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinkRate {
    pub rx: f64,
    pub tx: f64,
}

/// The core's last two minutes of shared radio reports (window-wide: it
/// stays when the tab changes) and each connected link's rates
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SharingHistory {
    samples: Vec<TransitSample>,
    rates: Vec<(String, LinkRate)>,
    last: Option<(f64, SharedRadioStatus)>,
}

impl SharingHistory {
    /// The core's report at `time` (ms): the history and the rates move on.
    /// The same report again within a second is the snapshot changing
    /// elsewhere, not a new one: false, nothing changes. The clock going
    /// back starts the history again.
    pub fn record(&mut self, time: f64, status: &SharedRadioStatus) -> bool {
        if let Some((at, last)) = &self.last {
            if time < *at {
                *self = SharingHistory::default();
            } else if last == status && time - at < 1000.0 {
                return false;
            }
        }
        let p99 = |tr: Option<SharedRadioTransit>| tr.map(|tr| f64::from(tr.p99_us));
        self.samples.push(TransitSample { time, audio: p99(status.audio_transit), guest: p99(status.guest_transit) });
        self.samples.retain(|s| time - s.time < HISTORY_MS);
        if self.samples.len() > HISTORY {
            self.samples.drain(..self.samples.len() - HISTORY);
        }
        if let Some((at, before)) = &self.last
            && time > *at
        {
            let s = (time - at) / 1000.0;
            self.rates = status
                .peers
                .iter()
                .filter(|p| p.connected)
                .filter_map(|p| {
                    let b = before.peers.iter().find(|q| q.address == p.address)?;
                    let rate = LinkRate {
                        rx: f64::from(p.rx_packets.saturating_sub(b.rx_packets)) / s,
                        tx: f64::from(p.tx_packets.saturating_sub(b.tx_packets)) / s,
                    };
                    Some((p.address.clone(), rate))
                })
                .collect();
        }
        self.last = Some((time, status.clone()));
        true
    }

    /// The chart's samples, oldest first
    pub fn samples(&self) -> &[TransitSample] {
        &self.samples
    }

    /// A connected link's rates over the last report
    pub fn rate(&self, address: &str) -> Option<LinkRate> {
        self.rates.iter().find(|(a, _)| a.eq_ignore_ascii_case(address)).map(|(_, r)| *r)
    }
}

/// The transit chart shows: sharing runs and two reports came
pub fn transit_chart_shown(status: Option<&SharedRadioStatus>, history: &SharingHistory) -> bool {
    status.is_some_and(|r| r.state != "stopped") && history.samples().len() > 1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> Settings {
        serde_json::from_value(serde_json::json!({
            "language": "en", "theme": "system", "start_with_windows": false, "start_minimized": false,
            "minimize_to_tray": false, "check_updates_on_startup": true, "include_prereleases": false,
            "media_keys": true, "developer_mode": true, "bt_chip_pid": 0, "bt_chip_fw_stem": "",
            "afh": "auto", "remote_sink": ""
        }))
        .unwrap()
    }

    fn peer(address: &str, name: &str) -> SharedRadioPeer {
        SharedRadioPeer { address: address.into(), name: name.into() }
    }

    fn sharing() -> Settings {
        Settings {
            shared_radio_enabled: true,
            shared_radio_adapter: "8087:0033".into(),
            shared_radio_peers: vec![peer("AC:8E:BD:28:83:A3", "Xbox"), peer("F3:11:22:33:44:55", "")],
            dev_features: ipc::DevFeatures::ALL_ON,
            ..settings()
        }
    }

    fn link(address: &str, connected: bool) -> SharedRadioLink {
        SharedRadioLink {
            address: address.into(),
            connected,
            rssi: Some(-52),
            interval: connected.then_some(6),
            latency: connected.then_some(0),
            timeout: connected.then_some(300),
            tx_packets: 0,
            rx_packets: 0,
            tx_bytes: 0,
            rx_bytes: 0,
            seconds: 0,
            seen: None,
        }
    }

    fn status(state: &str, peers: Vec<SharedRadioLink>) -> SharedRadioStatus {
        SharedRadioStatus { state: state.into(), peers, audio_transit: None, guest_transit: None, error: None }
    }

    fn nearby(address: &str, name: &str, random: bool, connectable: bool) -> NearbyLeDevice {
        NearbyLeDevice { address: address.into(), name: name.into(), rssi: -61, appearance: 0, random, connectable }
    }

    fn adapter(vid: u16, pid: u16, driver: DriverKind) -> AdapterInfo {
        AdapterInfo {
            instance_id: format!("USB\\VID_{vid:04X}&PID_{pid:04X}\\1"),
            vid,
            pid,
            display_name: "AX210".into(),
            device_name: String::new(),
            vendor: "Intel".into(),
            driver,
            driver_service: String::new(),
            realtek_chip: None,
            firmware_present: None,
            firmware_files: vec![],
            firmware_invalid: None,
            firmware_download: false,
            firmware_from_driver: false,
            firmware_driver: false,
            vendor_note: None,
            restart_needed: false,
            le_audio: None,
            address: None,
            bt_version: None,
            windows_name: None,
            driver_firmware: None,
            problem_code: None,
            health: None,
            driver_packages: None,
            firmware_source: None,
        }
    }

    #[test]
    fn sharing_is_on_in_developer_mode_with_peripherals_listed() {
        assert!(sharing_on(&sharing()));
        assert!(!sharing_on(&Settings { developer_mode: false, ..sharing() }));
        assert!(!sharing_on(&Settings { shared_radio_enabled: false, ..sharing() }));
        assert!(!sharing_on(&Settings { shared_radio_peers: vec![], ..sharing() }));
        // Offered in developer mode with Features > Peripherals, as the
        // core applies it
        assert!(shared_radio_offered(&sharing()));
        assert!(!shared_radio_offered(&Settings { developer_mode: false, ..sharing() }));
        let mut legacy = sharing();
        legacy.dev_features.peripherals = false;
        legacy.hid_host = true;
        assert!(!shared_radio_offered(&legacy) && !sharing_on(&legacy));
        // Shown while offered on a WinUSB adapter, or while peripherals are listed
        assert!(shared_radio_shown(true, true, 0));
        assert!(shared_radio_shown(true, false, 1));
        assert!(!shared_radio_shown(true, false, 0));
        assert!(!shared_radio_shown(false, true, 3));
    }

    #[test]
    fn a_changing_random_address_cannot_be_shared() {
        // Public, and static random (11 in the top bits)
        assert!(!changing_address(&nearby("5A:01:02:03:04:05", "", false, true)));
        assert!(!changing_address(&nearby("F3:11:22:33:44:55", "MX Keys", true, true)));
        // Resolvable (01) and non-resolvable (00) private
        assert!(changing_address(&nearby("5A:01:02:03:04:05", "", true, true)));
        assert!(changing_address(&nearby("1A:01:02:03:04:05", "", true, true)));
        assert!(changing_address(&nearby("", "", true, true)));
    }

    #[test]
    fn the_banner_tells_where_sharing_is() {
        let s = sharing();
        assert_eq!(shared_radio_banner(&Settings { shared_radio_enabled: false, ..sharing() }, None), None);
        let idle = shared_radio_banner(&s, None).unwrap();
        assert_eq!((idle.tone, idle.title.as_str()), (BannerTone::Info, "Not running"));
        assert_eq!(idle.text, Some(t("ui.adapter.shared_idle")));
        let b = |r: &SharedRadioStatus| shared_radio_banner(&s, Some(r)).unwrap();
        assert_eq!(b(&status("starting", vec![])).tone, BannerTone::Info);
        assert_eq!(b(&status("waiting", vec![])).tone, BannerTone::Warn);
        assert_eq!(b(&status("attached", vec![])).title, "Ready");
        let connected = b(&status(
            "connected",
            vec![link("AC:8E:BD:28:83:A3", true), link("F3:11:22:33:44:55", true), link("00:00:00:00:00:01", false)],
        ));
        assert_eq!(connected.tone, BannerTone::Good);
        assert_eq!(connected.text.as_deref(), Some("Connected to Windows: Xbox, F3:11:22:33:44:55."));
        let failed = b(&SharedRadioStatus { error: Some("usbip.exe not found".into()), ..status("stopped", vec![]) });
        assert_eq!((failed.tone, failed.text.as_deref()), (BannerTone::Error, Some("usbip.exe not found")));
        assert_eq!(b(&status("stopped", vec![])).tone, BannerTone::Info);
        // LE Audio and hearing aids give way to sharing: not paused for them
        let le = shared_radio_banner(&Settings { le_audio_experimental: true, hearing_aids: true, ..sharing() }, None);
        assert_eq!(le.unwrap().tone, BannerTone::Info);
        // Keyboards and mice on: paused, naming their switch
        let hid_blocked = shared_radio_banner(&Settings { hid_host: true, ..sharing() }, None).unwrap();
        assert_eq!((hid_blocked.tone, hid_blocked.title.as_str()), (BannerTone::Warn, "Paused"));
        assert_eq!(hid_blocked.text, Some(t("ui.adapter.shared_blocked_hid")));
        // Switch turned off while a shared session is still connected: live
        // banner and Sharing tab stay until the session actually stops
        let off = Settings { shared_radio_enabled: false, ..sharing() };
        let still_up = status("connected", vec![link("AC:8E:BD:28:83:A3", true)]);
        assert!(sharing_tab_shown(&off, Some(&still_up)));
        assert_eq!(shared_radio_banner(&off, Some(&still_up)).unwrap().tone, BannerTone::Good);
        assert!(!sharing_tab_shown(&off, Some(&status("stopped", vec![]))));
        assert_eq!(shared_radio_banner(&off, Some(&status("stopped", vec![]))), None);
    }

    #[test]
    fn the_adapter_is_one_on_winusb_named_by_its_usb_ids() {
        // Another vendor's adapter on WinUSB: its firmware would not load
        let realtek = AdapterInfo {
            display_name: "RTL8761BU".into(),
            vendor: "Realtek".into(),
            ..adapter(0x0bda, 0xa729, DriverKind::Winusb)
        };
        let list = [
            adapter(0x8087, 0x0033, DriverKind::Winusb),
            adapter(0x8087, 0x0032, DriverKind::None),
            realtek,
            adapter(0x8087, 0x0026, DriverKind::Winusb),
        ];
        let choices = adapter_choices(&list);
        assert_eq!(choices.iter().map(|c| c.value.as_str()).collect::<Vec<_>>(), ["8087:0033", "8087:0026"]);
        assert_eq!(choices[0].label, "Intel AX210");
        // The saved one, else the first
        assert_eq!(selected_adapter(&sharing(), &choices), "8087:0033");
        assert_eq!(
            selected_adapter(&Settings { shared_radio_adapter: String::new(), ..sharing() }, &choices),
            "8087:0033"
        );
        assert_eq!(selected_adapter(&Settings { shared_radio_adapter: String::new(), ..sharing() }, &[]), "");
        assert!(adapter_ok(&choices, "8087:0033"));
        assert!(!adapter_ok(&choices, "8087:0032"));
        assert!(!adapter_ok(&choices, "0BDA:A729"));
        // Two with the same IDs cannot be told apart
        let twins = adapter_choices(&[list[0].clone(), list[0].clone()]);
        assert!(!adapter_ok(&twins, "8087:0033"));
        assert_eq!(unique_choices(&twins).len(), 1);
    }

    #[test]
    fn peripherals_are_listed_once_up_to_the_limit() {
        let peers = sharing().shared_radio_peers;
        assert!(is_listed(&peers, "ac:8e:bd:28:83:a3"));
        assert_eq!(peers_heading(&peers), "Peripherals (2 of 8)");
        let added = with_peer(&peers, " 5a-01-02-03-04-05 ", " Mouse ").unwrap();
        assert_eq!(added.last(), Some(&peer("5A:01:02:03:04:05", "Mouse")));
        assert_eq!(with_peer(&peers, "AC:8E:BD:28:83:A3", ""), None);
        assert_eq!(with_peer(&peers, "AC:8E:BD:28:83", ""), None);
        assert!(can_add_typed(&peers, "00:11:22:33:44:55"));
        assert!(!can_add_typed(&peers, "not an address"));
        let full: Vec<SharedRadioPeer> = (0..8).map(|i| peer(&format!("00:00:00:00:00:{i:02X}"), "")).collect();
        assert!(peers_full(&full));
        assert!(!can_add_typed(&full, "00:11:22:33:44:55"));
        assert_eq!(without_peer(&peers, "ac:8e:bd:28:83:a3"), vec![peer("F3:11:22:33:44:55", "")]);
        assert_eq!(peer_label(&peers, "AC:8E:BD:28:83:A3"), "Xbox");
        assert_eq!(peer_label(&peers, "F3:11:22:33:44:55"), "F3:11:22:33:44:55");
        assert_eq!(peer_title(&peers[0]), "Xbox");
        assert_eq!(
            peer_line(&peers[0], Some(&link("AC:8E:BD:28:83:A3", true))),
            "AC:8E:BD:28:83:A3 · Connected to Windows"
        );
        assert_eq!(peer_line(&peers[1], None), "Not connected");
    }

    #[test]
    fn the_scan_lists_connectable_or_named_advertisers() {
        let found = listed_nearby(vec![
            nearby("AC:8E:BD:28:83:A3", "Xbox Wireless Controller", false, true),
            nearby("5A:01:02:03:04:05", "", true, true),
            nearby("11:22:33:44:55:66", "", false, false),
            nearby("12:22:33:44:55:66", "Beacon", false, false),
        ]);
        assert_eq!(found.len(), 3);
        let peers = sharing().shared_radio_peers;
        assert!(!can_add_found(&peers, &found[0]), "listed");
        assert!(!can_add_found(&[], &found[1]), "its address changes");
        assert!(!can_add_found(&[], &found[2]), "not connectable");
        assert!(can_add_found(&[], &found[0]));
        assert_eq!(found_title(&found[1]), "Unnamed");
        assert_eq!(found_line(&found[0]), "AC:8E:BD:28:83:A3 · -61 dBm");
        assert_eq!(found_line(&found[1]), "5A:01:02:03:04:05 · -61 dBm · changing address, cannot be shared");
    }

    #[test]
    fn the_sharing_tab_writes_its_figures() {
        assert_eq!(interval_text(Some(6)), "7.5 ms");
        assert_eq!(interval_text(Some(9)), "11.25 ms");
        assert_eq!(interval_text(None), DASH);
        assert_eq!(timeout_text(Some(300)), "3 s");
        assert_eq!(timeout_text(Some(72)), "0.72 s");
        assert_eq!(latency_text(Some(4)), "4");
        assert_eq!(rssi_text(Some(-52)), "-52 dBm");
        assert_eq!(uptime_text(42), "42 s");
        assert_eq!(uptime_text(185), "3 min 5 s");
        let mut l = link("AC:8E:BD:28:83:A3", true);
        l.seconds = 61;
        assert_eq!(link_state_text(Some(&l)), "Connected for 1 min 1 s");
        assert_eq!(link_state_text(None), "Not connected");
        assert_eq!(seen_text(Some(&SharedRadioLink { seen: Some(3), ..link("x", false) })), "3 s ago");
        assert_eq!(seen_text(None), "Not seen");
        assert_eq!(traffic_text(12, 100, 2.5), "12 packets, 100 B (3/s)");
        let tr = SharedRadioTransit { median_us: 180, p99_us: 900, packets: 52 };
        assert_eq!(transit_text(Some(&tr)), "median 180 µs, p99 900 µs (52 packets)");
        assert_eq!(transit_text(None), DASH);
        assert_eq!(transit_axis(900.4), "900 µs");
        assert_eq!(transit_axis(1250.0), "1.3 ms");
        assert_eq!(transit_axis(2000.0), "2 ms");
    }

    #[test]
    fn the_history_keeps_two_minutes_of_reports_and_the_rates() {
        let mut h = SharingHistory::default();
        let mut l = link("AC:8E:BD:28:83:A3", true);
        let mut r = status("connected", vec![l.clone()]);
        r.audio_transit = Some(SharedRadioTransit { median_us: 100, p99_us: 400, packets: 50 });
        assert!(h.record(1000.0, &r));
        // The snapshot changed elsewhere: the same report
        assert!(!h.record(1200.0, &r));
        assert_eq!(h.rate(&l.address), None);
        l.rx_packets = 30;
        l.tx_packets = 10;
        let r2 = status("connected", vec![l.clone()]);
        assert!(h.record(3000.0, &r2));
        assert_eq!(h.rate(&l.address), Some(LinkRate { rx: 15.0, tx: 5.0 }));
        assert_eq!(h.samples()[0].audio, Some(400.0));
        assert_eq!(h.samples()[1].audio, None);
        assert!(transit_chart_shown(Some(&r2), &h));
        assert!(!transit_chart_shown(Some(&status("stopped", vec![])), &h));
        // A disconnected link has no rate
        assert!(h.record(4000.0, &status("attached", vec![SharedRadioLink { connected: false, ..l.clone() }])));
        assert_eq!(h.rate(&l.address), None);
        // An unchanged report a second later is a new one; two minutes at most
        for i in 0..300 {
            assert!(h.record(5000.0 + f64::from(i) * 1000.0, &r2));
        }
        assert_eq!(h.samples().len(), HISTORY);
        assert!(h.samples().first().unwrap().time > 304_000.0 - HISTORY_MS);
    }
}

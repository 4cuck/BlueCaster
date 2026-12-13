//! The Adapter screen's rules: the order of the adapters, their names and
//! ids, the adapter to use, which firmware controls an adapter's card shows,
//! the loader line, AFH's mode and channels, LE Audio's switch, and when the
//! chip tools may run a script. The window draws them (app/src/ui:
//! screens/adapter.rs and chip_tools.rs).

use std::collections::BTreeMap;

use ipc::{
    ActiveAdapter, AdapterInfo, AdapterState, AdapterStatus, DriverKind, LoaderStatus, Msg, RepairAction, ScriptCheck,
    Settings,
};

use crate::chips::{
    AdapterFirmware, CHIP_NOT_REALTEK, ChipSetting, LoaderOutcome, TagStatus, VendorFirmware, chip_target_index,
    is_auto_chip, vendor_firmware,
};
use crate::i18n::t;
use crate::t;

/// The chip setting of `s`
pub fn chip_setting(s: &Settings) -> ChipSetting<'_> {
    ChipSetting { bt_chip_pid: s.bt_chip_pid, bt_chip_fw_stem: &s.bt_chip_fw_stem }
}

/// The adapters BlueCaster can use first (WinUSB), the ones without a driver
/// and then the ones it cannot use at all last
pub fn usable_first(list: &[AdapterInfo]) -> Vec<AdapterInfo> {
    let rank = |a: &AdapterInfo| {
        (if adapter_supported(a) { 0 } else { 3 })
            + match a.driver {
                DriverKind::Winusb => 0,
                DriverKind::None => 2,
                _ => 1,
            }
    };
    let mut sorted = list.to_vec();
    // Stable, as JavaScript's sort
    sorted.sort_by_key(rank);
    sorted
}

fn hex4(n: u16) -> String {
    format!("{n:04X}")
}

/// The adapter BlueCaster has open (AdapterState::active, which the core
/// takes from this list): the listed one with its VID:PID on WinUSB, and of
/// two such the one at `instance` (AdapterState::active_instance)
pub fn is_active_adapter(a: &AdapterInfo, active: Option<&ActiveAdapter>, instance: Option<&str>) -> bool {
    active.is_some_and(|active| a.vid == active.vid && a.pid == active.pid && a.driver == DriverKind::Winusb)
        && instance.is_none_or(|i| a.instance_id.eq_ignore_ascii_case(i))
}

/// Settings::adapter_id names this adapter (any case)
pub fn is_chosen_adapter(a: &AdapterInfo, chosen: &str) -> bool {
    let chosen = chosen.trim();
    !chosen.is_empty() && a.instance_id.to_lowercase() == chosen.to_lowercase()
}

/// The adapter button on a card ([`adapter_use_button`])
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UseButton {
    /// Use this adapter
    Use,
    /// Back to the first one found
    Auto,
}

/// The adapter button on a card on WinUSB: "auto" on the chosen one (back
/// to the first one found), "use" on the others but the one in use while
/// none is chosen, none on the rest
pub fn adapter_use_button(
    a: &AdapterInfo,
    chosen: &str,
    active: Option<&ActiveAdapter>,
    instance: Option<&str>,
) -> Option<UseButton> {
    if a.driver != DriverKind::Winusb {
        return None;
    }
    if is_chosen_adapter(a, chosen) {
        return Some(UseButton::Auto);
    }
    if chosen.trim().is_empty() && is_active_adapter(a, active, instance) {
        return None;
    }
    Some(UseButton::Use)
}

/// A chosen adapter that is not on WinUSB (unplugged, or its driver changed)
pub fn chosen_missing(list: &[AdapterInfo], chosen: &str) -> bool {
    !chosen.trim().is_empty() && !list.iter().any(|a| a.driver == DriverKind::Winusb && is_chosen_adapter(a, chosen))
}

/// The buttons choosing the adapter to use show: once two are on WinUSB or
/// while one is chosen
pub fn show_choice(list: &[AdapterInfo], chosen: &str) -> bool {
    list.iter().filter(|a| a.driver == DriverKind::Winusb).count() > 1 || !chosen.trim().is_empty()
}

/// `s` without the first " (0x0BDA:0xA729)" (any case)
fn without_usb_ids(s: &str) -> String {
    let b = s.as_bytes();
    let hex = |i: usize| b.get(i).is_some_and(u8::is_ascii_hexdigit);
    let is_ids = |i: usize| {
        b.len() >= i + 15
            && b[i] == b'('
            && b[i + 1] == b'0'
            && b[i + 2].eq_ignore_ascii_case(&b'x')
            && (i + 3..i + 7).all(hex)
            && b[i + 7] == b':'
            && b[i + 8] == b'0'
            && b[i + 9].eq_ignore_ascii_case(&b'x')
            && (i + 10..i + 14).all(hex)
            && b[i + 14] == b')'
    };
    match (0..b.len()).find(|&i| is_ids(i)) {
        Some(i) => format!("{}{}", s[..i].trim_end(), &s[i + 15..]),
        None => s.to_owned(),
    }
}

/// `s` without the first " [unsupported]" (any case)
fn without_unsupported(s: &str) -> String {
    const TAG: &str = "[unsupported]";
    match s.to_ascii_lowercase().find(TAG) {
        Some(i) => format!("{}{}", s[..i].trim_end(), &s[i + TAG.len()..]),
        None => s.to_owned(),
    }
}

/// "Realtek Bluetooth 5.3 Adapter (RTL8761BU)": the name Device Manager
/// gives it with the chip (issue #86); before Windows' Bluetooth ever ran
/// it and with no product name of its own, the vendor and chip ("Realtek
/// RTL8761BU"), without the VID:PID the line below shows and the
/// "[unsupported]" tag says
pub fn adapter_name(a: &AdapterInfo) -> String {
    let name = a.windows_name.as_deref().map(str::trim).unwrap_or_default();
    if name.is_empty() {
        let chip = without_unsupported(&without_usb_ids(&a.display_name)).trim().to_owned();
        if a.vendor.is_empty() || chip.to_lowercase().starts_with(&a.vendor.to_lowercase()) {
            return chip;
        }
        return format!("{} {chip}", a.vendor);
    }
    match a.realtek_chip.as_deref().filter(|c| !c.is_empty()) {
        Some(chip) if !name.to_uppercase().contains(&chip.to_uppercase()) => format!("{name} ({chip})"),
        _ => name.to_owned(),
    }
}

/// Where the user's own name of an adapter is kept (Settings.adapter_labels):
/// its address in capitals, or its Windows instance ID while the address is
/// not known (that one changes with the USB port)
pub fn adapter_label_key(a: &AdapterInfo) -> String {
    match a.address.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(address) => address.to_uppercase(),
        None => a.instance_id.clone(),
    }
}

/// The user's own name of an adapter: by its address, else by its instance
/// ID (named before its address was known); None without one
pub fn adapter_label<'a>(a: &AdapterInfo, s: &'a Settings) -> Option<&'a str> {
    label_in(a, &s.adapter_labels)
}

fn label_in<'a>(a: &AdapterInfo, labels: &'a BTreeMap<String, String>) -> Option<&'a str> {
    let by = |k: &str| labels.get(k).map(|l| l.trim()).filter(|l| !l.is_empty());
    by(&adapter_label_key(a)).or_else(|| by(&a.instance_id))
}

/// The adapter's name to show: the user's own, else [`adapter_name`]
pub fn adapter_title(a: &AdapterInfo, s: &Settings) -> String {
    adapter_title_in(a, &s.adapter_labels)
}

/// [`adapter_title`] from Settings.adapter_labels alone
pub fn adapter_title_in(a: &AdapterInfo, labels: &BTreeMap<String, String>) -> String {
    label_in(a, labels).map(str::to_owned).unwrap_or_else(|| adapter_name(a))
}

/// Gives the adapter the user's own name (empty: Windows' again); a name
/// kept by its instance ID moves to its address once that is known
pub fn set_adapter_label(s: &mut Settings, a: &AdapterInfo, label: &str) {
    let key = adapter_label_key(a);
    s.adapter_labels.remove(&a.instance_id);
    let label = label.trim();
    if label.is_empty() {
        s.adapter_labels.remove(&key);
    } else {
        s.adapter_labels.insert(key, label.to_owned());
    }
}

/// "8C:88:4B:46:DD:AE | 0BDA:A729 | v5.1": what is known of it
pub fn adapter_ids(a: &AdapterInfo) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(address) = a.address.as_deref().filter(|s| !s.is_empty()) {
        parts.push(address.to_owned());
    }
    parts.push(format!("{}:{}", hex4(a.vid), hex4(a.pid)));
    if let Some(v) = a.bt_version.as_deref().filter(|s| !s.is_empty()) {
        parts.push(format!("v{v}"));
    }
    parts.join(" | ")
}

/// The firmware box's line for firmware from the vendor's Windows driver:
/// the files and the driver's version ("BT_RAM_CODE_MT7925_1_1_hdr.bin ·
/// Driver 26.40.3.69"); the files only without a version (issue #86)
pub fn driver_firmware_line(a: &AdapterInfo) -> Option<String> {
    let fw = a.driver_firmware.as_ref().filter(|f| !f.files.is_empty())?;
    let files = fw.files.join(", ");
    Some(match fw.version.as_deref().filter(|v| !v.is_empty()) {
        Some(v) => format!("{files} · {}", t!("ui.adapter.driver_version", v)),
        None => files,
    })
}

/// Why adapter_ids lacks the address or the Bluetooth version: neither
/// Windows' Bluetooth (it runs one radio only) nor BlueCaster has
/// used the adapter yet (issue #86); None when both are known
pub fn adapter_ids_hint(a: &AdapterInfo) -> Option<String> {
    let known = |v: &Option<String>| v.as_deref().is_some_and(|s| !s.is_empty());
    if known(&a.address) && known(&a.bt_version) { None } else { Some(t("ui.adapter.ids_unknown")) }
}

/// BlueCaster can stream through it: not a chip whose firmware loader it lacks
/// (MediaTek, Qualcomm). Those need their firmware loaded at every start
/// before they answer as a Bluetooth controller, so they cannot work at all:
/// neither WinUSB nor a firmware download is offered for them (issue #86).
/// Developer mode offers WinUSB anyway, for the chip probe
pub fn adapter_supported(a: &AdapterInfo) -> bool {
    a.vendor_note.as_ref().is_none_or(|n| n.key != "firmware.vendor_unsupported")
}

/// The text of a driver ([`driver_text`]) and its colour
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverText {
    pub text: String,
    pub status: TagStatus,
}

/// The driver the adapter has now, in two names only whatever the adapter
/// and its manufacturer (issue #86): WinUSB, or the "original" one WinUSB
/// replaces (Windows' BTHUSB, or a vendor's own such as MediaTek's filter or
/// a composite device's; the service shows on hover)
pub fn driver_text(d: DriverKind) -> DriverText {
    match d {
        DriverKind::Winusb => DriverText { text: t("ui.adapter.driver_winusb"), status: TagStatus::Good },
        DriverKind::Bluetooth | DriverKind::Other => {
            DriverText { text: t("ui.adapter.driver_original"), status: TagStatus::Warn }
        }
        DriverKind::None => DriverText { text: t("ui.adapter.driver_none"), status: TagStatus::Bad },
    }
}

/// "Replace with WinUSB driver" can be chosen: one BlueCaster cannot use
/// keeps its driver (issue #86), but for the chip probe in developer mode
pub fn assign_enabled(a: &AdapterInfo, developer: bool) -> bool {
    adapter_supported(a) || developer
}

/// The hint under "Replace with WinUSB driver"
pub fn assign_hint(a: &AdapterInfo, developer: bool) -> String {
    t(if assign_enabled(a, developer) { "ui.adapter.assign_short" } else { "ui.adapter.assign_unsupported" })
}

/// The text of adapter.repair's button for `action`, as Windows names it
pub fn repair_label_key(action: RepairAction) -> &'static str {
    match action {
        RepairAction::Enable => "ui.adapter.repair_enable",
        RepairAction::Restart => "ui.adapter.repair_restart",
        RepairAction::MoveDriver => "ui.adapter.repair_move",
        RepairAction::RemovePackages => "ui.adapter.repair_remove_packages",
    }
}

/// The button that removes `n` driver packages
pub fn remove_packages_label(n: usize) -> String {
    t(if n == 1 { "ui.adapter.repair_remove_package" } else { "ui.adapter.repair_remove_packages" })
}

/// The driver packages another tool generated for the adapter that an
/// action removes once the user confirms them (named in its dialog):
/// remove_packages and a restore take every one no other device uses, a
/// move those of the adapter's functions. Empty: the action asks nothing.
pub fn packages_for(a: &AdapterInfo, action: Option<RepairAction>) -> Vec<String> {
    let Some(p) = a.driver_packages.as_ref() else { return Vec::new() };
    p.generated
        .iter()
        .filter(|g| !g.in_use_elsewhere)
        .filter(|g| match action {
            Some(RepairAction::MoveDriver) => g.interface.is_some(),
            Some(RepairAction::RemovePackages) | None => true,
            Some(_) => false,
        })
        .map(|g| g.published.clone())
        .collect()
}

/// One package in the dialog that removes it: what pnputil and Device
/// Manager show ("oem14.inf"), then the name it came with and its maker
pub fn package_line(a: &AdapterInfo, name: &str) -> String {
    let g = a.driver_packages.as_ref().and_then(|p| p.generated.iter().find(|g| g.published == name));
    match g {
        Some(g) => format!("{} ({}, {})", g.published, g.original, g.provider),
        None => name.to_string(),
    }
}

/// Why "Restore original driver" will leave the adapter on WinUSB although
/// nothing in the dialog removes the cause: a generated package another
/// present adapter uses (the message to show), None otherwise
pub fn restore_blocked(a: &AdapterInfo) -> Option<String> {
    let p = a.driver_packages.as_ref()?;
    if p.restore_outlook != Some(ipc::RestoreOutlook::Generated) || !packages_for(a, None).is_empty() {
        return None;
    }
    let used = p.generated.iter().find(|g| g.in_use_elsewhere)?;
    Some(t!("error.driver_package_in_use", &used.published))
}

/// The driver tag's tooltip: the service, and the filter drivers that are
/// not Windows' own (a vendor's with its vendor)
pub fn driver_tooltip(a: &AdapterInfo) -> String {
    let filters: Vec<String> = a
        .driver_packages
        .iter()
        .flat_map(|p| &p.filters)
        .filter(|f| f.kind != ipc::FilterKind::Windows)
        .map(|f| match &f.vendor {
            Some(v) => format!("{} ({v})", f.service),
            None => f.service.clone(),
        })
        .collect();
    if filters.is_empty() {
        a.driver_service.clone()
    } else {
        format!("{}\n{}", a.driver_service, t!("ui.adapter.driver_filters", &filters.join(", ")))
    }
}

/// What the driver box tells about an adapter that does not work
/// (AdapterInfo::health): the message and the repair's button, if one
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HealthLine {
    pub text: String,
    /// The repair and its button's text
    pub fix: Option<(RepairAction, String)>,
}

/// [`HealthLine`] of an adapter; None while nothing keeps it from working.
/// Moving the driver assigns WinUSB, so it is offered only where an
/// assignment is.
pub fn health_line(a: &AdapterInfo, developer: bool) -> Option<HealthLine> {
    let h = a.health.as_ref()?;
    let removable = packages_for(a, Some(RepairAction::RemovePackages)).len();
    let fix = h
        .fix
        .filter(|f| *f != RepairAction::MoveDriver || assign_enabled(a, developer))
        // Nothing left that may be removed: the message alone
        .filter(|f| *f != RepairAction::RemovePackages || removable > 0)
        .map(|f| match f {
            RepairAction::RemovePackages => (f, remove_packages_label(removable)),
            _ => (f, t(repair_label_key(f))),
        });
    Some(HealthLine { text: crate::i18n::tm(Some(&h.message)), fix })
}

/// The line under another vendor's firmware tag that says what to do. One
/// line per card, by precedence:
///
/// 1. nothing while the health line says what keeps the adapter from
///    working: that is the step to take first, and its firmware may well be
///    fine once it runs;
/// 2. the remedy of firmware not found before the start
///    (FirmwareSource::remedy): the very message a start would fail with,
///    which goes by the driver facts (install the vendor's driver, or a
///    version of it with the file);
/// 3. a broken folder file skipped while the firmware came from elsewhere;
/// 4. after a load that failed with no remedy known, or while Intel's files
///    are not there: where the files go (Intel's), or the driver to install.
pub fn firmware_hint(a: &AdapterInfo, outcome: Option<LoaderOutcome>) -> Option<Msg> {
    if a.health.is_some() {
        return None;
    }
    let source = a.firmware_source.as_ref();
    if let Some(remedy) = source.and_then(|s| s.remedy.clone()) {
        return Some(remedy);
    }
    let available = source.is_some_and(|s| s.available);
    if available && let Some(file) = source.and_then(|s| s.rejected_in_folder.first()) {
        return Some(Msg { key: "firmware.file_skipped".into(), args: vec![file.clone()] });
    }
    match vendor_firmware(&AdapterFirmware::from(a)) {
        Some(VendorFirmware::Folder) if outcome != Some(LoaderOutcome::Ok) && !available => {
            Some(Msg::new("firmware.intel_files"))
        }
        Some(VendorFirmware::Driver) if outcome == Some(LoaderOutcome::Failed) && !available => {
            Some(Msg { key: "error.firmware_driver_missing".into(), args: vec![a.vendor.clone()] })
        }
        _ => None,
    }
}

/// The messages an adapter's card shows: its health line and its firmware
/// hint ([`firmware_hint`])
pub fn card_messages(a: &AdapterInfo, outcome: Option<LoaderOutcome>) -> Vec<Msg> {
    a.health.iter().map(|h| h.message.clone()).chain(firmware_hint(a, outcome)).collect()
}

/// The stack's error is on an adapter's card already (its health line, or
/// the firmware remedy a failed start repeats): the page does not show it
/// a second time
pub fn error_on_card(adapters: &[AdapterInfo], loader: Option<&LoaderStatus>, error: &Msg) -> bool {
    adapters.iter().any(|a| {
        let outcome = crate::chips::loader_outcome(&AdapterFirmware::from(a), loader);
        card_messages(a, outcome).iter().any(|m| m == error)
    })
}

/// The "Replug or restart Windows" tag: Windows still has to load the new
/// driver, and no health line says more
pub fn restart_tag(a: &AdapterInfo) -> bool {
    a.restart_needed && a.health.is_none()
}

/// How often the shown list is asked for anew: there is no Refresh button
/// (issue #86) and the core has no device notification, so an adapter
/// plugged in or out shows up by itself
pub const ADAPTER_POLL_MS: u64 = 5000;

/// The card the chip choice goes in (an index into the sorted list); none
/// for an adapter BlueCaster cannot use, the choice then stands on its own
/// below the cards
pub fn chip_card(sorted: &[AdapterInfo]) -> Option<usize> {
    let firmware: Vec<AdapterFirmware> = sorted.iter().map(AdapterFirmware::from).collect();
    chip_target_index(&firmware).filter(|&i| adapter_supported(&sorted[i]))
}

/// Another vendor's adapter: where its firmware comes from, in place of the
/// Realtek chip choice (issue #86) while that is Auto or Not Realtek
pub fn vendor_box(a: &AdapterInfo, s: &Settings) -> bool {
    vendor_firmware(&AdapterFirmware::from(a)).is_some()
        && (is_auto_chip(&chip_setting(s)) || s.bt_chip_pid == CHIP_NOT_REALTEK)
}

/// Realtek's Windows driver has the firmware (issue #86): nothing to do, as
/// for MediaTek. A file in the firmware folder still takes priority, and the
/// chip choice is back once it is set by hand or the firmware did not load.
pub fn driver_firmware(a: &AdapterInfo, s: &Settings, rom_firmware: bool) -> bool {
    a.firmware_from_driver && is_auto_chip(&chip_setting(s)) && !rom_firmware
}

/// The firmware folder's files although the driver has the firmware: the
/// card offers the way back to the driver's
pub fn custom_firmware(a: &AdapterInfo, s: &Settings) -> bool {
    a.firmware_driver && s.realtek_custom_firmware
}

/// The chip the first Realtek adapter has
pub fn detected_chip(adapters: &[AdapterInfo]) -> Option<&str> {
    adapters.iter().find_map(|a| a.realtek_chip.as_deref())
}

/// The hint under the chip choice: none while Auto has found a chip
pub fn chip_hint(s: &Settings, adapters: &[AdapterInfo]) -> Option<String> {
    if is_auto_chip(&chip_setting(s)) && detected_chip(adapters).is_some() {
        None
    } else {
        Some(t("firmware.select_chip"))
    }
}

/// The colour of a status line's dot and text
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Warn,
    Bad,
    Idle,
}

/// The colour of the stack's state (`st-<status>`)
pub fn status_tone(status: AdapterStatus) -> Tone {
    match status {
        AdapterStatus::Ready => Tone::Good,
        AdapterStatus::Initializing => Tone::Warn,
        AdapterStatus::Error => Tone::Bad,
        AdapterStatus::Stopped => Tone::Idle,
    }
}

/// "Bluetooth stack: Ready": the stack's state
pub fn status_text(status: AdapterStatus) -> String {
    let key = match status {
        AdapterStatus::Stopped => "ui.adapter.status_stopped",
        AdapterStatus::Initializing => "ui.adapter.status_initializing",
        AdapterStatus::Ready => "ui.adapter.status_ready",
        AdapterStatus::Error => "ui.adapter.status_error",
    };
    crate::i18n::labelled(&t("ui.adapter.stack"), &t(key))
}

/// A firmware loader's line ([`loader_line`])
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoaderLine {
    pub tone: Tone,
    pub text: String,
    /// The step, in developer mode only
    pub step: Option<String>,
}

/// A firmware loader while the adapter starts (Intel's download), and how it
/// ended: "ready" and its steps in developer mode only
pub fn loader_line(loader: Option<&LoaderStatus>, developer: bool) -> Option<LoaderLine> {
    let l = loader?;
    if !developer && l.ok == Some(true) {
        return None;
    }
    let (tone, mut text) = match l.ok {
        Some(false) => (Tone::Bad, t!("ui.adapter.loader_failed", &l.vendor)),
        Some(true) => (Tone::Good, t!("ui.adapter.loader_ok", &l.vendor)),
        None => (Tone::Warn, t!("ui.adapter.loader_running", &l.vendor)),
    };
    if l.ok.is_none()
        && let Some(p) = l.percent
    {
        text.push_str(&format!(" {p}%"));
    }
    let step = (developer && !l.step.is_empty()).then(|| l.step.clone());
    Some(LoaderLine { tone, text, step })
}

/// "6,11": Wi-Fi channels 1..14, at least one
pub fn parse_afh_channels(s: &str) -> Option<String> {
    let parts: Vec<&str> = s.split(|c: char| c.is_whitespace() || c == ',').filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return None;
    }
    let mut nums: Vec<u8> = Vec::new();
    for p in parts {
        // Number(): "6.0" and "0x6" are whole numbers too
        let n: f64 = if let Some(hex) = p.strip_prefix("0x").or_else(|| p.strip_prefix("0X")) {
            u32::from_str_radix(hex, 16).ok()? as f64
        } else {
            p.parse().ok()?
        };
        if n.fract() != 0. || !(1. ..=14.).contains(&n) {
            return None;
        }
        nums.push(n as u8);
    }
    nums.sort_unstable();
    nums.dedup();
    Some(nums.iter().map(u8::to_string).collect::<Vec<_>>().join(","))
}

/// LE Audio for the whole stack, as Windows has it (issue #86): when an
/// adapter is known to have LE Audio's isochronous channels
pub fn le_audio_toggle_shown(adapter: &AdapterState) -> bool {
    adapter.le_audio == Some(true) || adapter.adapters.iter().any(|a| a.le_audio == Some(true))
}

/// AFH's mode as the section shows it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfhMode {
    Auto,
    Off,
    Manual,
    /// Experimental, developer mode only
    Blend,
}

impl AfhMode {
    /// The value a mode's button saves (Manual saves the typed channels)
    pub fn setting(self) -> &'static str {
        match self {
            AfhMode::Auto => "auto",
            AfhMode::Off => "off",
            AfhMode::Manual => "manual",
            AfhMode::Blend => "blend-medium",
        }
    }
}

/// "blend-mild" / "-medium" / "-strong" -> "mild", ...
pub fn afh_strictness(afh: &str) -> Option<&str> {
    afh.strip_prefix("blend-").filter(|s| !s.is_empty())
}

/// "blend-*" is experimental, developer mode only; without it the stack runs
/// Auto, and so it shows
pub fn afh_mode(afh: &str, developer: bool) -> AfhMode {
    match afh {
        "auto" => AfhMode::Auto,
        "off" => AfhMode::Off,
        _ if afh_strictness(afh).is_some() => {
            if developer {
                AfhMode::Blend
            } else {
                AfhMode::Auto
            }
        }
        _ => AfhMode::Manual,
    }
}

/// Typed channels that are no list of Wi-Fi channels (an empty box is none)
pub fn afh_channels_bad(manual: bool, channels: &str) -> bool {
    manual && !channels.trim().is_empty() && parse_afh_channels(channels).is_none()
}

/// The Wi-Fi channels the running stack avoids now, from its last link
/// sample ("6, 11" -> "6,11"; empty while none or no stack runs)
pub fn afh_avoided(last_sample: Option<&str>) -> String {
    last_sample.map(|s| s.split_whitespace().collect::<String>()).unwrap_or_default()
}

/// One box for the channels (issue #86): Auto shows what it chose, Off
/// nothing, both read only; Manual takes the user's
pub fn afh_shown(manual: bool, channels: &str, mode: AfhMode, avoided: &str) -> String {
    if manual {
        channels.to_owned()
    } else if matches!(mode, AfhMode::Auto | AfhMode::Blend) {
        avoided.to_owned()
    } else {
        String::new()
    }
}

/// Chip tools: the checked script can run: no error, no line the vendor
/// refuses, and lines that may change the chip only when allowed
pub fn script_runnable(check: Option<&ScriptCheck>, allow_writes: bool) -> bool {
    check.is_some_and(|c| c.errors.is_empty() && c.denied.is_empty() && (c.writes.is_empty() || allow_writes))
}

#[cfg(test)]
mod tests {
    use ipc::Msg;

    use super::*;

    fn adapter(display_name: &str, vendor: &str) -> AdapterInfo {
        AdapterInfo {
            instance_id: "USB\\VID_0BDA&PID_A729\\1".into(),
            vid: 0x0bda,
            pid: 0xa729,
            display_name: display_name.into(),
            device_name: String::new(),
            vendor: vendor.into(),
            driver: DriverKind::Winusb,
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

    fn note(key: &str) -> Option<Msg> {
        Some(Msg { key: key.into(), args: vec![] })
    }

    fn winusb(instance_id: &str, vid: u16, pid: u16) -> AdapterInfo {
        AdapterInfo { instance_id: instance_id.into(), vid, pid, ..adapter("x", "") }
    }

    fn active(vid: u16, pid: u16) -> ActiveAdapter {
        ActiveAdapter {
            display_name: String::new(),
            windows_name: None,
            vid,
            pid,
            vendor: "Intel".into(),
            chip: None,
            bt_version: None,
        }
    }

    // ---- adapter names ----

    #[test]
    fn adapter_labels() {
        let mut a = AdapterInfo { address: None, ..adapter("Bluetooth Controller", "ASUS") };
        let mut s = settings();
        assert_eq!(adapter_label(&a, &s), None);
        // Named while its address is unknown: by the instance ID
        set_adapter_label(&mut s, &a, "  Left dongle ");
        assert_eq!(adapter_label(&a, &s), Some("Left dongle"));
        // The address known: still found, and moved to it when named again
        a.address = Some("aa:bb:cc:dd:ee:ff".into());
        assert_eq!(adapter_label(&a, &s), Some("Left dongle"));
        set_adapter_label(&mut s, &a, "Hub dongle");
        assert_eq!(s.adapter_labels.len(), 1);
        assert_eq!(s.adapter_labels.get("AA:BB:CC:DD:EE:FF").map(String::as_str), Some("Hub dongle"));
        assert_eq!(adapter_title(&a, &s), "Hub dongle");
        // Empty: Windows' name again
        set_adapter_label(&mut s, &a, " ");
        assert!(s.adapter_labels.is_empty());
        assert_eq!(adapter_title(&a, &s), adapter_name(&a));
    }

    #[test]
    fn adapter_names() {
        let a =
            AdapterInfo { realtek_chip: Some("RTL8761BU".into()), ..adapter("RTL8761BU (0x0BDA:0xA729)", "Realtek") };
        // Windows' Bluetooth never ran it: vendor and chip
        assert_eq!(adapter_name(&a), "Realtek RTL8761BU");
        let mtk = AdapterInfo { realtek_chip: None, ..adapter("MediaTek (0x0E8D:0x7925) [unsupported]", "MediaTek") };
        assert_eq!(adapter_name(&mtk), "MediaTek");
        let named = AdapterInfo { windows_name: Some("Realtek Bluetooth 5.3 Adapter".into()), ..a.clone() };
        assert_eq!(adapter_name(&named), "Realtek Bluetooth 5.3 Adapter (RTL8761BU)");
        // The chip once only
        let named = AdapterInfo { windows_name: Some("Realtek RTL8761BU Bluetooth".into()), ..a.clone() };
        assert_eq!(adapter_name(&named), "Realtek RTL8761BU Bluetooth");
        assert_eq!(adapter_ids(&a), "0BDA:A729");
        // A Realtek adapter's USB serial gives the address before any stack ran it
        let addressed = AdapterInfo { address: Some("00:E0:4C:23:99:87".into()), ..a.clone() };
        assert_eq!(adapter_ids(&addressed), "00:E0:4C:23:99:87 | 0BDA:A729");
        assert_eq!(adapter_ids_hint(&addressed).as_deref(), Some("Shown once this adapter has been used."));
        let known = AdapterInfo { bt_version: Some("5.1".into()), ..addressed };
        assert_eq!(adapter_ids_hint(&known), None);
        assert_eq!(adapter_ids(&known), "00:E0:4C:23:99:87 | 0BDA:A729 | v5.1");
        // The driver in two names only, whatever the manufacturer
        assert_eq!(driver_text(DriverKind::Bluetooth).text, "Original driver");
        assert_eq!(driver_text(DriverKind::Other).text, "Original driver");
        assert_eq!(driver_text(DriverKind::Winusb).text, "WinUSB");
        assert_eq!(driver_text(DriverKind::None).text, "No driver");
        // An Intel adapter on WinUSB without a product string
        let intel = AdapterInfo { realtek_chip: None, ..adapter("Intel (0x8087:0x0033)", "Intel") };
        assert_eq!(adapter_name(&intel), "Intel");
    }

    // ---- the adapter to use ----

    #[test]
    fn marks_the_adapter_in_use_and_offers_the_ones_on_winusb() {
        let rtl = winusb("USB\\VID_2357&PID_0604\\1", 0x2357, 0x0604);
        let intel = winusb("USB\\VID_8087&PID_0033\\2", 0x8087, 0x0033);
        let on = active(0x8087, 0x0033);
        let active = Some(&on);
        assert!(is_active_adapter(&intel, active, None));
        assert!(!is_active_adapter(&rtl, active, None));
        assert!(!is_active_adapter(&intel, None, None));
        // The same VID:PID with Windows' driver is not the one open
        assert!(!is_active_adapter(&AdapterInfo { driver: DriverKind::Bluetooth, ..intel.clone() }, active, None));
        // Two of one model on WinUSB (issue #786): the one the stack opened
        let twin = AdapterInfo { instance_id: "USB\\VID_8087&PID_0033\\3".into(), ..intel.clone() };
        assert!(is_active_adapter(&intel, active, Some("usb\\vid_8087&pid_0033\\2")));
        assert!(!is_active_adapter(&twin, active, Some("usb\\vid_8087&pid_0033\\2")));
        assert_eq!(adapter_use_button(&twin, "", active, Some(&intel.instance_id)), Some(UseButton::Use));
        assert_eq!(adapter_use_button(&intel, "", active, Some(&intel.instance_id)), None);
        assert!(is_chosen_adapter(&intel, "usb\\vid_8087&pid_0033\\2"));
        assert!(!is_chosen_adapter(&intel, ""));
        // Nothing chosen: "use" on all on WinUSB but the one in use
        assert_eq!(adapter_use_button(&intel, "", active, None), None);
        assert_eq!(adapter_use_button(&rtl, "", active, None), Some(UseButton::Use));
        assert_eq!(
            adapter_use_button(&AdapterInfo { driver: DriverKind::Bluetooth, ..rtl.clone() }, "", active, None),
            None
        );
        // One chosen: "auto" on it, "use" on the others
        assert_eq!(adapter_use_button(&rtl, &rtl.instance_id, active, None), Some(UseButton::Auto));
        assert_eq!(adapter_use_button(&intel, &rtl.instance_id, active, None), Some(UseButton::Use));
        // A chosen adapter that is not on WinUSB is told, with a way back
        assert!(chosen_missing(std::slice::from_ref(&rtl), &intel.instance_id));
        assert!(!chosen_missing(&[rtl.clone(), intel.clone()], &intel.instance_id));
        assert!(!chosen_missing(std::slice::from_ref(&rtl), ""));
    }

    #[test]
    fn offers_the_choice_with_two_on_winusb_or_one_chosen() {
        // "is not offered with one adapter"
        let rtl = winusb("A", 1, 2);
        assert!(!show_choice(std::slice::from_ref(&rtl), ""));
        assert!(show_choice(std::slice::from_ref(&rtl), "A"));
        assert!(show_choice(&[rtl.clone(), winusb("B", 3, 4)], ""));
        let windows = AdapterInfo { driver: DriverKind::Bluetooth, ..winusb("B", 3, 4) };
        assert!(!show_choice(&[rtl, windows], " "));
    }

    // ---- adapter firmware (the card's rules) ----

    fn mediatek() -> AdapterInfo {
        AdapterInfo {
            driver: DriverKind::Other,
            driver_service: "mtkbtfilterx".into(),
            vendor_note: note("firmware.vendor_unsupported"),
            ..adapter("MediaTek (0x0E8D:0x7925) [unsupported]", "MediaTek")
        }
    }

    fn realtek() -> AdapterInfo {
        AdapterInfo {
            driver: DriverKind::Bluetooth,
            realtek_chip: Some("RTL8761BU".into()),
            firmware_present: Some(true),
            ..adapter("RTL8761BU (0x2357:0x0604)", "Realtek")
        }
    }

    fn intel() -> AdapterInfo {
        AdapterInfo { vendor_note: note("firmware.vendor_intel"), ..adapter("Intel (0x8087:0x0033)", "Intel") }
    }

    #[test]
    fn sorts_the_usable_adapters_first() {
        let none = AdapterInfo { driver: DriverKind::None, ..adapter("n", "") };
        let sorted = usable_first(&[mediatek(), none.clone(), realtek(), intel()]);
        let names: Vec<&str> = sorted.iter().map(|a| a.display_name.as_str()).collect();
        assert_eq!(
            names,
            ["Intel (0x8087:0x0033)", "RTL8761BU (0x2357:0x0604)", "n", "MediaTek (0x0E8D:0x7925) [unsupported]"]
        );
    }

    #[test]
    fn keeps_the_driver_of_an_adapter_bluecaster_cannot_use_but_in_developer_mode() {
        let mtk = mediatek();
        assert!(!adapter_supported(&mtk));
        assert!(!assign_enabled(&mtk, false));
        assert_eq!(assign_hint(&mtk, false), "BlueCaster cannot use this adapter, so its driver is left unchanged");
        // Developer mode: WinUSB for the chip probe
        assert!(assign_enabled(&mtk, true));
        assert!(assign_hint(&mtk, true).starts_with("Replaces the original driver"));
        assert!(assign_hint(&realtek(), false).starts_with("Replaces the original driver"));
    }

    #[test]
    fn puts_the_chip_choice_with_the_realtek_adapter_only() {
        let sorted = usable_first(&[mediatek(), realtek(), intel()]);
        let i = chip_card(&sorted).unwrap();
        assert_eq!(sorted[i].vendor, "Realtek");
        // Only an adapter BlueCaster cannot use: the choice on its own
        assert_eq!(chip_card(&[mediatek()]), None);
        assert_eq!(chip_card(&[]), None);
    }

    fn settings() -> Settings {
        serde_json::from_value(serde_json::json!({
            "language": "en", "theme": "system", "start_with_windows": false, "start_minimized": false,
            "minimize_to_tray": false, "check_updates_on_startup": true, "include_prereleases": false,
            "media_keys": true, "developer_mode": false, "bt_chip_pid": 0, "bt_chip_fw_stem": "",
            "afh": "auto", "remote_sink": ""
        }))
        .unwrap()
    }

    #[test]
    fn shows_another_vendors_firmware_in_place_of_the_chip_choice() {
        let mut s = settings();
        assert!(vendor_box(&intel(), &s));
        assert!(!vendor_box(&realtek(), &s));
        s.bt_chip_pid = CHIP_NOT_REALTEK;
        assert!(vendor_box(&intel(), &s));
        // A chip set by hand: the choice
        s.bt_chip_pid = 0x8771;
        s.bt_chip_fw_stem = "rtl8761bu".into();
        assert!(!vendor_box(&intel(), &s));
    }

    #[test]
    fn loads_realteks_driver_firmware_first_custom_firmware_on_request_and_back() {
        let rtl = AdapterInfo { firmware_from_driver: true, firmware_driver: true, ..realtek() };
        let mut s = settings();
        // Nothing to do: no chip choice
        assert!(driver_firmware(&rtl, &s, false));
        assert!(!custom_firmware(&rtl, &s));
        // On the ROM code: the choice is back
        assert!(!driver_firmware(&rtl, &s, true));
        // The firmware folder's files as before, and the way back
        s.realtek_custom_firmware = true;
        let custom = AdapterInfo { firmware_from_driver: false, ..rtl };
        assert!(!driver_firmware(&custom, &s, false));
        assert!(custom_firmware(&custom, &s));
    }

    #[test]
    fn hints_at_the_chip_until_auto_finds_one() {
        let s = settings();
        assert_eq!(chip_hint(&s, &[realtek()]), None);
        assert_eq!(chip_hint(&s, &[intel()]).as_deref(), Some(t("firmware.select_chip").as_str()));
        assert_eq!(detected_chip(&[intel(), realtek()]), Some("RTL8761BU"));
    }

    // ---- firmware loader progress ----

    #[test]
    fn shows_a_loader_while_the_adapter_starts_its_failure_and_its_steps_in_developer_mode() {
        let running = LoaderStatus { vendor: "Intel".into(), step: "Secure Send".into(), percent: Some(42), ok: None };
        let line = loader_line(Some(&running), false).unwrap();
        assert_eq!(line.text, "Intel firmware: loading 42%");
        assert_eq!(line.step, None);
        assert_eq!(line.tone, Tone::Warn);
        // Ready: only in developer mode, with the step
        let ready = LoaderStatus {
            vendor: "Intel".into(),
            step: "firmware ibt-0040-0041.sfi loaded".into(),
            percent: None,
            ok: Some(true),
        };
        assert_eq!(loader_line(Some(&ready), false), None);
        let line = loader_line(Some(&ready), true).unwrap();
        assert!(line.text.starts_with("Intel firmware: ready"));
        assert_eq!(line.step.as_deref(), Some("firmware ibt-0040-0041.sfi loaded"));
        let failed = LoaderStatus {
            vendor: "Intel".into(),
            step: "no answer from the controller (Read Version)".into(),
            percent: None,
            ok: Some(false),
        };
        let line = loader_line(Some(&failed), true).unwrap();
        assert!(line.text.starts_with("Intel firmware could not be loaded"));
        assert_eq!(line.tone, Tone::Bad);
        assert_eq!(loader_line(None, true), None);
    }

    // ---- the LE Audio switch ----

    #[test]
    fn le_audio_switch_when_an_adapter_supports_it() {
        let mut a =
            AdapterState { adapters: vec![AdapterInfo { le_audio: Some(true), ..realtek() }], ..Default::default() };
        assert!(le_audio_toggle_shown(&a));
        a.adapters[0].le_audio = Some(false);
        assert!(!le_audio_toggle_shown(&a));
        a.le_audio = Some(true);
        assert!(le_audio_toggle_shown(&a));
    }

    // ---- AFH ----

    #[test]
    fn afh_auto_and_off_read_only_manual_typed() {
        // Auto: what it avoids now
        let avoided = afh_avoided(Some(" 6, 11 "));
        assert_eq!(avoided, "6,11");
        assert_eq!(afh_shown(false, "", afh_mode("auto", false), &avoided), "6,11");
        assert_eq!(afh_avoided(None), "");
        // Off: nothing
        assert_eq!(afh_shown(false, "1", afh_mode("off", false), &avoided), "");
        // Manual: typed and saved sorted, once each
        assert_eq!(afh_mode("1,6", false), AfhMode::Manual);
        assert_eq!(afh_shown(true, "11, 6", AfhMode::Manual, &avoided), "11, 6");
        assert_eq!(parse_afh_channels("11, 6").as_deref(), Some("6,11"));
        assert_eq!(parse_afh_channels("6 6,1").as_deref(), Some("1,6"));
        assert_eq!(parse_afh_channels(""), None);
        assert_eq!(parse_afh_channels("0"), None);
        assert_eq!(parse_afh_channels("15"), None);
        assert_eq!(parse_afh_channels("6.5"), None);
        assert_eq!(parse_afh_channels("six"), None);
        assert!(afh_channels_bad(true, "6,x"));
        assert!(!afh_channels_bad(true, " "));
        assert!(!afh_channels_bad(false, "6,x"));
        // Blend: developer mode only, else it runs (and shows) Auto
        assert_eq!(afh_mode("blend-strong", true), AfhMode::Blend);
        assert_eq!(afh_mode("blend-strong", false), AfhMode::Auto);
        assert_eq!(afh_strictness("blend-strong"), Some("strong"));
        assert_eq!(afh_mode("blend-", true), AfhMode::Manual);
        assert_eq!(AfhMode::Blend.setting(), "blend-medium");
    }

    // ---- ChipTools ----

    #[test]
    fn runs_a_checked_script_and_one_that_may_change_the_chip_only_when_allowed() {
        let ok = ScriptCheck { errors: vec![], writes: vec![], denied: vec![] };
        assert!(script_runnable(Some(&ok), false));
        assert!(!script_runnable(None, true));
        let writes = ScriptCheck { writes: vec!["line 2: hci fc05 ff".into()], ..ok.clone() };
        assert!(!script_runnable(Some(&writes), false));
        assert!(script_runnable(Some(&writes), true));
        let denied = ScriptCheck { denied: vec!["line 1".into()], ..ok.clone() };
        assert!(!script_runnable(Some(&denied), true));
        let errors = ScriptCheck { errors: vec!["line 1".into()], ..ok };
        assert!(!script_runnable(Some(&errors), true));
    }

    fn unhealthy(key: &str, args: &[&str], fix: Option<RepairAction>) -> AdapterInfo {
        AdapterInfo {
            health: Some(ipc::AdapterHealth {
                issue: ipc::AdapterIssue::StartFailed,
                message: Msg { key: key.into(), args: args.iter().map(|a| a.to_string()).collect() },
                fix,
            }),
            ..realtek()
        }
    }

    #[test]
    fn an_adapter_that_does_not_work_says_why_with_its_repair() {
        assert_eq!(health_line(&realtek(), false), None);
        let line =
            health_line(&unhealthy("error.adapter_start_failed", &["43"], Some(RepairAction::Restart)), false).unwrap();
        assert_eq!(
            line.text,
            "Windows could not start the Bluetooth adapter (code 43). Restart the device to try again."
        );
        assert_eq!(line.fix, Some((RepairAction::Restart, "Restart device".to_string())));
        let disabled = unhealthy("error.adapter_disabled", &[], Some(RepairAction::Enable));
        assert_eq!(health_line(&disabled, false).unwrap().fix.map(|f| f.1).as_deref(), Some("Enable device"));
        // A repair that did not help: the user's step, no button
        let faulty = unhealthy("error.adapter_faulty", &["43"], None);
        let line = health_line(&faulty, false).unwrap();
        assert!(line.text.contains("(code 43)") && line.text.contains("another USB port"), "{}", line.text);
        assert_eq!(line.fix, None);
        // Moving the driver assigns WinUSB: not for an adapter BlueCaster
        // cannot use, but in developer mode
        let moved = AdapterInfo { vendor_note: note("firmware.vendor_unsupported"), ..mediatek() };
        let moved = AdapterInfo {
            health: unhealthy("error.adapter_wrong_node", &[], Some(RepairAction::MoveDriver)).health,
            ..moved
        };
        assert_eq!(health_line(&moved, false).unwrap().fix, None);
        assert_eq!(health_line(&moved, true).unwrap().fix.map(|f| f.1).as_deref(), Some("Move driver"));
        // The restart tag only where no line says more
        let pending = AdapterInfo { restart_needed: true, ..realtek() };
        assert!(restart_tag(&pending));
        assert!(!restart_tag(&AdapterInfo { restart_needed: true, ..disabled }));
    }

    #[test]
    fn driver_firmware_line_names_the_files_and_the_driver_version() {
        let a = adapter("MediaTek (0x0E8D:0x7925)", "MediaTek");
        assert_eq!(driver_firmware_line(&a), None);
        let fw = |files: &[&str], version: Option<&str>| AdapterInfo {
            driver_firmware: Some(ipc::DriverFirmware {
                files: files.iter().map(|f| f.to_string()).collect(),
                version: version.map(str::to_owned),
                package: None,
            }),
            ..a.clone()
        };
        let line = driver_firmware_line(&fw(&["BT_RAM_CODE_MT7925_1_1_hdr.bin"], Some("26.40.3.69"))).unwrap();
        assert!(line.starts_with("BT_RAM_CODE_MT7925_1_1_hdr.bin · "), "{line}");
        assert!(line.ends_with("26.40.3.69"), "{line}");
        assert_eq!(driver_firmware_line(&fw(&["a.dfu", "b.bin"], None)).as_deref(), Some("a.dfu, b.bin"));
        assert_eq!(driver_firmware_line(&fw(&[], Some("1.0"))), None);
    }

    fn generated(name: &str, interface: Option<u8>, elsewhere: bool) -> ipc::GeneratedPackage {
        ipc::GeneratedPackage {
            published: name.into(),
            original: "tp-link_ub500_adapter.inf".into(),
            provider: "libwdi".into(),
            service: "WinUSB".into(),
            interface,
            bound: false,
            in_use_elsewhere: elsewhere,
        }
    }

    fn with_packages(generated: Vec<ipc::GeneratedPackage>, outlook: Option<ipc::RestoreOutlook>) -> AdapterInfo {
        AdapterInfo {
            driver_packages: Some(ipc::AdapterDriverPackages {
                generated,
                restore_outlook: outlook,
                ..Default::default()
            }),
            ..realtek()
        }
    }

    #[test]
    fn generated_packages_are_named_before_they_go() {
        let a = with_packages(
            vec![
                generated("oem14.inf", None, false),
                generated("oem20.inf", Some(0), false),
                generated("oem97.inf", None, true),
            ],
            Some(ipc::RestoreOutlook::Generated),
        );
        // A restore and the removal: all but the one another adapter uses
        assert_eq!(packages_for(&a, None), ["oem14.inf", "oem20.inf"]);
        assert_eq!(packages_for(&a, Some(RepairAction::RemovePackages)), ["oem14.inf", "oem20.inf"]);
        // A move: the function's
        assert_eq!(packages_for(&a, Some(RepairAction::MoveDriver)), ["oem20.inf"]);
        assert!(packages_for(&a, Some(RepairAction::Restart)).is_empty());
        assert!(packages_for(&realtek(), None).is_empty());
        assert_eq!(package_line(&a, "oem14.inf"), "oem14.inf (tp-link_ub500_adapter.inf, libwdi)");
        assert_eq!(restore_blocked(&a), None);
        // Only one another adapter uses: the restore cannot help
        let blocked = with_packages(vec![generated("oem97.inf", None, true)], Some(ipc::RestoreOutlook::Generated));
        assert!(restore_blocked(&blocked).is_some_and(|m| m.contains("oem97.inf")));
        assert_eq!(restore_blocked(&with_packages(vec![], Some(ipc::RestoreOutlook::Windows))), None);
        // The health line's button counts them
        let left = |packages| AdapterInfo {
            health: unhealthy("error.adapter_generated_package", &[], Some(RepairAction::RemovePackages)).health,
            ..with_packages(packages, Some(ipc::RestoreOutlook::Generated))
        };
        let one = health_line(&left(vec![generated("oem14.inf", None, false)]), false).unwrap();
        assert_eq!(one.fix, Some((RepairAction::RemovePackages, "Remove driver package".to_string())));
        let two =
            health_line(&left(vec![generated("oem14.inf", None, false), generated("oem20.inf", None, false)]), false);
        assert_eq!(two.unwrap().fix.map(|f| f.1).as_deref(), Some("Remove driver packages"));
        // None left that may go: the message alone
        assert_eq!(health_line(&left(vec![generated("oem97.inf", None, true)]), false).unwrap().fix, None);
    }

    #[test]
    fn the_driver_tag_names_filters_that_are_not_windows() {
        assert_eq!(driver_tooltip(&realtek()), realtek().driver_service);
        let filter = |service: &str, kind, vendor: Option<&str>| ipc::FilterDriver {
            service: service.into(),
            kind,
            vendor: vendor.map(str::to_owned),
            class_wide: false,
            upper: false,
        };
        let a = AdapterInfo {
            driver_service: "BTHUSB".into(),
            driver_packages: Some(ipc::AdapterDriverPackages {
                filters: vec![
                    filter("brbtusb", ipc::FilterKind::Vendor, Some("Barrot")),
                    filter("WUDFRd", ipc::FilterKind::Windows, None),
                    filter("XFlt", ipc::FilterKind::ThirdParty, None),
                ],
                ..Default::default()
            }),
            ..realtek()
        };
        assert_eq!(driver_tooltip(&a), "BTHUSB\nFilter drivers: brbtusb (Barrot), XFlt");
    }

    #[test]
    fn one_line_says_what_to_do_on_a_card_and_the_page_does_not_repeat_it() {
        use ipc::{AdapterHealth, AdapterIssue, FirmwareSource, LoaderStatus};
        let remedy = Msg { key: "error.firmware_not_in_driver".into(), args: vec!["MediaTek".into()] };
        let missing = FirmwareSource { remedy: Some(remedy.clone()), ..FirmwareSource::default() };
        let mt = AdapterInfo {
            vendor_note: note("firmware.vendor_mediatek"),
            firmware_source: Some(missing.clone()),
            ..adapter("MT7925", "MediaTek")
        };
        // The firmware's remedy, as the start would fail with it
        assert_eq!(firmware_hint(&mt, None), Some(remedy.clone()));
        // The adapter's health comes first: one line, its own
        let disabled = AdapterInfo {
            health: Some(AdapterHealth {
                issue: AdapterIssue::Disabled,
                message: Msg::new("error.adapter_disabled"),
                fix: Some(RepairAction::Enable),
            }),
            ..mt.clone()
        };
        assert_eq!(firmware_hint(&disabled, None), None);
        assert_eq!(card_messages(&disabled, None), vec![Msg::new("error.adapter_disabled")]);
        // A broken folder file while the driver's firmware is there: named,
        // not as an error
        let skipped = AdapterInfo {
            firmware_source: Some(FirmwareSource {
                available: true,
                rejected_in_folder: vec!["x.bin".into()],
                ..FirmwareSource::default()
            }),
            ..mt.clone()
        };
        assert_eq!(firmware_hint(&skipped, None).map(|m| m.key), Some("firmware.file_skipped".into()));
        // There and loaded: nothing to say
        let found = AdapterInfo {
            firmware_source: Some(FirmwareSource { available: true, ..FirmwareSource::default() }),
            ..mt.clone()
        };
        assert_eq!(firmware_hint(&found, Some(LoaderOutcome::Ok)), None);
        // Intel's files are named by the card itself
        let intel = AdapterInfo {
            vendor_note: note("firmware.vendor_intel"),
            firmware_source: Some(FirmwareSource::default()),
            ..adapter("Intel AX211", "Intel")
        };
        assert_eq!(firmware_hint(&intel, None).map(|m| m.key), Some("firmware.intel_files".into()));
        // The page's error: not again when a card says it
        let loader = LoaderStatus { vendor: "MediaTek".into(), step: String::new(), percent: None, ok: Some(false) };
        assert!(error_on_card(std::slice::from_ref(&mt), Some(&loader), &remedy));
        assert!(error_on_card(std::slice::from_ref(&disabled), None, &Msg::new("error.adapter_disabled")));
        assert!(!error_on_card(std::slice::from_ref(&disabled), None, &remedy));
        assert!(!error_on_card(std::slice::from_ref(&found), None, &Msg::new("error.btstack_init")));
    }
}

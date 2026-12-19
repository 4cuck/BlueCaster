//! The Developer screen's rules: what counts as changed, how its number and
//! text fields read what is typed, and the vendors' overrides (issue #237).

use std::collections::BTreeMap;

use ipc::{
    DevDebug, DevFeatures, DevLog, DevOverrides, KeyCounts, Settings, VendorMode, VendorOverride, WindowsValueName,
};

use crate::codecs::{PACKET_MAX, PACKET_MIN};

/// A feature of Developer > Features in force: developer mode on and the
/// feature's switch on
pub fn feature(s: &Settings, on: impl FnOnce(&DevFeatures) -> bool) -> bool {
    s.developer_mode && on(&s.dev_features)
}

/// The codec of developer mode (Opus 05) offered, as the core
/// has it
pub fn developer_codecs(s: &Settings) -> bool {
    feature(s, |f| f.developer_codecs)
}

/// What the A2DP sink tool receives is offered as a source: developer mode
/// with Features > A2DP sink on, as the core has it
pub fn a2dp_sink(s: &Settings) -> bool {
    feature(s, |f| f.a2dp_sink)
}

/// A switch of Developer > Features bound to a setting
#[derive(Clone, Copy)]
pub struct FeatureSwitch {
    /// The switch's element id
    pub id: &'static str,
    /// Language keys of its label and hint
    pub label: &'static str,
    pub hint: Option<&'static str>,
    pub get: fn(&Settings) -> bool,
    pub set: fn(&mut Settings, bool),
}

/// One line of Developer > Features
#[derive(Clone, Copy)]
pub enum FeatureItem {
    Setting(FeatureSwitch),
}

/// A group of Developer > Features under its heading (a language key)
pub struct FeatureGroup {
    pub title: &'static str,
    pub items: Vec<FeatureItem>,
}

const fn switch(
    id: &'static str,
    label: &'static str,
    hint: Option<&'static str>,
    get: fn(&Settings) -> bool,
    set: fn(&mut Settings, bool),
) -> FeatureItem {
    FeatureItem::Setting(FeatureSwitch { id, label, hint, get, set })
}

/// Developer > Features: the experimental features of developer mode that
/// belong to no other tab, by group. A switch of a feature with a setting of
/// its own is that setting (also shown where the feature is); the others say
/// whether the feature shows and runs at all (Settings.dev_features). The
/// other tabs have their own switches: [`tool_switches`],
/// [`adapter_switches`], [`developer_codecs_switch`], [`services_switch`] and
/// [`pairing_keys_switch`].
pub fn feature_groups() -> Vec<FeatureGroup> {
    vec![
        FeatureGroup {
            title: "ui.dev.group_audio",
            items: vec![
                switch(
                    "dev-volume-mixer",
                    "ui.dev.volume_mixer",
                    Some("ui.dev.volume_mixer_hint"),
                    |s| s.volume_mixer,
                    |s, v| s.volume_mixer = v,
                ),
                switch(
                    "dev-all-audio-devices",
                    "ui.dev.all_audio_devices",
                    Some("ui.dev.feature_all_audio_devices_hint"),
                    |s| s.all_audio_devices,
                    |s, v| s.all_audio_devices = v,
                ),
                switch(
                    "dev-feature-crossfeed",
                    "ui.dev.crossfeed",
                    Some("ui.dev.crossfeed_hint"),
                    |s| s.dev_features.crossfeed,
                    |s, v| s.dev_features.crossfeed = v,
                ),
            ],
        },
        FeatureGroup {
            title: "ui.dev.group_display",
            items: vec![
                switch(
                    "dev-feature-tray-battery",
                    "ui.dev.feature_tray_battery",
                    None,
                    |s| s.dev_features.tray_battery,
                    |s, v| s.dev_features.tray_battery = v,
                ),
                switch(
                    "dev-hide-cable-warning",
                    "ui.dev.hide_cable_warning",
                    None,
                    |s| s.vb_cable_note_hidden || s.hifi_cable_note_hidden,
                    |s, v| {
                        s.vb_cable_note_hidden = v;
                        s.hifi_cable_note_hidden = v;
                    },
                ),
            ],
        },
        FeatureGroup {
            title: "ui.dev.group_updates",
            items: vec![switch(
                "dev-include-alphas",
                "ui.dev.include_alphas",
                Some("ui.dev.include_alphas_hint"),
                |s| s.include_alphas,
                |s, v| s.include_alphas = v,
            )],
        },
    ]
}

fn setting(item: FeatureItem) -> FeatureSwitch {
    let FeatureItem::Setting(f) = item;
    f
}

/// Tools: which tools the page offers, in [`tools`]' order
pub fn tool_switches() -> Vec<FeatureSwitch> {
    [
        // Turned on through the confirmation of keyboards and mice
        // (screens::developer)
        switch(
            "dev-feature-peripherals",
            "ui.dev.peripherals_tab",
            Some("ui.dev.feature_peripherals_hint"),
            |s| s.dev_features.peripherals,
            |s, v| s.dev_features.peripherals = v,
        ),
        switch(
            "dev-feature-auracast",
            "ui.dev.auracast",
            Some("ui.dev.auracast_intro"),
            |s| s.dev_features.auracast,
            |s, v| s.dev_features.auracast = v,
        ),
        switch(
            "dev-feature-tws",
            "ui.dev.tws",
            Some("ui.dev.feature_tws_hint"),
            |s| s.dev_features.tws,
            |s, v| s.dev_features.tws = v,
        ),
        switch(
            "dev-feature-receiver-test",
            "receiver.title",
            Some("ui.dev.feature_receiver_test_hint"),
            |s| s.dev_features.receiver_test,
            |s, v| s.dev_features.receiver_test = v,
        ),
        switch(
            "dev-feature-chip-tools",
            "ui.dev.feature_chip_tools",
            Some("ui.dev.feature_chip_tools_hint"),
            |s| s.dev_features.chip_tools,
            |s, v| s.dev_features.chip_tools = v,
        ),
        switch(
            "dev-feature-measure",
            "ui.dev.measure",
            Some("ui.dev.feature_measure_hint"),
            |s| s.dev_features.measure,
            |s, v| s.dev_features.measure = v,
        ),
        switch(
            "dev-feature-sink",
            "ui.dev.sink",
            Some("ui.dev.feature_sink_hint"),
            |s| s.dev_features.a2dp_sink,
            |s, v| s.dev_features.a2dp_sink = v,
        ),
        switch(
            "dev-feature-multi",
            "ui.dev.multi",
            Some("ui.dev.feature_multi_hint"),
            |s| s.dev_features.multi_output,
            |s, v| s.dev_features.multi_output = v,
        ),
        switch(
            "dev-feature-pc-link",
            "ui.dev.pc_link",
            Some("ui.dev.pc_link_hint"),
            |s| s.dev_features.pc_link,
            |s, v| s.dev_features.pc_link = v,
        ),
        switch(
            "dev-feature-gaia",
            "gaia.title",
            Some("gaia.feature_hint"),
            |s| s.dev_features.gaia,
            |s, v| s.dev_features.gaia = v,
        ),
        switch(
            "dev-feature-rate-test",
            "ui.dev.rate_test",
            Some("ui.dev.feature_rate_test_hint"),
            |s| s.dev_features.rate_test,
            |s, v| s.dev_features.rate_test = v,
        ),
    ]
    .into_iter()
    .map(setting)
    .collect()
}

/// Developer > Adapters: the adapter's firmware, its radio and which
/// devices count as adapters
pub fn adapter_switches() -> Vec<FeatureSwitch> {
    [
        switch(
            "dev-feature-afh-blend",
            "ui.dev.feature_afh_blend",
            Some("ui.dev.feature_afh_blend_hint"),
            |s| s.dev_features.afh_blend,
            |s, v| s.dev_features.afh_blend = v,
        ),
        switch(
            "dev-feature-realtek-package-patch",
            "ui.dev.feature_realtek_package_patch",
            Some("ui.dev.feature_realtek_package_patch_hint"),
            |s| s.dev_features.realtek_package_patch,
            |s, v| s.dev_features.realtek_package_patch = v,
        ),
        switch(
            "dev-adapter-filter",
            "ui.adapter.show_others",
            Some("ui.adapter.show_others_hint"),
            |s| !s.adapter_filter,
            |s, v| s.adapter_filter = !v,
        ),
    ]
    .into_iter()
    .map(setting)
    .collect()
}

/// Developer > Stream: the codec of developer mode offered on Codecs
pub fn developer_codecs_switch() -> FeatureSwitch {
    setting(switch(
        "dev-feature-developer-codecs",
        "ui.dev.feature_developer_codecs",
        Some("ui.dev.feature_developer_codecs_hint"),
        |s| s.dev_features.developer_codecs,
        |s, v| s.dev_features.developer_codecs = v,
    ))
}

/// Developer > Debug: a device's SDP services in its settings
pub fn services_switch() -> FeatureSwitch {
    setting(switch(
        "dev-feature-services",
        "ui.dev.feature_services",
        Some("ui.dev.feature_services_hint"),
        |s| s.dev_features.services,
        |s, v| s.dev_features.services = v,
    ))
}

/// Developer > Debug: a device's pairing keys in its settings
pub fn pairing_keys_switch() -> FeatureSwitch {
    setting(switch(
        "dev-feature-pairing-keys",
        "ui.dev.feature_pairing_keys",
        Some("ui.dev.feature_pairing_keys_hint"),
        |s| s.dev_features.pairing_keys,
        |s, v| s.dev_features.pairing_keys = v,
    ))
}

/// Keyboards and mice, while they are on: a Magic Keyboard shows in
/// Windows as a USB keyboard
pub fn virtual_keyboard_switch() -> FeatureSwitch {
    setting(switch(
        "hid-virtual-keyboard",
        "ui.dev.hid_virtual_keyboard",
        Some("ui.dev.hid_virtual_keyboard_hint"),
        |s| s.dev_features.virtual_keyboard,
        |s, v| s.dev_features.virtual_keyboard = v,
    ))
}

/// Every switch of Developer, wherever it is
pub fn every_switch() -> Vec<FeatureSwitch> {
    let mut all: Vec<FeatureSwitch> = feature_groups().into_iter().flat_map(|g| g.items).map(setting).collect();
    all.extend(tool_switches());
    all.extend(adapter_switches());
    all.extend([developer_codecs_switch(), services_switch(), pairing_keys_switch(), virtual_keyboard_switch()]);
    all
}

/// Developer > Adapters' MediaTek experiments changed
pub fn adapter_debug_changed(d: &DevDebug) -> bool {
    let none = no_debug();
    d.mtk_iso_bulk != none.mtk_iso_bulk
        || d.mtk_iso_pad != none.mtk_iso_pad
        || d.mtk_command != none.mtk_command
        || d.mtk_iso_queue != none.mtk_iso_queue
        || d.mtk_command_before_reset != none.mtk_command_before_reset
        || d.mtk_register != none.mtk_register
}

/// Developer > Stream > LE Audio's experiments changed: Debug's but the
/// MediaTek ones and the keys copied to Windows
pub fn le_debug_changed(d: &DevDebug) -> bool {
    let none = no_debug();
    let le = DevDebug {
        mtk_iso_bulk: none.mtk_iso_bulk,
        mtk_iso_pad: none.mtk_iso_pad,
        mtk_command: none.mtk_command.clone(),
        mtk_iso_queue: none.mtk_iso_queue,
        mtk_command_before_reset: none.mtk_command_before_reset,
        mtk_register: none.mtk_register.clone(),
        le_keys_to_windows: none.le_keys_to_windows,
        ..d.clone()
    };
    le != none
}

/// Developer > Stream > Codec settings changed: the overrides but the first
/// packets' dump, which is on Logging
pub fn overrides_changed(o: &DevOverrides) -> bool {
    DevOverrides { packet_dump: false, ..*o } != no_overrides()
}

/// Developer > Logging changed: its files, its detail and the first
/// packets' dump
pub fn log_changed(s: &Settings) -> bool {
    s.dev_log != default_log() || s.dev_overrides.packet_dump
}

/// A tool of Developer > Tools
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    /// Keyboards and mice: always there (their own switch turns them on)
    Hid,
    Auracast,
    Tws,
    Receiver,
    Chip,
    Measure,
    /// The A2DP sink: the PC as a Bluetooth speaker
    Sink,
    /// More headphones: further headphones play the stream's audio too
    MoreHeadphones,
    /// PC audio link: another PC's audio over the local network
    PcLink,
    /// The headphones' equalizer and noise control over GAIA
    Gaia,
    /// The stream steps through bit rates, the drops of each counted
    RateTest,
}

/// The tools Developer > Tools offers, in their order: those turned on in
/// Features
pub fn tools(s: &Settings) -> Vec<Tool> {
    let f = &s.dev_features;
    [
        // Also while keyboards and mice are on from before Peripherals
        // existed: their devices stay reachable
        (Tool::Hid, f.peripherals || s.hid_host),
        (Tool::Auracast, f.auracast),
        (Tool::Tws, f.tws),
        (Tool::Receiver, f.receiver_test),
        (Tool::Chip, f.chip_tools),
        (Tool::Measure, f.measure),
        (Tool::Sink, f.a2dp_sink),
        (Tool::MoreHeadphones, f.multi_output),
        (Tool::PcLink, f.pc_link),
        (Tool::Gaia, f.gaia),
        (Tool::RateTest, f.rate_test),
    ]
    .into_iter()
    .filter_map(|(t, on)| on.then_some(t))
    .collect()
}

/// Developer > Codec settings with nothing overridden
pub fn no_overrides() -> DevOverrides {
    DevOverrides::default()
}

/// A codec's own developer overrides: a tab of its settings on Codecs
/// (developer mode), not a section of Developer > Codecs
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodecOverrides {
    /// AAC's encoder and LATM switches
    Aac,
    /// LDAC's and LHDC V5's faster ABR
    Abr,
    /// LE Audio: the media and microphone presets taken as they are
    Le,
    /// Opus and Opus 05: the encoder's bit rate only
    Opus,
}

/// The kbps a codec card's encoder bit rate field takes (developer mode),
/// for the codecs whose encoders take any rate in it
pub fn bitrate_range(card: &str) -> Option<(u32, u32)> {
    match card {
        "aac" => Some((32, 512)),
        "lhdcv5" => Some((64, 1000)),
        "opus" | "opus05" => Some((6, 510)),
        _ => None,
    }
}

/// The encoder bit rate set for `card` (0 = the quality's), for a card
/// with a [`bitrate_range`]
pub fn bitrate_kbps(card: &str, o: &DevOverrides) -> u32 {
    match card {
        "aac" => o.aac_bitrate_kbps,
        "lhdcv5" => o.lhdcv5_bitrate_kbps,
        "opus" => o.opus_bitrate_kbps,
        "opus05" => o.opus05_bitrate_kbps,
        _ => 0,
    }
}

/// Sets [`bitrate_kbps`] of `card`
pub fn set_bitrate_kbps(card: &str, o: &mut DevOverrides, kbps: u32) {
    match card {
        "aac" => o.aac_bitrate_kbps = kbps,
        "lhdcv5" => o.lhdcv5_bitrate_kbps = kbps,
        "opus" => o.opus_bitrate_kbps = kbps,
        "opus05" => o.opus05_bitrate_kbps = kbps,
        _ => {}
    }
}

/// The overrides of the codec card `card`, if it has any
pub fn codec_overrides(card: &str) -> Option<CodecOverrides> {
    match card {
        "aac" => Some(CodecOverrides::Aac),
        "ldac" | "lhdcv5" => Some(CodecOverrides::Abr),
        "lc3" | "lc3_ll" => Some(CodecOverrides::Le),
        "opus" | "opus05" => Some(CodecOverrides::Opus),
        _ => None,
    }
}

/// One of the overrides of `card` is set (its settings button and tab
/// show it): only in developer mode, where the tab is
pub fn codec_overridden(card: &str, s: &Settings) -> bool {
    let (o, d) = (&s.dev_overrides, &s.dev_debug);
    s.developer_mode
        && (bitrate_kbps(card, o) != 0
            || match codec_overrides(card) {
                Some(CodecOverrides::Aac) => {
                    o.aac_latm_v0 || o.aac_config_bitrate0 || o.aac_no_peak || o.aac_no_afterburner
                }
                Some(CodecOverrides::Abr) => o.abr_extended,
                Some(CodecOverrides::Le) => !d.le_media_preset.trim().is_empty() || !d.le_mic_preset.trim().is_empty(),
                Some(CodecOverrides::Opus) | None => false,
            })
}

/// Developer > Debug: experiments for one adapter's transport (issue #86)
pub fn no_debug() -> DevDebug {
    DevDebug::default()
}

/// Developer > Logging as it comes
pub fn default_log() -> DevLog {
    DevLog::default()
}

/// The microphone presets Developer > Debug offers (le-audio presets.rs)
pub const MIC_PRESETS: [&str; 16] = [
    "16_1_1", "16_2_1", "24_1_1", "24_2_1", "32_1_1", "32_2_1", "48_1_1", "48_2_1", "16_2_2", "24_2_2", "32_2_2",
    "48_2_2", "32_1_gs", "32_2_gs", "48_1_gs", "48_2_gs",
];

/// The media presets Developer > Debug offers (le-audio presets.rs)
pub const MEDIA_PRESETS: [&str; 10] =
    ["16_2_2", "24_2_2", "32_2_2", "48_2_2", "48_4_2", "48_6_2", "32_2_1", "48_2_1", "48_4_1", "48_6_1"];

/// When vendors' protocols are used, in the order the select lists them
pub const VENDOR_MODES: [VendorMode; 3] = [VendorMode::Auto, VendorMode::Always, VendorMode::Never];

/// The language key of a vendor mode's label
pub fn vendor_mode_key(m: VendorMode) -> &'static str {
    match m {
        VendorMode::Auto => "ui.dev.vendor_mode.auto",
        VendorMode::Always => "ui.dev.vendor_mode.always",
        VendorMode::Never => "ui.dev.vendor_mode.never",
    }
}

/// Whether vendor overrides are on (defaults left in the map count as off)
pub fn vendors_active(value: &BTreeMap<String, VendorOverride>) -> bool {
    value.values().any(|o| o.mode != VendorMode::Auto || !o.options.is_empty())
}

/// A vendor's override (Auto, no options while it has none)
pub fn vendor_of(value: &BTreeMap<String, VendorOverride>, id: &str) -> VendorOverride {
    value.get(id).cloned().unwrap_or_default()
}

/// The overrides with one vendor's mode changed
pub fn vendor_with_mode(
    value: &BTreeMap<String, VendorOverride>,
    id: &str,
    mode: VendorMode,
) -> BTreeMap<String, VendorOverride> {
    let mut next = value.clone();
    next.insert(id.to_owned(), VendorOverride { mode, ..vendor_of(value, id) });
    next
}

/// The overrides with one vendor's option turned on or off
pub fn vendor_with_option(
    value: &BTreeMap<String, VendorOverride>,
    id: &str,
    option: &str,
    on: bool,
) -> BTreeMap<String, VendorOverride> {
    let mut o = vendor_of(value, id);
    if on {
        o.options.push(option.to_owned());
    } else {
        o.options.retain(|x| x != option);
    }
    let mut next = value.clone();
    next.insert(id.to_owned(), o);
    next
}

/// Every setting of this screen at its default (developer mode stays on)
pub fn all_default(s: &Settings) -> bool {
    !s.volume_mixer
        && !s.all_audio_devices
        && !s.vb_cable_note_hidden
        && !s.hifi_cable_note_hidden
        && s.dev_overrides == no_overrides()
        && !vendors_active(&s.dev_vendors)
        && s.dev_log == default_log()
        && s.dev_debug == no_debug()
}

/// "Reset all": every setting of this screen back to its default
pub fn reset_all(s: &mut Settings) {
    s.volume_mixer = false;
    s.all_audio_devices = false;
    s.vb_cable_note_hidden = false;
    s.hifi_cable_note_hidden = false;
    s.dev_overrides = no_overrides();
    s.dev_vendors = BTreeMap::new();
    s.dev_log = default_log();
    s.dev_debug = no_debug();
}

/// A field's text as JavaScript's `Number(text)`: empty or blank is 0,
/// anything that is not a number is NaN
fn js_number(text: &str) -> f64 {
    let s = text.trim();
    if s.is_empty() {
        return 0.0;
    }
    // Rust reads "inf" and "nan" too; JavaScript only "Infinity"
    if s.chars().any(|c| c.is_ascii_alphabetic() && c != 'e' && c != 'E') {
        return f64::NAN;
    }
    s.parse::<f64>().unwrap_or(f64::NAN)
}

/// `Math.round`: halves go up
fn js_round(n: f64) -> f64 {
    (n + 0.5).floor()
}

/// A whole number in min..=max from a field; the fallback when it is not one
pub fn clamp_int(text: &str, min: i64, max: i64, fallback: i64) -> i64 {
    let n = js_round(js_number(text));
    if !text.trim().is_empty() && n.is_finite() { (n as i64).clamp(min, max) } else { fallback }
}

/// A positive number clamped to min..=max; 0 (the default) for empty, 0 or
/// not a number
fn positive_clamped(text: &str, min: u32, max: u32) -> u32 {
    let n = js_round(js_number(text));
    if n.is_finite() && n > 0.0 { (n.min(f64::from(max)) as u32).max(min) } else { 0 }
}

/// A codec's bit rate field when it is left: within its
/// [`bitrate_range`], 0 = the quality's (empty, or a card without one)
pub fn commit_bitrate(card: &str, text: &str) -> u32 {
    bitrate_range(card).map_or(0, |(min, max)| positive_clamped(text, min, max))
}

/// The send queue limit too; empty = the default (50..=2000 ms)
pub fn commit_queue_wait(text: &str) -> u32 {
    positive_clamped(text, 50, 2000)
}

/// The MediaTek padding field (0..=4096, 0 = the default)
pub fn commit_pad(text: &str) -> u16 {
    clamp_int(text, 0, 4096, 0) as u16
}

/// The MediaTek ISO queue field (0..=12, 0 = the default)
pub fn commit_iso_queue(text: &str) -> u8 {
    clamp_int(text, 0, 12, 0) as u8
}

/// An HCI command or register write as typed: trimmed, upper case
pub fn hex_text(text: &str) -> String {
    text.trim().to_uppercase()
}

/// One of the LE Audio numbers: empty keeps what BlueCaster plans (None),
/// else a whole number in 0..=max
pub fn le_number(text: &str, max: i64) -> Option<i64> {
    if text.trim().is_empty() { None } else { Some(clamp_int(text, 0, max, 0)) }
}

/// A number field's text for a value where 0 is the default: empty then
/// (`value || ""`)
pub fn zero_empty(n: u64) -> String {
    if n == 0 { String::new() } else { n.to_string() }
}

/// Logging: daily files kept, 1..=365 (the current value when not a number)
pub fn commit_keep_days(text: &str, current: u32) -> u32 {
    clamp_int(text, 1, 365, i64::from(current)) as u32
}

/// Logging: the daily size cap, 10..=10240 MB
pub fn commit_day_cap(text: &str, current: u32) -> u32 {
    clamp_int(text, 10, 10240, i64::from(current)) as u32
}

/// A device's max media packet size as typed: a whole number in range
pub fn packet_valid(text: &str) -> bool {
    let n = js_number(text);
    n.fract() == 0.0 && n >= f64::from(PACKET_MIN) && n <= f64::from(PACKET_MAX)
}

/// The value a packet size field saves when it is left: None when what is
/// typed is not valid or is the saved value
pub fn packet_commit(text: Option<&str>, saved: u16) -> Option<u16> {
    let s = text?;
    if !packet_valid(s) {
        return None;
    }
    let n = js_number(s) as u16;
    (n != saved).then_some(n)
}

/// The words of the search on Developer, in lower case; none: no search
pub fn search_words(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// A line of Developer found by the search: every word is in one of its
/// texts (its label, hint, section title, ...), in any case
pub fn search_hit(words: &[String], texts: &[String]) -> bool {
    let texts: Vec<String> = texts.iter().map(|s| s.to_lowercase()).collect();
    words.iter().all(|w| texts.iter().any(|s| s.contains(w.as_str())))
}

/// A language key's text as shown and in English, for the search: an
/// English name ("LDAC", "HCI") is found in every language
pub fn search_texts(key: &str) -> [String; 2] {
    [crate::i18n::t(key), crate::i18n::english(key)]
}

/// The arguments of ui.dev.keys_link / keys_le
pub fn key_count_args(c: &KeyCounts) -> [u32; 4] {
    [c.same, c.differ, c.only_bluecaster, c.only_windows]
}

/// What Windows keeps: names, types and sizes, never the data
pub fn value_names(list: &[WindowsValueName]) -> String {
    list.iter()
        .map(|v| {
            let count = if v.count > 1 { format!(", ×{}", v.count) } else { String::new() };
            format!("{} ({}, {} B{count})", v.name, v.kind, v.size)
        })
        .collect::<Vec<_>>()
        .join(", ")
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

    #[test]
    fn a_codec_shows_its_own_overrides_set_in_developer_mode_only() {
        let mut s = settings();
        assert!(["aac", "ldac", "lhdcv5", "lc3", "lc3_ll"].iter().all(|c| !codec_overridden(c, &s)));
        assert_eq!(codec_overrides("sbc"), None);
        s.dev_overrides.aac_bitrate_kbps = 256;
        s.dev_debug.le_media_preset = "48_4_1".into();
        assert!(codec_overridden("aac", &s) && codec_overridden("lc3", &s) && codec_overridden("lc3_ll", &s));
        assert!(!codec_overridden("ldac", &s), "another codec's override");
        s.dev_overrides.abr_extended = true;
        assert!(codec_overridden("ldac", &s) && codec_overridden("lhdcv5", &s));
        assert!(!codec_overridden("opus", &s));
        set_bitrate_kbps("opus05", &mut s.dev_overrides, 300);
        assert!(codec_overridden("opus05", &s) && !codec_overridden("opus", &s));
        s.developer_mode = false;
        assert!(!codec_overridden("aac", &s));
    }

    #[test]
    fn features_are_off_until_turned_on_and_count_only_in_developer_mode() {
        // A file without the switches: every feature off, no tool
        let mut s = settings();
        assert_eq!(s.dev_features, DevFeatures::default());
        assert!(!developer_codecs(&s) && !feature(&s, |f| f.crossfeed || f.pairing_keys));
        assert!(tools(&s).is_empty());
        // Keyboards and mice on from before: their page stays
        s.hid_host = true;
        assert_eq!(tools(&s), [Tool::Hid]);
        s.hid_host = false;
        s.dev_features = DevFeatures::ALL_ON;
        assert!(developer_codecs(&s) && feature(&s, |f| f.crossfeed && f.pairing_keys));
        assert_eq!(
            tools(&s),
            [
                Tool::Hid,
                Tool::Auracast,
                Tool::Tws,
                Tool::Receiver,
                Tool::Chip,
                Tool::Measure,
                Tool::Sink,
                Tool::MoreHeadphones,
                Tool::PcLink,
                Tool::Gaia,
                Tool::RateTest
            ]
        );
        s.dev_features.developer_codecs = false;
        s.dev_features.auracast = false;
        s.dev_features.measure = false;
        s.dev_features.a2dp_sink = false;
        s.dev_features.multi_output = false;
        s.dev_features.pc_link = false;
        s.dev_features.gaia = false;
        s.dev_features.rate_test = false;
        assert!(!developer_codecs(&s));
        assert_eq!(tools(&s), [Tool::Hid, Tool::Tws, Tool::Receiver, Tool::Chip]);
        // The PC audio link's tab comes with its switch alone
        s.dev_features.pc_link = true;
        assert_eq!(tools(&s), [Tool::Hid, Tool::Tws, Tool::Receiver, Tool::Chip, Tool::PcLink]);
        s.dev_features.pc_link = false;
        s.dev_features = DevFeatures::ALL_ON;
        s.developer_mode = false;
        assert!(!developer_codecs(&s) && !feature(&s, |f| f.crossfeed));
    }

    #[test]
    fn each_switch_reads_what_it_writes() {
        let all = every_switch();
        let mut ids = Vec::new();
        for f in &all {
            let mut s = settings();
            for v in [true, false, true] {
                (f.set)(&mut s, v);
                assert_eq!((f.get)(&s), v, "{}", f.id);
            }
            ids.push(f.id);
        }
        let count = ids.len();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), count, "ids are unique");
        // Every flag of DevFeatures has its switch
        let mut s = settings();
        s.dev_features = DevFeatures::ALL_ON;
        for f in &all {
            (f.set)(&mut s, false);
            // Every label and hint has its English text
            for key in [Some(f.label), f.hint].into_iter().flatten() {
                assert_ne!(crate::i18n::english(key), key, "{}", f.id);
            }
        }
        let off = serde_json::to_value(s.dev_features).unwrap();
        assert!(off.as_object().unwrap().values().all(|v| v == false), "{off}");
    }

    #[test]
    fn every_tool_has_its_switch_in_the_tools_order() {
        let mut s = settings();
        let mut order = Vec::new();
        for f in tool_switches() {
            let before = tools(&s);
            (f.set)(&mut s, true);
            let added: Vec<Tool> = tools(&s).into_iter().filter(|t| !before.contains(t)).collect();
            assert_eq!(added.len(), 1, "{}", f.id);
            order.push(added[0]);
        }
        assert_eq!(order, tools(&s));
        let pc = tool_switches().into_iter().find(|f| f.id == "dev-feature-pc-link").unwrap();
        assert_eq!(pc.label, "ui.dev.pc_link");
    }

    #[test]
    fn each_tab_counts_only_its_own_changes() {
        let mut d = no_debug();
        assert!(!adapter_debug_changed(&d) && !le_debug_changed(&d));
        d.mtk_iso_bulk = true;
        d.le_keys_to_windows = true;
        assert!(adapter_debug_changed(&d) && !le_debug_changed(&d));
        d = no_debug();
        d.le_rtn_p_to_c = Some(0);
        assert!(!adapter_debug_changed(&d) && le_debug_changed(&d));
        let mut s = settings();
        assert!(!overrides_changed(&s.dev_overrides) && !log_changed(&s));
        s.dev_overrides.packet_dump = true;
        assert!(!overrides_changed(&s.dev_overrides) && log_changed(&s));
        s.dev_overrides.rtp_marker = true;
        assert!(overrides_changed(&s.dev_overrides));
    }

    #[test]
    fn vendors_by_id() {
        // Developer.test: "sets each vendor's protocol and options by vendor id (issue #237)"
        let none = BTreeMap::new();
        assert!(!vendors_active(&none));
        let v = vendor_with_mode(&none, "oppo", VendorMode::Always);
        assert_eq!(
            v,
            BTreeMap::from([("oppo".to_owned(), VendorOverride { mode: VendorMode::Always, options: vec![] })])
        );
        assert!(vendors_active(&v));
        let v = vendor_with_option(&v, "oppo", "every_connection", true);
        assert_eq!(v["oppo"].options, vec!["every_connection".to_owned()]);
        assert_eq!(v["oppo"].mode, VendorMode::Always);
        let v = vendor_with_option(&v, "oppo", "every_connection", false);
        let v = vendor_with_mode(&v, "oppo", VendorMode::Auto);
        // Defaults left in the map count as off
        assert!(!vendors_active(&v));
        assert_eq!(vendor_of(&none, "huawei"), VendorOverride::default());
    }

    #[test]
    fn debug_fields() {
        // Developer.test: "keeps the MediaTek experiments on the Debug tab"
        assert_eq!(commit_pad("99999"), 4096);
        assert_eq!(commit_pad(""), 0);
        assert_eq!(commit_pad("abc"), 0);
        assert_eq!(hex_text(" fc00 01 "), "FC00 01");
        assert_eq!(hex_text(" 40 01 0000abcd 00000001 "), "40 01 0000ABCD 00000001");
        assert_eq!(commit_iso_queue("20"), 12);
        // LE Audio: empty fields are Auto, RTN 0 is a value of its own
        assert_eq!(le_number("100", 4000), Some(100));
        assert_eq!(le_number("0", 15), Some(0));
        assert_eq!(le_number("", 15), None);
        assert_eq!(le_number("  ", 15), None);
        assert_eq!(le_number("99", 15), Some(15));
        assert_eq!(MIC_PRESETS.len(), 16);
        assert_eq!(MEDIA_PRESETS.len(), 10);
    }

    #[test]
    fn overrides_fields() {
        // Developer.test: "saves the overrides and resets them from the app settings"
        assert_eq!(commit_bitrate("aac", "9999"), 512);
        assert_eq!(commit_bitrate("aac", "10"), 32);
        assert_eq!(commit_bitrate("aac", ""), 0);
        assert_eq!(commit_bitrate("aac", "-5"), 0);
        assert_eq!(commit_bitrate("aac", "x"), 0);
        // Any rate LHDC V5's encoder takes, not only its table's (#897)
        assert_eq!(commit_bitrate("lhdcv5", "530"), 530);
        assert_eq!(commit_bitrate("lhdcv5", "1400"), 1000);
        assert_eq!(commit_bitrate("opus", "1"), 6);
        assert_eq!(commit_bitrate("ldac", "500"), 0, "no field");
        assert_eq!(commit_queue_wait("5"), 50);
        assert_eq!(commit_queue_wait(""), 0);
        assert_eq!(commit_queue_wait("3000"), 2000);
        assert_eq!(commit_queue_wait("125.5"), 126);
        assert_eq!(zero_empty(0), "");
        assert_eq!(zero_empty(512), "512");
    }

    #[test]
    fn logging_fields() {
        // Developer.test: "saves the logging settings in range"
        assert_eq!(commit_keep_days("1000", 7), 365);
        assert_eq!(commit_keep_days("0", 7), 1);
        assert_eq!(commit_keep_days("", 7), 7);
        assert_eq!(commit_keep_days("x", 9), 9);
        assert_eq!(commit_day_cap("5", 100), 10);
        assert_eq!(commit_day_cap("99999", 100), 10240);
    }

    #[test]
    fn reset_all_clears_every_tab() {
        let mut s = settings();
        assert!(all_default(&s));
        s.dev_overrides.rtp_marker = true;
        s.dev_debug.mtk_iso_bulk = true;
        s.dev_debug.le_rtn_p_to_c = Some(0);
        s.dev_log.keep_days = 365;
        s.volume_mixer = true;
        s.dev_vendors = vendor_with_mode(&BTreeMap::new(), "oppo", VendorMode::Never);
        assert!(!all_default(&s));
        reset_all(&mut s);
        assert!(all_default(&s));
        assert_eq!(s.dev_debug, no_debug());
        assert!(s.developer_mode);
        // A vendor left at its defaults counts as default
        s.dev_vendors = vendor_with_mode(&BTreeMap::new(), "oppo", VendorMode::Auto);
        assert!(all_default(&s));
        // Alphas are not this screen's reset
        s.include_alphas = true;
        assert!(all_default(&s));
    }

    #[test]
    fn packet_sizes() {
        assert!(packet_valid("1023"));
        assert!(!packet_valid("678"));
        assert!(!packet_valid("1680"));
        assert!(!packet_valid("1000.5"));
        assert!(!packet_valid(""));
        assert_eq!(packet_commit(Some("800"), 1023), Some(800));
        assert_eq!(packet_commit(Some("1023"), 1023), None);
        assert_eq!(packet_commit(Some("1"), 1023), None);
        assert_eq!(packet_commit(None, 1023), None);
    }

    #[test]
    fn search_finds_every_word_in_any_text_and_case() {
        let texts = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
        let row = texts(&["Keep the LDAC bit rate on a slow link", "Media path"]);
        assert_eq!(search_words("  LDAC   slow "), ["ldac", "slow"]);
        assert!(search_words(" \t ").is_empty());
        assert!(search_hit(&search_words("ldac"), &row));
        assert!(search_hit(&search_words("Bit Rate"), &row), "words in any order and case");
        // A word in the label, another in the section title
        assert!(search_hit(&search_words("media ldac"), &row));
        assert!(!search_hit(&search_words("ldac mic"), &row), "every word must be found");
        assert!(!search_hit(&search_words("aac"), &texts(&["Codecs"])));
        // Not ASCII
        assert!(search_hit(&search_words("ÉCHANTILLON"), &texts(&["Taux d'échantillonnage"])));
        assert!(search_hit(&search_words("ログ"), &texts(&["ログの保存日数"])));
        // No words: everything (the caller shows the tabs then)
        assert!(search_hit(&[], &row));
    }

    #[test]
    fn search_reads_the_english_text_too() {
        let [shown, english] = search_texts("ui.dev.features");
        assert_eq!(shown, english, "English is shown in tests");
        assert_eq!(english, crate::i18n::english("ui.dev.features"));
        assert!(!english.is_empty() && english != "ui.dev.features");
    }

    #[test]
    fn windows_value_names() {
        // Developer.test: names, types and sizes, never the data
        let v = |name: &str, kind: &str, size, count| WindowsValueName {
            name: name.into(),
            kind: kind.into(),
            size,
            count,
        };
        assert_eq!(
            value_names(&[v("LTK", "binary", 16, 1), v("ERand", "QWORD", 8, 1)]),
            "LTK (binary, 16 B), ERand (QWORD, 8 B)"
        );
        assert_eq!(value_names(&[v("IRK", "binary", 16, 3)]), "IRK (binary, 16 B, ×3)");
        assert_eq!(
            key_count_args(&KeyCounts { same: 1, differ: 0, only_bluecaster: 2, only_windows: 3 }),
            [1, 0, 2, 3]
        );
    }
}

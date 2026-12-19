//! The decisions behind the Auracast tab (Developer screen) and its matrix
//! mixer: the broadcast's choices and the request they make, when the
//! broadcast counts as live, the length checks, the adapter list, and the
//! mixer's fields.

use std::collections::{BTreeMap, HashMap};

use ipc::{
    AdapterInfo, AudioDevice, AuracastReceiverCandidate, AuracastReceiverStatus, AuracastSub, BroadcastReceiver,
    DriverKind, Method, SourceInfo, StreamState, StreamStatus,
};

use super::adapter::adapter_title_in;
use crate::format::js_trim;
use crate::i18n::{js_number, t, tm};
use crate::series::to_fixed;
use crate::t;

/// What is broadcast: the test tone, the system audio, the loopback of an
/// output device or a recording device (each by its endpoint id)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Source {
    Tone,
    Loopback,
    Output(String),
    Input(String),
    /// What the A2DP sink tool receives
    Received,
}

/// A device source's kind
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Output,
    Input,
}

impl DeviceKind {
    pub fn as_str(self) -> &'static str {
        match self {
            DeviceKind::Output => "output",
            DeviceKind::Input => "input",
        }
    }
}

impl Source {
    /// A device source's kind and endpoint id; None: the tone or system audio
    pub fn device(&self) -> Option<(DeviceKind, &str)> {
        match self {
            Source::Output(id) => Some((DeviceKind::Output, id)),
            Source::Input(id) => Some((DeviceKind::Input, id)),
            Source::Tone | Source::Loopback | Source::Received => None,
        }
    }
}

/// The names of the devices listed so far, by id, for a chosen one that is gone
pub type DeviceNames = HashMap<String, String>;

/// The source as stream.start_broadcast and auracast.set_source take it
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceParams {
    pub source: String,
    pub source_id: Option<String>,
    pub source_name: Option<String>,
}

impl SourceParams {
    pub fn set_source_request(&self) -> Method {
        Method::AuracastSetSource {
            source: self.source.clone(),
            source_id: self.source_id.clone(),
            source_name: self.source_name.clone(),
        }
    }
}

/// The source as stream.start_broadcast and auracast.set_source take it
/// (`names`: the names of devices listed before, for one that is gone)
pub fn source_params(
    source: &Source,
    outputs: &[AudioDevice],
    inputs: &[AudioDevice],
    names: &DeviceNames,
) -> SourceParams {
    let Some((kind, id)) = source.device() else {
        let source = match source {
            Source::Tone => "tone",
            Source::Received => "bluetooth",
            _ => "loopback",
        };
        return SourceParams { source: source.to_owned(), source_id: None, source_name: None };
    };
    let list = if kind == DeviceKind::Output { outputs } else { inputs };
    let name = list.iter().find(|d| d.id == id).map(|d| d.name.clone()).or_else(|| names.get(id).cloned());
    SourceParams { source: kind.as_str().to_owned(), source_id: Some(id.to_owned()), source_name: name }
}

/// Whether the broadcast's stream info names the source sent as `params`
/// (a device by the name sent, or by its id when none was)
pub fn plays_source(info: Option<&SourceInfo>, params: &SourceParams) -> bool {
    let Some(info) = info else { return false };
    let kind = if info.kind == "virtual" { "output" } else { info.kind.as_str() };
    if kind != params.source {
        return false;
    }
    match &params.source_id {
        None => true,
        Some(id) => info.name == *params.source_name.as_ref().unwrap_or(id),
    }
}

/// The choice of what the broadcast plays (its stream info), a device by
/// its name (the first of two with the same name); None: none of them
pub fn source_of_info(info: Option<&SourceInfo>, outputs: &[AudioDevice], inputs: &[AudioDevice]) -> Option<Source> {
    let info = info?;
    let named = |list: &[AudioDevice]| list.iter().find(|d| d.name == info.name).map(|d| d.id.clone());
    match info.kind.as_str() {
        "tone" => Some(Source::Tone),
        "loopback" => Some(Source::Loopback),
        "bluetooth" => Some(Source::Received),
        "output" | "virtual" => named(outputs).map(Source::Output),
        "input" => named(inputs).map(Source::Input),
        _ => None,
    }
}

/// One entry of the source list; entries with the same group (next to each
/// other) go under one heading
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceOption {
    pub value: Source,
    pub label: String,
    pub group: Option<String>,
}

/// The sources to choose from: the tone, the system audio, what the A2DP
/// sink tool receives (`received`: its feature is on, view::developer::
/// a2dp_sink; kept in the list while chosen), Windows' output and recording
/// devices, and a chosen device that is not there now (by its name in
/// `names`, the devices listed before)
pub fn source_options(
    chosen: &Source,
    outputs: &[AudioDevice],
    inputs: &[AudioDevice],
    names: &DeviceNames,
    received: bool,
) -> Vec<SourceOption> {
    let plain = |value: Source, key: &str| SourceOption { value, label: t(key), group: None };
    let device = |make: fn(String) -> Source, group: String| {
        move |d: &AudioDevice| SourceOption {
            value: make(d.id.clone()),
            label: d.name.clone(),
            group: Some(group.clone()),
        }
    };
    let mut options =
        vec![plain(Source::Tone, "receiver.source_tone"), plain(Source::Loopback, "receiver.source_system")];
    if received || *chosen == Source::Received {
        options.push(plain(Source::Received, "capture.bluetooth"));
    }
    options.extend(outputs.iter().map(device(Source::Output, t("ui.dev.auracast_outputs"))));
    options.extend(inputs.iter().map(device(Source::Input, t("ui.dev.auracast_inputs"))));
    if !options.iter().any(|o| o.value == *chosen) {
        let d = chosen.device();
        let input = matches!(d, Some((DeviceKind::Input, _)));
        let group = t(if input { "ui.dev.auracast_inputs" } else { "ui.dev.auracast_outputs" });
        let name = d
            .and_then(|(_, id)| names.get(id))
            .filter(|n| !n.is_empty())
            .cloned()
            .unwrap_or_else(|| t(if input { "capture.input" } else { "capture.output" }));
        options.push(SourceOption {
            value: chosen.clone(),
            label: t!("ui.dev.auracast_device_gone", name),
            group: Some(group),
        });
    }
    options
}

/// A source whose Windows volume the broadcast can follow (not the tone,
/// nor a recording device: its recording level is in the audio already;
/// nor the received audio, which has no Windows device)
pub fn followable(s: &Source) -> bool {
    !matches!(s, Source::Tone | Source::Input(_) | Source::Received)
}

/// The broadcast's configuration (BAP broadcast settings, 10 ms frames):
/// 48 kHz at 124, 96 (high, the default) or 80 kbps per channel, 32 kHz,
/// 24 kHz (standard), 16 kHz. Less per channel leaves more air for the
/// retransmissions and for a receiver that syncs two broadcasts at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    /// 48_6: 155 octets
    Hq124,
    /// 48_4: 120 octets
    Hq,
    /// 48_2: 100 octets
    Hq80,
    /// 32_2: 80 octets
    Mq,
    /// 24_2: 60 octets
    Sq,
    /// 16_2: 40 octets
    Lq,
}

impl Quality {
    /// In the order the list shows them
    pub const ALL: [Quality; 6] = [Quality::Hq124, Quality::Hq, Quality::Hq80, Quality::Mq, Quality::Sq, Quality::Lq];

    /// From [`Quality::as_str`]; None for another
    pub fn parse(s: &str) -> Option<Quality> {
        Quality::ALL.into_iter().find(|q| q.as_str() == s)
    }

    /// The value stream.start_broadcast takes ("hq", "mq", "sq" as before)
    pub fn as_str(self) -> &'static str {
        match self {
            Quality::Hq124 => "48_6",
            Quality::Hq => "hq",
            Quality::Hq80 => "48_2",
            Quality::Mq => "mq",
            Quality::Sq => "sq",
            Quality::Lq => "16_2",
        }
    }

    pub fn sampling_khz(self) -> u32 {
        match self {
            Quality::Hq124 | Quality::Hq | Quality::Hq80 => 48,
            Quality::Mq => 32,
            Quality::Sq => 24,
            Quality::Lq => 16,
        }
    }

    /// LC3 bitrate of one channel
    pub fn kbps(self) -> u32 {
        match self {
            Quality::Hq124 => 124,
            Quality::Hq => 96,
            Quality::Hq80 => 80,
            Quality::Mq => 64,
            Quality::Sq => 48,
            Quality::Lq => 32,
        }
    }
}

/// How long the broadcast's audio may take (presentation delay,
/// transport latency, retransmissions; le_audio::broadcast::BroadcastLatency)
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Latency {
    /// 40 ms
    #[default]
    Normal,
    /// 20 ms
    Low,
    /// 10 ms
    Lowest,
}

impl Latency {
    pub const ALL: [Latency; 3] = [Latency::Normal, Latency::Low, Latency::Lowest];

    pub fn parse(s: &str) -> Option<Latency> {
        Latency::ALL.into_iter().find(|l| l.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Latency::Normal => "normal",
            Latency::Low => "low",
            Latency::Lowest => "lowest",
        }
    }

    /// The presentation delay
    pub fn delay_ms(self) -> u32 {
        match self {
            Latency::Normal => 40,
            Latency::Low => 20,
            Latency::Lowest => 10,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channels {
    Stereo,
    Mono,
    Split,
    Matrix,
    /// The matrix mixer's four outputs in one BIG of four BIS
    Single,
}

/// How [`Channels::Single`] lays out its four BIS (le_audio::broadcast::SingleMode)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleLayout {
    /// FL FR, the rear without a location, one subgroup
    RearMono,
    /// FL FR BL BR, one subgroup
    Located,
    /// Two subgroups of FL FR
    Pairs,
    /// A subgroup per BIS, none located
    PerBis,
    /// 2.1: the subwoofer's FL FR subgroup first (for receivers left to
    /// themselves), then the main pair's
    Sub,
    /// 2.1 with one mono subwoofer BIS first, then FL FR (three BIS)
    SubMono,
    /// 3.1: a mono subwoofer BIS first, then FL FR and the centre
    Center,
    /// 5.1: a mono subwoofer BIS first, then FL FR and the centre, then
    /// the rear (six BIS)
    Surround,
    /// 5.1 as two broadcasts of three BIS: the rear and the subwoofer
    /// ("Rear", on the assistant's adapter when one is set), then the
    /// front and the centre ("Front")
    SurroundPair,
    /// 5.1 as two broadcasts the other way round: 1.1 (the subwoofer and
    /// the centre, "Sub", on the assistant's adapter, first), then 4.0
    /// (FL FR, RL RR, "Quad")
    SurroundQuad,
}

impl SingleLayout {
    pub const ALL: [SingleLayout; 10] = [
        SingleLayout::RearMono,
        SingleLayout::Located,
        SingleLayout::Pairs,
        SingleLayout::PerBis,
        SingleLayout::Sub,
        SingleLayout::SubMono,
        SingleLayout::Center,
        SingleLayout::Surround,
        SingleLayout::SurroundPair,
        SingleLayout::SurroundQuad,
    ];

    /// The layout's name as stream.start_broadcast takes it
    pub fn layout(self) -> &'static str {
        match self {
            SingleLayout::RearMono => "single",
            SingleLayout::Located => "single_located",
            SingleLayout::Pairs => "single_pairs",
            SingleLayout::PerBis => "single_per_bis",
            SingleLayout::Sub => "single_2_1",
            SingleLayout::SubMono => "single_2_1_mono",
            SingleLayout::Center => "single_3_1",
            SingleLayout::Surround => "single_5_1",
            SingleLayout::SurroundPair => "single_5_1_pair",
            SingleLayout::SurroundQuad => "single_5_1_quad",
        }
    }

    pub fn label_key(self) -> &'static str {
        match self {
            SingleLayout::RearMono => "ui.dev.auracast_single_rear_mono",
            SingleLayout::Located => "ui.dev.auracast_single_located",
            SingleLayout::Pairs => "ui.dev.auracast_single_pairs",
            SingleLayout::PerBis => "ui.dev.auracast_single_per_bis",
            SingleLayout::Sub => "ui.dev.auracast_single_sub",
            SingleLayout::SubMono => "ui.dev.auracast_single_sub_mono",
            SingleLayout::Center => "ui.dev.auracast_single_3_1",
            SingleLayout::Surround => "ui.dev.auracast_single_5_1",
            SingleLayout::SurroundPair => "ui.dev.auracast_single_5_1_pair",
            SingleLayout::SurroundQuad => "ui.dev.auracast_single_5_1_quad",
        }
    }

    /// 5.1 as two broadcasts, one per adapter
    pub fn two_halves(self) -> bool {
        matches!(self, SingleLayout::SurroundPair | SingleLayout::SurroundQuad)
    }

    /// The quality label of the second adapter's broadcast
    pub fn second_quality_key(self) -> &'static str {
        match self {
            SingleLayout::SurroundQuad => "ui.dev.auracast_low_center_quality",
            _ => "ui.dev.auracast_rear_quality",
        }
    }
}

/// Which receivers play which outputs (one or more each, as an Auracast
/// assistant tells them)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrangement {
    /// One receiver for all: stereo, or the mono one
    One,
    /// A left and a right receiver
    LeftRight,
    /// Four mono receivers: FL FR RL RR
    FourMono,
    /// A stereo front and two mono rears
    StereoTwoMono,
    /// A stereo front and a stereo rear
    TwoStereo,
    /// 3.1: a left, a right and a centre receiver
    ThreeMono,
    /// 3.1: a stereo front and a centre receiver
    StereoCenter,
    /// 5.1: six mono receivers, FL FR C RL RR and the subwoofer
    SixMono,
}

impl Arrangement {
    pub fn label_key(self) -> &'static str {
        match self {
            Arrangement::One => "ui.dev.auracast_rx_one",
            Arrangement::LeftRight => "ui.dev.auracast_rx_left_right",
            Arrangement::FourMono => "ui.dev.auracast_rx_four_mono",
            Arrangement::StereoTwoMono => "ui.dev.auracast_rx_stereo_two_mono",
            Arrangement::TwoStereo => "ui.dev.auracast_rx_two_stereo",
            Arrangement::ThreeMono => "ui.dev.auracast_rx_three_mono",
            Arrangement::StereoCenter => "ui.dev.auracast_rx_stereo_center",
            Arrangement::SixMono => "ui.dev.auracast_rx_six_mono",
        }
    }
}

/// The arrangements a layout offers, the first its default. A 2.1
/// broadcast's are for the main pair: the subwoofer is a receiver left to
/// itself (it takes the first subgroup).
pub fn arrangements(channels: Channels, single: SingleLayout) -> &'static [Arrangement] {
    match channels {
        Channels::Stereo => &[Arrangement::One, Arrangement::LeftRight],
        Channels::Mono => &[Arrangement::One],
        Channels::Split => &[Arrangement::LeftRight],
        Channels::Single if matches!(single, SingleLayout::Sub | SingleLayout::SubMono) => {
            &[Arrangement::LeftRight, Arrangement::One]
        }
        Channels::Single if single == SingleLayout::Center => &[Arrangement::ThreeMono, Arrangement::StereoCenter],
        Channels::Single
            if matches!(single, SingleLayout::Surround | SingleLayout::SurroundPair | SingleLayout::SurroundQuad) =>
        {
            &[Arrangement::SixMono]
        }
        Channels::Matrix | Channels::Single => {
            &[Arrangement::FourMono, Arrangement::StereoTwoMono, Arrangement::TwoStereo]
        }
    }
}

/// A place for receivers: the outputs they play
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Slot {
    /// Its key in [`Choices::receivers`] (kept from one arrangement to another)
    pub key: &'static str,
    /// The outputs, as stream.start_broadcast's receivers name them
    pub channels: &'static [&'static str],
    pub label_key: &'static str,
}

const FRONT: Slot = Slot { key: "FL+FR", channels: &["FL", "FR"], label_key: "ui.dev.auracast_slot_front" };
const REAR: Slot = Slot { key: "RL+RR", channels: &["RL", "RR"], label_key: "ui.dev.auracast_slot_rear" };
const STEREO: Slot = Slot { key: "FL+FR", channels: &["FL", "FR"], label_key: "ui.dev.auracast_slot_stereo" };
const MONO: Slot = Slot { key: "M", channels: &["M"], label_key: "ui.dev.auracast_slot_mono" };
const LEFT: Slot = Slot { key: "FL", channels: &["FL"], label_key: "ui.dev.auracast_slot_left" };
const RIGHT: Slot = Slot { key: "FR", channels: &["FR"], label_key: "ui.dev.auracast_slot_right" };
const FL: Slot = Slot { key: "FL", channels: &["FL"], label_key: "ui.dev.auracast_slot_fl" };
const FR: Slot = Slot { key: "FR", channels: &["FR"], label_key: "ui.dev.auracast_slot_fr" };
const RL: Slot = Slot { key: "RL", channels: &["RL"], label_key: "ui.dev.auracast_slot_rl" };
const RR: Slot = Slot { key: "RR", channels: &["RR"], label_key: "ui.dev.auracast_slot_rr" };
const CENTER: Slot = Slot { key: "C", channels: &["C"], label_key: "ui.dev.auracast_slot_c" };
const SUB: Slot = Slot { key: "SUB", channels: &["SUB"], label_key: "ui.dev.auracast_slot_sub" };

/// A receiver chosen for a slot
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReceiverPick {
    pub address: String,
    pub name: String,
}

/// Saved LE Audio devices to offer as receivers: those without BASS left
/// out, those not known yet marked
pub fn receiver_options(candidates: &[AuracastReceiverCandidate]) -> Vec<(String, String)> {
    let mut v = vec![(String::new(), t("ui.dev.auracast_rx_none"))];
    v.extend(candidates.iter().filter(|c| c.bass != Some(false)).map(|c| {
        let name = if c.name.is_empty() { c.address.clone() } else { c.name.clone() };
        let label = if c.bass.is_none() { t!("ui.dev.auracast_rx_unchecked", name) } else { name };
        (c.address.clone(), label)
    }));
    v
}

/// A receiver's output by its name in the API ("FL", "RR", "M"), as the
/// slots name it; the name itself for another
pub fn channel_label(channel: &str) -> String {
    let key = match channel {
        "FL" | "L" => "ui.dev.auracast_slot_fl",
        "FR" | "R" => "ui.dev.auracast_slot_fr",
        "RL" => "ui.dev.auracast_slot_rl",
        "RR" => "ui.dev.auracast_slot_rr",
        "C" => "ui.dev.auracast_slot_c",
        "SUB" => "ui.dev.auracast_slot_sub",
        "M" => "ui.dev.auracast_slot_mono",
        other => return other.to_string(),
    };
    t(key)
}

/// A receiver's state as the list of the broadcast's receivers shows it
pub fn receiver_status_text(r: &AuracastReceiverStatus) -> String {
    let who = if r.name.is_empty() { r.address.clone() } else { r.name.clone() };
    format!("{who}: {}", receiver_status_line(r))
}

/// The receiver's state alone, without its BIS or battery: the tray's
/// narrow rows ("playing", "synchronized (muted on it)")
pub fn receiver_status_short(r: &AuracastReceiverStatus) -> String {
    let phase = match r.phase.as_str() {
        "playing" => t("ui.dev.auracast_rx_playing_short"),
        p @ ("waiting" | "looking" | "connecting" | "ready" | "added" | "synced" | "done" | "not_found" | "no_bass"
        | "refused" | "failed") => t(&format!("ui.dev.auracast_rx_{p}")),
        other => other.to_owned(),
    };
    if r.detail.is_empty() { phase } else { format!("{phase} ({})", detail_text(&r.detail)) }
}

/// How a receiver's name is coloured (its state is in its tooltip)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RxTone {
    /// Being reached, or between states: the plain text colour
    Plain,
    /// It plays, the assistant's link up (or closed by the assistant)
    Good,
    /// It plays, but closed the assistant's link: not reached from here
    Warn,
    /// Not reached at all, or it refused
    Bad,
}

pub fn receiver_tone(r: &AuracastReceiverStatus) -> RxTone {
    match r.phase.as_str() {
        "playing" if r.detail == "link closed by it" => RxTone::Warn,
        "playing" => RxTone::Good,
        "not_found" | "no_bass" | "refused" | "failed" => RxTone::Bad,
        _ => RxTone::Plain,
    }
}

/// A receiver's detail as shown: the assistant's known ones translated,
/// any other as it came
fn detail_text(detail: &str) -> String {
    match detail {
        "link closed" => t("ui.dev.auracast_rx_link_closed"),
        "link closed by it" => t("ui.dev.auracast_rx_link_closed_by_it"),
        other => other.to_owned(),
    }
}

/// [`receiver_status_text`] without the receiver's name (an earbud shown
/// under its set's name)
pub fn receiver_status_line(r: &AuracastReceiverStatus) -> String {
    let bis = |v: &[u8]| v.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(", ");
    let phase = match r.phase.as_str() {
        "playing" => t!("ui.dev.auracast_rx_playing", bis(&r.bis)),
        p @ ("waiting" | "looking" | "connecting" | "ready" | "added" | "synced" | "done" | "not_found" | "no_bass"
        | "refused" | "failed") => t(&format!("ui.dev.auracast_rx_{p}")),
        other => other.to_owned(),
    };
    let asked = if r.asked.is_empty() { String::new() } else { t!("ui.dev.auracast_rx_asked", bis(&r.asked)) };
    let detail = if r.detail.is_empty() { String::new() } else { format!(" ({})", detail_text(&r.detail)) };
    let battery = r.battery.map_or(String::new(), |b| t!("ui.dev.auracast_rx_battery", b));
    format!("{phase}{detail}{asked}{battery}")
}

/// How a pair of matrix outputs is sent (le_audio::broadcast::PairMode)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairMode {
    Stereo,
    Separate,
    Subgroups,
    Off,
}

impl PairMode {
    /// From [`PairMode::as_str`]; None for another
    pub fn parse(s: &str) -> Option<PairMode> {
        [PairMode::Stereo, PairMode::Separate, PairMode::Subgroups, PairMode::Off].into_iter().find(|m| m.as_str() == s)
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PairMode::Stereo => "stereo",
            PairMode::Separate => "separate",
            PairMode::Subgroups => "subgroups",
            PairMode::Off => "off",
        }
    }
}

/// The BIGs (broadcasts) a pair takes
pub fn pair_bigs(m: PairMode) -> u32 {
    match m {
        PairMode::Separate => 2,
        PairMode::Off => 0,
        PairMode::Stereo | PairMode::Subgroups => 1,
    }
}

/// How long after a change of source the stream info names the one that
/// plays (the core switches at its next 200 ms tick, then opens the capture)
pub const SOURCE_SETTLE_MS: u64 = 1500;
/// BIGs the ASUS BT600 runs at most (a third: LE Create BIG 0x0D)
pub const MAX_BIGS: u32 = 2;

/// The core's limits (le_audio::broadcast): UTF-8 bytes
pub const NAME_BYTES: (usize, usize) = (4, 32);
pub const CODE_BYTES: (usize, usize) = (4, 16);

/// The form's choices; they outlive the view (one set per core connection)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choices {
    pub name: String,
    pub code: String,
    pub quality: Quality,
    pub latency: Latency,
    pub channels: Channels,
    /// Matrix: the front (FL FR) and the rear (RL RR), each with its rate
    pub front: PairMode,
    pub rear: PairMode,
    pub front_quality: Quality,
    pub rear_quality: Quality,
    /// [`Channels::Single`]: how its BIS are laid out
    pub single: SingleLayout,
    /// Who plays what (of [`arrangements`] for the channels)
    pub arrangement: Arrangement,
    /// The receivers of each slot by its key (one each for now)
    pub receivers: BTreeMap<String, Vec<ReceiverPick>>,
    pub source: Source,
    /// The broadcast's volume follows the Windows volume
    pub follow: bool,
    /// The assistant closes its link to each receiver once it plays
    pub leave_receivers: bool,
    /// Left / right separately with each BIS located (layout split_located)
    pub split_located: bool,
}

impl Default for Choices {
    fn default() -> Choices {
        Choices {
            name: "BlueCaster".to_owned(),
            code: String::new(),
            quality: Quality::Hq,
            latency: Latency::Normal,
            channels: Channels::Stereo,
            front: PairMode::Stereo,
            rear: PairMode::Stereo,
            front_quality: Quality::Hq,
            rear_quality: Quality::Hq,
            single: SingleLayout::RearMono,
            arrangement: Arrangement::One,
            receivers: BTreeMap::new(),
            source: Source::Tone,
            follow: false,
            leave_receivers: false,
            split_located: false,
        }
    }
}

/// The layout as stream.start_broadcast takes it
pub fn layout_of(channels: Channels, front: PairMode, rear: PairMode) -> Option<String> {
    match channels {
        Channels::Mono => None,
        Channels::Matrix => Some(format!("matrix_{}_{}", front.as_str(), rear.as_str())),
        Channels::Stereo => Some("stereo".to_owned()),
        Channels::Split => Some("split".to_owned()),
        Channels::Single => Some("single".to_owned()),
    }
}

/// The error of a name or code field, None when it is fine (an empty code: none)
pub fn length_error(text: &str, (min, max): (usize, usize), optional: bool) -> Option<String> {
    let n = if optional { text.len() } else { js_trim(text).len() };
    if optional && n == 0 {
        return None;
    }
    (n < min || n > max).then(|| t!("ui.dev.auracast_err_length", min, max))
}

impl Choices {
    pub fn matrix(&self) -> bool {
        self.channels == Channels::Matrix
    }

    /// 5.1 as two broadcasts: the rear's (with the subwoofer) at a quality
    /// of its own
    pub fn two_halves(&self) -> bool {
        self.channels == Channels::Single && self.single.two_halves()
    }

    /// Chooses the channels. One BIG of four BIS goes from high quality to
    /// medium: at 48 kHz its four BIS lost most of their audio on the
    /// adapter tried (an ASUS BT600), at 32 kHz none. High stays choosable.
    pub fn set_channels(&mut self, channels: Channels) {
        if channels == Channels::Single && self.channels != Channels::Single && self.quality.sampling_khz() == 48 {
            self.quality = Quality::Mq;
        }
        // 5.1's rear as its front until chosen otherwise (the same rule)
        if channels == Channels::Single && self.channels != Channels::Single && self.rear_quality.sampling_khz() == 48 {
            self.rear_quality = Quality::Mq;
        }
        // 5.1's rear as its front until chosen otherwise (the same rule)
        if channels == Channels::Single && self.channels != Channels::Single && self.rear_quality.sampling_khz() == 48 {
            self.rear_quality = Quality::Mq;
        }
        self.channels = channels;
    }

    /// Fed by the matrix mixer: a matrix, or its outputs in one BIG
    pub fn mixed(&self) -> bool {
        matches!(self.channels, Channels::Matrix | Channels::Single)
    }

    /// The layout as stream.start_broadcast takes it
    pub fn layout(&self) -> Option<String> {
        match self.channels {
            Channels::Single => Some(self.single.layout().to_owned()),
            Channels::Split if self.split_located => Some("split_located".to_owned()),
            _ => layout_of(self.channels, self.front, self.rear),
        }
    }

    /// The arrangement in force: the one chosen if the channels offer it,
    /// else their first
    pub fn arrangement(&self) -> Arrangement {
        let offered = arrangements(self.channels, self.single);
        if offered.contains(&self.arrangement) { self.arrangement } else { offered[0] }
    }

    /// The subwoofer of the layout: what the mixer's third and fourth
    /// outputs are
    pub fn sub(&self) -> AuracastSub {
        if self.channels != Channels::Single {
            return AuracastSub::None;
        }
        match self.single {
            SingleLayout::Sub => AuracastSub::Stereo,
            SingleLayout::SubMono => AuracastSub::Mono,
            SingleLayout::Center => AuracastSub::Center,
            SingleLayout::Surround | SingleLayout::SurroundPair | SingleLayout::SurroundQuad => AuracastSub::Surround,
            _ => AuracastSub::None,
        }
    }

    /// The slots for receivers: of the arrangement, those whose outputs
    /// the layout sends (a matrix pair off sends none). A matrix pair sent
    /// separately is two broadcasts, and a receiver plays one: its stereo
    /// slot is the two mono ones.
    pub fn slots(&self) -> Vec<Slot> {
        let all: &[Slot] = match self.arrangement() {
            Arrangement::One if self.channels == Channels::Mono => &[MONO],
            Arrangement::One => &[STEREO],
            Arrangement::LeftRight => &[LEFT, RIGHT],
            Arrangement::FourMono => &[FL, FR, RL, RR],
            Arrangement::StereoTwoMono => &[FRONT, RL, RR],
            Arrangement::TwoStereo => &[FRONT, REAR],
            Arrangement::ThreeMono => &[FL, FR, CENTER],
            Arrangement::StereoCenter => &[FRONT, CENTER],
            Arrangement::SixMono => &[FL, FR, CENTER, RL, RR, SUB],
        };
        let sent = |s: &Slot| {
            !self.matrix()
                || s.channels
                    .iter()
                    .all(|c| if c.starts_with('R') { self.rear != PairMode::Off } else { self.front != PairMode::Off })
        };
        let apart = |pair: PairMode| self.matrix() && pair == PairMode::Separate;
        all.iter()
            .copied()
            .filter(sent)
            .flat_map(|s| match s.key {
                "FL+FR" if apart(self.front) => vec![FL, FR],
                "RL+RR" if apart(self.rear) => vec![RL, RR],
                _ => vec![s],
            })
            .collect()
    }

    /// The receiver chosen for a slot (its first)
    pub fn receiver_of(&self, slot: &Slot) -> Option<&ReceiverPick> {
        self.receivers.get(slot.key).and_then(|v| v.first())
    }

    /// Sets the one receiver of a slot (None: none)
    pub fn set_receiver(&mut self, key: &str, pick: Option<ReceiverPick>) {
        match pick {
            Some(p) => {
                self.receivers.insert(key.to_owned(), vec![p]);
            }
            None => {
                self.receivers.remove(key);
            }
        }
    }

    /// The receivers to tell, of the slots in force
    pub fn receivers_request(&self) -> Vec<BroadcastReceiver> {
        self.slots()
            .iter()
            .flat_map(|s| {
                self.receivers.get(s.key).into_iter().flatten().map(move |r| BroadcastReceiver {
                    address: r.address.clone(),
                    name: r.name.clone(),
                    channels: s.channels.iter().map(|c| (*c).to_owned()).collect(),
                })
            })
            .collect()
    }

    /// A receiver chosen for two slots: an error (it can be told one source)
    pub fn receiver_error(&self) -> Option<String> {
        let list = self.receivers_request();
        let twice = list.iter().enumerate().find(|(i, r)| list[..*i].iter().any(|o| o.address == r.address))?;
        let r = twice.1;
        Some(t!("ui.dev.auracast_rx_twice", if r.name.is_empty() { r.address.clone() } else { r.name.clone() }))
    }

    /// The BIGs a matrix takes (0 for the other layouts)
    pub fn bigs(&self) -> u32 {
        if self.matrix() { pair_bigs(self.front) + pair_bigs(self.rear) } else { 0 }
    }

    pub fn name_error(&self) -> Option<String> {
        length_error(&self.name, NAME_BYTES, false)
    }

    pub fn code_error(&self) -> Option<String> {
        length_error(&self.code, CODE_BYTES, true)
    }

    /// Start is off while a field is wrong or a matrix sends nothing
    pub fn start_disabled(&self, live: bool) -> bool {
        !live
            && (self.name_error().is_some()
                || self.code_error().is_some()
                || self.receiver_error().is_some()
                || (self.matrix() && self.bigs() == 0))
    }

    /// The choices a stream.start_broadcast was made from (auracast.last_start:
    /// a window opened while it runs shows them); None for another method.
    /// Who plays what is the first arrangement with a slot for each receiver.
    pub fn from_start(m: &Method) -> Option<Choices> {
        let Method::StreamStartBroadcast {
            name,
            code,
            quality,
            rear_quality,
            mono,
            split,
            layout,
            source,
            source_id,
            follow_volume,
            receivers,
            leave_receivers,
            latency,
            ..
        } = m
        else {
            return None;
        };
        let mut c = Choices { name: name.clone(), code: code.clone().unwrap_or_default(), ..Choices::default() };
        c.latency = latency.as_deref().and_then(Latency::parse).unwrap_or_default();
        let quality = Quality::parse(quality).unwrap_or(Quality::Hq);
        c.quality = quality;
        let layout = layout.as_deref().unwrap_or(if *split == Some(true) { "split" } else { "stereo" });
        if *mono == Some(true) {
            c.channels = Channels::Mono;
        } else if layout == "split" || layout == "split_located" {
            c.channels = Channels::Split;
            c.split_located = layout == "split_located";
        } else if let Some(pairs) = layout.strip_prefix("matrix_") {
            let mut it = pairs.splitn(2, '_');
            c.channels = Channels::Matrix;
            c.front = it.next().and_then(PairMode::parse).unwrap_or(PairMode::Stereo);
            c.rear = it.next().and_then(PairMode::parse).unwrap_or(PairMode::Stereo);
            c.front_quality = quality;
            c.rear_quality = rear_quality.as_deref().and_then(Quality::parse).unwrap_or(quality);
        } else if let Some(single) = SingleLayout::ALL.into_iter().find(|s| s.layout() == layout) {
            c.channels = Channels::Single;
            c.single = single;
        }
        c.source = match (source.as_str(), source_id) {
            ("tone", _) => Source::Tone,
            ("output" | "virtual", Some(id)) => Source::Output(id.clone()),
            ("input", Some(id)) => Source::Input(id.clone()),
            _ => Source::Loopback,
        };
        c.follow = follow_volume.unwrap_or(false);
        c.leave_receivers = leave_receivers.unwrap_or(false);
        let receivers = receivers.as_deref().unwrap_or_default();
        let key = |r: &BroadcastReceiver| r.channels.join("+");
        for &a in arrangements(c.channels, c.single) {
            c.arrangement = a;
            let keys: Vec<&str> = c.slots().iter().map(|s| s.key).collect();
            if receivers.iter().all(|r| keys.contains(&key(r).as_str())) {
                break;
            }
        }
        if receivers.is_empty() {
            c.arrangement = arrangements(c.channels, c.single)[0];
        }
        for r in receivers {
            let pick = ReceiverPick { address: r.address.clone(), name: r.name.clone() };
            c.receivers.entry(key(r)).or_default().push(pick);
        }
        Some(c)
    }

    /// stream.start_broadcast with the source as `source` names it (see
    /// [`source_params`]); a matrix's rates come from its front and rear
    /// rows, not Quality. The volume is left to the core (the last one).
    pub fn start_request(&self, source: SourceParams) -> Method {
        let matrix = self.matrix();
        Method::StreamStartBroadcast {
            name: js_trim(&self.name).to_owned(),
            code: (!self.code.is_empty()).then(|| self.code.clone()),
            quality: if matrix { self.front_quality } else { self.quality }.as_str().to_owned(),
            rear_quality: (matrix || self.two_halves()).then(|| self.rear_quality.as_str().to_owned()),
            latency: (self.latency != Latency::Normal).then(|| self.latency.as_str().to_owned()),
            mono: Some(self.channels == Channels::Mono),
            split: None,
            layout: self.layout(),
            source: source.source,
            source_id: source.source_id,
            source_name: source.source_name,
            volume: None,
            follow_volume: Some(self.follow),
            receivers: Some(self.receivers_request()).filter(|v| !v.is_empty()),
            leave_receivers: self.leave_receivers.then_some(true),
        }
    }
}

impl Choices {
    /// auracast.set_quality for the running broadcast: the quality and
    /// latency as start_request sends them
    pub fn quality_request(&self) -> Method {
        let matrix = self.matrix();
        Method::AuracastSetQuality {
            quality: if matrix { self.front_quality } else { self.quality }.as_str().to_owned(),
            rear_quality: (matrix || self.two_halves()).then(|| self.rear_quality.as_str().to_owned()),
            latency: (self.latency != Latency::Normal).then(|| self.latency.as_str().to_owned()),
        }
    }
}

/// A broadcast asked for here, as the stream goes
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Session {
    /// A broadcast asked for here, until the stream it started ends or
    /// another takes over
    pub mine: bool,
    /// Why the last broadcast asked for here ended with an error
    pub failed: Option<String>,
    /// stream.start_broadcast not answered yet: the stream before it still shows
    pub asking: bool,
    /// The broadcast asked for here went on air. Until then an Idle is the
    /// session before it ending: the core answers stream.start_broadcast,
    /// then stops what ran before (Idle), then sets the broadcast up
    pub on_air: bool,
}

impl Session {
    /// Follows the stream's state
    pub fn follow(&mut self, st: &StreamStatus) {
        if !self.mine || self.asking {
            return;
        }
        let broadcasting = st.message.key == "status.broadcasting";
        match st.state {
            StreamState::Error => {
                self.failed = Some(tm(Some(&st.message)));
                self.mine = false;
            }
            StreamState::Streaming if broadcasting => self.on_air = true,
            // Stopped, or another stream took over
            StreamState::Streaming => self.mine = false,
            StreamState::Idle if self.on_air => self.mine = false,
            _ => {}
        }
    }

    /// The running stream is the broadcast
    pub fn live(&self, st: &StreamStatus) -> bool {
        match st.state {
            StreamState::Streaming => st.message.key == "status.broadcasting",
            // Setting up, or starting again after the adapter stopped working
            StreamState::Connecting | StreamState::Reconnecting => self.mine && st.profile.is_none(),
            _ => false,
        }
    }

    /// What to show under the form: the broadcast's state, or why it ended
    /// (true: an error)
    pub fn status(&self, st: &StreamStatus) -> Option<(String, bool)> {
        if self.live(st) {
            return Some((tm(Some(&st.message)), false));
        }
        self.failed.clone().map(|f| (f, true))
    }

    /// The form's fields are locked
    pub fn locked(&self, st: &StreamStatus) -> bool {
        self.live(st) || self.asking
    }

    /// While its broadcasts come up the source cannot change yet
    pub fn source_locked(&self, st: &StreamStatus) -> bool {
        self.asking || (self.live(st) && st.state != StreamState::Streaming)
    }

    /// The quality and latency change while it streams, as the source does
    /// (auracast.set_quality)
    pub fn quality_locked(&self, st: &StreamStatus) -> bool {
        self.source_locked(st)
    }
}

/// After a change of source from `before` to `asked` (each with what was
/// sent for it) and SOURCE_SETTLE_MS: a source that cannot be captured
/// leaves the broadcast on the one before, which its stream info then still
/// names -> the source to show again. By what was sent, not by name alone:
/// two devices can share a name.
pub fn settled_source(
    live: bool,
    chosen: &Source,
    (asked, sent): (&Source, &SourceParams),
    (before, sent_before): (&Source, &SourceParams),
    info: Option<&SourceInfo>,
    outputs: &[AudioDevice],
    inputs: &[AudioDevice],
) -> Option<Source> {
    if !live || chosen != asked || plays_source(info, sent) {
        return None;
    }
    let playing =
        if plays_source(info, sent_before) { Some(before.clone()) } else { source_of_info(info, outputs, inputs) };
    playing.filter(|p| p != asked)
}

fn hex4(n: u16) -> String {
    format!("{n:04X}")
}

/// The adapter for broadcasts (Settings::auracast_adapter_id): the current
/// one first, then each adapter on WinUSB by name and MAC address (two
/// adapters can share a name, "Bluetooth Controller"), VID:PID while its
/// address is not known yet, and a chosen one that is not there. The value
/// returned is the option the setting names, whatever its case.
pub fn auracast_adapter_choices(
    list: &[AdapterInfo],
    chosen: &str,
    labels: &std::collections::BTreeMap<String, String>,
) -> (String, Vec<(String, String)>) {
    adapter_choices(list, chosen, labels, t("ui.dev.auracast_adapter_current"))
}

/// The adapter the assistants reach the receivers through
/// (Settings::auracast_assist_adapter_id): the broadcast's own first, then
/// as [`auracast_adapter_choices`]
pub fn auracast_assist_adapter_choices(
    list: &[AdapterInfo],
    chosen: &str,
    labels: &std::collections::BTreeMap<String, String>,
) -> (String, Vec<(String, String)>) {
    adapter_choices(list, chosen, labels, t("ui.dev.auracast_assist_adapter_same"))
}

fn adapter_choices(
    list: &[AdapterInfo],
    chosen: &str,
    labels: &std::collections::BTreeMap<String, String>,
    first: String,
) -> (String, Vec<(String, String)>) {
    let winusb: Vec<&AdapterInfo> = list.iter().filter(|a| a.driver == DriverKind::Winusb).collect();
    let id = js_trim(chosen);
    let mut options = vec![(String::new(), first)];
    options.extend(winusb.iter().map(|a| {
        let at = a.address.clone().unwrap_or_else(|| format!("{}:{}", hex4(a.vid), hex4(a.pid)));
        (a.instance_id.clone(), format!("{} · {at}", adapter_title_in(a, labels)))
    }));
    let found = winusb.iter().find(|a| !id.is_empty() && a.instance_id.to_lowercase() == id.to_lowercase());
    if !id.is_empty() && found.is_none() {
        options.push((id.to_owned(), t("ui.dev.auracast_adapter_missing")));
    }
    (found.map(|a| a.instance_id.clone()).unwrap_or_else(|| id.to_owned()), options)
}

/// The adapter choice is offered while several adapters are on WinUSB, or
/// while one is chosen (to go back to the current one)
pub fn show_adapter(list: &[AdapterInfo], chosen: &str) -> bool {
    list.iter().filter(|a| a.driver == DriverKind::Winusb).count() > 1 || !js_trim(chosen).is_empty()
}

// ---- The matrix mixer ------------------------------------------------------

pub const INPUT_NAMES: [&str; 8] = ["FL", "FR", "FC", "LFE", "BL", "BR", "SL", "SR"];
/// The mixer's six outputs: the fronts, the rear (or a stereo
/// subwoofer), the centre, a mono subwoofer
pub const OUTPUTS: usize = 6;
/// An output the layout does not send
pub const UNUSED: &str = "—";
pub const OUTPUT_NAMES: [&str; OUTPUTS] = ["FL", "FR", "RL", "RR", "C", "Sub"];
/// The outputs' names for a broadcast's subwoofer ([`UNUSED`]: not sent)
pub fn output_names(sub: AuracastSub) -> [&'static str; OUTPUTS] {
    let u = UNUSED;
    match sub {
        AuracastSub::None => ["FL", "FR", "RL", "RR", u, u],
        AuracastSub::Stereo => ["FL", "FR", "Sub L", "Sub R", u, u],
        AuracastSub::Mono => ["FL", "FR", u, u, u, "Sub"],
        AuracastSub::Center => ["FL", "FR", u, u, "C", "Sub"],
        AuracastSub::Surround => OUTPUT_NAMES,
    }
}
/// The crossover of a 2.1 broadcast (Hz): the choices, the default
pub const CROSSOVER_CHOICES: [u32; 11] = [40, 60, 80, 100, 120, 150, 200, 250, 300, 400, 500];
pub const CROSSOVER_DEFAULT: u32 = 80;

/// The crossover a mixer setting holds, as one of [`CROSSOVER_CHOICES`]
/// (the nearest; 0 or missing: the default)
pub fn crossover_choice(hz: f32) -> u32 {
    if hz.is_nan() || hz <= 0.0 {
        return CROSSOVER_DEFAULT;
    }
    CROSSOVER_CHOICES
        .into_iter()
        .min_by(|a, b| (*a as f32 - hz).abs().total_cmp(&(*b as f32 - hz).abs()))
        .unwrap_or(CROSSOVER_DEFAULT)
}
/// The mixer's stereo width (%): 100 as it is, 0 mono
pub const WIDTH_CHOICES: [u32; 14] = [0, 25, 50, 60, 70, 80, 90, 100, 110, 120, 130, 150, 175, 200];
/// Where the low width gives way to the high one (Hz)
pub const WIDTH_SPLIT_CHOICES: [u32; 10] = [100, 150, 200, 300, 400, 500, 700, 1000, 1500, 2000];
pub const WIDTH_SPLIT_DEFAULT: u32 = 300;

fn nearest(choices: &[u32], x: f32, default: u32) -> u32 {
    choices.iter().copied().min_by(|a, b| (*a as f32 - x).abs().total_cmp(&(*b as f32 - x).abs())).unwrap_or(default)
}

/// A mixer's stereo width below (0) and above (1) the split, as ratios
/// (missing: 1)
pub fn width_pair(width: &[f32]) -> [f32; 2] {
    std::array::from_fn(|i| width.get(i).copied().filter(|w| w.is_finite()).unwrap_or(1.0))
}

/// One of the widths as one of [`WIDTH_CHOICES`] (the nearest)
pub fn width_choice(width: &[f32], i: usize) -> u32 {
    nearest(&WIDTH_CHOICES, width_pair(width)[i] * 100.0, 100)
}

/// The split as one of [`WIDTH_SPLIT_CHOICES`] (0 or missing: the default)
pub fn width_split_choice(hz: f32) -> u32 {
    if hz.is_nan() || hz <= 0.0 {
        return WIDTH_SPLIT_DEFAULT;
    }
    nearest(&WIDTH_SPLIT_CHOICES, hz, WIDTH_SPLIT_DEFAULT)
}

/// The rear pair's width in force (empty: the front's)
pub fn rear_width_pair(mix: &ipc::AuracastMix) -> [f32; 2] {
    if mix.width_rear.is_empty() { width_pair(&mix.width) } else { width_pair(&mix.width_rear) }
}

/// The rear pair's split in force (as one of [`WIDTH_SPLIT_CHOICES`]): its
/// own only while its width is its own
pub fn rear_split_choice(mix: &ipc::AuracastMix) -> u32 {
    if !mix.width_rear.is_empty() && mix.width_rear_split_hz > 0.0 {
        width_split_choice(mix.width_rear_split_hz)
    } else {
        width_split_choice(mix.width_split_hz)
    }
}

/// The subwoofer's cut in force (Hz, as one of [`CROSSOVER_CHOICES`])
/// 5.1's rear high pass as its select holds it: 0 the fronts', -1 the
/// full range, else one of [`CROSSOVER_CHOICES`]
pub fn rear_crossover_choice(mix: &ipc::AuracastMix) -> i32 {
    match mix.rear_crossover_hz {
        hz if hz > 0.0 => crossover_choice(hz) as i32,
        hz if hz < 0.0 => -1,
        _ => 0,
    }
}

/// The subwoofer limiter's ceilings (dBFS) offered; 0: off
pub const SUB_LIMIT_CHOICES: [i32; 9] = [0, -1, -3, -6, -9, -12, -15, -18, -24];

/// The limiter a mixer setting holds, as one of [`SUB_LIMIT_CHOICES`] (the
/// nearest; 0 or above: off)
pub fn sub_limit_choice(mix: &ipc::AuracastMix) -> i32 {
    let db = mix.sub_limit_db;
    if !db.is_finite() || db >= 0.0 {
        return 0;
    }
    SUB_LIMIT_CHOICES
        .into_iter()
        .filter(|c| *c < 0)
        .min_by(|a, b| (*a as f32 - db).abs().total_cmp(&(*b as f32 - db).abs()))
        .unwrap_or(0)
}

pub fn sub_cut_choice(mix: &ipc::AuracastMix) -> u32 {
    if mix.sub_crossover_hz > 0.0 { crossover_choice(mix.sub_crossover_hz) } else { crossover_choice(mix.crossover_hz) }
}

/// A broadcast's equalizers, by the outputs they act on
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MixEq {
    Front,
    Rear,
    Center,
    Sub,
}

impl MixEq {
    /// The equalizers of a broadcast with or without its rear, and its
    /// subwoofer
    pub fn of_layout(rear: bool, sub: AuracastSub) -> Vec<MixEq> {
        match (rear, sub) {
            (false, _) => vec![MixEq::Front],
            (true, AuracastSub::None) => vec![MixEq::Front, MixEq::Rear],
            (true, AuracastSub::Stereo | AuracastSub::Mono) => vec![MixEq::Front, MixEq::Sub],
            (true, AuracastSub::Center) => vec![MixEq::Front, MixEq::Center, MixEq::Sub],
            (true, AuracastSub::Surround) => vec![MixEq::Front, MixEq::Rear, MixEq::Center, MixEq::Sub],
        }
    }

    /// The language key of its name
    pub fn key(self) -> &'static str {
        match self {
            MixEq::Front => "ui.dev.mix_eq_front",
            MixEq::Rear => "ui.dev.mix_eq_rear",
            MixEq::Center => "ui.dev.mix_eq_center",
            MixEq::Sub => "ui.dev.mix_eq_sub",
        }
    }

    /// The rear's and the centre's may be the fronts'
    pub fn may_follow_front(self) -> bool {
        matches!(self, MixEq::Rear | MixEq::Center)
    }

    /// It is the fronts' now
    pub fn as_front(self, mix: &ipc::AuracastMix) -> bool {
        match self {
            MixEq::Rear => mix.eq_rear.is_none(),
            MixEq::Center => mix.eq_center.is_none(),
            _ => false,
        }
    }

    /// The equalizer in force (the fronts' while it follows them)
    pub fn get(self, mix: &ipc::AuracastMix) -> ipc::MediaEq {
        match self {
            MixEq::Front => mix.eq_front.clone(),
            MixEq::Rear => mix.eq_rear.clone().unwrap_or_else(|| mix.eq_front.clone()),
            MixEq::Center => mix.eq_center.clone().unwrap_or_else(|| mix.eq_front.clone()),
            MixEq::Sub => mix.eq_sub.clone(),
        }
    }

    /// Sets it (one that followed the fronts goes its own way)
    pub fn set(self, mix: &mut ipc::AuracastMix, eq: ipc::MediaEq) {
        match self {
            MixEq::Front => mix.eq_front = eq,
            MixEq::Rear => mix.eq_rear = Some(eq),
            MixEq::Center => mix.eq_center = Some(eq),
            MixEq::Sub => mix.eq_sub = eq,
        }
    }

    /// The rear's or the centre's follows the fronts (on), or starts from
    /// them on its own (off)
    pub fn set_as_front(self, mix: &mut ipc::AuracastMix, on: bool) {
        let own = (!on).then(|| mix.eq_front.clone());
        match self {
            MixEq::Rear => mix.eq_rear = own,
            MixEq::Center => mix.eq_center = own,
            _ => {}
        }
    }
}

/// Sound in air at about 20 °C: metres per millisecond
pub const M_PER_MS: f64 = 0.343;
pub const MAX_DELAY_MS: f64 = 500.;
pub const MAX_GAIN: f64 = 4.;
/// Changes go out after this pause (typing, dragging)
pub const MIX_SEND_MS: u64 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unit {
    Ms,
    M,
}

/// `Math.round`: halves go up
fn js_round(n: f64) -> f64 {
    (n + 0.5).floor()
}

/// A gain as the grid shows it
pub fn gain_text(g: f64) -> String {
    if g == 0. {
        return "0".to_owned();
    }
    let s = to_fixed(g, 3);
    let s = s.trim_end_matches('0');
    s.strip_suffix('.').unwrap_or(s).to_owned()
}

/// A delay field's value in `unit` (ms kept to 0.01)
pub fn delay_in(ms: f64, unit: Unit) -> String {
    match unit {
        Unit::Ms => js_number(js_round(ms * 100.) / 100.),
        Unit::M => js_number(js_round(ms * M_PER_MS * 10000.) / 10000.),
    }
}

/// A field's number ("0,25" too), None when it is none
fn number(text: &str) -> Option<f64> {
    let text = text.replacen(',', ".", 1);
    let s = js_trim(&text);
    if s.is_empty() {
        return None;
    }
    s.parse::<f64>().ok().filter(|v| v.is_finite())
}

/// A delay typed in `unit`, in ms within range (None: not a number)
pub fn delay_from(text: &str, unit: Unit) -> Option<f64> {
    let v = number(text)?;
    let ms = match unit {
        Unit::Ms => v,
        Unit::M => v / M_PER_MS,
    };
    Some((js_round(ms * 100.) / 100.).clamp(0., MAX_DELAY_MS))
}

/// A number field's value within lo..=hi (None: not a number)
pub fn num(text: &str, lo: f64, hi: f64) -> Option<f64> {
    number(text).map(|v| v.clamp(lo, hi))
}

/// A preset's name in the list: the built-in ones translated
pub fn preset_label(name: &str, builtin: bool) -> String {
    if builtin { t(&format!("ui.dev.auracast_mix_preset_{name}")) } else { name.to_owned() }
}

/// A name, and not a built-in preset's (the core refuses those)
pub fn can_save_preset(name: &str, builtin_names: &[&str]) -> bool {
    let name = js_trim(name);
    !name.is_empty() && !builtin_names.contains(&name)
}

/// The outputs the automatic matrix sends the LFE to unless set
pub const FULL_RANGE_DEFAULT: [bool; 4] = [true, true, false, false];

/// Whether output `i` gets the LFE (missing: [`FULL_RANGE_DEFAULT`])
pub fn full_range(flags: &[bool], i: usize) -> bool {
    if flags.is_empty() { FULL_RANGE_DEFAULT.get(i).copied().unwrap_or(false) } else { flag(flags, i) }
}

/// A per-output or per-input flag (missing: off)
pub fn flag(flags: &[bool], i: usize) -> bool {
    flags.get(i).copied().unwrap_or(false)
}

/// Sets flag `i` of `len`, filling the missing ones with `fill`
pub fn set_flag(flags: &mut Vec<bool>, len: usize, fill: &[bool], i: usize, on: bool) {
    while flags.len() < len {
        flags.push(fill.get(flags.len()).copied().unwrap_or(false));
    }
    if let Some(f) = flags.get_mut(i) {
        *f = on;
    }
}

/// Row or column `i` is heard: not muted, and soloed when any is
pub fn heard(solo: &[bool], mute: &[bool], i: usize) -> bool {
    (!solo.contains(&true) || flag(solo, i)) && !flag(mute, i)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_receiver_that_closed_its_link_shows_it_plays_on() {
        use super::*;

        let r = AuracastReceiverStatus {
            address: "C0:00:00:00:00:01".into(),
            name: "Rear".into(),
            asked: vec![3],
            channels: vec!["RL".into()],
            volume: None,
            phase: "playing".into(),
            bis: vec![3],
            // bluecaster_core::auracast_assist::LINK_CLOSED_BY_IT
            detail: "link closed by it".into(),
            battery: None,
            set_of: None,
            muted: false,
        };
        let short = receiver_status_short(&r);
        assert!(short.starts_with(&t("ui.dev.auracast_rx_playing_short")), "{short}");
        assert!(short.contains(&t("ui.dev.auracast_rx_link_closed_by_it")), "{short}");
        assert!(receiver_status_line(&r).contains(&t("ui.dev.auracast_rx_link_closed_by_it")));
        assert_eq!(receiver_tone(&r), RxTone::Warn);
        // another detail as it came
        let other = AuracastReceiverStatus { detail: "paused on it".into(), ..r };
        assert!(receiver_status_short(&other).ends_with("(paused on it)"));
        assert_eq!(receiver_tone(&other), RxTone::Good);
        let lost = AuracastReceiverStatus { phase: "not_found".into(), ..other.clone() };
        assert_eq!(receiver_tone(&lost), RxTone::Bad);
        assert_eq!(receiver_tone(&AuracastReceiverStatus { phase: "looking".into(), ..other }), RxTone::Plain);
    }

    #[test]
    fn every_quality_goes_out_and_comes_back() {
        use super::*;

        for q in Quality::ALL {
            assert_eq!(Quality::parse(q.as_str()), Some(q));
            let c = Choices { name: "Room".into(), quality: q, ..Choices::default() };
            let m = c.start_request(source_params(&c.source, &[], &[], &DeviceNames::new()));
            let Method::StreamStartBroadcast { quality, .. } = &m else { panic!("{m:?}") };
            assert_eq!(quality, q.as_str());
            assert_eq!(Choices::from_start(&m).map(|c| c.quality), Some(q));
        }
        for l in Latency::ALL {
            let c = Choices { name: "Room".into(), latency: l, ..Choices::default() };
            let m = c.start_request(source_params(&c.source, &[], &[], &DeviceNames::new()));
            let Method::StreamStartBroadcast { latency, .. } = &m else { panic!("{m:?}") };
            assert_eq!(latency.as_deref(), (l != Latency::Normal).then_some(l.as_str()));
            assert_eq!(Choices::from_start(&m).map(|c| c.latency), Some(l));
        }
        // the stored values of before stay
        assert_eq!(["hq", "mq", "sq"].map(Quality::parse), [Some(Quality::Hq), Some(Quality::Mq), Some(Quality::Sq)]);
        assert_eq!(Quality::ALL.map(Quality::kbps), [124, 96, 80, 64, 48, 32]);
        assert_eq!(Quality::ALL.map(Quality::sampling_khz), [48, 48, 48, 32, 24, 16]);
    }

    #[test]
    fn the_quality_request_sends_what_a_start_sends() {
        use super::*;
        let mut c = Choices { quality: Quality::Hq80, latency: Latency::Low, ..Choices::default() };
        let sent = source_params(&Source::Tone, &[], &[], &DeviceNames::new());
        let check = |c: &Choices| {
            let Method::StreamStartBroadcast { quality, rear_quality, latency, .. } = c.start_request(sent.clone())
            else {
                unreachable!()
            };
            assert_eq!(c.quality_request(), Method::AuracastSetQuality { quality, rear_quality, latency });
        };
        check(&c);
        assert_eq!(
            c.quality_request(),
            Method::AuracastSetQuality { quality: "48_2".into(), rear_quality: None, latency: Some("low".into()) }
        );
        c.latency = Latency::Normal;
        c.set_channels(Channels::Matrix);
        c.front_quality = Quality::Hq;
        c.rear_quality = Quality::Sq;
        check(&c);
    }

    #[test]
    fn the_choices_come_back_from_their_start_request() {
        use super::*;
        let pick = |a: &str| ReceiverPick { address: a.into(), name: format!("R {a}") };
        let mut cases = Vec::new();
        let mut c =
            Choices { name: "Room".into(), code: "secret12".into(), quality: Quality::Mq, ..Choices::default() };
        c.source = Source::Output("{0.0.0.0}.{abc}".into());
        cases.push(c.clone());
        c.set_channels(Channels::Mono);
        c.source = Source::Tone;
        cases.push(c.clone());
        c.set_channels(Channels::Split);
        c.arrangement = Arrangement::LeftRight;
        c.set_receiver("FL", Some(pick("A")));
        cases.push(c.clone());
        let located = Choices { split_located: true, ..c.clone() };
        assert_eq!(located.layout().as_deref(), Some("split_located"));
        cases.push(located);
        let mut m = Choices { channels: Channels::Matrix, front: PairMode::Subgroups, rear: PairMode::Separate, ..c };
        m.receivers.clear();
        m.front_quality = Quality::Hq;
        m.rear_quality = Quality::Sq;
        m.arrangement = Arrangement::TwoStereo;
        m.set_receiver("FL+FR", Some(pick("B")));
        m.set_receiver("RR", Some(pick("C")));
        m.follow = true;
        cases.push(m);
        for single in SingleLayout::ALL {
            let mut s = Choices { channels: Channels::Single, single, quality: Quality::Mq, ..Choices::default() };
            s.source = Source::Input("mic".into());
            s.arrangement = arrangements(Channels::Single, single)[0];
            s.leave_receivers = true;
            for (i, slot) in s.slots().into_iter().enumerate() {
                s.set_receiver(slot.key, Some(pick(&i.to_string())));
            }
            cases.push(s);
        }
        for c in cases {
            let sent = source_params(&c.source, &[], &[], &DeviceNames::new());
            let back = Choices::from_start(&c.start_request(sent.clone())).unwrap();
            // The request each makes is the same
            assert_eq!(back.start_request(sent.clone()), c.start_request(sent), "{c:?}");
            assert_eq!((back.channels, back.single, back.source.clone()), (c.channels, c.single, c.source.clone()));
            assert_eq!(back.split_located, c.split_located);
            assert_eq!(back.slots(), c.slots(), "{c:?}");
        }
        assert!(Choices::from_start(&Method::StreamStop).is_none());
    }

    #[test]
    fn solo_and_mute_choose_what_is_heard() {
        use super::{heard, set_flag};
        let (mut solo, mut mute) = (Vec::new(), Vec::new());
        assert!((0..8).all(|i| heard(&solo, &mute, i)));
        set_flag(&mut solo, 8, &[], 2, true);
        assert_eq!(solo.len(), 8);
        assert!(heard(&solo, &mute, 2) && !heard(&solo, &mute, 0));
        set_flag(&mut solo, 8, &[], 3, true);
        assert!(heard(&solo, &mute, 3));
        // A muted one stays silent, soloed or not
        set_flag(&mut mute, 8, &[], 3, true);
        assert!(!heard(&solo, &mute, 3) && heard(&solo, &mute, 2));
        set_flag(&mut solo, 8, &[], 2, false);
        set_flag(&mut solo, 8, &[], 3, false);
        assert!(heard(&solo, &mute, 0) && !heard(&solo, &mute, 3));
    }

    #[test]
    fn full_range_defaults_to_the_fronts() {
        use super::{FULL_RANGE_DEFAULT, full_range, set_flag};
        assert!(full_range(&[], 0) && full_range(&[], 1) && !full_range(&[], 2));
        // Set on a missing list: the others keep their defaults
        let mut v = Vec::new();
        set_flag(&mut v, 4, &FULL_RANGE_DEFAULT, 2, true);
        assert_eq!(v, [true, true, true, false]);
        set_flag(&mut v, 4, &FULL_RANGE_DEFAULT, 0, false);
        assert!(!full_range(&v, 0) && full_range(&v, 2));
    }

    use ipc::Msg;

    use super::*;

    // The broadcast form
    #[test]
    fn names_the_layout_as_the_core_takes_it() {
        let (f, r) = (PairMode::Stereo, PairMode::Separate);
        assert_eq!(layout_of(Channels::Stereo, f, r).as_deref(), Some("stereo"));
        assert_eq!(layout_of(Channels::Mono, f, r), None);
        assert_eq!(layout_of(Channels::Split, f, r).as_deref(), Some("split"));
        assert_eq!(layout_of(Channels::Matrix, f, r).as_deref(), Some("matrix_stereo_separate"));
    }

    #[test]
    fn counts_the_bigs_of_each_pair_mode() {
        let all = [PairMode::Stereo, PairMode::Separate, PairMode::Subgroups, PairMode::Off];
        assert_eq!(all.map(pair_bigs), [1, 2, 1, 0]);
    }

    // The matrix mixer
    #[test]
    fn shows_delays_in_ms_or_metres_and_reads_them_back_in_ms() {
        assert_eq!(delay_in(1.234, Unit::Ms), "1.23");
        assert_eq!(delay_in(10., Unit::M), "3.43");
        assert_eq!(delay_from("3.43", Unit::M), Some(10.));
        assert_eq!(delay_from("0,25", Unit::Ms), Some(0.25));
        assert_eq!(delay_from("900", Unit::Ms), Some(500.));
        assert_eq!(delay_from("-1", Unit::Ms), Some(0.));
        assert_eq!(delay_from("", Unit::Ms), None);
        assert_eq!(delay_from("x", Unit::M), None);
    }

    #[test]
    fn shows_gains_without_trailing_zeros() {
        assert_eq!(gain_text(0.), "0");
        assert_eq!(gain_text(1.), "1");
        assert_eq!(gain_text(0.70794), "0.708");
        assert_eq!(gain_text(-0.5), "-0.5");
        assert_eq!(gain_text(10.), "10");
    }

    #[test]
    fn fields_within_range() {
        assert_eq!(num("13", -60., 12.), Some(12.));
        assert_eq!(num("-3,5", -60., 12.), Some(-3.5));
        assert_eq!(num(" ", -60., 12.), None);
    }

    #[test]
    fn presets() {
        assert_eq!(preset_label("Mine", false), "Mine");
        assert!(can_save_preset(" Mine ", &["stereo"]));
        assert!(!can_save_preset("stereo", &["stereo"]));
        assert!(!can_save_preset("  ", &[]));
    }

    // The Auracast tab of the Developer screen
    #[test]
    fn takes_a_matrix_rates_from_the_front_and_rear_rows_not_quality() {
        let c = Choices {
            quality: Quality::Sq,
            channels: Channels::Matrix,
            rear_quality: Quality::Sq,
            ..Choices::default()
        };
        let tone = source_params(&c.source, &[], &[], &DeviceNames::new());
        let Method::StreamStartBroadcast { quality, rear_quality, layout, .. } = c.start_request(tone) else {
            panic!("not a broadcast")
        };
        assert_eq!((quality.as_str(), rear_quality.as_deref()), ("hq", Some("sq")));
        assert_eq!(layout.as_deref(), Some("matrix_stereo_stereo"));
    }

    #[test]
    fn starts_a_broadcast_with_the_checked_name_and_code() {
        let mut c = Choices { name: "abc".into(), ..Choices::default() };
        assert_eq!(c.name_error(), Some(t!("ui.dev.auracast_err_length", 4, 32)));
        assert!(c.start_disabled(false));
        assert!(!c.start_disabled(true));
        c.name = "Living room".into();
        // Name and password are checked in bytes
        c.code = "ああああああ".into();
        assert_eq!(c.code_error(), Some(t!("ui.dev.auracast_err_length", 4, 16)));
        c.code = "secret".into();
        assert!(!c.start_disabled(false));
        c.quality = Quality::Sq;
        c.channels = Channels::Mono;
        assert_eq!(
            c.start_request(source_params(&c.source, &[], &[], &DeviceNames::new())),
            Method::StreamStartBroadcast {
                name: "Living room".into(),
                code: Some("secret".into()),
                quality: "sq".into(),
                rear_quality: None,
                latency: None,
                mono: Some(true),
                split: None,
                layout: None,
                source: "tone".into(),
                source_id: None,
                source_name: None,
                volume: None,
                follow_volume: Some(false),
                receivers: None,
                leave_receivers: None,
            }
        );
        // A matrix with both pairs off sends nothing
        let off = Choices { channels: Channels::Matrix, front: PairMode::Off, rear: PairMode::Off, ..c };
        assert!(off.start_disabled(false));
    }

    #[test]
    fn one_big_of_four_bis_starts_at_medium_quality() {
        let mut c = Choices::default();
        assert_eq!(c.quality, Quality::Hq);
        c.set_channels(Channels::Matrix);
        assert_eq!(c.quality, Quality::Hq);
        c.set_channels(Channels::Single);
        assert_eq!((c.channels, c.quality), (Channels::Single, Quality::Mq));
        // High chosen for it stays, and so does standard
        c.quality = Quality::Hq;
        c.set_channels(Channels::Single);
        assert_eq!(c.quality, Quality::Hq);
        let mut c = Choices { quality: Quality::Sq, ..Choices::default() };
        c.set_channels(Channels::Single);
        assert_eq!(c.quality, Quality::Sq);
    }

    #[test]
    fn a_pair_sent_separately_has_a_slot_per_speaker() {
        let keys = |c: &Choices| c.slots().iter().map(|s| s.key).collect::<Vec<_>>();
        let mut c = Choices {
            channels: Channels::Matrix,
            front: PairMode::Stereo,
            rear: PairMode::Stereo,
            arrangement: Arrangement::TwoStereo,
            ..Choices::default()
        };
        assert_eq!(keys(&c), ["FL+FR", "RL+RR"]);
        // Two broadcasts: no receiver plays both
        c.rear = PairMode::Separate;
        assert_eq!(keys(&c), ["FL+FR", "RL", "RR"]);
        c.front = PairMode::Separate;
        assert_eq!(keys(&c), ["FL", "FR", "RL", "RR"]);
        // Subgroups are one broadcast
        c.front = PairMode::Subgroups;
        assert_eq!(keys(&c), ["FL+FR", "RL", "RR"]);
        c.rear = PairMode::Off;
        assert_eq!(keys(&c), ["FL+FR"]);
        // One BIG: every output in the one broadcast, whatever the pairs say
        c.channels = Channels::Single;
        c.front = PairMode::Separate;
        assert_eq!(keys(&c), ["FL+FR", "RL+RR"]);
    }

    fn stream(state: StreamState, key: &str, profile: Option<&str>) -> StreamStatus {
        StreamStatus { state, message: Msg::new(key), profile: profile.map(str::to_owned), ..StreamStatus::default() }
    }

    #[test]
    fn keeps_a_broadcast_whose_adapter_stopped_working_while_it_starts_again() {
        let mut s = Session { mine: true, ..Session::default() };
        let on_air = stream(StreamState::Streaming, "status.broadcasting", None);
        s.follow(&on_air);
        assert!(s.on_air && s.live(&on_air));
        let again = stream(StreamState::Reconnecting, "status.reconnect_attempt", None);
        s.follow(&again);
        assert!(s.mine && s.live(&again) && s.locked(&again) && s.source_locked(&again));
        s.follow(&on_air);
        assert!(s.live(&on_air) && !s.source_locked(&on_air));
        // Stopped
        s.follow(&stream(StreamState::Idle, "status.idle", None));
        assert!(!s.mine);
    }

    #[test]
    fn an_idle_before_going_on_air_is_the_stream_before_ending() {
        let mut s = Session { mine: true, ..Session::default() };
        s.follow(&stream(StreamState::Idle, "status.idle", None));
        assert!(s.mine);
        // Another stream took over
        s.follow(&stream(StreamState::Streaming, "status.streaming", Some("Headphones")));
        assert!(!s.mine);
        // A profile's reconnect is not the broadcast
        let mut s = Session { mine: true, ..Session::default() };
        assert!(!s.live(&stream(StreamState::Connecting, "status.connecting", Some("Headphones"))));
        assert!(s.live(&stream(StreamState::Connecting, "status.connecting", None)));
        s.asking = true;
        s.follow(&stream(StreamState::Error, "error.btstack_init", None));
        assert!(s.mine && s.failed.is_none());
    }

    #[test]
    fn shows_why_a_broadcast_did_not_start() {
        let mut s = Session { mine: true, ..Session::default() };
        let failed = stream(StreamState::Error, "error.btstack_init", None);
        s.follow(&failed);
        assert!(!s.mine);
        assert_eq!(s.status(&failed), Some((t("error.btstack_init"), true)));
        assert_eq!(s.status(&stream(StreamState::Idle, "status.idle", None)), Some((t("error.btstack_init"), true)));
    }

    #[test]
    fn the_received_audio_is_a_source_of_its_own() {
        let none = DeviceNames::new();
        let sent = source_params(&Source::Received, &[], &[], &none);
        assert_eq!((sent.source.as_str(), sent.source_id), ("bluetooth", None));
        assert!(plays_source(Some(&info("bluetooth", "")), &source_params(&Source::Received, &[], &[], &none)));
        assert_eq!(source_of_info(Some(&info("bluetooth", "")), &[], &[]), Some(Source::Received));
        let offered = |chosen: &Source, received| {
            source_options(chosen, &[], &[], &none, received).iter().any(|o| o.value == Source::Received)
        };
        assert!(offered(&Source::Tone, true));
        // Without Features > A2DP sink only while it is the one chosen
        assert!(!offered(&Source::Tone, false));
        assert!(offered(&Source::Received, false));
        assert!(!followable(&Source::Received));
    }

    #[test]
    fn a_source_that_cannot_be_captured_shows_the_one_that_plays() {
        let none = DeviceNames::new();
        let params = |s: &Source| source_params(s, &[], &[], &none);
        let (tone, loopback) = (Source::Tone, Source::Loopback);
        let asked = (&loopback, &params(&loopback));
        let before = (&tone, &params(&tone));
        let settled = |live: bool, chosen: &Source, kind: &str| {
            settled_source(live, chosen, asked, before, Some(&info(kind, "")), &[], &[])
        };
        assert_eq!(settled(true, &loopback, "tone"), Some(Source::Tone));
        assert_eq!(settled(true, &loopback, "loopback"), None);
        assert_eq!(settled(false, &loopback, "tone"), None);
        assert_eq!(settled(true, &tone, "tone"), None);
        assert_eq!(settled(true, &loopback, "app"), None);
    }

    #[test]
    fn a_device_that_cannot_be_captured_goes_back_to_the_one_sent_before_not_its_twin() {
        let none = DeviceNames::new();
        let twins = [dev("{mic1}", "Microphone"), dev("{mic2}", "Microphone")];
        let (first, second) = (Source::Input("{mic1}".into()), Source::Input("{mic2}".into()));
        let sent_first = source_params(&first, &[], &twins, &none);
        let sent_second = source_params(&second, &[], &twins, &none);
        let mic = info("input", "Microphone");
        // From the second microphone to the tone, which did not start: the
        // second one plays on, though by name alone it would be the first
        let tone = Source::Tone;
        let sent_tone = source_params(&tone, &[], &twins, &none);
        let back = settled_source(true, &tone, (&tone, &sent_tone), (&second, &sent_second), Some(&mic), &[], &twins);
        assert_eq!(back, Some(second.clone()));
        // The device asked for plays (the name sent)
        let kept =
            settled_source(true, &second, (&second, &sent_second), (&first, &sent_first), Some(&mic), &[], &twins);
        assert_eq!(kept, None);
    }

    fn dev(id: &str, name: &str) -> AudioDevice {
        AudioDevice {
            id: id.into(),
            name: name.into(),
            short_name: None,
            adapter_name: None,
            is_default: false,
            is_virtual: false,
            is_display: false,
            mix_rate: None,
            mix_channels: None,
            mix_bits: None,
            capture_name: None,
            capture_rate: None,
            capture_is_default: false,
        }
    }

    fn info(kind: &str, name: &str) -> SourceInfo {
        SourceInfo { kind: kind.into(), name: name.into(), waiting: false }
    }

    fn params(source: &str, id: Option<&str>, name: Option<&str>) -> SourceParams {
        SourceParams { source: source.into(), source_id: id.map(str::to_owned), source_name: name.map(str::to_owned) }
    }

    // Auracast sources (Auracast.test.ts)
    #[test]
    fn names_a_device_with_its_id_and_name() {
        let (outputs, inputs, none) = ([dev("{spk}", "Speakers")], [dev("{mic}", "Microphone")], DeviceNames::new());
        assert_eq!(source_params(&Source::Tone, &outputs, &inputs, &none), params("tone", None, None));
        assert_eq!(
            source_params(&Source::Output("{spk}".into()), &outputs, &inputs, &none),
            params("output", Some("{spk}"), Some("Speakers"))
        );
        assert_eq!(
            source_params(&Source::Input("{mic}".into()), &outputs, &inputs, &none),
            params("input", Some("{mic}"), Some("Microphone"))
        );
        // Gone: the core opens it by its id, under the name it had if it was listed
        let old = Source::Input("{old}".into());
        assert_eq!(source_params(&old, &outputs, &inputs, &none).source_name, None);
        let names = DeviceNames::from([("{old}".to_owned(), "Headset".to_owned())]);
        assert_eq!(source_params(&old, &outputs, &inputs, &names).source_name.as_deref(), Some("Headset"));
    }

    #[test]
    fn tells_what_was_sent_from_another_device_of_the_same_name() {
        let (outputs, inputs, none) = ([dev("{spk}", "Speakers")], [dev("{mic}", "Microphone")], DeviceNames::new());
        let twins = [dev("{mic1}", "Microphone"), dev("{mic2}", "Microphone")];
        let second = source_params(&Source::Input("{mic2}".into()), &outputs, &twins, &none);
        // By name alone it would be the first one
        assert_eq!(
            source_of_info(Some(&info("input", "Microphone")), &outputs, &twins),
            Some(Source::Input("{mic1}".into()))
        );
        assert!(plays_source(Some(&info("input", "Microphone")), &second));
        assert!(!plays_source(Some(&info("output", "Microphone")), &second));
        assert!(!plays_source(Some(&info("input", "Headset")), &second));
        let tone = source_params(&Source::Tone, &outputs, &twins, &none);
        assert!(plays_source(Some(&info("tone", "")), &tone));
        assert!(!plays_source(Some(&info("loopback", "")), &tone));
        // An older client's virtual device is an output; no name sent: the id shows
        let spk = source_params(&Source::Output("{spk}".into()), &outputs, &inputs, &none);
        assert!(plays_source(Some(&info("virtual", "Speakers")), &spk));
        let old = source_params(&Source::Input("{old}".into()), &outputs, &inputs, &none);
        assert!(plays_source(Some(&info("input", "{old}")), &old));
        assert!(!plays_source(None, &second));
    }

    #[test]
    fn finds_the_choice_of_what_plays() {
        let (outputs, inputs) = ([dev("{spk}", "Speakers")], [dev("{mic}", "Microphone")]);
        let of = |kind: &str, name: &str| source_of_info(Some(&info(kind, name)), &outputs, &inputs);
        assert_eq!(of("loopback", ""), Some(Source::Loopback));
        assert_eq!(of("output", "Speakers"), Some(Source::Output("{spk}".into())));
        assert_eq!(of("input", "Microphone"), Some(Source::Input("{mic}".into())));
        assert_eq!(of("input", "Headset"), None);
        assert_eq!(source_of_info(None, &outputs, &inputs), None);
    }

    #[test]
    fn lists_the_devices_under_their_headings_and_one_chosen_that_is_gone() {
        let (outputs, inputs, none) = ([dev("{spk}", "Speakers")], [dev("{mic}", "Microphone")], DeviceNames::new());
        let options = source_options(&Source::Tone, &outputs, &inputs, &none, true);
        let values: Vec<Source> = options.iter().map(|o| o.value.clone()).collect();
        assert_eq!(
            values,
            [
                Source::Tone,
                Source::Loopback,
                Source::Received,
                Source::Output("{spk}".into()),
                Source::Input("{mic}".into())
            ]
        );
        assert_ne!(options[3].group, options[4].group);
        let old = Source::Input("{old}".into());
        let names = DeviceNames::from([("{old}".to_owned(), "Headset".to_owned())]);
        let gone = source_options(&old, &outputs, &inputs, &names, true);
        let last = gone.last().expect("an entry for the device gone");
        assert_eq!((&last.value, &last.group), (&old, &options[4].group));
        // By the name it had, never by its id
        assert!(last.label.contains("Headset"));
        let unnamed = source_options(&old, &outputs, &inputs, &none, true);
        assert!(!unnamed.last().expect("an entry").label.contains("{old}"));
    }

    #[test]
    fn follows_the_windows_volume_of_output_devices_only() {
        let sources = [Source::Tone, Source::Loopback, Source::Output("{spk}".into()), Source::Input("{mic}".into())];
        assert_eq!(sources.map(|s| followable(&s)), [false, true, true, false]);
    }

    #[test]
    fn starts_a_broadcast_with_the_device_and_follow() {
        let c = Choices { source: Source::Output("{spk}".into()), follow: true, ..Choices::default() };
        let sent = source_params(&c.source, &[dev("{spk}", "Speakers")], &[], &DeviceNames::new());
        let Method::StreamStartBroadcast { source, source_id, source_name, volume, follow_volume, .. } =
            c.start_request(sent)
        else {
            panic!("not a broadcast")
        };
        assert_eq!(
            (source.as_str(), source_id.as_deref(), source_name.as_deref()),
            ("output", Some("{spk}"), Some("Speakers"))
        );
        assert_eq!((volume, follow_volume), (None, Some(true)));
    }

    fn adapter(instance_id: &str, address: Option<&str>, driver: DriverKind) -> AdapterInfo {
        AdapterInfo {
            instance_id: instance_id.into(),
            vid: 0x8087,
            pid: 0x0033,
            display_name: "Intel AX211 (0x8087:0x0033)".into(),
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
            address: address.map(str::to_owned),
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
    fn chooses_the_adapter_for_broadcasts_by_name_and_mac_address() {
        let list = [
            adapter("USB\\A", Some("00:1A:7D:DA:71:13"), DriverKind::Winusb),
            adapter("USB\\B", None, DriverKind::Winusb),
            adapter("USB\\C", Some("11:22:33:44:55:66"), DriverKind::Bluetooth),
        ];
        let (_, assist) = auracast_assist_adapter_choices(&list, "", &Default::default());
        assert_eq!(assist[0].1, t("ui.dev.auracast_assist_adapter_same"));
        let (value, options) = auracast_adapter_choices(&list, "", &Default::default());
        assert_eq!(value, "");
        let labels: Vec<&str> = options.iter().map(|(_, l)| l.as_str()).collect();
        assert_eq!(labels[0], t("ui.dev.auracast_adapter_current"));
        assert!(labels[1].ends_with(" · 00:1A:7D:DA:71:13"));
        assert!(labels[2].ends_with(" · 8087:0033"));
        assert_eq!(labels.len(), 3);
        // Whatever its case; a chosen one that is not there
        assert_eq!(auracast_adapter_choices(&list, "usb\\b", &Default::default()).0, "USB\\B");
        let (value, options) = auracast_adapter_choices(&list, " USB\\Z ", &Default::default());
        assert_eq!(value, "USB\\Z");
        assert_eq!(options.last().map(|(_, l)| l.clone()), Some(t("ui.dev.auracast_adapter_missing")));
        // Offered with several adapters, or one chosen
        assert!(show_adapter(&list, ""));
        assert!(!show_adapter(&list[..1], ""));
        assert!(show_adapter(&list[..1], "USB\\A"));
    }

    #[test]
    fn a_broadcasts_equalizers_by_layout() {
        use ipc::{AuracastMix, MediaEq};
        assert_eq!(MixEq::of_layout(false, AuracastSub::Center), [MixEq::Front]);
        assert_eq!(MixEq::of_layout(true, AuracastSub::None), [MixEq::Front, MixEq::Rear]);
        assert_eq!(MixEq::of_layout(true, AuracastSub::Center), [MixEq::Front, MixEq::Center, MixEq::Sub]);
        let mut mix = AuracastMix { eq_front: MediaEq { enabled: true, bands: Vec::new() }, ..Default::default() };
        // The rear follows the fronts until set apart, then starts from them
        assert!(MixEq::Rear.as_front(&mix) && MixEq::Rear.get(&mix).enabled);
        MixEq::Rear.set_as_front(&mut mix, false);
        assert!(!MixEq::Rear.as_front(&mix) && mix.eq_rear.as_ref().is_some_and(|e| e.enabled));
        MixEq::Rear.set(&mut mix, MediaEq::default());
        assert!(!MixEq::Rear.get(&mix).enabled && mix.eq_front.enabled);
        assert_eq!(rear_width_pair(&AuracastMix { width: vec![0.5, 1.5], ..Default::default() }), [0.5, 1.5]);
        assert_eq!(sub_cut_choice(&AuracastMix { crossover_hz: 100.0, ..Default::default() }), 100);
        assert_eq!(
            sub_cut_choice(&AuracastMix { crossover_hz: 100.0, sub_crossover_hz: 150.0, ..Default::default() }),
            150
        );
    }
}

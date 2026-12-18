//! Developer (shown while developer mode is on), one topic per tab.
//! Features: experimental features that belong to no other tab, one switch
//! each, by group (ui_model::view::developer::feature_groups). Stream: the
//! codec and the media path's overrides for finding out why a sink stays
//! silent (issue #87; read when the next stream is set up), each saved
//! device's max media packet size (issue #86), the LE Audio stream's
//! experiments and when vendors' own protocols are used (issue #237: kept by
//! vendor id, the vendors as the core lists them, so a new vendor needs only
//! its option labels here). Adapters: the adapter's firmware and radio, the
//! MediaTek experiments. Logging: retention, the daily size cap, verbose
//! logging that stays on, the stream health line every interval (issue #84),
//! the first packets' dump and marker lines. Debug: unsupported features
//! shown, the services and pairing keys.
//! Tools is a page of its own (keyboards and mice, an Auracast broadcast, the
//! earbuds' matrix mixer, the peer receiver test, the chip tools,
//! measurements, ...), with the switches that offer each tool.
//! The search above the tabs shows the lines of every tab that match what is
//! typed, each the same control as on its tab: every tab is drawn from its
//! [`Section`]s, which the search filters.

use std::collections::{BTreeMap, HashMap};

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight, IntoElement,
    ParentElement as _, Render, SharedString, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use ipc::{KeysComparison, LogLevel, Method, Profile, Settings as CoreSettings, Snapshot, VendorOverride};
use ui_model::codecs::{PACKET_DEFAULT, PACKET_MAX, PACKET_MIN};
use ui_model::i18n::t;
use ui_model::profile::{audio_entries, normalize_profile, profiles_of};
use ui_model::t;
use ui_model::view::developer::{
    FeatureItem, FeatureSwitch, Tool, VENDOR_MODES, adapter_debug_changed, adapter_switches, all_default,
    commit_day_cap, commit_iso_queue, commit_keep_days, commit_pad, commit_queue_wait, default_log,
    developer_codecs_switch, feature_groups, hex_text, key_count_args, le_debug_changed, le_number, log_changed,
    overrides_changed, packet_commit, packet_valid, pairing_keys_switch, reset_all, search_hit, search_texts,
    search_words, services_switch, tool_switches, tools, value_names, vendor_mode_key, vendor_of, vendor_with_mode,
    vendor_with_option, vendors_active, zero_empty,
};

use crate::app;
use crate::core::Core;
use crate::host;
use crate::screens::auracast::Auracast;
use crate::screens::chip_tools::ChipTools;
use crate::screens::gaia::Gaia;
use crate::screens::hid_enable_dialog::open_peripherals_dialog;
use crate::screens::hid_host::{HidSection, hid_off_dialog_then};
use crate::screens::measure::Measure;
use crate::screens::more_headphones::MoreHeadphones;
use crate::screens::pc_link::PcLink;
use crate::screens::rate_test::RateTest;
use crate::screens::receiver_test::ReceiverTest;
use crate::screens::sink::Sink;
use crate::screens::tws::Tws;
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, BannerKind, ButtonKind, Choice, IconName, icon};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    /// The experimental features developer mode shows
    Features,
    /// The codec and media path's overrides, LE Audio's and the vendors'
    Stream,
    /// The adapter's firmware, its radio and MediaTek's experiments
    Adapter,
    /// The Tools page: the switches that offer each tool, then the tools
    Tools,
    Logging,
    Debug,
}

/// The part of Stream shown
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StreamPart {
    Overrides,
    LeAudio,
    Vendors,
}

/// A text field bound to a setting: shows the saved value, saves what is
/// typed when it is left or Enter is pressed
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Num {
    QueueWait,
    IdleSuspend,
    MtkPad,
    MtkCommand,
    MtkRegister,
    MtkQueue,
    LeLatencyCToP,
    LeLatencyPToC,
    LeRtnCToP,
    LeRtnPToC,
    LeBufferMargin,
    LeSendLead,
    ControllerMedia,
    KeepDays,
    DayCap,
}

impl Num {
    const ALL: [Num; 15] = [
        Num::QueueWait,
        Num::IdleSuspend,
        Num::MtkPad,
        Num::MtkCommand,
        Num::MtkRegister,
        Num::MtkQueue,
        Num::LeLatencyCToP,
        Num::LeLatencyPToC,
        Num::LeRtnCToP,
        Num::LeRtnPToC,
        Num::LeBufferMargin,
        Num::LeSendLead,
        Num::ControllerMedia,
        Num::KeepDays,
        Num::DayCap,
    ];

    /// The text the field shows for the saved settings
    fn shown(self, s: &CoreSettings) -> String {
        let (o, d, l) = (&s.dev_overrides, &s.dev_debug, &s.dev_log);
        match self {
            Num::IdleSuspend => zero_empty(o.idle_suspend_secs.into()),
            Num::QueueWait => zero_empty(o.queue_max_wait_ms.into()),
            Num::MtkPad => zero_empty(d.mtk_iso_pad.into()),
            Num::MtkCommand => d.mtk_command.clone(),
            Num::MtkRegister => d.mtk_register.clone(),
            Num::MtkQueue => zero_empty(d.mtk_iso_queue.into()),
            Num::LeLatencyCToP => zero_empty(d.le_latency_c_to_p_ms.into()),
            Num::LeLatencyPToC => zero_empty(d.le_latency_p_to_c_ms.into()),
            Num::LeRtnCToP => d.le_rtn_c_to_p.map_or_else(String::new, |n| n.to_string()),
            Num::LeRtnPToC => d.le_rtn_p_to_c.map_or_else(String::new, |n| n.to_string()),
            Num::LeBufferMargin => d.le_buffer_margin.map_or_else(String::new, |n| n.to_string()),
            Num::LeSendLead => zero_empty(d.le_send_lead.into()),
            Num::ControllerMedia => zero_empty(o.controller_media_max.into()),
            Num::KeepDays => l.keep_days.to_string(),
            Num::DayCap => l.day_cap_mb.to_string(),
        }
    }

    /// What is typed, into the settings
    fn commit(self, text: &str, s: &mut CoreSettings) {
        let (o, d, l) = (&mut s.dev_overrides, &mut s.dev_debug, &mut s.dev_log);
        let le = |max| le_number(text, max);
        match self {
            // The send queue limit too; empty = the default
            Num::IdleSuspend => o.idle_suspend_secs = text.trim().parse().unwrap_or(0),
            Num::QueueWait => o.queue_max_wait_ms = commit_queue_wait(text),
            Num::MtkPad => d.mtk_iso_pad = commit_pad(text),
            Num::MtkCommand => d.mtk_command = hex_text(text),
            Num::MtkRegister => d.mtk_register = hex_text(text),
            Num::MtkQueue => d.mtk_iso_queue = commit_iso_queue(text),
            Num::LeLatencyCToP => d.le_latency_c_to_p_ms = le(4000).unwrap_or(0) as u16,
            Num::LeLatencyPToC => d.le_latency_p_to_c_ms = le(4000).unwrap_or(0) as u16,
            Num::LeRtnCToP => d.le_rtn_c_to_p = le(15).map(|n| n as u8),
            Num::LeRtnPToC => d.le_rtn_p_to_c = le(15).map(|n| n as u8),
            // Empty: the core's own margin (3 frames)
            Num::LeBufferMargin => d.le_buffer_margin = le(7).map(|n| n as u8),
            // Empty or 0: the core's own lead (2 frames), no limit
            Num::LeSendLead => d.le_send_lead = le(4).unwrap_or(0) as u8,
            Num::ControllerMedia => o.controller_media_max = le(32).unwrap_or(0) as u8,
            Num::KeepDays => l.keep_days = commit_keep_days(text, l.keep_days),
            Num::DayCap => l.day_cap_mb = commit_day_cap(text, l.day_cap_mb),
        }
    }

    fn placeholder(self) -> Option<String> {
        match self {
            Num::IdleSuspend => Some("0".into()),
            Num::QueueWait => Some(t("ui.dev.queue_wait_auto")),
            Num::MtkPad => Some("342".into()),
            Num::MtkQueue => Some("12".into()),
            Num::LeLatencyCToP | Num::LeLatencyPToC | Num::LeRtnCToP | Num::LeRtnPToC => Some(t("codec.auto")),
            Num::LeBufferMargin => Some("3".into()),
            Num::LeSendLead => Some("2".into()),
            Num::MtkCommand | Num::MtkRegister | Num::ControllerMedia | Num::KeepDays | Num::DayCap => None,
        }
    }

    /// Text in hex, the others whole numbers
    fn text(self) -> bool {
        matches!(self, Num::MtkCommand | Num::MtkRegister)
    }
}

/// Where a section of Developer is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    /// A group of Features (its title's key)
    Features(&'static str),
    Stream(StreamPart),
    Adapter,
    /// The switches of the Tools page
    Tools,
    Logging,
    Debug,
}

impl Place {
    fn tab(self) -> Tab {
        match self {
            Place::Features(_) => Tab::Features,
            Place::Stream(_) => Tab::Stream,
            Place::Adapter => Tab::Adapter,
            Place::Tools => Tab::Tools,
            Place::Logging => Tab::Logging,
            Place::Debug => Tab::Debug,
        }
    }
}

/// A line of Developer: the same control on its tab and in the search's
/// results
#[derive(Clone)]
enum Row {
    /// A switch bound to a setting; `disabled` while it reads true
    Switch(FeatureSwitch, fn(&CoreSettings) -> bool),
    /// A field bound to a setting, its label and hint (language keys)
    Num(Num, &'static str, Option<&'static str>, fn(&CoreSettings) -> bool),
    /// Logging: verbose logging that stays on
    LogAlways,
    /// Logging: a marker line's note and its button
    Mark,
    /// Debug: features shown as supported (the window's own, not saved)
    AssumeSupported,
    /// Debug: BlueCaster's pairing keys against Windows'
    KeysCompare,
    /// A saved device's max media packet size: its entry's key, address
    /// and name
    Packet { key: String, address: String, label: String },
    /// A vendor's mode, by the vendor's id
    VendorMode(String),
    /// A vendor's option: the vendor's id, the option
    VendorOption(String, String),
}

/// Never disabled
fn enabled(_: &CoreSettings) -> bool {
    false
}

/// A switch bound to a setting, always usable
fn switch(
    id: &'static str,
    label: &'static str,
    hint: Option<&'static str>,
    get: fn(&CoreSettings) -> bool,
    set: fn(&mut CoreSettings, bool),
) -> Row {
    Row::Switch(FeatureSwitch { id, label, hint, get, set }, enabled)
}

/// A field bound to a setting, always usable
fn num(n: Num, label: &'static str, hint: Option<&'static str>) -> Row {
    Row::Num(n, label, hint, enabled)
}

impl Row {
    /// What the search reads: the label and hint, as shown and in English
    fn texts(&self) -> Vec<String> {
        let keys: Vec<String> = match self {
            Row::Switch(f, _) => [Some(f.label), f.hint].into_iter().flatten().map(str::to_owned).collect(),
            Row::Num(_, label, hint, _) => [Some(*label), *hint].into_iter().flatten().map(str::to_owned).collect(),
            Row::LogAlways => {
                ["ui.dev.log_always", "ui.dev.log_always_hint", "ui.dev.log_always_debug", "ui.dev.log_always_trace"]
                    .map(str::to_owned)
                    .into()
            }
            Row::Mark => ["ui.dev.mark_note", "ui.dev.mark_hint", "ui.dev.mark_add"].map(str::to_owned).into(),
            Row::AssumeSupported => vec!["ui.dev.assume_supported".to_owned()],
            Row::KeysCompare => ["ui.dev.keys_compare", "ui.dev.keys_adapter"].map(str::to_owned).into(),
            Row::Packet { label, .. } => return vec![label.clone()],
            Row::VendorMode(_) => vec!["ui.dev.vendor_mode".to_owned()],
            Row::VendorOption(id, o) => vec![format!("ui.dev.vendor_option.{id}.{o}")],
        };
        keys.iter().flat_map(|k| search_texts(k)).collect()
    }
}

/// A card of Developer: its heading and lines
struct Section {
    /// Its actions at the heading are found by it
    id: &'static str,
    place: Place,
    /// Its heading; None: a card without one
    title: Option<SharedString>,
    /// What the search reads of the heading (as shown and in English)
    title_texts: Vec<String>,
    /// A hint under the heading
    hint: Option<SharedString>,
    rows: Vec<Row>,
}

impl Section {
    /// A section headed by a language key
    fn keyed(id: &'static str, place: Place, title: &str, rows: Vec<Row>) -> Section {
        Section { id, place, title: Some(t(title).into()), title_texts: search_texts(title).into(), hint: None, rows }
    }

    fn hint(mut self, hint: impl Into<SharedString>) -> Section {
        self.hint = Some(hint.into());
        self
    }
}

/// One device's max media packet size field
struct PacketField {
    input: Entity<InputState>,
    /// What is typed; None: the saved value
    text: Option<String>,
    value: u16,
    _sub: Subscription,
}

pub struct Developer {
    core: Entity<Core>,
    tab: Tab,
    /// The Tools page of the navigation: the tools alone
    tools_page: bool,
    stream_part: StreamPart,
    /// What Tools shows: a tool (another one shows while it is turned off),
    /// or None: the switches that offer the tools
    tool: Option<Tool>,
    fields: Vec<(Num, Entity<InputState>)>,
    packets: HashMap<String, PacketField>,
    note: Entity<InputState>,
    marked: Option<u64>,
    hid: Entity<HidSection>,
    /// Share with Windows, under the keyboards and mice
    shared_radio: Entity<crate::screens::shared_radio::SharedRadio>,
    receiver: Option<Entity<ReceiverTest>>,
    auracast: Option<Entity<Auracast>>,
    tws: Option<Entity<Tws>>,
    chip: Option<Entity<ChipTools>>,
    measure: Option<Entity<Measure>>,
    sink: Option<Entity<Sink>>,
    more_headphones: Option<Entity<MoreHeadphones>>,
    pc_link: Option<Entity<PcLink>>,
    gaia: Option<Entity<Gaia>>,
    rate_test: Option<Entity<RateTest>>,
    keys_chosen: Option<String>,
    keys_busy: bool,
    keys_result: Option<KeysComparison>,
    /// The search above the tabs: while it has words, the lines of every
    /// tab that match them show instead of the tab
    search: Entity<InputState>,
    _subs: Vec<Subscription>,
}

impl Developer {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Developer {
        let core = app::core(cx);
        let mut subs = vec![cx.observe_in(&core, window, |this, _, window, cx| {
            this.sync_fields(window, cx);
            this.sync_packets(window, cx);
            cx.notify();
        })];
        let snap = core.read(cx).snap().cloned();
        let fields = Num::ALL
            .into_iter()
            .map(|n| {
                let shown = snap.as_ref().map(|s| n.shown(&s.settings)).unwrap_or_default();
                let input = cx.new(|cx| {
                    let mut i = InputState::new(window, cx).default_value(shown);
                    if let Some(p) = n.placeholder() {
                        i = i.placeholder(p);
                    }
                    if !n.text() {
                        i = i.validate(|s, _| s.chars().all(|c| c.is_ascii_digit()));
                    }
                    i
                });
                subs.push(cx.subscribe_in(&input, window, move |this, _, ev: &InputEvent, window, cx| {
                    if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        this.commit(n, window, cx);
                    }
                }));
                (n, input)
            })
            .collect();
        let note = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(t("ui.dev.mark_placeholder"))
                .validate(|s, _| s.chars().count() <= 200)
        });
        subs.push(cx.subscribe_in(&note, window, |this, _, ev: &InputEvent, window, cx| {
            if matches!(ev, InputEvent::PressEnter { .. }) {
                this.mark(window, cx);
            }
        }));
        // Esc empties it, and the tab that was open shows again
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("ui.dev.search")).clean_on_escape());
        subs.push(cx.subscribe(&search, |_, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        }));
        let hid = cx.new(|cx| HidSection::new(window, cx));
        let shared_radio = cx.new(|cx| crate::screens::shared_radio::SharedRadio::new(window, cx));
        let mut this = Developer {
            core,
            tab: Tab::Features,
            tools_page: false,
            stream_part: StreamPart::Overrides,
            tool: Some(Tool::Hid),
            fields,
            packets: HashMap::new(),
            note,
            marked: None,
            hid,
            shared_radio,
            receiver: None,
            auracast: None,
            tws: None,
            chip: None,
            measure: None,
            sink: None,
            more_headphones: None,
            pc_link: None,
            gaia: None,
            rate_test: None,
            keys_chosen: None,
            keys_busy: false,
            keys_result: None,
            search,
            _subs: subs,
        };
        this.sync_packets(window, cx);
        // For looking at one screen: open another tab first
        if let Some(name) = crate::demo::dev_tab() {
            let tool = |t| (Tab::Tools, Some(t));
            let (tab, tool) = match name.as_str() {
                "stream" | "codecs" | "overrides" => (Tab::Stream, None),
                "le-audio" => {
                    this.stream_part = StreamPart::LeAudio;
                    (Tab::Stream, None)
                }
                "vendors" => {
                    this.stream_part = StreamPart::Vendors;
                    (Tab::Stream, None)
                }
                "adapter" => (Tab::Adapter, None),
                "tool-switches" => (Tab::Tools, Some(None)),
                "logging" => (Tab::Logging, None),
                "debug" => (Tab::Debug, None),
                "tools" | "hid" => tool(Some(Tool::Hid)),
                "receiver" => tool(Some(Tool::Receiver)),
                "auracast" => tool(Some(Tool::Auracast)),
                "tws" => tool(Some(Tool::Tws)),
                "chip" => tool(Some(Tool::Chip)),
                "measure" => tool(Some(Tool::Measure)),
                "sink" => tool(Some(Tool::Sink)),
                "more-headphones" => tool(Some(Tool::MoreHeadphones)),
                "pc-link" => tool(Some(Tool::PcLink)),
                "rate-test" => tool(Some(Tool::RateTest)),
                _ => (Tab::Features, None),
            };
            if let Some(t) = tool {
                this.tool = t;
            }
            this.select_tab(tab, window, cx);
        }
        this
    }

    fn settings(&self, cx: &App) -> Option<CoreSettings> {
        self.core.read(cx).snap().map(|s| s.settings.clone())
    }

    fn input(&self, n: Num) -> &Entity<InputState> {
        &self.fields.iter().find(|(f, _)| *f == n).expect("every field has an input").1
    }

    /// The fields not being edited show what is saved
    fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.settings(cx) else { return };
        for (n, input) in &self.fields {
            let shown = n.shown(&s);
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            if !focused && input.read(cx).value().as_ref() != shown {
                input.update(cx, |i, cx| i.set_value(shown, window, cx));
            }
        }
    }

    fn commit(&mut self, n: Num, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut s) = self.settings(cx) else { return };
        let input = self.input(n).clone();
        let text = input.read(cx).value().to_string();
        if text == n.shown(&s) {
            return;
        }
        n.commit(&text, &mut s);
        // The field shows what is saved (clamped) at once
        let shown = n.shown(&s);
        input.update(cx, |i, cx| i.set_value(shown, window, cx));
        app::save_settings(move |settings| n.commit(&text, settings), cx);
    }

    /// The navigation's Tools page (developer mode)
    pub fn tools_page(window: &mut Window, cx: &mut Context<Self>) -> Developer {
        let mut this = Developer::new(window, cx);
        this.tab = Tab::Tools;
        this.tools_page = true;
        this.sync_tool(window, cx);
        this
    }

    fn select_tab(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        self.sync_tool(window, cx);
        cx.notify();
    }

    /// Shows a tool, or None: the switches that offer the tools
    fn select_tool(&mut self, tool: Option<Tool>, window: &mut Window, cx: &mut Context<Self>) {
        self.tool = tool;
        self.sync_tool(window, cx);
        cx.notify();
    }

    /// The tool shown: the one chosen while it is offered, else the first
    /// one; None: the switches, chosen or while no tool is offered
    fn shown_tool(&self, cx: &App) -> Option<Tool> {
        let chosen = self.tool?;
        let offered = self.settings(cx).map(|s| tools(&s)).unwrap_or_default();
        if offered.contains(&chosen) { Some(chosen) } else { offered.first().copied() }
    }

    /// A tool's part lives while it is shown
    fn sync_tool(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = (self.tab == Tab::Tools).then(|| self.shown_tool(cx)).flatten();
        let wants = |t: Tool| shown == Some(t);
        if wants(Tool::Receiver) != self.receiver.is_some() {
            self.receiver = wants(Tool::Receiver).then(|| cx.new(|cx| ReceiverTest::new(window, cx)));
        }
        if wants(Tool::Auracast) != self.auracast.is_some() {
            self.auracast = wants(Tool::Auracast).then(|| cx.new(|cx| Auracast::new(window, cx)));
        }
        if wants(Tool::Tws) != self.tws.is_some() {
            self.tws = wants(Tool::Tws).then(|| cx.new(|cx| Tws::new(window, cx)));
        }
        if wants(Tool::Chip) != self.chip.is_some() {
            self.chip = wants(Tool::Chip).then(|| cx.new(|cx| ChipTools::new(window, cx)));
        }
        if wants(Tool::Measure) != self.measure.is_some() {
            self.measure = wants(Tool::Measure).then(|| cx.new(|cx| Measure::new(window, cx)));
        }
        if wants(Tool::Sink) != self.sink.is_some() {
            self.sink = wants(Tool::Sink).then(|| cx.new(|cx| Sink::new(window, cx)));
        }
        if wants(Tool::MoreHeadphones) != self.more_headphones.is_some() {
            self.more_headphones = wants(Tool::MoreHeadphones).then(|| cx.new(|cx| MoreHeadphones::new(window, cx)));
        }
        if wants(Tool::PcLink) != self.pc_link.is_some() {
            self.pc_link = wants(Tool::PcLink).then(|| cx.new(|cx| PcLink::new(window, cx)));
        }
        if wants(Tool::Gaia) != self.gaia.is_some() {
            self.gaia = wants(Tool::Gaia).then(|| cx.new(|cx| Gaia::new(window, cx)));
        }
        if wants(Tool::RateTest) != self.rate_test.is_some() {
            self.rate_test = wants(Tool::RateTest).then(|| cx.new(|cx| RateTest::new(window, cx)));
        }
    }

    // ---- Sections, lines and the search ----

    /// Every section of the tabs, in their order
    fn sections(snap: &Snapshot) -> Vec<Section> {
        let mut all = feature_sections();
        all.extend(override_sections(snap));
        all.push(le_section());
        all.extend(vendor_sections(snap));
        all.extend(adapter_sections());
        all.extend(logging_sections());
        all.extend(debug_sections());
        all.push(tool_section());
        all
    }

    /// The cards of the sections at `place`; `heading`: with their headings
    fn cards(&self, place: Place, heading: bool, snap: &Snapshot, cx: &mut Context<Self>) -> Vec<Div> {
        Self::sections(snap)
            .iter()
            .filter(|sec| sec.place == place)
            .map(|sec| self.card(sec, &sec.rows.iter().collect::<Vec<_>>(), heading, snap, cx))
            .collect()
    }

    /// A section's card with `rows` of it; `heading`: under its heading
    fn card(&self, sec: &Section, rows: &[&Row], heading: bool, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let lines: Vec<Div> = rows.iter().map(|r| self.row(r, snap, cx)).collect();
        match sec.title.clone().filter(|_| heading) {
            Some(title) => {
                let actions = (sec.id == LOG_FILES).then(|| Self::log_actions(snap));
                ui::section(title, actions, cx)
                    .when_some(sec.hint.clone(), |d, h| d.child(ui::hint(h, cx)))
                    .children(lines)
            }
            None => feature_group(lines.into_iter(), cx),
        }
    }

    /// One line, the same control wherever it shows
    fn row(&self, row: &Row, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let s = &snap.settings;
        match row {
            Row::Switch(f, disabled) => switch_line(*f, s, disabled(s), cx),
            Row::Num(n, label, hint, disabled) => self.num_field(*n, label, *hint, disabled(s), cx),
            Row::LogAlways => Self::log_always_line(&s.dev_log, cx),
            Row::Mark => self.mark_line(cx),
            // The window's own, not saved
            Row::AssumeSupported => ui::toggle(
                "dev-assume-supported",
                t("ui.dev.assume_supported"),
                None,
                self.core.read(cx).store.assume_supported(),
                false,
                |v, _, cx| {
                    let v = *v;
                    app::core(cx).update(cx, |core, cx| core.set_assume_supported(v, cx));
                },
                cx,
            ),
            Row::KeysCompare => div().flex().flex_col().gap(theme::S3).children(self.keys_compare(snap, cx)),
            Row::Packet { key, address, label } => self.packet_line(key, address, label, cx),
            Row::VendorMode(id) => vendor_mode_line(&s.dev_vendors, id, cx),
            Row::VendorOption(id, option) => vendor_option_line(&s.dev_vendors, id, option, cx),
        }
    }

    /// The lines of every tab that match `words`, under their tab's name and
    /// their section's heading
    fn results(&self, words: &[String], snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let mut panel = tab_panel();
        let mut tab = None;
        for sec in Self::sections(snap) {
            let rows: Vec<&Row> = sec
                .rows
                .iter()
                .filter(|r| {
                    let mut texts = r.texts();
                    texts.extend(sec.title_texts.iter().cloned());
                    search_hit(words, &texts)
                })
                .collect();
            if rows.is_empty() {
                continue;
            }
            if tab != Some(sec.place.tab()) {
                tab = Some(sec.place.tab());
                panel = panel.child(results_heading(tab_name(sec.place.tab()), cx));
            }
            panel = panel.child(self.card(&sec, &rows, true, snap, cx));
        }
        if tab.is_none() {
            panel = panel.child(ui::muted(t("ui.dev.search_none"), cx));
        }
        panel
    }

    /// The words searched for; none: the tabs show
    fn search_words(&self, cx: &App) -> Vec<String> {
        search_words(&self.search.read(cx).value())
    }

    // ---- Features ----

    fn features_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let s = &snap.settings;
        let assume = self.core.read(cx).store.assume_supported();
        let reset = ui::button("dev-reset-all", t("ui.dev.reset_all"), ButtonKind::Default)
            .icon(icon(IconName::ArrowReset))
            .disabled(all_default(s) && !assume)
            .on_click(|_, _, cx| {
                app::save_settings(reset_all, cx);
                app::core(cx).update(cx, |core, cx| core.set_assume_supported(false, cx));
            });
        let groups: Vec<Div> =
            feature_groups().iter().flat_map(|g| self.cards(Place::Features(g.title), true, snap, cx)).collect();
        tab_panel()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::S4)
                    .child(div().flex_1().min_w_0().child(ui::hint(t("ui.dev.features_hint"), cx)))
                    .child(div().flex_none().child(reset)),
            )
            .children(groups)
    }

    // ---- Tools ----

    fn tools_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let shown = self.shown_tool(cx);
        let label = |tool: Tool| match tool {
            Tool::Hid => t("ui.dev.peripherals_tab"),
            Tool::Auracast => t("ui.dev.auracast"),
            Tool::Tws => t("ui.dev.tws"),
            Tool::Receiver => t("receiver.title"),
            Tool::Chip => t("ui.dev.chip"),
            Tool::Measure => t("ui.dev.measure"),
            Tool::Sink => t("ui.dev.sink"),
            Tool::MoreHeadphones => t("ui.dev.multi"),
            Tool::PcLink => t("ui.dev.pc_link"),
            Tool::Gaia => t("gaia.title"),
            Tool::RateTest => t("ui.dev.rate_test"),
        };
        // The tools offered, then the switches that offer them
        let mut choices: Vec<Choice<Option<Tool>>> =
            tools(&snap.settings).into_iter().map(|tool| Choice::new(Some(tool), label(tool))).collect();
        choices.push(Choice::new(None, t("ui.dev.tools_choose")).icon(IconName::Settings));
        let pick = ui::segmented(
            "dev-tool",
            &shown,
            choices,
            cx.listener(|this, tool: &Option<Tool>, window, cx| this.select_tool(*tool, window, cx)),
        );
        let Some(shown) = shown else {
            return tab_panel()
                .child(div().flex().child(pick))
                .child(ui::hint(t("ui.dev.features_hint"), cx))
                .children(self.cards(Place::Tools, false, snap, cx));
        };
        let part: AnyElement = match shown {
            // Peripherals: BlueCaster's own keyboards and mice, then Windows'
            // (sharing)
            Tool::Hid => div()
                .flex()
                .flex_col()
                .gap(theme::S4)
                .child(self.hid.clone())
                .child(self.shared_radio.clone())
                .into_any_element(),
            Tool::Receiver => self.receiver.clone().map_or_else(|| div().into_any_element(), |r| r.into_any_element()),
            Tool::Auracast => self.auracast.clone().map_or_else(|| div().into_any_element(), |a| a.into_any_element()),
            Tool::Tws => self.tws.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element()),
            Tool::Chip => self.chip.clone().map_or_else(|| div().into_any_element(), |c| c.into_any_element()),
            Tool::Measure => self.measure.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element()),
            Tool::Sink => self.sink.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element()),
            Tool::MoreHeadphones => {
                self.more_headphones.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element())
            }
            Tool::PcLink => self.pc_link.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element()),
            Tool::Gaia => self.gaia.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element()),
            Tool::RateTest => self.rate_test.clone().map_or_else(|| div().into_any_element(), |m| m.into_any_element()),
        };
        tab_panel().child(div().flex().child(pick)).child(part)
    }

    // ---- Stream ----

    fn stream_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let parts = vec![
            Choice::new(StreamPart::Overrides, t("ui.dev.codec_settings")),
            Choice::new(StreamPart::LeAudio, t("ui.dev.le_section")),
            Choice::new(StreamPart::Vendors, t("ui.dev.vendors")),
        ];
        let pick = ui::segmented(
            "dev-stream-part",
            &self.stream_part,
            parts,
            cx.listener(|this, part: &StreamPart, _, cx| {
                this.stream_part = *part;
                cx.notify();
            }),
        );
        let part = match self.stream_part {
            StreamPart::Overrides => self.overrides_tab(snap, cx),
            StreamPart::LeAudio => tab_panel()
                .child(intro_banner(le_debug_changed(&snap.settings.dev_debug), "ui.dev.le_section_hint", cx))
                .children(self.cards(Place::Stream(StreamPart::LeAudio), true, snap, cx)),
            StreamPart::Vendors => self.vendors_tab(snap, cx),
        };
        tab_panel().child(div().flex().child(pick)).child(part)
    }

    // ---- Codec settings ----

    fn overrides_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let active = overrides_changed(&snap.settings.dev_overrides);
        tab_panel()
            .child(intro_banner(active, "ui.dev.intro", cx))
            // One codec's own overrides are in its settings on Codecs
            .child(ui::hint(t("ui.dev.codec_own_hint"), cx))
            .children(self.cards(Place::Stream(StreamPart::Overrides), true, snap, cx))
    }

    // ---- Adapters ----

    fn adapter_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let active = adapter_debug_changed(&snap.settings.dev_debug);
        tab_panel().child(intro_banner(active, "ui.dev.debug_intro", cx)).children(self.cards(
            Place::Adapter,
            true,
            snap,
            cx,
        ))
    }

    /// A field bound to a setting, its label and hint on the left
    fn num_field(&self, n: Num, label: &str, hint: Option<&str>, disabled: bool, cx: &App) -> Div {
        let mut input = Input::new(self.input(n)).aria_label(t(label)).disabled(disabled);
        if n.text() {
            input = input.font_family(theme::FONT_MONO);
        }
        let width = if n.text() { px(240.) } else { px(140.) };
        ui::field(t(label), hint.map(|h| t(h).into()), None, div().w(width).child(input), cx)
    }

    /// The saved devices' packet fields, keyed by the entry, so a field keeps
    /// what is typed across updates
    fn sync_packets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(snap) = self.core.read(cx).snap().cloned() else { return };
        let entries: Vec<_> = audio_entries(&snap).into_iter().filter(|e| !e.le_audio && e.profile.is_some()).collect();
        self.packets.retain(|k, _| entries.iter().any(|e| e.key == *k));
        for e in entries {
            let value = e.profile.as_ref().map_or(PACKET_DEFAULT, |p| p.max_media_payload);
            if let Some(f) = self.packets.get_mut(&e.key) {
                // The saved value changed: what was typed goes, once the field
                // is left (a field being edited is never overwritten)
                if f.value != value && !f.input.read(cx).focus_handle(cx).is_focused(window) {
                    f.value = value;
                    f.text = None;
                    f.input.update(cx, |i, cx| i.set_value(value.to_string(), window, cx));
                }
                continue;
            }
            let input = cx.new(|cx| {
                InputState::new(window, cx)
                    .default_value(value.to_string())
                    .validate(|s, _| s.chars().all(|c| c.is_ascii_digit()))
            });
            let key = e.key.clone();
            let address = e.address.clone();
            let sub = cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, _, cx| match ev {
                InputEvent::Change => {
                    let v = input.read(cx).value().to_string();
                    if let Some(f) = this.packets.get_mut(&key) {
                        f.text = Some(v);
                    }
                    cx.notify();
                }
                InputEvent::Blur | InputEvent::PressEnter { .. } => {
                    // Saved when a valid value is left
                    let Some(f) = this.packets.get(&key) else { return };
                    if let Some(v) = packet_commit(f.text.as_deref(), f.value) {
                        this.save_packet(address.clone(), v, cx);
                    }
                }
                _ => {}
            });
            self.packets.insert(e.key.clone(), PacketField { input, text: None, value, _sub: sub });
        }
    }

    /// Kept in the device's profiles, as the core reads it from the one it
    /// streams; LE Audio sends no A2DP packets
    fn save_packet(&mut self, address: String, v: u16, cx: &mut Context<Self>) {
        let profiles: Vec<Profile> = self
            .core
            .read(cx)
            .snap()
            .map(|s| profiles_of(&s.profiles, &address).into_iter().cloned().collect())
            .unwrap_or_default();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            for p in profiles {
                if p.le_audio || p.max_media_payload == v {
                    continue;
                }
                let profile = normalize_profile(&Profile { max_media_payload: v, ..p.clone() });
                let Ok(task) = this.update(cx, |_, cx| {
                    app::run(
                        app::request::<serde_json::Value>(
                            Method::ProfileSave { profile: Box::new(profile), original_name: Some(p.name.clone()) },
                            cx,
                        ),
                        cx,
                    )
                }) else {
                    return;
                };
                if task.await.is_none() {
                    break;
                }
            }
        })
        .detach();
    }

    /// A saved device's max media packet size (issue #86: not one for end
    /// users, so here and not in the device's settings)
    fn packet_line(&self, key: &str, address: &str, label: &str, cx: &mut Context<Self>) -> Div {
        let Some(f) = self.packets.get(key) else { return div() };
        let invalid = f.text.as_deref().is_some_and(|s| !packet_valid(s));
        let error = invalid.then(|| SharedString::from(t!("ui.profile.err_packet", PACKET_MIN, PACKET_MAX)));
        let address = address.to_owned();
        let recommended = ui::button(
            SharedString::from(format!("dev-packet-default-{key}")),
            t!("advanced.max_packet_recommended", PACKET_DEFAULT),
            ButtonKind::Subtle,
        )
        .disabled(f.value == PACKET_DEFAULT && f.text.is_none())
        .on_click(cx.listener(move |this, _, _, cx| this.save_packet(address.clone(), PACKET_DEFAULT, cx)));
        ui::field(
            label.to_owned(),
            None,
            error,
            ui::inline()
                .child(div().w(px(100.)).child(Input::new(&f.input).aria_label(label.to_owned())))
                .child(recommended),
            cx,
        )
    }

    // ---- Vendors ----

    fn vendors_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        let active = vendors_active(&snap.settings.dev_vendors);
        tab_panel()
            .child(intro_banner(active, "ui.dev.vendors_intro", cx))
            .children(self.cards(Place::Stream(StreamPart::Vendors), true, snap, cx))
            .child(
                div().flex().child(
                    ui::button("dev-vendors-reset", t("ui.dev.reset"), ButtonKind::Default)
                        .icon(icon(IconName::ArrowReset))
                        .disabled(!active)
                        .on_click(|_, _, cx| app::save_settings(|s| s.dev_vendors = Default::default(), cx)),
                ),
            )
    }

    // ---- Logging ----

    /// The files' actions at their heading: open the folder, reset
    fn log_actions(snap: &Snapshot) -> AnyElement {
        let changed = log_changed(&snap.settings);
        let log_dir = snap.log_dir.clone();
        ui::inline()
            // None while the core runs as a service: its log folder is protected
            .when(!log_dir.is_empty(), |d| {
                d.child(
                    ui::button("dev-open-logs", t("ui.diag.open_logs"), ButtonKind::Subtle)
                        .icon(icon(IconName::FolderOpen))
                        .tooltip(t("ui.diag.logs_unmasked"))
                        .on_click(move |_, _, cx| host::open_folder(&log_dir, cx)),
                )
            })
            .child(
                ui::button("dev-log-reset", t("ui.dev.log_reset"), ButtonKind::Default)
                    .icon(icon(IconName::ArrowReset))
                    .disabled(!changed)
                    .on_click(|_, _, cx| {
                        app::save_settings(
                            |s| {
                                s.dev_log = default_log();
                                s.dev_overrides.packet_dump = false;
                            },
                            cx,
                        )
                    }),
            )
            .into_any_element()
    }

    /// Verbose logging that stays on, and the warning while it is Trace
    fn log_always_line(l: &ipc::DevLog, cx: &App) -> Div {
        let levels = vec![
            Choice::new(None, t("ui.diag.verbose_off")),
            Choice::new(Some(LogLevel::Debug), t("ui.dev.log_always_debug")),
            Choice::new(Some(LogLevel::Trace), t("ui.dev.log_always_trace")),
        ];
        div()
            .flex()
            .flex_col()
            .gap(theme::S3)
            .child(ui::field(
                t("ui.dev.log_always"),
                Some(t("ui.dev.log_always_hint").into()),
                None,
                ui::select("dev-log-always", &l.always_verbose, levels, false, |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.dev_log.always_verbose = v, cx);
                }),
                cx,
            ))
            .when(l.always_verbose == Some(LogLevel::Trace), |d| {
                d.child(ui::banner(BannerKind::Warn, Some(t("ui.dev.log_trace_warn").into()), None, None, None, cx))
            })
    }

    /// A marker line's note and its button
    fn mark_line(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(theme::S3)
            .child(ui::field_stacked(
                t("ui.dev.mark_note"),
                Some(t("ui.dev.mark_hint").into()),
                None,
                Input::new(&self.note).aria_label(t("ui.dev.mark_note")),
                cx,
            ))
            .child(
                ui::inline()
                    .child(
                        ui::button("dev-mark-add", t("ui.dev.mark_add"), ButtonKind::Default)
                            .icon(icon(IconName::Add))
                            .on_click(cx.listener(|this, _, window, cx| this.mark(window, cx))),
                    )
                    .when_some(self.marked, |d, n| d.child(ui::muted(t!("ui.dev.mark_done", n), cx))),
            )
    }

    fn mark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let note = self.note.read(cx).value().to_string();
        let task = app::run(app::request::<u64>(Method::DiagMark { note }, cx), cx);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx| {
            let Some(n) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.marked = Some(n);
                this.note.update(cx, |i, cx| i.set_value("", window, cx));
                cx.notify();
            });
        })
        .detach();
    }

    fn logging_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        tab_panel()
            .child(ui::banner(BannerKind::Info, Some(t("ui.dev.log_intro").into()), None, None, None, cx))
            .children(self.cards(Place::Logging, true, snap, cx))
    }

    // ---- Debug ----

    fn debug_tab(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Div {
        tab_panel().children(self.cards(Place::Debug, true, snap, cx))
    }

    /// The adapters the comparison can be run for, and the one chosen
    fn keys_adapter(&self, snap: &Snapshot) -> Option<String> {
        let adapters: Vec<&String> = snap.adapter.adapters.iter().filter_map(|a| a.address.as_ref()).collect();
        adapters
            .iter()
            .find(|a| Some(a.as_str()) == self.keys_chosen.as_deref())
            .or(adapters.first())
            .map(|a| (*a).clone())
    }

    fn compare_keys(&mut self, cx: &mut Context<Self>) {
        let Some(adapter) = self.core.read(cx).snap().and_then(|s| self.keys_adapter(s)) else { return };
        self.keys_busy = true;
        cx.notify();
        let task = app::request::<KeysComparison>(Method::DevCompareWindowsKeys { adapter }, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = task.await;
            let _ = this.update(cx, |this, cx| {
                match r {
                    Ok(k) => this.keys_result = Some(k),
                    Err(e) => app::notify(app::error_text(&e), app::NoticeKind::Error, cx),
                }
                this.keys_busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// BlueCaster's pairing keys against Windows' for one adapter (issue
    /// #86): numbers only, so the result can be shared without addresses
    /// or keys
    fn keys_compare(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut out = Vec::new();
        let adapters: Vec<_> = snap.adapter.adapters.iter().filter(|a| a.address.is_some()).collect();
        let adapter = self.keys_adapter(snap);
        if adapters.len() > 1 {
            let choices = adapters
                .iter()
                .map(|a| Choice::new(a.address.clone().unwrap_or_default(), a.display_name.clone()))
                .collect();
            out.push(
                ui::field(
                    t("ui.dev.keys_adapter"),
                    None,
                    None,
                    ui::select(
                        "dev-keys-adapter",
                        &adapter.clone().unwrap_or_default(),
                        choices,
                        false,
                        cx.listener(|this, v: &String, _, cx| {
                            this.keys_chosen = Some(v.clone());
                            this.keys_result = None;
                            cx.notify();
                        }),
                    ),
                    cx,
                )
                .into_any_element(),
            );
        }
        out.push(
            div()
                .flex()
                .child(
                    ui::button("dev-keys-compare", t("ui.dev.keys_compare"), ButtonKind::Default)
                        .icon(icon(IconName::Shield))
                        .loading(self.keys_busy)
                        .disabled(adapter.is_none())
                        .on_click(cx.listener(|this, _, _, cx| this.compare_keys(cx))),
                )
                .into_any_element(),
        );
        if let Some(r) = &self.keys_result {
            if !r.adapter_found {
                out.push(ui::muted(t("ui.dev.keys_no_windows"), cx).into_any_element());
            } else {
                let counts = |key: &str, c| {
                    let [a, b, c2, d] = key_count_args(c);
                    t!(key, a, b, c2, d)
                };
                out.push(div().child(counts("ui.dev.keys_link", &r.classic)).into_any_element());
                out.push(
                    div()
                        .child(
                            r.le.as_ref()
                                .map_or_else(|| t("ui.dev.keys_le_unreadable"), |le| counts("ui.dev.keys_le", le)),
                        )
                        .into_any_element(),
                );
                let mono_muted = |text: String| ui::muted(text, cx).font_family(theme::FONT_MONO).into_any_element();
                if !r.le_values.is_empty() {
                    out.push(mono_muted(t!("ui.dev.keys_le_values", value_names(&r.le_values))));
                }
                if !r.radio_values.is_empty() {
                    out.push(mono_muted(t!("ui.dev.keys_radio_values", value_names(&r.radio_values))));
                }
            }
        }
        out
    }
}

/// The tab's content, its sections one below the other
fn tab_panel() -> Div {
    div().flex().flex_col().gap(theme::S4)
}

/// A card without a heading: its switches
fn feature_group(rows: impl Iterator<Item = Div>, cx: &App) -> Div {
    // The first line without its top border, as other cards
    ui::card(cx).children(rows.enumerate().map(|(i, r)| if i == 0 { ui::first_row(r) } else { r }))
}

/// A tab's intro, a warning while anything on it is changed
fn intro_banner(active: bool, intro: &str, cx: &App) -> gpui_kit::Stateful<Div> {
    if active {
        ui::banner(BannerKind::Warn, Some(t("ui.dev.active").into()), None, None, None, cx)
    } else {
        ui::banner(BannerKind::Info, Some(t(intro).into()), None, None, None, cx)
    }
}

/// A tab's name, on the tab and over its lines in the search's results
fn tab_name(tab: Tab) -> String {
    match tab {
        Tab::Features => t("ui.dev.features"),
        Tab::Stream => t("ui.dev.stream"),
        Tab::Adapter => t("ui.nav.adapter"),
        Tab::Tools => t("ui.dev.tools"),
        Tab::Logging => t("ui.dev.logging"),
        Tab::Debug => t("ui.dev.debug"),
    }
}

/// A tab's name over its cards in the search's results
fn results_heading(name: String, cx: &App) -> Div {
    div()
        .text_size(theme::FS_SMALL)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(cx.palette().text_2)
        .child(ui::text(name))
}

/// A switch bound to a setting
fn switch_line(f: FeatureSwitch, s: &CoreSettings, disabled: bool, cx: &App) -> Div {
    let peripherals = f.id == "dev-feature-peripherals";
    ui::toggle(
        f.id,
        t(f.label),
        f.hint.map(|h| t(h).into()),
        (f.get)(s),
        disabled,
        move |v, window, cx| {
            let v = *v;
            if peripherals {
                peripherals_switch(v, window, cx);
            } else {
                app::save_settings(move |s| (f.set)(s, v), cx);
            }
        },
        cx,
    )
}

/// When a vendor's protocol is used
fn vendor_mode_line(value: &BTreeMap<String, VendorOverride>, id: &str, cx: &App) -> Div {
    let modes = VENDOR_MODES.iter().map(|m| Choice::new(*m, t(vendor_mode_key(*m)))).collect();
    let (id, all) = (id.to_owned(), value.clone());
    ui::field(
        t("ui.dev.vendor_mode"),
        None,
        None,
        ui::select(
            SharedString::from(format!("dev-vendor-{id}")),
            &vendor_of(value, &id).mode,
            modes,
            false,
            move |m, _, cx| {
                let next = vendor_with_mode(&all, &id, *m);
                app::save_settings(move |s| s.dev_vendors = next, cx);
            },
        ),
        cx,
    )
}

/// One of a vendor's own options
fn vendor_option_line(value: &BTreeMap<String, VendorOverride>, id: &str, option: &str, cx: &App) -> Div {
    let (id, option, all) = (id.to_owned(), option.to_owned(), value.clone());
    ui::toggle(
        SharedString::from(format!("dev-vendor-{id}-{option}")),
        t(&format!("ui.dev.vendor_option.{id}.{option}")),
        None,
        vendor_of(value, &id).options.contains(&option),
        false,
        move |on, _, cx| {
            let next = vendor_with_option(&all, &id, &option, *on);
            app::save_settings(move |s| s.dev_vendors = next, cx);
        },
        cx,
    )
}

/// Features: a card per group under its heading
fn feature_sections() -> Vec<Section> {
    feature_groups()
        .into_iter()
        .map(|g| {
            let rows = g.items.into_iter().map(|FeatureItem::Setting(f)| Row::Switch(f, enabled)).collect();
            Section::keyed(g.title, Place::Features(g.title), g.title, rows)
        })
        .collect()
}

/// Stream > Codec settings: the codec of developer mode, the codec and the
/// media path's overrides, the saved devices' packet sizes
fn override_sections(snap: &Snapshot) -> Vec<Section> {
    let place = Place::Stream(StreamPart::Overrides);
    let mut out = vec![
        Section::keyed(
            "codecs",
            place,
            "ui.nav.codecs",
            vec![
                Row::Switch(developer_codecs_switch(), enabled),
                switch(
                    "dev-auto-codec-settings",
                    "ui.dev.auto_codec_settings",
                    Some("ui.dev.auto_codec_settings_hint"),
                    |s| s.dev_overrides.auto_codec_settings,
                    |s, v| s.dev_overrides.auto_codec_settings = v,
                ),
                switch(
                    "dev-match-source",
                    "ui.dev.match_source",
                    Some("ui.dev.match_source_hint"),
                    |s| s.dev_overrides.match_source,
                    |s, v| s.dev_overrides.match_source = v,
                ),
                switch(
                    "dev-ignore-sink-max",
                    "ui.dev.ignore_sink_max",
                    None,
                    |s| s.dev_overrides.ignore_sink_max,
                    |s, v| s.dev_overrides.ignore_sink_max = v,
                ),
            ],
        ),
        Section::keyed(
            "media",
            place,
            "ui.dev.section_media",
            vec![
                switch(
                    "dev-rtp-marker",
                    "ui.dev.rtp_marker",
                    None,
                    |s| s.dev_overrides.rtp_marker,
                    |s, v| s.dev_overrides.rtp_marker = v,
                ),
                num(Num::IdleSuspend, "ui.dev.idle_suspend", Some("ui.dev.idle_suspend_hint")),
                num(Num::QueueWait, "ui.dev.queue_wait", Some("ui.dev.queue_wait_hint")),
                num(Num::ControllerMedia, "ui.dev.controller_media_max", Some("ui.dev.controller_media_max_hint")),
                switch(
                    "dev-media-flush-off",
                    "ui.dev.media_flush_off",
                    Some("ui.dev.media_flush_off_hint"),
                    |s| s.dev_overrides.media_flush_off,
                    |s, v| s.dev_overrides.media_flush_off = v,
                ),
                switch(
                    "dev-silence-behind",
                    "ui.dev.silence_behind",
                    Some("ui.dev.silence_behind_hint"),
                    |s| s.dev_overrides.silence_behind,
                    |s, v| s.dev_overrides.silence_behind = v,
                ),
                switch(
                    "dev-encode-at-send",
                    "ui.dev.encode_at_send",
                    Some("ui.dev.encode_at_send_hint"),
                    |s| s.dev_overrides.encode_at_send,
                    |s, v| s.dev_overrides.encode_at_send = v,
                ),
                switch(
                    "dev-keep-bitrate",
                    "ui.dev.keep_bitrate_on_slow_link",
                    None,
                    |s| s.dev_overrides.keep_bitrate_on_slow_link,
                    |s, v| s.dev_overrides.keep_bitrate_on_slow_link = v,
                ),
            ],
        ),
    ];
    // Each saved device's max media packet size; LE Audio sends no A2DP packets
    let packets: Vec<Row> = audio_entries(snap)
        .into_iter()
        .filter(|e| !e.le_audio && e.profile.is_some())
        .map(|e| Row::Packet {
            label: if e.name.is_empty() { e.address.clone() } else { e.name.clone() },
            key: e.key,
            address: e.address,
        })
        .collect();
    if !packets.is_empty() {
        out.push(Section::keyed("packets", place, "advanced.max_packet", packets).hint(t!(
            "advanced.max_packet_help",
            PACKET_MIN,
            PACKET_MAX,
            PACKET_DEFAULT
        )));
    }
    out.push(Section::keyed(
        "mic",
        place,
        "ui.diag.mic_title",
        vec![switch(
            "dev-auto-mic-tick-poll",
            "ui.dev.auto_mic_tick_poll",
            None,
            |s| s.dev_overrides.auto_mic_tick_poll,
            |s, v| s.dev_overrides.auto_mic_tick_poll = v,
        )],
    ));
    out
}

/// Stream > Vendors: a card per vendor as the core lists them, headed by
/// its name
fn vendor_sections(snap: &Snapshot) -> Vec<Section> {
    snap.vendors
        .iter()
        .map(|v| {
            let mut rows = vec![Row::VendorMode(v.id.clone())];
            rows.extend(v.options.iter().map(|o| Row::VendorOption(v.id.clone(), o.clone())));
            Section {
                id: "vendor",
                place: Place::Stream(StreamPart::Vendors),
                title: Some(v.name.clone().into()),
                title_texts: vec![v.name.clone()],
                hint: None,
                rows,
            }
        })
        .collect()
}

/// The id of Logging's files section, which has actions at its heading
const LOG_FILES: &str = "log-files";

/// Logging: the files, the detail (the first packets' dump too) and marker
/// lines
fn logging_sections() -> Vec<Section> {
    vec![
        Section::keyed(
            LOG_FILES,
            Place::Logging,
            "ui.dev.log_files",
            vec![
                num(Num::KeepDays, "ui.dev.log_keep_days", Some("ui.dev.log_keep_days_hint")),
                num(Num::DayCap, "ui.dev.log_day_cap", Some("ui.dev.log_day_cap_hint")),
            ],
        ),
        Section::keyed(
            "log-detail",
            Place::Logging,
            "ui.dev.log_detail",
            vec![
                Row::LogAlways,
                switch(
                    "dev-log-health",
                    "ui.dev.log_health",
                    Some("ui.dev.log_health_hint"),
                    |s| s.dev_log.health_every_interval,
                    |s, v| s.dev_log.health_every_interval = v,
                ),
                switch(
                    "dev-capture-audio",
                    "ui.dev.capture_audio",
                    None,
                    |s| s.dev_log.capture_audio,
                    |s, v| s.dev_log.capture_audio = v,
                ),
                switch(
                    "dev-capture-private",
                    "ui.dev.capture_private",
                    None,
                    |s| s.dev_log.capture_private,
                    |s, v| s.dev_log.capture_private = v,
                ),
                // Kept with the codec's overrides, but a log's
                switch(
                    "dev-packet-dump",
                    "ui.dev.packet_dump",
                    Some("ui.dev.packet_dump_hint"),
                    |s| s.dev_overrides.packet_dump,
                    |s, v| s.dev_overrides.packet_dump = v,
                ),
            ],
        ),
        Section::keyed("log-mark", Place::Logging, "ui.dev.mark", vec![Row::Mark]),
    ]
}

/// Stream > LE Audio: the CIG's latency, RTN and packing, the jitter
/// buffer, where the retry without the microphone runs. Empty fields keep
/// what BlueCaster plans.
fn le_section() -> Section {
    Section::keyed(
        "le",
        Place::Stream(StreamPart::LeAudio),
        "ui.dev.le_section",
        vec![
            num(Num::LeLatencyCToP, "ui.dev.le_latency_c_to_p", None),
            num(Num::LeLatencyPToC, "ui.dev.le_latency_p_to_c", None),
            num(Num::LeRtnCToP, "ui.dev.le_rtn_c_to_p", None),
            num(Num::LeRtnPToC, "ui.dev.le_rtn_p_to_c", None),
            switch(
                "dev-le-interleaved",
                "ui.dev.le_interleaved",
                None,
                |s| s.dev_debug.le_interleaved,
                |s, v| s.dev_debug.le_interleaved = v,
            ),
            num(Num::LeBufferMargin, "ui.dev.le_buffer_margin", Some("ui.dev.le_buffer_margin_hint")),
            num(Num::LeSendLead, "ui.dev.le_send_lead", None),
            switch(
                "dev-le-buffer-trim",
                "ui.dev.le_buffer_trim",
                None,
                |s| s.dev_debug.le_buffer_trim,
                |s, v| s.dev_debug.le_buffer_trim = v,
            ),
            // On unless turned off: saved as le_realign_off
            switch(
                "dev-le-realign",
                "ui.dev.le_realign",
                None,
                |s| !s.dev_debug.le_realign_off,
                |s, v| s.dev_debug.le_realign_off = !v,
            ),
            Row::Switch(
                FeatureSwitch {
                    id: "lc3-fast-realign",
                    label: "ui.codecs.fast_realign",
                    hint: Some("ui.codecs.fast_realign_hint"),
                    get: |s| s.le_fast_realign,
                    set: |s, v| s.le_fast_realign = v,
                },
                |s| s.dev_debug.le_realign_off,
            ),
            switch(
                "dev-le-mic-retry",
                "ui.dev.le_mic_retry_same_link",
                None,
                |s| s.dev_debug.le_mic_retry_same_link,
                |s, v| s.dev_debug.le_mic_retry_same_link = v,
            ),
        ],
    )
}

/// Adapters: the firmware, the radio and which devices count as adapters,
/// then MediaTek's experiments
fn adapter_sections() -> Vec<Section> {
    vec![
        Section::keyed(
            "bluetooth",
            Place::Adapter,
            "ui.dev.group_bluetooth",
            adapter_switches().into_iter().map(|f| Row::Switch(f, enabled)).collect(),
        ),
        Section::keyed(
            "mtk",
            Place::Adapter,
            "ui.dev.mtk_section",
            vec![
                switch(
                    "dev-mtk-iso-bulk",
                    "ui.dev.mtk_iso_bulk",
                    None,
                    |s| s.dev_debug.mtk_iso_bulk,
                    |s, v| s.dev_debug.mtk_iso_bulk = v,
                ),
                // No padding over the bulk endpoint
                Row::Num(Num::MtkPad, "ui.dev.mtk_iso_pad", None, |s| s.dev_debug.mtk_iso_bulk),
                num(Num::MtkCommand, "ui.dev.mtk_command", Some("ui.dev.mtk_command_hint")),
                // Only with a command to send
                Row::Switch(
                    FeatureSwitch {
                        id: "dev-mtk-command-before-reset",
                        label: "ui.dev.mtk_command_before_reset",
                        hint: None,
                        get: |s| s.dev_debug.mtk_command_before_reset,
                        set: |s, v| s.dev_debug.mtk_command_before_reset = v,
                    },
                    |s| s.dev_debug.mtk_command.is_empty(),
                ),
                num(Num::MtkRegister, "ui.dev.mtk_register", Some("ui.dev.mtk_register_hint")),
                num(Num::MtkQueue, "ui.dev.mtk_iso_queue", None),
            ],
        ),
    ]
}

/// Debug: services, the pairing keys, then the screens as if everything
/// were supported
fn debug_sections() -> Vec<Section> {
    vec![
        Section {
            id: "debug",
            place: Place::Debug,
            title: None,
            title_texts: Vec::new(),
            hint: None,
            rows: vec![Row::Switch(services_switch(), enabled)],
        },
        Section::keyed(
            "keys",
            Place::Debug,
            "ui.dev.keys_section",
            vec![
                Row::Switch(pairing_keys_switch(), enabled),
                switch(
                    "dev-le-keys-to-windows",
                    "ui.dev.le_keys_to_windows",
                    None,
                    |s| s.dev_debug.le_keys_to_windows,
                    |s, v| s.dev_debug.le_keys_to_windows = v,
                ),
                Row::KeysCompare,
            ],
        ),
        Section::keyed("ui", Place::Debug, "ui.dev.ui_section", vec![Row::AssumeSupported]),
    ]
}

/// Tools: the switches that offer each tool, a card without a heading
/// there, under its own in the search's results
fn tool_section() -> Section {
    Section {
        id: "tools",
        place: Place::Tools,
        title: Some(t("ui.dev.tools_choose").into()),
        title_texts: search_texts("ui.dev.tools_choose").into(),
        hint: None,
        rows: tool_switches().into_iter().map(|f| Row::Switch(f, enabled)).collect(),
    }
}

impl Render for Developer {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(snap) = self.core.read(cx).snap().cloned() else { return div().into_any_element() };
        // A tool turned off while it was shown: the first one
        self.sync_tool(window, cx);
        if self.tools_page {
            return ui::page("tools", t("ui.dev.tools")).child(self.tools_tab(&snap, cx)).into_any_element();
        }
        let search = div().max_w(px(360.)).child(
            Input::new(&self.search)
                .prefix(icon(IconName::Search).text_color(cx.palette().text_3))
                .cleanable(true)
                .aria_label(t("ui.dev.search")),
        );
        let page = ui::page("developer", t("ui.nav.developer")).child(search);
        // While searching: the lines of every tab that match, without the tabs
        let words = self.search_words(cx);
        if !words.is_empty() {
            return page.child(self.results(&words, &snap, cx)).into_any_element();
        }
        let tabs = [Tab::Features, Tab::Stream, Tab::Adapter, Tab::Logging, Tab::Debug];
        let icons = [IconName::Settings, IconName::Pulse, IconName::Bluetooth, IconName::Record, IconName::Layer];
        let tabs = tabs.into_iter().zip(icons).map(|(tab, i)| Choice::new(tab, tab_name(tab)).icon(i)).collect();
        let panel: AnyElement = match self.tab {
            Tab::Features => self.features_tab(&snap, cx).into_any_element(),
            Tab::Stream => self.stream_tab(&snap, cx).into_any_element(),
            Tab::Adapter => self.adapter_tab(&snap, cx).into_any_element(),
            Tab::Tools => self.tools_tab(&snap, cx).into_any_element(),
            Tab::Logging => self.logging_tab(&snap, cx).into_any_element(),
            Tab::Debug => self.debug_tab(&snap, cx).into_any_element(),
        };
        page.child(ui::tab_bar(
            "developer-tabs",
            &self.tab,
            tabs,
            cx.listener(|this, tab: &Tab, window, cx| this.select_tab(*tab, window, cx)),
        ))
        .child(panel)
        .into_any_element()
    }
}

#[cfg(test)]
mod interaction_tests;

/// Tools > Choose tools > Peripherals: on after the confirmation of
/// keyboards and mice; off at once, through the question of keyboards and
/// mice while they are on (they go off with it)
fn peripherals_switch(on: bool, window: &mut Window, cx: &mut App) {
    let off = || app::save_settings(|s| s.dev_features.peripherals = false, cx);
    if on {
        open_peripherals_dialog(window, cx);
    } else if ui_model::view::hid::hid_on(app::core(cx).read(cx).snap().map(|s| &s.settings)) {
        hid_off_dialog_then(|cx| app::save_settings(|s| s.dev_features.peripherals = false, cx), window, cx);
    } else {
        off();
    }
}

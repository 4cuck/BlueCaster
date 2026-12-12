//! Codecs (issue #86, it replaced Profiles): each saved audio device with
//! its codec cards, the codecs it offered when it last connected in green
//! and the others in red (hidden unless asked for), each with its settings
//! behind "...", and a dot beside the device's name that is green while it
//! streams. The cards are dragged into the device's own order (its
//! profile's codec_order, issue #86 round 8; with Alt+arrow keys too while
//! Auto-select is off), highest sound quality first unless changed; Auto
//! takes the first card the device offers. "Auto-select the codec with the
//! highest quality" is one setting for every device (settings.auto_codec,
//! on by default; each device had its own before): on, the cards show what
//! Auto picks, and a click on one, or on its "...", offers to turn
//! Auto-select off; off, choosing a card is choosing that device's codec (a
//! device with none chosen yet, its profile's codec "auto", goes on with
//! Auto's pick). A card the device does not offer is chosen like any other
//! (issue #86: without Auto-select the choice is the user's): the core asks
//! for it anyway (the profile's codec_forced) and the stream stops with an
//! error if the device refuses it. A codec chosen while the device offered
//! it and no longer offered (earbuds switched codecs) falls back to the
//! first card it offers in that order (ui_model::codecs effective_codec, as
//! the core), shown chosen. A codec it may offer only once chosen
//! (Device.codecs_on_request) stays a card of its own, chosen also while
//! another one streams instead (issue #30). The codec chosen stays in the
//! device's profile while Auto-select is on. The device is named without
//! its address (shown on Audio Devices).
//! Choosing changes the device's profile (made when first needed; the core
//! keeps one per device and starts a stream in use again with it). What
//! belongs to the device rather than the codec (capture source, volume sync,
//! packet size) is on Audio Devices. An LE Audio entry (experimental) has LC3
//! only: its cards LC3 (the default) and LC3 LL (the profile's
//! le_low_latency, issue #86). aptX Adaptive's low latency mode is a card of
//! its own, aptX Adaptive LL (ui_model::codecs APTXAD_LL: aptX Adaptive with
//! quality "ll" in the profile; Auto never takes it). The LE Audio and call
//! codec cards' "..." shows the fields of an A2DP codec's, read only.
//! The microphone's codec (issue #86): a classic device's call codec cards
//! sit beside the music ones while its microphone is used (headset mode not
//! Off, or the call link open; always with developer mode's "Show
//! unsupported features"). A device saved on both sides has one list: the
//! LE Audio cards among the classic ones, the side in use showing its codec
//! chosen. A codec's settings can hide its card (DeviceModes.codecs_off):
//! Home's list leaves it out, and so does this page while only the supported
//! codecs show. Under
//! Auto-select they show what the link took (a call codec card clicked
//! offers to turn Auto-select off); off, a call codec card is chosen (the
//! profile's voice_codec: the best the link may use, the next lower one the
//! headphones list otherwise). The choice stays in the profile while
//! Auto-select is on. The
//! microphone stays mono. The call codec cards say which the headphones
//! list (CVSD always) while the unsupported ones show. While the call link
//! opens again with another codec (A2DP in between) or the LE Audio stream
//! is set up again for another rate, the microphone's cards stay, waiting.
//! A codec's "..." applies each change at once (issue #86): the codec in use
//! is saved, which starts the stream again but for the bitpools, which the
//! encoder takes as the slider moves; another codec's settings are only kept
//! for when it is chosen.
//! A codec chosen while a stream runs starts it again: the cards (and Home's
//! Codec card) then wait until it streams again before the next choice
//! (issue #86: quick switches left no sound or crackling; a fixed 3 s was
//! slow on a quick device and too short on a slow one). With the unsupported
//! codecs hidden, the cards shown need no "Supported" tag (issue #86).
//!
//! The rules are ui_model::view::codecs; the cards and the codec dialog are
//! ui/codec_cards.rs.

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, DragMoveEvent, Entity, FocusHandle, FontWeight, Global,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Render, Role, ScrollAnchor, ScrollHandle,
    SharedString, StatefulInteractiveElement as _, Styled as _, Subscription, Task, WeakEntity, Window, div, px,
};
use ipc::{AudioDevice, MediaEq, Method, Profile, StreamState};
use ui_model::codecs::{
    CARD_ORDER, CodecChoice, DevMode, auto_keeps_codec_settings, caps_for_settings, card_of, card_order, codec_spec,
    sbc_caps_for_settings,
};
use ui_model::i18n::t;
use ui_model::le_presets;
use ui_model::profile::{
    AudioEntry, EntryByKey, capture_device, codecs_entries, followed_name, known_codec_caps, normalize_profile,
};
use ui_model::sbc::known_sbc_caps;
use ui_model::t;
use ui_model::view::codecs::{
    FixedCard, MicView, REOPEN_WAIT_MS, SAVE_DELAY_MS, SETTLE_MAX_MS, SETTLE_MIN_MS, call_cards, calls_shown,
    chosen_profile, device_cards, fixed_values, forced_for, hidden_by_user, le_cards, le_side_chosen, mic_view,
    moved_by, only_bitpools, order_keys, placed, shown_in_default_order, shown_profile, values_of,
};
use ui_model::view::stream::{entry_state, state_label};

// What Home and the flyout take from here
#[allow(unused_imports)]
pub use ui_model::view::codecs::{codec_shown, picked_codec, restarting, streaming_codec};

use crate::app;
use crate::core::Core;
use crate::theme::{self, ActivePalette as _};
use crate::ui::codec_cards::{
    Act, CardActions, CardSpec, CardState, DraggedCodec, MoveAct, SettingsInput, card_min_w, codec_card, hide_toggle,
    open_codec_settings, value_box,
};
use crate::ui::codec_dev::{self, SettingsTab};
use crate::ui::device_picker::tag;
use crate::ui::dialog::{self, Question};
use crate::ui::mic_processing::{
    MicProcessingBypass, MicProcessingSave, MicProcessingSource, mic_processing_row_bypass,
};
use crate::ui::stream::{dot, state_colors};
use crate::ui::{self, BannerKind, ButtonKind, IconName, icon};
use ui_model::view::codecs::side_moved;
use ui_model::view::developer::codec_overridden;

// ---- saving a device's profile ----------------------------------------------------

/// Saves the device's profile as `edit` changes it (the profile is made
/// when the device has none yet); its name follows the codec while it is
/// "<device> | <codec>". The profile's name once saved, None if that failed.
pub fn save_entry(entry: &AudioEntry, edit: impl FnOnce(&mut Profile), cx: &App) -> Task<Option<String>> {
    let Some(snap) = app::core(cx).read(cx).snap() else { return Task::ready(None) };
    let cur = entry.profile.clone();
    let mut next = cur.clone().unwrap_or_else(|| ui_model::profile::device_base(&entry.device, &snap.profiles));
    edit(&mut next);
    let cur_name = cur.as_ref().map(|c| c.name.clone());
    let taken: Vec<&str> =
        snap.profiles.iter().map(|p| p.name.as_str()).filter(|n| Some(*n) != cur_name.as_deref()).collect();
    let codec = if entry.le_audio { String::new() } else { t(codec_spec(card_of(&next.codec, &next.quality)).label) };
    next.name = followed_name(&next, &codec, &taken);
    if cur.as_ref() == Some(&next) {
        return Task::ready(Some(next.name));
    }
    let saved = normalize_profile(&next);
    let name = saved.name.clone();
    let task = app::run(
        app::request::<serde_json::Value>(
            Method::ProfileSave { profile: Box::new(saved), original_name: cur_name },
            cx,
        ),
        cx,
    );
    cx.spawn(async move |_: &mut AsyncApp| task.await.map(|_| name))
}

/// Saves a device's headset mode, microphone output, default input, the
/// microphone's processing (Audio Devices) or mute (Home's and the flyout's
/// chip). The core opens or closes the microphone link (Auto: as apps record
/// from the output); the processing applies in place. True once saved.
pub fn save_headset_mic(entry: &AudioEntry, patch: impl FnOnce(&mut Profile), cx: &App) -> Task<bool> {
    let task = save_entry(entry, patch, cx);
    cx.spawn(async move |_: &mut AsyncApp| task.await.is_some())
}

/// Saves the microphone's codec chosen for a device: the call codec of a
/// classic one, the microphone's rate (Hz, 0 = Auto) of an LE Audio one.
/// The core takes it in place or sets the stream up again. True once saved.
pub fn save_mic_codec(entry: &AudioEntry, patch: impl FnOnce(&mut Profile), cx: &App) -> Task<bool> {
    let task = save_entry(entry, patch, cx);
    cx.spawn(async move |_: &mut AsyncApp| task.await.is_some())
}

/// Saves a device's playback EQ (Audio Devices). A stream of it takes the
/// change in place. One for the device: its other side's saved profile
/// (classic or LE Audio) takes it too, so switching sides keeps the sound.
/// True once saved.
pub fn save_media_eq(entry: &AudioEntry, eq: MediaEq, cx: &App) -> Task<bool> {
    let other = app::core(cx)
        .read(cx)
        .snap()
        .and_then(|s| ui_model::profile::side_entry(s, entry, !entry.le_audio))
        .filter(|o| o.profile.as_ref().is_some_and(|p| p.media_eq != eq));
    if let Some(o) = other {
        let eq = eq.clone();
        save_entry(&o, move |p| p.media_eq = eq, cx).detach();
    }
    let task = save_entry(entry, move |p| p.media_eq = eq, cx);
    cx.spawn(async move |_: &mut AsyncApp| task.await.is_some())
}

/// Saves the device's profile with `codec` chosen (`values`: from its "..."
/// dialog; `order`: the device's codec order, when one is not saved yet;
/// `forced`: chosen though the device does not offer it, asked for anyway).
/// The profile's name once saved, None if that failed.
pub fn choose_codec(
    entry: &AudioEntry,
    codec: &str,
    values: Option<&CodecChoice>,
    order: Option<&[&'static str]>,
    forced: bool,
    cx: &App,
) -> Task<Option<String>> {
    let values = values.map(values_of);
    let le_audio = entry.le_audio;
    save_entry(entry, |p| *p = chosen_profile(p, le_audio, codec, values.as_ref(), order, forced), cx)
}

/// Saves the device's codec order (its cards' order)
pub fn save_codec_order(entry: &AudioEntry, order: &[&'static str], cx: &App) -> Task<Option<String>> {
    let keys = order_keys(order);
    save_entry(entry, move |p| p.codec_order = keys, cx)
}

// ---- waiting for a stream started again ---------------------------------------

/// For every device and across pages: one stream starts again at a time
pub struct Settle {
    pub settling: bool,
    timer: Option<Task<()>>,
}

struct SettleGlobal(Entity<Settle>);

impl Global for SettleGlobal {}

/// The codec cards' wait, to observe
pub fn settle_state(cx: &mut App) -> Entity<Settle> {
    if let Some(g) = cx.try_global::<SettleGlobal>() {
        return g.0.clone();
    }
    let state = cx.new(|_| Settle { settling: false, timer: None });
    cx.set_global(SettleGlobal(state.clone()));
    // Home's and the flyout's codec lists (functions, not views) wait too
    cx.observe(&state, |_, cx| cx.refresh_windows()).detach();
    state
}

/// The codec cards wait for the stream started again with a new codec
pub fn settling(cx: &App) -> bool {
    cx.try_global::<SettleGlobal>().is_some_and(|g| g.0.read(cx).settling)
}

/// The codec cards wait for the stream started again with a new codec: at
/// least SETTLE_MIN_MS and until the stream is no longer starting again,
/// never longer than SETTLE_MAX_MS
pub fn settle(cx: &mut App) {
    let state = settle_state(cx);
    state.update(cx, |s, cx| {
        let since = Instant::now();
        s.settling = true;
        s.timer = Some(cx.spawn(async move |this: WeakEntity<Settle>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor().timer(Duration::from_millis(200)).await;
                let waited = since.elapsed();
                let again = cx.update(|cx| app::try_core(cx).is_some_and(|c| restarting(c.read(cx).snap())));
                if (waited >= Duration::from_millis(SETTLE_MIN_MS) && !again)
                    || waited >= Duration::from_millis(SETTLE_MAX_MS)
                {
                    let _ = this.update(cx, |s, cx| {
                        s.settling = false;
                        cx.notify();
                    });
                    return;
                }
            }
        }));
        cx.notify();
    });
}

/// Resolves once the codec cards no longer wait
async fn until_settled(cx: &mut AsyncApp) {
    while cx.update(|cx| settling(cx)) {
        cx.background_executor().timer(Duration::from_millis(100)).await;
    }
}

// ---- Auto-select in the way -----------------------------------------------------

/// A card, or its "...", clicked under Auto-select (issue #86 round 8):
/// offers to turn it off, then `then` (the card chosen, or its "..." opened)
fn ask_auto_off(then: Act, window: &mut Window, cx: &mut App) {
    dialog::ask(
        Question::new(t("ui.codecs.auto_dialog_title")).confirm(t("ui.codecs.auto_dialog_disable")),
        |_, _| div().child(t("ui.codecs.auto_dialog_text")).into_any_element(),
        move |window, cx| {
            let saved = app::apply_settings(|s| s.auto_codec = false, cx);
            let then = then.clone();
            window
                .spawn(cx, async move |cx| {
                    if saved.await.is_some() {
                        let _ = cx.update(|window, cx| then(window, cx));
                    }
                })
                .detach();
        },
        window,
        cx,
    );
}

// ---- the screen -------------------------------------------------------------------

pub struct Codecs {
    core: Entity<Core>,
    /// By key: a device keeps its section (and an open dialog) across updates
    sections: Vec<(String, Entity<DeviceCodecs>)>,
    /// The PC's output devices with their formats (the headset microphone's
    /// output, Auto matching them in developer mode), again when the window
    /// comes back (changed in Windows meanwhile)
    audio_devices: Rc<Vec<AudioDevice>>,
    audio_key: String,
    /// The page's scrolling, and the card of the device in use (else the
    /// one used last), scrolled to once the page opens
    scroll: ScrollHandle,
    anchor: ScrollAnchor,
    scroll_pending: bool,
    drawn: bool,
    /// Device cards folded or unfolded by hand (their key); the others are
    /// unfolded for the device in use, else the one used last
    folded: HashMap<String, bool>,
}

/// The device the Codecs page opens at: the one streaming, else the one
/// used last (its address)
pub(crate) fn focus_address(snap: &ipc::Snapshot) -> Option<String> {
    ui_model::profile::side_in_use(snap).map(|(a, _)| a).or_else(|| {
        let name = snap.active_profile.as_deref()?;
        snap.profiles.iter().find(|p| p.name == name).map(|p| p.device_address.clone())
    })
}

impl Codecs {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Codecs {
        let core = app::core(cx);
        let audio_key = ui::audio_devices_key(core.read(cx).snap());
        cx.observe(&core, |this: &mut Self, core, cx| {
            let key = ui::audio_devices_key(core.read(cx).snap());
            if key != this.audio_key {
                this.audio_key = key;
                this.load_devices(cx);
            }
            this.sync(cx);
            cx.notify();
        })
        .detach();
        cx.observe_window_activation(window, |this, window, cx| {
            if window.is_window_active() {
                this.load_devices(cx);
            }
        })
        .detach();
        let scroll = ScrollHandle::new();
        let mut this = Codecs {
            core,
            sections: Vec::new(),
            audio_devices: Rc::new(Vec::new()),
            audio_key,
            anchor: ScrollAnchor::for_handle(scroll.clone()),
            scroll,
            scroll_pending: true,
            drawn: false,
            folded: HashMap::new(),
        };
        this.load_devices(cx);
        this.sync(cx);
        this
    }

    fn load_devices(&mut self, cx: &mut Context<Self>) {
        let task = app::request::<Vec<AudioDevice>>(Method::AudioDevices, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let Ok(list) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.audio_devices = Rc::new(list);
                for (_, s) in &this.sections {
                    let devices = this.audio_devices.clone();
                    s.update(cx, |s, cx| s.set_audio_devices(devices, cx));
                }
            });
        })
        .detach();
    }

    /// One section per saved device, kept by its key
    fn sync(&mut self, cx: &mut Context<Self>) {
        let Some(snap) = self.core.read(cx).snap() else { return };
        let entries = codecs_entries(snap);
        let keys: Vec<String> = entries.iter().map(|e| e.key.clone()).collect();
        if keys.iter().eq(self.sections.iter().map(|(k, _)| k)) {
            return;
        }
        let mut old = std::mem::take(&mut self.sections);
        for key in keys {
            let section = match old.iter().position(|(k, _)| *k == key) {
                Some(i) => old.swap_remove(i).1,
                None => {
                    let devices = self.audio_devices.clone();
                    let k = key.clone();
                    let codecs = cx.entity().downgrade();
                    cx.new(|cx| DeviceCodecs::new(k, devices, codecs, cx))
                }
            };
            self.sections.push((key, section));
        }
        // A device saved on both sides: its classic part draws the LE Audio
        // cards among its own
        let entry = |key: &str| entries.iter().find(|e| e.key == key);
        for i in 0..self.sections.len() {
            let (key, section) = &self.sections[i];
            let twin = self.sections.get(i + 1).and_then(|(k2, s2)| {
                let (a, b) = (entry(key)?, entry(k2)?);
                (!a.le_audio && b.le_audio && a.address == b.address).then(|| s2.clone())
            });
            section.update(cx, |s, cx| s.set_twin(twin, cx));
        }
    }

    fn set_hide(&mut self, hide: bool, cx: &mut Context<Self>) {
        crate::ui_state::set_hide_unsupported(hide);
        for (_, s) in &self.sections {
            s.update(cx, |_, cx| cx.notify());
        }
        cx.notify();
    }

    /// No saved device: a way to add one
    fn empty(cx: &App) -> Div {
        let p = cx.palette();
        ui::card(cx)
            .items_center()
            .py(theme::S8)
            .child(div().text_color(p.text_3).child(icon(IconName::Headphones).size(px(48.))))
            .child(div().text_color(p.text_2).child(t("ui.home.no_device")))
            .child(
                ui::button("add-device", t("ui.home.add_device"), ButtonKind::Strong)
                    .icon(icon(IconName::Add))
                    .on_click(|_, _, cx| app::add_device(cx)),
            )
    }
}

impl Render for Codecs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(auto) = self.core.read(cx).snap().map(|s| s.settings.auto_codec) else {
            return div().into_any_element();
        };
        let hide = hide();
        let options = ui::card(cx)
            .child(ui::first_row(ui::toggle(
                "auto-select",
                t("ui.codecs.auto_select"),
                None,
                auto,
                false,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.auto_codec = v, cx);
                },
                cx,
            )))
            .child(ui::toggle(
                "codecs-hide",
                t("ui.profile.codecs_hide"),
                None,
                hide,
                false,
                cx.listener(|this, v: &bool, _, cx| this.set_hide(*v, cx)),
                cx,
            ));
        let page = ui::page("codecs", t("ui.nav.codecs")).scroll(self.scroll.clone()).child(options);
        if self.sections.is_empty() {
            return page.child(Self::empty(cx)).into_any_element();
        }
        // A device saved on both sides: one card, its name once, the LE
        // Audio cards among the classic ones
        let Some(snap) = self.core.read(cx).snap().cloned() else { return page.into_any_element() };
        let entries = codecs_entries(&snap);
        let entry = |key: &str| entries.iter().find(|e| e.key == key);
        let open = focus_address(&snap);
        let is_open = |key: &str| open.as_ref().zip(entry(key)).is_some_and(|(f, e)| e.address.eq_ignore_ascii_case(f));
        let is_focus = |key: &str| self.scroll_pending && is_open(key);
        // Only the device in use (else the one used last) shows its codecs,
        // the first one's without either; one device alone never folds
        let mut addresses: Vec<String> = entries.iter().map(|e| e.address.to_ascii_uppercase()).collect();
        addresses.sort();
        addresses.dedup();
        let open_any = entries.iter().any(|e| is_open(&e.key));
        let first = self.sections.first().map(|(k, _)| k.clone());
        self.folded.retain(|k, _| entries.iter().any(|e| e.key == *k));
        let folded_of = |key: &str| {
            (addresses.len() > 1).then(|| {
                *self.folded.get(key).unwrap_or(&if open_any { !is_open(key) } else { first.as_deref() != Some(key) })
            })
        };
        let weak = cx.entity().downgrade();
        // The item the page scrolls to (none for the first: the page's top
        // shows it)
        let mut focus_at = None;
        let mut items: Vec<AnyElement> = Vec::new();
        let mut i = 0;
        while i < self.sections.len() {
            let (key, section) = &self.sections[i];
            if focus_at.is_none() && is_focus(key) {
                focus_at = Some(items.len());
            }
            let pair = self.sections.get(i + 1).and_then(|(k2, _)| {
                let (a, b) = (entry(key)?, entry(k2)?);
                (!a.le_audio && b.le_audio && a.address == b.address).then_some((a, b))
            });
            match pair {
                Some((a, b)) => {
                    let state = [entry_state(&snap, a), entry_state(&snap, b)]
                        .into_iter()
                        .find(|s| *s != StreamState::Idle && *s != StreamState::Error)
                        .unwrap_or(StreamState::Idle);
                    let folded = folded_of(key);
                    let fold = folded.map(|f| fold_button(weak.clone(), key, &a.name, f));
                    let folded = folded == Some(true);
                    let head = device_head(
                        key,
                        &a.name,
                        &device_macs(&[a, b]),
                        state,
                        DeviceHeadEnds { fold, extra: dual_head(&snap, a), folded },
                        cx,
                    );
                    items.push(
                        ui::card(cx)
                            .min_w_0()
                            .child(head)
                            .when(!folded, |d| d.child(section.clone()))
                            .into_any_element(),
                    );
                    i += 2;
                }
                None => {
                    let folded = folded_of(key);
                    section.update(cx, |s, cx| {
                        if s.fold != folded {
                            s.fold = folded;
                            cx.notify();
                        }
                    });
                    items.push(section.clone().into_any_element());
                    i += 1;
                }
            }
        }
        if self.scroll_pending {
            match focus_at.filter(|&at| at > 0) {
                Some(at) => {
                    let item = std::mem::replace(&mut items[at], div().into_any_element());
                    items[at] = div()
                        .id("codecs-focus")
                        .min_w_0()
                        .anchor_scroll(Some(self.anchor.clone()))
                        .child(item)
                        .into_any_element();
                    if self.drawn {
                        self.scroll_pending = false;
                        self.anchor.scroll_to(window, cx);
                    } else {
                        cx.on_next_frame(window, |_, _, cx| cx.notify());
                    }
                }
                None => self.scroll_pending = false,
            }
        }
        self.drawn = true;
        page.children(items).into_any_element()
    }
}

/// The header of a device saved on both sides: how it connects, Classic,
/// LE Audio or both (the side it connects in first is the first card's,
/// on the grid; the other one is the fallback)
fn dual_head(snap: &ipc::Snapshot, e: &AudioEntry) -> Option<AnyElement> {
    if !ui_model::profile::dual_mode_on(&snap.settings) {
        return None;
    }
    let modes = ui_model::profile::device_modes(&snap.settings, &e.address);
    let current = match (modes.classic_off, modes.le_off) {
        (false, true) => "classic",
        (true, false) => "le",
        _ => "both",
    };
    let choices = ["classic", "le", "both"]
        .into_iter()
        .map(|m| ui::Choice::new(m, t(&format!("ui.adapter.le_mode_{m}"))))
        .collect();
    let address = e.address.clone();
    Some(
        ui::segmented(
            SharedString::from(format!("device-mode-{}", e.address)),
            &current,
            choices,
            move |m: &&'static str, _, cx| {
                let (m, address) = (*m, address.clone());
                app::save_settings(
                    move |s| {
                        let d = s.device_modes.entry(address.clone()).or_default();
                        d.classic_off = m == "le";
                        d.le_off = m == "classic";
                    },
                    cx,
                );
            },
        )
        .into_any_element(),
    )
}

/// The addresses of a device's entries (both sides, the other earbuds of
/// its set), once each
fn device_macs(entries: &[&AudioEntry]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for e in entries {
        for a in std::iter::once(&e.address).chain(e.device.set_addresses.iter()) {
            let a = a.to_uppercase();
            if !a.is_empty() && !out.contains(&a) {
                out.push(a);
            }
        }
    }
    out
}

/// A call codec's dialog: its own microphone adjustments and playback EQ
/// while the microphone runs with it; switched off (the default), the
/// device's apply, shown greyed out
fn call_section(weak: WeakEntity<DeviceCodecs>, card: &'static str, e: &AudioEntry, shown: &Profile, cx: &App) -> Div {
    type Edit = Box<dyn FnOnce(&mut Profile)>;
    type Save = Rc<dyn Fn(Edit, &mut App) -> Task<bool>>;
    let save: Save = {
        let weak = weak.clone();
        Rc::new(move |edit: Edit, cx: &mut App| {
            let Some(e) = weak.upgrade().and_then(|t| t.read(cx).current.clone()) else { return Task::ready(false) };
            save_headset_mic(&e, edit, cx)
        })
    };
    let own_mic = shown.call_mic_processing.get(card).copied();
    let own_eq = shown.call_media_eq.get(card).cloned();
    let address = e.address.clone();
    let s = save.clone();
    let mic_toggle = ui::toggle(
        "call-mic-own",
        t("ui.codecs.call_own_mic"),
        None,
        own_mic.is_some(),
        false,
        move |on: &bool, _, cx| {
            let on = *on;
            s(
                Box::new(move |p: &mut Profile| {
                    // Own adjustments are on (no second switch to turn)
                    if on {
                        p.call_mic_processing
                            .insert(card.to_owned(), ipc::MicProcessing { enabled: true, ..p.mic_processing });
                    } else {
                        p.call_mic_processing.remove(card);
                    }
                }),
                cx,
            )
            .detach();
        },
        cx,
    );
    let w = weak.clone();
    let source: MicProcessingSource = Rc::new(move |cx: &App| {
        let e = w.upgrade()?.read(cx).current.clone()?;
        let p = shown_profile(app::core(cx).read(cx).snap()?, &e);
        Some((p.call_mic_processing.get(card).copied().unwrap_or(p.mic_processing), false))
    });
    let s = save.clone();
    let on_change: MicProcessingSave = Rc::new(move |v: ipc::MicProcessing, cx: &mut App| {
        s(
            Box::new(move |p: &mut Profile| {
                p.call_mic_processing.insert(card.to_owned(), v);
            }),
            cx,
        )
    });
    // Bypass: the microphone without them for now, while it runs with
    // this codec; back as saved when switched off or the dialog closes
    let w = weak.clone();
    let bypass: MicProcessingBypass = Rc::new(move |on: bool, cx: &mut App| {
        let Some(e) = w.upgrade().and_then(|t| t.read(cx).current.clone()) else { return };
        let Some(snap) = app::core(cx).read(cx).snap() else { return };
        let p = shown_profile(snap, &e);
        let here = snap.stream.voice.as_ref().is_some_and(|v| le_presets::call_card(&p, v) == card);
        if on && !here {
            return;
        }
        let processing = on.then_some(ipc::MicProcessing { enabled: false, ..p.mic_processing });
        app::request::<serde_json::Value>(Method::MicProcessingPreview { name: p.name, processing }, cx).detach();
    });
    let mic_row = mic_processing_row_bypass(
        "call-mic-processing",
        &own_mic.unwrap_or(shown.mic_processing),
        own_mic.is_none(),
        source,
        on_change,
        bypass,
        cx,
    );
    let s = save;
    let eq_toggle = ui::toggle(
        "call-eq-own",
        t("ui.codecs.call_own_eq"),
        None,
        own_eq.is_some(),
        false,
        move |on: &bool, _, cx| {
            let on = *on;
            // Turned on, the device's equalizers are on again too
            if on {
                crate::ui::media_eq::set_eq_off(&address, false, cx);
            }
            s(
                Box::new(move |p: &mut Profile| {
                    // An own EQ is on, from the device's points (or the
                    // default ones)
                    if on {
                        p.call_media_eq.insert(card.to_owned(), ui_model::view::media_eq::toggled(&p.media_eq, true));
                    } else {
                        p.call_media_eq.remove(card);
                    }
                }),
                cx,
            )
            .detach();
        },
        cx,
    );
    let eq_on = own_eq.as_ref().unwrap_or(&shown.media_eq).enabled;
    let key = e.key.clone();
    let eq_row = ui::nav_line(
        "call-eq",
        t("eq.title"),
        t(if eq_on { "ui.state_on" } else { "ui.state_off" }),
        own_eq.is_none(),
        move |_, window, cx| crate::ui::media_eq::open_call_editor(key.clone(), card, window, cx),
        cx,
    );
    div()
        .flex()
        .flex_col()
        .gap(theme::S2)
        .pt(theme::S3)
        .border_t_1()
        .border_color(cx.palette().border)
        .child(div().font_weight(FontWeight::SEMIBOLD).child(t("ui.codecs.call_own")))
        .child(ui::hint(t("ui.codecs.call_own_hint"), cx))
        .child(mic_toggle)
        .child(div().mx(-theme::S2).child(mic_row))
        .child(eq_toggle)
        .child(div().mx(-theme::S2).child(eq_row))
}

/// The device's name and address in a card's header: what is beside them
/// goes to the next line when less is left
const HEAD_NAME_MIN: f32 = 260.;

/// What a [`device_head`] has besides the device: its fold button first,
/// `extra` on the right; `folded`: the line is all of its card
struct DeviceHeadEnds {
    fold: Option<AnyElement>,
    extra: Option<AnyElement>,
    folded: bool,
}

/// The button that folds a device's card to its line, or unfolds it
fn fold_button(codecs: WeakEntity<Codecs>, key: &str, name: &str, folded: bool) -> AnyElement {
    let key = key.to_owned();
    ui::icon_button(
        SharedString::from(format!("fold-{key}")),
        if folded { IconName::ChevronRight } else { IconName::ChevronDown },
        format!("{}: {name}", t(if folded { "ui.adapter.expand" } else { "ui.adapter.collapse" })),
    )
    .on_click(move |_, _, cx| {
        let _ = codecs.update(cx, |this, cx| {
            this.folded.insert(key.clone(), !folded);
            cx.notify();
        });
    })
    .into_any_element()
}

/// A device's line above its codecs: the dot of its activity, its name and
/// its addresses
fn device_head(key: &str, name: &str, macs: &[String], state: StreamState, ends: DeviceHeadEnds, cx: &App) -> Div {
    let DeviceHeadEnds { fold, extra, folded } = ends;
    let p = *cx.palette();
    // Which device is in use (issue #86 round 8), as the sidebar's dot;
    // never red here, it looked like recording (issue #86)
    let state = if state == StreamState::Error { StreamState::Idle } else { state };
    let name = if name.is_empty() { t("device.name_unknown") } else { name.to_owned() };
    div()
        .flex()
        // A narrow window: the summary, the EQ and "Connect first with" go
        // under the name instead of over it
        .flex_wrap()
        .items_center()
        .gap(theme::S3)
        // A line between the device and its codecs
        .when(!folded, |d| d.pb(theme::S3).border_b_1().border_color(p.border))
        .children(fold.map(|f| div().flex_none().child(f)))
        .child(
            div()
                .id(SharedString::from(format!("dot-{key}")))
                .role(Role::Image)
                .aria_label(state_label(state))
                .tooltip(crate::ui::stream::tip(state_label(state)))
                .child(dot(state_colors(state, &p).0).size(px(10.))),
        )
        .child(div().flex_none().text_color(p.text_2).child(icon(IconName::Headphones).size(px(24.))))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .gap_x(theme::S2)
                .flex_1()
                // As wide as a name and its address need before what is
                // beside it wraps
                .min_w(px(HEAD_NAME_MIN))
                // A long name ends in "…" instead of running over the EQ
                .child(
                    div().min_w_0().truncate().text_size(theme::FS_LARGE).font_weight(FontWeight::SEMIBOLD).child(name),
                )
                .when(!macs.is_empty(), |d| {
                    d.child(div().text_color(p.text_2).child(format!("({})", macs.join(", "))))
                }),
        )
        .children(extra)
}

// ---- one device -------------------------------------------------------------------

type Job = Box<dyn FnOnce(&mut App) -> Task<Option<String>>>;
/// A fixed card's choice or click, by its id
type CardAct = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

/// Both modes: the LE Audio cards drawn among the classic ones can be
/// dragged and moved with Alt+arrow keys, which the classic part (`owner`)
/// takes as the side put first
#[derive(Clone)]
struct LeDrag {
    owner: WeakEntity<DeviceCodecs>,
    /// The classic part's key, which a dragged card carries
    device: String,
    width: Pixels,
    dragging: Option<&'static str>,
}

/// The microphone's link opening again with a codec chosen: the call codec
/// shown chosen meanwhile, the LE microphone's rate
#[derive(Debug, Clone, PartialEq)]
struct Reopening {
    to: String,
    rate: u32,
}

/// One device: its activity, name and tags, then its codec cards
pub struct DeviceCodecs {
    core: Entity<Core>,
    key: String,
    entry: EntryByKey,
    /// The entry as last seen
    current: Option<AudioEntry>,
    audio_devices: Rc<Vec<AudioDevice>>,
    busy: bool,
    // The device's saves one after the other: a card chosen right after one
    // was moved starts from the profile with the new order
    queue: VecDeque<(Job, tokio::sync::oneshot::Sender<Option<String>>)>,
    saving: bool,
    // ---- a "..." dialog's changes (issue #86: applied at once) ----
    pending: Option<CodecChoice>,
    save_timer: Option<Task<()>>,
    // ---- the microphone's codec ----
    reopening: Option<Reopening>,
    reopen_timer: Option<Task<()>>,
    went_down: bool,
    last_auto: Option<bool>,
    // ---- the device's order (issue #86 round 8) ----
    /// The device's order while it is being dragged (None: the saved one)
    drag_order: Option<Vec<&'static str>>,
    last_order: Vec<String>,
    /// Not `busy`: the card moved with the keyboard keeps the focus
    ordering: bool,
    dragging: Option<&'static str>,
    /// Both modes: LE Audio's cards put first (true) or last by a drag or
    /// Alt+arrow, until the settings say so
    side_first: Option<bool>,
    focus: HashMap<&'static str, FocusHandle>,
    /// The grid's width, for its columns (`.codec-grid`: auto-fill)
    grid_width: Rc<Cell<f32>>,
    /// A card's smallest width in the language shown (card_min_w), as of the
    /// last draw
    card_min_w: f32,
    /// While the classic row is drawn: grids as wide as their cards
    fixed_grid: bool,
    /// A device saved on both sides, this its classic part: the LE Audio
    /// part, whose cards it draws among its own
    twin: Option<Entity<DeviceCodecs>>,
    _twin_changed: Option<Subscription>,
    /// Folded to its line (Some(true)), unfolded, or not foldable (None);
    /// Codecs decides and keeps what was chosen by hand
    fold: Option<bool>,
    codecs: WeakEntity<Codecs>,
}

impl DeviceCodecs {
    fn new(
        key: String,
        audio_devices: Rc<Vec<AudioDevice>>,
        codecs: WeakEntity<Codecs>,
        cx: &mut Context<Self>,
    ) -> DeviceCodecs {
        let core = app::core(cx);
        cx.observe(&core, |this: &mut Self, _, cx| {
            this.on_core(cx);
            cx.notify();
        })
        .detach();
        let settle = settle_state(cx);
        cx.observe(&settle, |_, _, cx| cx.notify()).detach();
        let mut this = DeviceCodecs {
            core,
            entry: EntryByKey::new(key.clone()),
            key,
            current: None,
            audio_devices,
            busy: false,
            queue: VecDeque::new(),
            saving: false,
            pending: None,
            save_timer: None,
            reopening: None,
            reopen_timer: None,
            went_down: false,
            last_auto: None,
            drag_order: None,
            last_order: Vec::new(),
            ordering: false,
            dragging: None,
            side_first: None,
            focus: HashMap::new(),
            grid_width: Rc::new(Cell::new(0.)),
            card_min_w: 152.,
            fixed_grid: false,
            twin: None,
            _twin_changed: None,
            fold: None,
            codecs,
        };
        this.on_core(cx);
        this
    }

    /// The LE Audio part of the device whose cards it draws (None: none)
    fn set_twin(&mut self, twin: Option<Entity<DeviceCodecs>>, cx: &mut Context<Self>) {
        if self.twin.as_ref().map(|t| t.entity_id()) == twin.as_ref().map(|t| t.entity_id()) {
            return;
        }
        self._twin_changed = twin.as_ref().map(|t| cx.observe(t, |_, _, cx| cx.notify()));
        self.twin = twin;
        cx.notify();
    }

    fn set_audio_devices(&mut self, devices: Rc<Vec<AudioDevice>>, cx: &mut Context<Self>) {
        self.audio_devices = devices;
        cx.notify();
    }

    /// What follows the core: the entry, a saved order replacing the one
    /// dragged, the microphone's link opening again, Auto-select switched
    fn on_core(&mut self, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.entry.get(&codecs_entries(snap)).cloned() else { return };
        let shown = shown_profile(snap, &e);
        // A saved order replaces the one dragged
        if shown.codec_order != self.last_order {
            self.last_order = shown.codec_order.clone();
            self.drag_order = None;
        }
        let mic = mic_view(snap, &e);
        if self.reopening.is_some() {
            // A classic stream stays while its call link opens again: gone, it stopped
            if !e.le_audio && !mic.ours {
                self.end_reopen();
            } else if !mic.up(e.le_audio) {
                self.went_down = true;
            } else if self.went_down {
                self.end_reopen();
            }
        }
        // Auto-select switched while the microphone runs with a codec chosen:
        // it opens again (Auto's or the one chosen, as the core)
        let auto = snap.settings.auto_codec;
        if self.last_auto.is_some_and(|a| a != auto) {
            let chosen = !e.le_audio && !shown.voice_codec.is_empty();
            if mic.up(e.le_audio) && chosen {
                self.await_reopen(mic.call_codec.clone().unwrap_or_default(), mic.le_mic_rate.unwrap_or(0), cx);
            }
        }
        self.last_auto = Some(auto);
        self.current = Some(e);
    }

    fn locked(&self, cx: &App) -> bool {
        self.busy || settling(cx) || self.reopening.is_some()
    }

    /// Runs `job` once the device's earlier saves are done
    fn queued(&mut self, job: Job, cx: &mut Context<Self>) -> Task<Option<String>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.queue.push_back((job, tx));
        self.pump(cx);
        cx.background_executor().spawn(async move { rx.await.ok().flatten() })
    }

    fn pump(&mut self, cx: &mut Context<Self>) {
        if self.saving {
            return;
        }
        let Some((job, tx)) = self.queue.pop_front() else { return };
        self.saving = true;
        let task = job(cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let _ = tx.send(task.await);
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.pump(cx);
            });
        })
        .detach();
    }

    /// The entry as it is when a queued save runs
    fn fresh(key: &str, fallback: &AudioEntry, cx: &App) -> AudioEntry {
        app::core(cx)
            .read(cx)
            .snap()
            .and_then(|s| codecs_entries(s).into_iter().find(|e| e.key == key))
            .unwrap_or_else(|| fallback.clone())
    }

    /// Chooses a card (`values`: from its "..." dialog; `live`: only the
    /// bitpools changed, which the encoder takes without starting again)
    fn choose(&mut self, id: &'static str, values: Option<CodecChoice>, live: bool, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        let auto = snap.settings.auto_codec;
        let shown = shown_profile(snap, &e);
        let order = self.order(snap, &e);
        let picked = picked_codec(snap, &e, auto, &order);
        let forced = forced_for(snap, &e, &shown, picked.as_deref(), id);
        // The device's stream starts again with the codec: give it time first
        let state = entry_state(snap, &e);
        let running = state != StreamState::Idle && state != StreamState::Error;
        // An order moved but not back from the core yet goes with it
        let drag = if auto { None } else { self.drag_order.clone() };
        let key = self.key.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            // A "..." dialog's change while the cards wait: applied after (the
            // cards themselves are disabled meanwhile)
            until_settled(cx).await;
            let Ok(task) = this.update(cx, |this, cx| {
                this.busy = true;
                cx.notify();
                this.queued(
                    Box::new(move |cx: &mut App| {
                        let e = Self::fresh(&key, &e, cx);
                        choose_codec(&e, id, values.as_ref(), drag.as_deref(), forced, cx)
                    }),
                    cx,
                )
            }) else {
                return;
            };
            let saved = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
                if saved.is_some() && running && !live {
                    settle(cx);
                }
            });
        })
        .detach();
    }

    /// Its cards' order, which Auto follows under Auto-select too
    fn order(&self, snap: &ipc::Snapshot, e: &AudioEntry) -> Vec<&'static str> {
        self.drag_order.clone().unwrap_or_else(|| card_order(&shown_profile(snap, e).codec_order))
    }

    // ---- a "..." dialog's changes ----

    fn apply(&mut self, values: CodecChoice, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        let p = shown_profile(snap, &e);
        let id = codec_spec(&values.codec).id;
        let mine = id == card_of(&p.codec, &p.quality);
        let order = self.order(snap, &e);
        let picked = picked_codec(snap, &e, snap.settings.auto_codec, &order);
        if mine || picked.as_deref() == Some(id) {
            let live = mine && only_bitpools(&p, &values);
            self.choose(id, Some(values), live, cx);
        } else {
            let key = self.key.clone();
            let kept = values_of(&values);
            self.queued(
                Box::new(move |cx: &mut App| {
                    let e = Self::fresh(&key, &e, cx);
                    save_entry(
                        &e,
                        move |p| {
                            p.codec_settings.insert(id.to_owned(), kept);
                        },
                        cx,
                    )
                }),
                cx,
            )
            .detach();
        }
    }

    fn on_settings_change(&mut self, values: CodecChoice, cx: &mut Context<Self>) {
        self.pending = Some(values);
        self.save_timer = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(SAVE_DELAY_MS)).await;
            let _ = this.update(cx, |this, cx| this.save_now(cx));
        }));
    }

    fn save_now(&mut self, cx: &mut Context<Self>) {
        self.save_timer = None;
        if let Some(values) = self.pending.take() {
            self.apply(values, cx);
        }
    }

    /// What a codec's dialog goes by
    fn settings_input(&self, cx: &App) -> Option<SettingsInput> {
        let snap = self.core.read(cx).snap()?;
        let e = self.current.as_ref()?;
        let p = shown_profile(snap, e);
        let s = &snap.settings;
        // The format Windows plays its source in (one app: the default
        // output, as the core reads it)
        let d = if p.capture_mode == "app" {
            self.audio_devices.iter().find(|x| x.is_default)
        } else {
            capture_device(&p.capture_mode, &p.audio_device_id, &self.audio_devices)
        };
        let source_format = d.and_then(|d| Some((d.mix_rate?, u32::from(d.mix_bits?))));
        let dev = DevMode::from(s);
        Some(SettingsInput {
            caps: caps_for_settings(known_codec_caps(&snap.devices, &e.address), dev),
            sbc_caps: sbc_caps_for_settings(known_sbc_caps(&snap.devices, &e.address), dev),
            developer: s.developer_mode,
            match_source: s.developer_mode && s.dev_overrides.match_source,
            source_format,
            device_name: e.name.clone(),
            address: e.address.clone(),
            warn_unlisted: !s.unlisted_options_warned,
            codecs_off: ui_model::profile::device_modes(s, &e.address).codecs_off,
            codecs: ui_model::profile::known_codecs(&snap.devices, &e.address).to_vec(),
            codecs_assumed: ui_model::profile::codecs_assumed(&snap.devices, &e.address).to_vec(),
            profile: p,
        })
    }

    fn open_settings(weak: WeakEntity<Self>, id: &'static str, window: &mut Window, cx: &mut App) {
        let w = weak.clone();
        let source = Rc::new(move |cx: &App| w.upgrade().and_then(|this| this.read(cx).settings_input(cx)));
        let w = weak.clone();
        let on_change = Rc::new(move |values: CodecChoice, cx: &mut App| {
            let _ = w.update(cx, |this, cx| this.on_settings_change(values, cx));
        });
        open_codec_settings(
            id,
            source,
            on_change,
            move |cx| {
                let _ = weak.update(cx, |this, cx| this.save_now(cx));
            },
            window,
            cx,
        );
    }

    // ---- the microphone's codec ----

    fn end_reopen(&mut self) {
        self.reopen_timer = None;
        self.reopening = None;
    }

    /// The microphone's codec chosen (or Auto-select switched) closes the
    /// call link and opens it again with A2DP in between, or sets the LE
    /// Audio stream up again: its cards stay until it is back (issue #86: the
    /// music cards flashed up meanwhile, the LE microphone's "..." closed)
    fn await_reopen(&mut self, to: String, rate: u32, cx: &mut Context<Self>) {
        self.went_down = false;
        self.reopening = Some(Reopening { to, rate });
        self.reopen_timer = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(REOPEN_WAIT_MS)).await;
            // Not closed soon: nothing to wait for (it kept what it had)
            let Ok(down) = this.update(cx, |this, _| this.went_down) else { return };
            if down {
                cx.background_executor().timer(Duration::from_millis(SETTLE_MAX_MS)).await;
            }
            let _ = this.update(cx, |this, cx| {
                this.reopening = None;
                cx.notify();
            });
        }));
        cx.notify();
    }

    /// The microphone's codec chosen (issue #86): the call link (or the LE
    /// stream) opens again with it
    fn save_mic(&mut self, voice_codec: Option<String>, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        let mic = mic_view(snap, &e);
        self.busy = true;
        if mic.up(e.le_audio) {
            self.await_reopen(voice_codec.clone().unwrap_or_default(), mic.le_mic_rate.unwrap_or(0), cx);
        }
        let key = self.key.clone();
        let task = self.queued(
            Box::new(move |cx: &mut App| {
                let e = Self::fresh(&key, &e, cx);
                let task = save_mic_codec(
                    &e,
                    move |p| {
                        if let Some(c) = voice_codec {
                            p.voice_codec = c;
                        }
                    },
                    cx,
                );
                cx.spawn(async move |_: &mut AsyncApp| task.await.then(String::new))
            }),
            cx,
        );
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                if !ok {
                    this.end_reopen();
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// LE Audio: the LC3 or LC3 LL card chosen
    fn save_le_card(&mut self, id: &'static str, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        if e.profile.is_some() && le_presets::card_of(&shown_profile(snap, &e)) == id {
            return;
        }
        self.save_le(move |p, _| le_presets::choose_card(p, id), cx);
    }

    fn save_le(&mut self, edit: impl Fn(&mut Profile, &ipc::Device) + 'static, cx: &mut Context<Self>) {
        let Some(e) = self.current.clone() else { return };
        self.busy = true;
        let key = self.key.clone();
        let task = self.queued(
            Box::new(move |cx: &mut App| {
                let e = Self::fresh(&key, &e, cx);
                let device = e.device.clone();
                save_entry(&e, move |p| edit(p, &device), cx)
            }),
            cx,
        );
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    // ---- the device's order (issue #86 round 8) ----

    fn save_order(&mut self, next: Vec<&'static str>, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        let ids: Vec<&'static str> =
            device_cards(snap, &e, hide(), snap.settings.auto_codec, self.drag_order.as_deref())
                .cards
                .iter()
                .map(|c| c.id)
                .collect();
        // The cards shown back in their default order: the default order, the
        // hidden ones too (issue #86: no Reset for an order that changes nothing)
        let next = if shown_in_default_order(&next, &ids) { CARD_ORDER.to_vec() } else { next };
        if next == card_order(&shown_profile(snap, &e).codec_order) {
            self.drag_order = None;
            cx.notify();
            return;
        }
        self.drag_order = Some(next.clone());
        self.ordering = true;
        let key = self.key.clone();
        let task = self.queued(
            Box::new(move |cx: &mut App| {
                let e = Self::fresh(&key, &e, cx);
                save_codec_order(&e, &next, cx)
            }),
            cx,
        );
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            let _ = this.update(cx, |this, cx| {
                this.ordering = false;
                if !ok {
                    this.drag_order = None;
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Alt+arrow keys: next to the card before or after it among those shown
    /// Both modes, LE Audio's cards among these: the first ones (the side
    /// the device connects with first). Not both modes: None.
    fn le_first(&self, snap: &ipc::Snapshot) -> Option<bool> {
        let e = self.current.as_ref()?;
        let modes = ui_model::profile::device_modes(&snap.settings, &e.address);
        let both = self.twin.is_some() && !modes.le_off && !modes.classic_off;
        both.then(|| self.side_first.unwrap_or_else(|| ui_model::profile::first_le(&modes)))
    }

    /// Alt+arrow keys: next to the card before or after it among those
    /// shown; past the end of its side (both modes), its side first or last
    fn move_by(&mut self, id: &'static str, by: i32, cx: &mut Context<Self>) {
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        let view = device_cards(snap, &e, hide(), snap.settings.auto_codec, self.drag_order.as_deref());
        let ids: Vec<&'static str> = view.cards.iter().map(|c| c.id).collect();
        let le_card = ui_model::view::home::LE_CHOICES.contains(&id);
        if !le_card && let Some((next, _)) = moved_by(&view.order, &ids, id, by) {
            self.save_order(next, cx);
            return;
        }
        // At the end of its side (LE Audio's two move as one)
        if let Some(le_first) = self.le_first(snap)
            && let Some(first) = side_moved(le_first, le_card, by)
        {
            self.save_side_first(first, cx);
        }
    }

    /// Both modes: LE Audio's cards first or last, which the device then
    /// connects with first or last (Settings.device_modes' default)
    fn save_side_first(&mut self, le_first: bool, cx: &mut Context<Self>) {
        let Some(e) = self.current.as_ref() else { return };
        let address = e.address.trim().to_uppercase();
        self.side_first = Some(le_first);
        app::save_settings(
            move |s| {
                s.device_modes.entry(address.clone()).or_default().default =
                    if le_first { "le" } else { "classic" }.to_owned();
            },
            cx,
        );
        cx.notify();
    }

    /// The card dragged is over `over`: it takes that place (hidden cards
    /// keep theirs)
    fn drag_over(&mut self, id: &'static str, over: &'static str, cx: &mut Context<Self>) {
        if self.dragging.is_none() {
            self.dragging = Some(id);
        }
        if over == id {
            return;
        }
        let core = self.core.clone();
        let Some(snap) = core.read(cx).snap() else { return };
        let Some(e) = self.current.clone() else { return };
        // Both modes: over a card of the other side, the dragged card's
        // side goes first (LE Audio's two move as one)
        let (from_le, over_le) =
            (ui_model::view::home::LE_CHOICES.contains(&id), ui_model::view::home::LE_CHOICES.contains(&over));
        if from_le || over_le {
            if from_le != over_le && self.le_first(snap).is_some() && self.side_first != Some(from_le) {
                self.side_first = Some(from_le);
                cx.notify();
            }
            return;
        }
        let order = self.order(snap, &e);
        self.drag_order = Some(placed(&order, id, over));
        cx.notify();
    }

    /// The card let go: the order is saved where it is
    fn end_drag(&mut self, cx: &mut Context<Self>) {
        self.dragging = None;
        // Both modes: the side put first, saved when it changed
        let first = self.core.read(cx).snap().and_then(|snap| {
            let e = self.current.as_ref()?;
            let saved = ui_model::profile::first_le(&ui_model::profile::device_modes(&snap.settings, &e.address));
            self.side_first.filter(|f| *f != saved)
        });
        match first {
            Some(f) => self.save_side_first(f, cx),
            None => self.side_first = None,
        }
        let Some(order) = self.drag_order.clone() else {
            cx.notify();
            return;
        };
        self.save_order(order, cx);
    }

    // ---- drawing ----

    fn head(&self, e: &AudioEntry, state: StreamState, cx: &App) -> Div {
        // No "Paired": that is the Audio Devices page's (issue #86); LE
        // Audio: that tag alone
        let tags = div()
            .flex()
            .gap(theme::S1)
            .when(e.device.audio && !e.le_audio, |d| d.child(tag(t("device.tag_audio"), cx)))
            .when(e.le_audio, |d| d.child(tag(t(ui_model::view::devices::le_tag(&e.device)), cx)));
        let fold = self.fold.map(|f| fold_button(self.codecs.clone(), &self.key, &e.name, f));
        let ends = DeviceHeadEnds { fold, extra: Some(tags.into_any_element()), folded: self.fold == Some(true) };
        device_head(&self.key, &e.name, &device_macs(&[e]), state, ends, cx)
    }

    /// The grid of cards, its columns as wide as `.codec-grid` makes them
    fn grid(&self, cells: Vec<AnyElement>, cx: &mut Context<Self>) -> Div {
        // The classic row (music beside the calls): as many columns as cards,
        // the width measured on the row
        if self.fixed_grid {
            let n = cells.len().clamp(1, usize::from(self.cols()));
            return div().grid().grid_cols(n as u16).gap(theme::S2).w(self.cards_width(n)).children(cells);
        }
        div()
            .relative()
            .w_full()
            .child(ui::measure_width(self.grid_width.clone(), cx.entity_id()))
            .child(div().grid().grid_cols(self.cols()).gap(theme::S2).children(cells))
    }

    /// Columns of cards the measured width takes
    fn cols(&self) -> u16 {
        let w = self.grid_width.get();
        if w > 0. { (((w + 8.) / (self.card_min_w + 8.)).floor() as u16).max(1) } else { 3 }
    }

    /// `n` cards side by side with their gaps
    fn cards_width(&self, n: usize) -> Pixels {
        let n = n.max(1) as f32;
        px(f32::from(self.cell_width()) * n + 8. * (n - 1.))
    }

    /// Measures the width the cards have (`grid_width`)
    fn measure(&self, cx: &mut Context<Self>) -> impl IntoElement {
        ui::measure_width(self.grid_width.clone(), cx.entity_id())
    }

    fn cell_width(&self) -> Pixels {
        let w = self.grid_width.get();
        let gap = 8.;
        let cols = if w > 0. { ((w + gap) / (self.card_min_w + gap)).floor().max(1.) } else { 3. };
        px(if w > 0. { (w - gap * (cols - 1.)) / cols } else { self.card_min_w })
    }

    /// The music codec cards with their order hint and Reset
    fn music(&mut self, snap: &ipc::Snapshot, e: &AudioEntry, window: &Window, cx: &mut Context<Self>) -> Div {
        let auto = snap.settings.auto_codec;
        let hide = hide();
        let view = device_cards(snap, e, hide, auto, self.drag_order.as_deref());
        let locked = self.locked(cx);
        let weak = cx.entity().downgrade();
        let keeps_settings = auto_keeps_codec_settings(DevMode::from(&snap.settings));
        let width = self.cell_width();
        // With the LE Audio cards beside them: the side in use shows its
        // codec chosen
        let le_chosen = self.twin.is_some() && le_side_chosen(snap, &e.address);
        // A side put first that the settings now say: no longer held
        if self.dragging.is_none()
            && self.side_first.is_some()
            && self.side_first
                == Some(ui_model::profile::first_le(&ui_model::profile::device_modes(&snap.settings, &e.address)))
        {
            self.side_first = None;
        }
        let le_first = self.le_first(snap);
        let mut cells = Vec::new();
        for c in &view.cards {
            let id = c.id;
            let spec = CardSpec { id, name: t(c.label).into(), bars: c.bars };
            let focus = self.focus.entry(id).or_insert_with(|| cx.focus_handle()).clone();
            let state = CardState {
                selected: c.selected && !le_chosen,
                disabled: locked,
                read_only: auto,
                support: c.support,
                orderable: true,
                dragging: self.dragging == Some(id),
                focused: !locked && !auto && focus.is_focused(window),
                hidden: c.hidden,
                overridden: codec_overridden(id, &snap.settings),
            };
            let (w1, w2, w3, w4) = (weak.clone(), weak.clone(), weak.clone(), weak.clone());
            let actions = CardActions {
                on_pick: Rc::new(move |_, cx| {
                    let _ = w1.update(cx, |this, cx| this.pick(id, cx));
                }),
                on_read_only: Rc::new(move |settings, window, cx| {
                    // Developer mode: the codec's settings apply under Auto-select
                    if settings && keeps_settings {
                        Self::open_settings(w2.clone(), id, window, cx);
                        return;
                    }
                    let w = w2.clone();
                    ask_auto_off(
                        Rc::new(move |window, cx| {
                            if settings {
                                Self::open_settings(w.clone(), id, window, cx);
                            } else {
                                let _ = w.update(cx, |this, cx| this.pick(id, cx));
                            }
                        }),
                        window,
                        cx,
                    );
                }),
                on_settings: Rc::new(move |window, cx| Self::open_settings(w3.clone(), id, window, cx)),
                on_move: Some(Rc::new(move |by, _, cx| {
                    let _ = w4.update(cx, |this, cx| this.move_by(id, by, cx));
                })),
            };
            // The keys need a card that takes the focus (not under Auto-select)
            let description = (!auto).then(|| SharedString::from(t("ui.codecs.order_keys")));
            let cell_id: SharedString = format!("codec-{}-{id}", self.key).into();
            let mut cell = codec_card(cell_id, &spec, state, actions, Some(&focus), description, cx);
            let over = weak.clone();
            let device = self.key.clone();
            cell = cell.on_drag_move(move |ev: &DragMoveEvent<DraggedCodec>, _, cx| {
                if !ev.bounds.contains(&ev.event.position) {
                    return;
                }
                let dragged = ev.drag(cx);
                if dragged.device != device {
                    return;
                }
                let from = dragged.id;
                let _ = over.update(cx, |this, cx| this.drag_over(from, id, cx));
            });
            // The card dragged is lifted and follows the pointer; the others
            // take their new places as it passes (a click without moving
            // still chooses)
            if !locked {
                let state = CardState { focused: false, ..state };
                let dragged = DraggedCodec { device: self.key.clone(), id, spec: spec.clone(), state, width };
                let start = weak.clone();
                cell = cell.on_drag(dragged, move |d, _, _, cx| {
                    let id = d.id;
                    let _ = start.update(cx, |this, cx| {
                        this.dragging = Some(id);
                        cx.notify();
                    });
                    let d = d.clone();
                    cx.new(|_| d)
                });
            }
            cells.push(cell.into_any_element());
        }
        // The LE Audio part's cards after the classic ones, or before them
        // when the device connects with LE Audio first (both modes, both
        // sides used: they can be dragged there)
        let mut le_banner = None;
        // A side the device does not use (its Classic / LE Audio / Both
        // choice): its cards are not shown
        let modes = ui_model::profile::device_modes(&snap.settings, &e.address);
        if self.twin.is_some() && modes.classic_off {
            cells.clear();
        }
        if let Some(twin) = self.twin.clone().filter(|_| !modes.le_off) {
            let drag = le_first.map(|_| LeDrag {
                owner: weak.clone(),
                device: self.key.clone(),
                width,
                dragging: self.dragging,
            });
            let (le, banner) = twin.update(cx, |le, cx| le.le_part(snap, drag, cx));
            if le_first == Some(true) {
                cells.splice(0..0, le);
            } else {
                cells.extend(le);
            }
            le_banner = banner;
        }
        let reset = view.reset;
        let busy = self.busy || self.ordering;
        div()
            .flex()
            .flex_col()
            .gap(theme::S3)
            .child(self.grid(cells, cx).on_drop(cx.listener(|this, d: &DraggedCodec, _, cx| {
                if d.device == this.key {
                    this.end_drag(cx);
                }
            })))
            // Visible hint for dragging (the cards' description has the keys
            // too); Reset beside it while the order is changed
            .when(view.cards.len() > 1, |d| {
                let hint = t("ui.codecs.order_hint");
                d.child(ui::inline().child(ui::hint(hint, cx)).when(reset, |d| {
                    d.child(
                        ui::button(
                            SharedString::from(format!("order-reset-{}", self.key)),
                            t("ui.codecs.order_reset"),
                            ButtonKind::Default,
                        )
                        .icon(icon(IconName::ArrowReset))
                        .disabled(busy)
                        .on_click(cx.listener(|this, _, _, cx| this.save_order(CARD_ORDER.to_vec(), cx))),
                    )
                }))
            })
            .when(view.unknown, |d| d.child(ui::hint(t("ui.profile.codecs_unknown"), cx)))
            .children(le_banner)
    }

    /// A classic card chosen; the LE Audio side in use (both modes): the
    /// device switches to classic with it, as on Home
    fn pick(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.twin.is_some() && self.switch_side(id, cx) {
            return;
        }
        self.choose(id, None, false, cx);
    }

    /// An LE Audio card chosen; the classic side in use (both modes): the
    /// device switches to LE Audio with it, as on Home
    fn pick_le(&mut self, id: &'static str, cx: &mut Context<Self>) {
        if self.switch_side(id, cx) {
            return;
        }
        self.save_le_card(id, cx);
    }

    /// Both modes: a card of the side not in use chosen, which the device
    /// then connects with (Home's list does the same). False: the card is
    /// this side's choice alone.
    fn switch_side(&self, id: &'static str, cx: &mut App) -> bool {
        let Some(snap) = self.core.read(cx).snap().cloned() else { return false };
        let Some(e) = self.current.as_ref() else { return false };
        if le_side_chosen(&snap, &e.address) == e.le_audio {
            return false;
        }
        // An adapter known to have no LE Audio connects the classic side
        // anyway: an LE Audio card keeps its choice for another adapter
        if e.le_audio && snap.adapter.le_audio == Some(false) {
            return false;
        }
        let Some(first) = ui_model::profile::audio_entries(&snap).into_iter().find(|x| x.address == e.address) else {
            return false;
        };
        let Some(dual) = ui_model::view::home::dual_picker(&snap, &first) else { return false };
        crate::screens::home::choose_dual(&first, &dual, id, cx);
        true
    }

    /// Cards that only show their codec (`FixedCards`): the call codecs and
    /// LE Audio's, their "..." read only; `picked` shown chosen; each card
    /// with its tag and whether the user hid it
    #[allow(clippy::too_many_arguments)]
    fn fixed_cells(
        &self,
        group: &str,
        cards: &[(FixedCard, Option<ui_model::codecs::CodecSupport>, bool)],
        picked: &str,
        read_only: bool,
        pick: Option<CardAct>,
        on_locked: Option<CardAct>,
        drag: Option<LeDrag>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let locked = self.locked(cx);
        let weak = cx.entity().downgrade();
        let settings = self.core.read(cx).snap().map(|s| s.settings.clone());
        cards
            .iter()
            .map(|(c, support, hidden)| {
                let card = *c;
                let spec = CardSpec { id: c.id, name: t(c.label).into(), bars: Some(c.bars) };
                let state = CardState {
                    selected: picked == c.id,
                    disabled: locked,
                    read_only: read_only || pick.is_none(),
                    support: *support,
                    hidden: *hidden,
                    overridden: settings.as_ref().is_some_and(|s| codec_overridden(c.id, s)),
                    orderable: drag.is_some(),
                    dragging: drag.as_ref().is_some_and(|d| d.dragging == Some(c.id)),
                    ..CardState::default()
                };
                let (pick, on_locked) = (pick.clone(), on_locked.clone());
                let (w1, w2) = (weak.clone(), weak.clone());
                let actions = CardActions {
                    on_pick: Rc::new(move |window, cx| {
                        if let Some(f) = &pick {
                            f(card.id, window, cx);
                        }
                    }),
                    on_read_only: Rc::new(move |settings, window, cx| {
                        if settings {
                            Self::open_fixed(w1.clone(), card, window, cx);
                        } else if let Some(f) = &on_locked {
                            f(card.id, window, cx);
                        }
                    }),
                    on_settings: Rc::new(move |window, cx| Self::open_fixed(w2.clone(), card, window, cx)),
                    on_move: drag.as_ref().map(|d| {
                        let owner = d.owner.clone();
                        let id = card.id;
                        Rc::new(move |by: i32, _: &mut Window, cx: &mut App| {
                            let _ = owner.update(cx, |this, cx| this.move_by(id, by, cx));
                        }) as MoveAct
                    }),
                };
                let cell = codec_card(
                    format!("fixed-{}-{group}-{}", self.key, c.id).into(),
                    &spec,
                    state,
                    actions,
                    None,
                    None,
                    cx,
                );
                let Some(d) = drag.clone().filter(|_| !locked) else { return cell.into_any_element() };
                // A classic card dragged over it puts the classic cards
                // first; it dragged puts LE Audio's first
                let over = d.owner.clone();
                let device = d.device.clone();
                let id = card.id;
                let lifted = DraggedCodec {
                    device: d.device.clone(),
                    id,
                    spec: spec.clone(),
                    state: CardState { focused: false, ..state },
                    width: d.width,
                };
                let start = d.owner.clone();
                cell.on_drag_move(move |ev: &DragMoveEvent<DraggedCodec>, _, cx| {
                    if !ev.bounds.contains(&ev.event.position) {
                        return;
                    }
                    let dragged = ev.drag(cx);
                    if dragged.device != device {
                        return;
                    }
                    let from = dragged.id;
                    let _ = over.update(cx, |this, cx| this.drag_over(from, id, cx));
                })
                .on_drag(lifted, move |d, _, _, cx| {
                    let id = d.id;
                    let _ = start.update(cx, |this, cx| {
                        this.dragging = Some(id);
                        cx.notify();
                    });
                    let d = d.clone();
                    cx.new(|_| d)
                })
                .into_any_element()
            })
            .collect()
    }

    /// The card a fixed group shows chosen
    fn fixed_picked(&self, snap: &ipc::Snapshot, e: &AudioEntry) -> String {
        let shown = shown_profile(snap, e);
        if e.le_audio {
            return le_presets::card_of(&shown).to_owned();
        }
        let mic = mic_view(snap, e);
        mic.call_codec.or_else(|| self.reopening.as_ref().map(|r| r.to.clone())).unwrap_or_default()
    }

    /// A read-only card's "...": as an A2DP codec's settings, read only, with
    /// the same descriptions (issue #86); in developer mode LE Audio's have
    /// a tab with their presets taken as they are
    fn open_fixed(weak: WeakEntity<Self>, card: FixedCard, window: &mut Window, cx: &mut App) {
        let title = t!("ui.profile.codec_settings", t(card.label));
        let tab = Rc::new(Cell::new(SettingsTab::default()));
        dialog::ask(
            Question::new(title).cancel(t("modal.close")),
            move |_, cx| {
                let Some(this) = weak.upgrade() else { return div().into_any_element() };
                let this = this.read(cx);
                let Some(snap) = this.core.read(cx).snap() else { return div().into_any_element() };
                let Some(e) = this.current.as_ref() else { return div().into_any_element() };
                let chosen = tab.clone();
                let tabs = codec_dev::tabs(
                    card.id,
                    tab.get(),
                    &snap.settings,
                    move |t, window, _| {
                        chosen.set(t);
                        window.refresh();
                    },
                    cx,
                );
                if tab.get() == SettingsTab::Developer && tabs.is_some() {
                    return div()
                        .flex()
                        .flex_col()
                        .gap(theme::S3)
                        .children(tabs)
                        .child(codec_dev::panel(card.id, &snap.settings, None, Some(e), cx))
                        .into_any_element();
                }
                let picked = this.fixed_picked(snap, e);
                // LE Audio's rate and bit rate are the stream's, while it plays
                let st = &snap.stream;
                let info = st.info.as_ref().filter(|_| {
                    st.state == StreamState::Streaming && st.profile == e.profile.as_ref().map(|p| p.name.clone())
                });
                let (rate, kbps) = fixed_values(&card, &picked, info);
                let shown = shown_profile(snap, e);
                let mono = !e.le_audio;
                // LE Audio's cards can be hidden as the music codecs' can;
                // first in the dialog, as there, away from the microphone's
                // settings
                let hide = (e.le_audio && !e.device.hearing_aid).then(|| {
                    let off = ui_model::profile::device_modes(&snap.settings, &e.address).codecs_off;
                    hide_toggle(&e.address, card.id, hidden_by_user(&off, card.id), cx)
                });
                // A call codec's (an LE card's too) own microphone
                // adjustments and EQ, on its card
                let call = (le_presets::CALL_CARDS.contains(&card.id) && !e.device.hearing_aid)
                    .then(|| call_section(weak.clone(), card.id, e, &shown, cx));
                let rate_control = value_box(rate, cx).into_any_element();
                // Under the tabs' own line: no second line above the first row
                let hide = hide.map(|h| if tabs.is_some() { ui::first_row(h) } else { h });
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S3)
                    .children(tabs)
                    .children(hide)
                    .when(e.le_audio && matches!(card.id, "lc3" | "lc3_ll"), |d| {
                        d.child(ui::toggle(
                            "lc3-fast-realign",
                            t("ui.codecs.fast_realign"),
                            Some(t("ui.codecs.fast_realign_hint").into()),
                            snap.settings.le_fast_realign,
                            snap.settings.developer_mode && snap.settings.dev_debug.le_realign_off,
                            |v, _, cx| {
                                let enabled = *v;
                                app::save_settings(move |s| s.le_fast_realign = enabled, cx);
                            },
                            cx,
                        ))
                    })
                    .when(!card.no_bit_rate, |d| {
                        d.child(ui::field(
                            t("connection.quality"),
                            Some(t("tooltip.quality").into()),
                            None,
                            value_box(kbps, cx),
                            cx,
                        ))
                    })
                    .child(ui::field(
                        t("connection.sample_rate"),
                        Some(t("tooltip.sample_rate").into()),
                        None,
                        rate_control,
                        cx,
                    ))
                    // LC3 and the call codecs carry 16-bit samples
                    .child(ui::field(
                        t("connection.bit_depth"),
                        Some(t("tooltip.bit_depth").into()),
                        None,
                        value_box(t("bitdepth.16"), cx),
                        cx,
                    ))
                    // The call link and the microphone are one channel
                    .when(mono, |d| {
                        d.child(ui::field(
                            t("ui.diag.cd_channel_mode"),
                            Some(t("tooltip.channel_mode").into()),
                            None,
                            value_box(t("ui.diag.cd_mode.mono"), cx),
                            cx,
                        ))
                    })
                    .when(cfg!(feature = "le-game-codec") && card.id == "game", |d| {
                        d.children(codec_dev::game_settings(&snap.settings, cx))
                    })
                    .children(call)
                    .into_any_element()
            },
            |_, _| {},
            window,
            cx,
        );
    }

    /// The LE Audio cards (a hearing aid's), or a classic device's call
    /// codecs; `chosen`: the card chosen is shown so (LE Audio beside the
    /// classic cards: while its side is the one in use)
    fn mic_cells(
        &mut self,
        snap: &ipc::Snapshot,
        e: &AudioEntry,
        chosen: bool,
        drag: Option<LeDrag>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let auto = snap.settings.auto_codec;
        let mic: MicView = mic_view(snap, e);
        let shown = shown_profile(snap, e);
        let weak = cx.entity().downgrade();
        let w = weak.clone();
        let hearing_aid = e.device.hearing_aid;
        let pick: CardAct = if hearing_aid {
            // G.722 is all a hearing aid takes
            Rc::new(|_, _, _| {})
        } else if e.le_audio {
            Rc::new(move |id, _, cx| {
                let _ = w.update(cx, |this, cx| this.pick_le(id, cx));
            })
        } else {
            Rc::new(move |id, _, cx| {
                let _ = w.update(cx, |this, cx| this.save_mic(Some(id.to_owned()), cx));
            })
        };
        let w = weak.clone();
        let on_locked: CardAct = Rc::new(move |id, window, cx| {
            let w = w.clone();
            ask_auto_off(
                Rc::new(move |_, cx| {
                    let _ = w.update(cx, |this, cx| this.save_mic(Some(id.to_owned()), cx));
                }),
                window,
                cx,
            );
        });
        // LE Audio: LC3 unless LC3 LL is chosen (issue #86)
        let picked = if hearing_aid {
            "g722".to_owned()
        } else if e.le_audio {
            le_presets::card_of(&shown).to_owned()
        } else {
            mic.call_codec.clone().or_else(|| self.reopening.as_ref().map(|r| r.to.clone())).unwrap_or_default()
        };
        let cards: Vec<(FixedCard, Option<ui_model::codecs::CodecSupport>, bool)> = if hearing_aid {
            ui_model::view::codecs::HEARING_AID_CARDS.iter().map(|c| (*c, None, false)).collect()
        } else if e.le_audio {
            let off = ui_model::profile::device_modes(&snap.settings, &e.address).codecs_off;
            le_cards(&snap.settings, &off, le_presets::card_of(&shown))
                .into_iter()
                .map(|(c, hidden)| (c, None, hidden))
                .collect()
        } else {
            call_cards(&mic.listed_calls, mic.call_codec.as_deref(), hide())
                .into_iter()
                .map(|(c, s)| (c, s, false))
                .collect()
        };
        let picked = if chosen { picked } else { String::new() };
        // LE Audio: LC3 or its low latency configuration, from the device's
        // next connection, under Auto-select too; the call codec only with
        // Auto-select off (issue #86)
        let read_only = !e.le_audio && auto;
        self.fixed_cells("main", &cards, &picked, read_only, Some(pick), Some(on_locked), drag, cx)
    }

    /// LE Audio without an adapter known to have it: why
    fn le_banner(snap: &ipc::Snapshot, e: &AudioEntry, cx: &App) -> Option<AnyElement> {
        let le_support = snap.adapter.le_audio;
        if !e.le_audio || le_support == Some(true) {
            return None;
        }
        let text = if le_support == Some(false) {
            t("ui.profile.le_audio_unsupported")
        } else {
            t("ui.profile.le_audio_unchecked")
        };
        Some(
            ui::banner(BannerKind::Warn, None, Some(div().child(text).into_any_element()), None, None, cx)
                .into_any_element(),
        )
    }

    /// The LE Audio part of a device saved on both sides, for its classic
    /// part to draw: its cards and the banner below them
    fn le_part(
        &mut self,
        snap: &ipc::Snapshot,
        drag: Option<LeDrag>,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, Option<AnyElement>) {
        let Some(e) = self.current.clone() else { return (Vec::new(), None) };
        let chosen = le_side_chosen(snap, &e.address);
        (self.mic_cells(snap, &e, chosen, drag, cx), Self::le_banner(snap, &e, cx))
    }

    /// An LE Audio device's (a hearing aid's) cards on their own, or a
    /// classic device's call codecs
    fn microphone(&mut self, snap: &ipc::Snapshot, e: &AudioEntry, cx: &mut Context<Self>) -> Div {
        let cells = self.mic_cells(snap, e, true, None, cx);
        div().flex().flex_col().gap(theme::S3).child(self.grid(cells, cx)).children(Self::le_banner(snap, e, cx))
    }
}

/// "Show only supported codecs", on unless turned off (kept across starts
/// in ui_state)
fn hide() -> bool {
    crate::ui_state::hide_unsupported()
}

impl Render for DeviceCodecs {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The card let go (anywhere): its order is saved
        if self.dragging.is_some() && !cx.has_active_drag() {
            self.end_drag(cx);
        }
        self.card_min_w = card_min_w(window);
        let Some(snap) = self.core.read(cx).snap().cloned() else { return div() };
        let snap = &snap;
        let Some(e) = self.current.clone() else { return div() };
        let state = entry_state(snap, &e);
        // A device saved on both sides: the device's card holds the classic
        // part (Codecs draws the name once above it), which draws the LE
        // Audio cards among its own
        let part = codecs_entries(snap).iter().any(|x| x.address == e.address && x.le_audio != e.le_audio);
        if !part && self.fold == Some(true) {
            return ui::card(cx).min_w_0().child(self.head(&e, state, cx));
        }
        // LE Audio (and a hearing aid): its cards, the microphone's settings
        // in LC3 manual's
        let body = if e.le_audio {
            self.microphone(snap, &e, cx)
        } else {
            // The music codecs (A2DP) on the left; while the microphone is
            // used, the call codecs (HFP) on the right, below them when the
            // row is too narrow
            let text_2 = cx.palette().text_2;
            let heading = move |key: &str| div().text_size(theme::FS_SMALL).text_color(text_2).child(t(key));
            let mic = mic_view(snap, &e);
            let show_all = snap.settings.developer_mode && self.core.read(cx).store.assume_supported();
            let calls_open = mic.call_codec.is_some() || self.reopening.is_some();
            let with_calls = calls_shown(&shown_profile(snap, &e).headset_mic, calls_open, show_all);
            self.fixed_grid = true;
            let music = self.music(snap, &e, window, cx);
            let calls = with_calls.then(|| self.microphone(snap, &e, cx));
            self.fixed_grid = false;
            let n_le = self.twin.as_ref().map_or(0, |t| {
                let off = ui_model::profile::device_modes(&snap.settings, &e.address).codecs_off;
                t.read(cx).current.as_ref().map_or(0, |_| le_cards(&snap.settings, &off, "").len())
            });
            let n_music =
                device_cards(snap, &e, hide(), snap.settings.auto_codec, self.drag_order.as_deref()).cards.len() + n_le;
            let n_calls = call_cards(&mic.listed_calls, mic.call_codec.as_deref(), hide()).len();
            let cols = usize::from(self.cols());
            // The music block takes the room the calls leave (its hints on one
            // line), at least its cards' width; the calls only theirs
            let block = |key: &str, n: usize, body: Div, grow: bool| {
                let w = self.cards_width(n.clamp(1, cols));
                div()
                    .flex()
                    .flex_col()
                    .gap(theme::S2)
                    .map(|d| if grow { d.flex_1().min_w(w) } else { d.flex_none().w(w) })
                    .when(with_calls, |d| d.child(heading(key)))
                    .child(body)
            };
            let measure = self.measure(cx);
            div().relative().w_full().child(measure).child(
                div()
                    .flex()
                    .flex_wrap()
                    .justify_between()
                    .gap(px(8.))
                    .child(block("ui.codecs.section_music", n_music, music, true))
                    .children(calls.map(|c| block("ui.codecs.section_calls", n_calls, c, false))),
            )
        };
        if part {
            return div().pt(theme::S3).child(body);
        }
        ui::card(cx).min_w_0().child(self.head(&e, state, cx)).child(body)
    }
}

#[cfg(test)]
mod interaction_tests;

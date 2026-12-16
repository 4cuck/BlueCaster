//! The receivers of an Auracast broadcast, on the Auracast screen and in
//! the tray flyout, one block each: its state on a line, and under it a
//! row of the same width for every receiver: a button per output it plays
//! that makes it say that output (Windows' voice, played on that BIS only;
//! a stereo receiver's two outputs share the place of one, by their short
//! names), its own volume (VCP: a slider as the stream's, kept per speaker
//! and set at each connection, auracast.set_receiver_volume) and Reconnect
//! (auracast.reconnect_receiver), and whether its buttons and ear detection
//! control the PC's player while the broadcast runs (off by default:
//! Developer > Debug's auracast_control_receivers names those that do).
//! Before the broadcast starts the receivers chosen show too, their volume
//! settable ahead.

use std::collections::HashMap;
use std::time::Duration;

use base64::Engine as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::{InteractiveElement as _, StatefulInteractiveElement as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Entity, FontWeight, IntoElement, ParentElement as _, Render, SharedString,
    Styled as _, Task, WeakEntity, Window, div, px,
};
use ipc::{AuracastReceiverStatus, Method};
use ui_model::i18n::t;
use ui_model::view::auracast::{channel_label, receiver_status_line, receiver_status_short, receiver_status_text};

use crate::app::{self, NoticeKind};
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, ButtonKind, IconName};

/// A receiver to show: chosen for the broadcast, and what it does while
/// one runs
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RxRow {
    pub address: String,
    pub name: String,
    /// The outputs it plays ("FL", "RR")
    pub channels: Vec<String>,
    /// While the broadcast runs: its state
    pub status: Option<AuracastReceiverStatus>,
    /// Its own volume (%): as it reports it, else as kept for it
    pub volume: Option<u8>,
}

impl RxRow {
    /// A receiver of the running broadcast; `kept`: its volume kept, when
    /// it reports none yet
    pub fn live(s: &AuracastReceiverStatus, kept: Option<u8>) -> RxRow {
        RxRow {
            address: s.address.clone(),
            name: s.name.clone(),
            channels: s.channels.clone(),
            status: Some(s.clone()),
            volume: s.volume.or(kept),
        }
    }
}

/// The widths of a row's parts: the outputs' buttons, the volume's number,
/// Reconnect
#[derive(Clone, Copy)]
struct Widths {
    outputs: f32,
    percent: f32,
    /// None: Reconnect as a small square button as mute and control (the
    /// narrow flyout), its battery level above it
    again: Option<f32>,
}

const WIDE: Widths = Widths { outputs: 156., percent: 44., again: Some(156.) };
const NARROW: Widths = Widths { outputs: 84., percent: 36., again: None };

/// The side of the flyout's small square buttons
const SQUARE: f32 = 26.;

/// A square button with its icon alone (no label: no side padding, the
/// icon fits); `on`: highlighted; `narrow`: the flyout's small one
fn square(id: String, glyph: IconName, on: bool, narrow: bool) -> Button {
    let b = Button::new(SharedString::from(id));
    let b = if on { b.primary() } else { b };
    if narrow { b.icon(ui::icon(glyph).xsmall()).with_size(px(SQUARE)) } else { b.icon(ui::icon(glyph)) }
}

/// The receivers' list (see the module)
pub struct ReceiverList {
    id: SharedString,
    narrow: bool,
    rows: Vec<RxRow>,
    live: bool,
    volumes: HashMap<String, Entity<RxVolume>>,
    /// The receivers let to control the player (the setting)
    allowed: Vec<String>,
    /// A set's earbuds each at its own volume (the setting); else together
    apart: bool,
}

impl ReceiverList {
    /// `id`: the ids' prefix, one per place; `narrow`: the flyout's widths
    pub fn new(id: &str, narrow: bool) -> ReceiverList {
        ReceiverList {
            id: id.to_owned().into(),
            narrow,
            rows: Vec::new(),
            live: false,
            volumes: HashMap::new(),
            allowed: Vec::new(),
            apart: false,
        }
    }

    /// What to show; `live`: the broadcast runs (the outputs speak,
    /// Reconnect works)
    pub fn set(&mut self, rows: Vec<RxRow>, live: bool, cx: &mut Context<Self>) {
        for r in &rows {
            let v = self
                .volumes
                .entry(r.address.clone())
                .or_insert_with(|| cx.new(|cx| RxVolume::new(r.address.clone(), cx)))
                .clone();
            v.update(cx, |v, cx| v.set_known(r.volume, cx));
        }
        self.volumes.retain(|a, _| rows.iter().any(|r| r.address == *a));
        // A set's earbuds: each moves the others, unless kept apart
        let head = |r: &RxRow| r.status.as_ref().and_then(|s| s.set_of.clone()).unwrap_or_else(|| r.address.clone());
        for r in &rows {
            let partners: Vec<(String, Entity<RxVolume>)> = if self.apart {
                Vec::new()
            } else {
                rows.iter()
                    .filter(|x| x.address != r.address && head(x).eq_ignore_ascii_case(&head(r)))
                    .filter_map(|x| self.volumes.get(&x.address).map(|v| (x.address.clone(), v.clone())))
                    .collect()
            };
            if let Some(v) = self.volumes.get(&r.address) {
                v.update(cx, |v, _| v.partners = partners);
            }
        }
        if self.rows != rows || self.live != live {
            self.rows = rows;
            self.live = live;
            cx.notify();
        }
    }

    /// A set's earbuds each at its own volume, as the setting has it
    pub fn set_apart(&mut self, apart: bool, cx: &mut Context<Self>) {
        if self.apart != apart {
            self.apart = apart;
            cx.notify();
        }
    }

    /// The receivers let to control the player, as the setting has them
    pub fn set_allowed(&mut self, allowed: &[String], cx: &mut Context<Self>) {
        if self.allowed != allowed {
            self.allowed = allowed.to_vec();
            cx.notify();
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl Render for ReceiverList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let w = if self.narrow { NARROW } else { WIDE };
        let (id, live) = (self.id.clone(), self.live);
        // The earbuds of a set (one receiver each) under the set's name
        let set_of = |r: &RxRow| r.status.as_ref().and_then(|s| s.set_of.clone());
        let in_set: Vec<bool> = (0..self.rows.len())
            .map(|ix| {
                set_of(&self.rows[ix]).is_some()
                    || self.rows.get(ix + 1).and_then(set_of).is_some_and(|a| a == self.rows[ix].address)
            })
            .collect();
        let rows = self.rows.iter().enumerate().map(|(ix, r)| {
            let member = in_set[ix];
            let heads = member && set_of(r).is_none();
            let phase = r.status.as_ref().map_or("", |s| s.phase.as_str());
            let bad = matches!(phase, "failed" | "not_found" | "no_bass" | "refused");
            // Not while it is being reached already
            let busy = matches!(phase, "waiting" | "looking" | "connecting");
            // The tray: its name (or side) and its state, no BIS
            let narrow = self.narrow;
            let text = match &r.status {
                // Its side, then its state
                Some(s) if member => {
                    let side: Vec<String> = s.channels.iter().map(|c| channel_label(c)).collect();
                    let state = if narrow { receiver_status_short(s) } else { receiver_status_line(s) };
                    format!("{}: {state}", side.join(", "))
                }
                Some(s) if narrow => {
                    let who = if s.name.is_empty() { s.address.clone() } else { s.name.clone() };
                    format!("{who}: {}", receiver_status_short(s))
                }
                Some(s) => receiver_status_text(s),
                None => {
                    let who = if r.name.is_empty() { r.address.clone() } else { r.name.clone() };
                    let outputs: Vec<String> = r.channels.iter().map(|c| channel_label(c)).collect();
                    format!("{who}: {}", outputs.join(", "))
                }
            };
            // A stereo receiver's two outputs in the place of one: short names
            let two = r.channels.len() > 1;
            let each = (w.outputs - 4. * (r.channels.len().max(1) - 1) as f32) / r.channels.len().max(1) as f32;
            let outputs = r.channels.iter().enumerate().map(|(n, ch)| {
                let label = if two { ch.clone() } else { channel_label(ch) };
                let (channel, spoken) = (ch.clone(), channel_label(ch));
                ui::button(SharedString::from(format!("{id}-say-{ix}-{n}")), label, ButtonKind::Default)
                    .when(narrow, |b| b.small().h(px(SQUARE)))
                    .w(px(each))
                    .disabled(!live)
                    .tooltip(format!("{}: {}", channel_label(ch), t("ui.dev.auracast_rx_say_hint")))
                    .on_click(move |_, _, cx| say(channel.clone(), spoken.clone(), cx))
            });
            let address = r.address.clone();
            let reconnect = move |_: &_, _: &mut Window, cx: &mut App| {
                let m = Method::AuracastReconnectReceiver { address: address.clone() };
                app::run(app::request::<bool>(m, cx), cx).detach();
            };
            let again = match w.again {
                Some(width) => ui::button(
                    SharedString::from(format!("{id}-again-{ix}")),
                    t("ui.dev.auracast_rx_again"),
                    ButtonKind::Default,
                )
                .w(px(width))
                .disabled(!live || busy)
                .tooltip(t("ui.dev.auracast_rx_again_hint"))
                .on_click(reconnect)
                .into_any_element(),
                None => square(format!("{id}-again-{ix}"), IconName::ArrowSync, false, true)
                    .disabled(!live || busy)
                    .accessibility_label(t("ui.dev.auracast_rx_again"))
                    .tooltip(t("ui.dev.auracast_rx_again_hint"))
                    .on_click(reconnect)
                    .into_any_element(),
            };
            // Its buttons and ear detection reach the player, or not
            let allowed = self.allowed.iter().any(|a| a.eq_ignore_ascii_case(&r.address));
            // An earbud's choice is its set's: both earbuds or neither
            let head = set_of(r).unwrap_or_else(|| r.address.clone());
            let set: Vec<String> = self
                .rows
                .iter()
                .filter(|x| x.address.eq_ignore_ascii_case(&head) || set_of(x).is_some_and(|s| s.eq_ignore_ascii_case(&head)))
                .map(|x| x.address.to_ascii_uppercase())
                .collect();
            let mute_set = set.clone();
            let control = square(format!("{id}-control-{ix}"), IconName::Play, allowed, narrow)
            .accessibility_label(t("ui.dev.auracast_rx_control"))
            .tooltip(t(if allowed { "ui.dev.auracast_rx_control_on" } else { "ui.dev.auracast_rx_control_off" }))
            .on_click(move |_, _, cx| {
                let set = set.clone();
                app::save_settings(
                    move |s| {
                        let list = &mut s.dev_debug.auracast_control_receivers;
                        list.retain(|a| !set.iter().any(|m| m.eq_ignore_ascii_case(a)));
                        if !allowed {
                            list.extend(set.iter().cloned());
                        }
                    },
                    cx,
                );
            });
            // Off its BIS or back on: its own mute button does the same
            let muted = r.status.as_ref().is_some_and(|s| s.muted);
            let mute = square(format!("{id}-mute-{ix}"), IconName::SpeakerMute, muted, narrow)
            .disabled(!live || r.status.is_none())
            .accessibility_label(t("ui.dev.auracast_rx_mute"))
            .tooltip(t(if muted { "ui.dev.auracast_rx_mute_on" } else { "ui.dev.auracast_rx_mute_off" }))
            .on_click(move |_, _, cx| {
                // An earbud's set together
                for address in &mute_set {
                    let m = Method::AuracastMuteReceiver { address: address.clone(), muted: !muted };
                    app::run(app::request::<bool>(m, cx), cx).detach();
                }
            });
            let volume = self.volumes.get(&r.address).cloned();
            let battery = r.status.as_ref().and_then(|s| s.battery).filter(|_| narrow);
            // Between a set's two volumes (over the second's number): its
            // earbuds' volumes together or apart
            let apart = self.apart;
            let together = set_of(r).is_some().then(|| {
                // What is right of the number: mute, control, Reconnect
                let right = match w.again {
                    Some(again) => 32. + 32. + again + 3. * 8.,
                    None => 3. * SQUARE + 3. * 6.,
                };
                div()
                    .absolute()
                    .top_0()
                    .bottom_0()
                    .right(px(right))
                    .w(px(w.percent))
                    .flex()
                    .items_center()
                    .justify_end()
                    .child(
                        div()
                            .id(SharedString::from(format!("{id}-together-{ix}")))
                            .tooltip(crate::ui::stream::tip(t("ui.dev.auracast_set_volume_together_hint")))
                            .child(Checkbox::new(SharedString::from(format!("{id}-together-box-{ix}"))).checked(!apart).on_change(
                                |v: &bool, _, cx| {
                                    let apart = !*v;
                                    app::save_settings(move |s| s.dev_debug.auracast_set_volume_apart = apart, cx);
                                },
                            )),
                    )
            });
            let head = heads.then(|| {
                let who = if r.name.is_empty() { r.address.clone() } else { r.name.clone() };
                div().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(who)
            });
            div()
                .flex()
                .flex_col()
                .gap(theme::S1)
                .children(head)
                .child(
                    div()
                        .relative()
                        .flex()
                        .items_center()
                        .gap(theme::S2)
                        .children(together)
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .when(member, |d| d.pl(theme::S3))
                                .when(bad, |d| d.text_color(p.bad_text))
                                .child(text),
                        )
                        // The tray: its battery level above Reconnect
                        .children(battery.map(|b| div().flex_none().text_color(p.text_2).child(format!("{b}%")))),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(if narrow { px(6.) } else { theme::S2 })
                        .child(div().flex_none().flex().gap(px(4.)).w(px(w.outputs)).children(outputs))
                        .child(
                            div().flex_1().min_w_0().children(volume.map(|v| RxVolumeView { v, percent: w.percent })),
                        )
                        .child(div().flex_none().child(mute))
                        .child(div().flex_none().child(control))
                        .child(div().flex_none().child(again)),
                )
        });
        div().flex().flex_col().gap(theme::S3).text_size(theme::FS_SMALL).children(rows)
    }
}

/// A receiver's own volume: a slider as the stream's, sent at most ten
/// times a second while dragged
struct RxVolume {
    address: String,
    slider: Entity<SliderState>,
    /// As it reports it, or as kept for it
    known: Option<u8>,
    /// The value under the pointer while dragging, so that an older one
    /// read back does not move the thumb
    held: Option<u8>,
    last_sent: Option<std::time::Instant>,
    pending: Option<Task<()>>,
    release: Option<Task<()>>,
    /// The other earbuds of its set, moved with it (the setting)
    partners: Vec<(String, Entity<RxVolume>)>,
}

impl RxVolume {
    fn new(address: String, cx: &mut Context<Self>) -> RxVolume {
        let slider = cx.new(|_| SliderState::new().min(0.).max(100.).step(1.));
        cx.subscribe(&slider, |this: &mut Self, _, ev: &SliderEvent, cx| match ev {
            SliderEvent::Change(v) => {
                let v = v.end().round().clamp(0., 100.) as u8;
                this.held = Some(v);
                this.release = None;
                this.send(v, cx);
            }
            SliderEvent::Release(v) => {
                this.send(v.end().round().clamp(0., 100.) as u8, cx);
                // The value read back takes over once it had time to come
                this.release = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                    cx.background_executor().timer(Duration::from_millis(1500)).await;
                    let _ = this.update(cx, |this, cx| {
                        this.held = None;
                        cx.notify();
                    });
                }));
            }
        })
        .detach();
        RxVolume {
            address,
            slider,
            known: None,
            held: None,
            last_sent: None,
            pending: None,
            release: None,
            partners: Vec::new(),
        }
    }

    fn set_known(&mut self, v: Option<u8>, cx: &mut Context<Self>) {
        if self.known != v {
            self.known = v;
            cx.notify();
        }
    }

    fn send(&mut self, pct: u8, cx: &mut Context<Self>) {
        self.pending = None;
        let go = move |this: &mut RxVolume, cx: &mut Context<Self>| {
            this.last_sent = Some(cx.background_executor().now());
            this.known = Some(pct);
            let m = Method::AuracastSetReceiverVolume { address: this.address.clone(), volume: pct };
            drop(app::request::<bool>(m, cx));
            // Its set's other earbuds with it
            for (address, v) in this.partners.clone() {
                v.update(cx, |v, cx| {
                    v.known = Some(pct);
                    cx.notify();
                });
                let m = Method::AuracastSetReceiverVolume { address, volume: pct };
                drop(app::request::<bool>(m, cx));
            }
        };
        let now = cx.background_executor().now();
        let since = self.last_sent.map_or(Duration::MAX, |t| now.saturating_duration_since(t));
        let Some(wait) = Duration::from_millis(100).checked_sub(since).filter(|w| !w.is_zero()) else {
            go(self, cx);
            return;
        };
        self.pending = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| go(this, cx));
        }));
    }
}

/// [`RxVolume`] in its row, with the number beside it
#[derive(IntoElement)]
struct RxVolumeView {
    v: Entity<RxVolume>,
    percent: f32,
}

impl gpui_kit::RenderOnce for RxVolumeView {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = *cx.palette();
        let (shown, slider) = {
            let v = self.v.read(cx);
            (v.held.or(v.known), v.slider.clone())
        };
        let at = f32::from(shown.unwrap_or(0));
        if self.v.read(cx).held.is_none() && (slider.read(cx).value().end() - at).abs() >= 0.5 {
            slider.update(cx, |s, cx| s.set_value(at, window, cx));
        }
        div()
            .flex()
            .items_center()
            .gap(theme::S2)
            .child(div().flex_1().min_w_0().child(Slider::new(&slider).accessibility_label(t("volume.label"))))
            .child(
                div()
                    .flex_none()
                    .w(px(self.percent))
                    .text_right()
                    .text_color(p.text)
                    .child(shown.map_or("–".to_owned(), |v| format!("{v}%"))),
            )
    }
}

/// The receiver of `channel` says `text`: spoken by Windows' voice of the
/// app's language, played once on that output in place of its audio
fn say(channel: String, text: String, cx: &mut App) {
    let lang = ui_model::i18n::lang().to_string();
    let spoken = cx.background_spawn(async move { win_sys::speech::speak(&text, &lang) });
    cx.spawn(async move |cx: &mut AsyncApp| match spoken.await {
        Ok(s) => {
            let bytes: Vec<u8> = s.samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            let pcm = base64::engine::general_purpose::STANDARD.encode(bytes);
            let m = Method::AuracastAnnounce { channel, rate: s.rate, pcm };
            cx.update(|cx| app::run(app::request::<bool>(m, cx), cx).detach());
        }
        Err(e) => {
            tracing::warn!("auracast: the channel was not spoken: {e}");
            cx.update(|cx| app::notify(t("ui.dev.auracast_rx_say_failed"), NoticeKind::Error, cx));
        }
    })
    .detach();
}

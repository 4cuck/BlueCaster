//! More headphones' TWS pair (OutputState.tws), in its block and in the tray
//! flyout: which device plays left and which right, a volume for each
//! (the stream's own: stream.set_volume; the second: outputs.volume, over
//! its AVRCP), Volume together, Swap and Mono (outputs.tws). The shift
//! between the two is the block's own ([`crate::ui::channel_shift`]).

use std::time::Duration;

use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Entity, FontWeight, IntoElement, ParentElement as _, Render,
    Styled as _, Task, WeakEntity, Window, div, px,
};
use ipc::{Method, OutputState, Snapshot};
use ui_model::i18n::t;
use ui_model::t;
use ui_model::view::multi;

use crate::app;
use crate::theme::{self, ActivePalette as _};
use crate::ui;

/// The pair, when there is one: its second
pub fn pair_output(snap: &Snapshot) -> Option<&OutputState> {
    snap.outputs.iter().find(|o| o.tws.is_some())
}

/// A device's name by its address (its classic entry first)
pub fn name_of(snap: &Snapshot, address: &str) -> String {
    snap.devices
        .iter()
        .filter(|d| d.address.eq_ignore_ascii_case(address) && !d.name.is_empty())
        .min_by_key(|d| d.le_audio)
        .map_or_else(|| address.to_owned(), |d| d.name.clone())
}

/// AVRCP 0..127 as percent and back
fn pct(v: u8) -> u8 {
    ((u32::from(v) * 100 + 63) / 127) as u8
}

fn avrcp(pct: u8) -> u8 {
    ((u32::from(pct.min(100)) * 127 + 50) / 100) as u8
}

/// One side's volume
#[derive(Debug, Clone, PartialEq, Eq)]
enum Side {
    /// The stream's own headphones
    Stream,
    /// The pair's second
    Added(String),
}

struct SideVolume {
    side: Side,
    slider: Entity<SliderState>,
    /// While dragged: the thumb's value, so an older one read back does not
    /// move it
    held: Option<u8>,
    last_sent: Option<std::time::Instant>,
    pending: Option<Task<()>>,
    release: Option<Task<()>>,
}

impl SideVolume {
    fn new(side: Side, cx: &mut Context<Self>) -> SideVolume {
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
        SideVolume { side, slider, held: None, last_sent: None, pending: None, release: None }
    }

    fn send(&mut self, pct: u8, cx: &mut Context<Self>) {
        self.pending = None;
        let method = match &self.side {
            Side::Stream => Method::StreamSetVolume { volume: avrcp(pct) },
            Side::Added(address) => Method::OutputsVolume { address: address.clone(), volume: avrcp(pct) },
        };
        let go = move |this: &mut SideVolume, cx: &mut Context<Self>| {
            this.last_sent = Some(cx.background_executor().now());
            drop(app::request::<serde_json::Value>(method.clone(), cx));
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

    /// The slider with its number; `known`: the device's volume (AVRCP),
    /// None: not settable (shown off)
    fn view(this: &Entity<Self>, known: Option<u8>, window: &mut Window, cx: &mut App) -> AnyElement {
        let p = *cx.palette();
        let (held, slider) = {
            let v = this.read(cx);
            (v.held, v.slider.clone())
        };
        let shown = held.or(known.map(pct));
        let at = f32::from(shown.unwrap_or(0));
        if held.is_none() && (slider.read(cx).value().end() - at).abs() >= 0.5 {
            slider.update(cx, |s, cx| s.set_value(at, window, cx));
        }
        div()
            .flex()
            .items_center()
            .gap(theme::S2)
            .flex_1()
            .min_w_0()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(Slider::new(&slider).disabled(known.is_none()).accessibility_label(t("volume.label"))),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(40.))
                    .text_right()
                    .text_color(p.text)
                    .child(shown.map_or("\u{2013}".to_owned(), |v| format!("{v}%"))),
            )
            .into_any_element()
    }
}

/// The pair's controls; `id` keeps the flyout's apart from the block's
pub struct TwsPairControls {
    id: &'static str,
    stream: Entity<SideVolume>,
    added: Option<(String, Entity<SideVolume>)>,
}

impl TwsPairControls {
    pub fn new(id: &'static str, cx: &mut Context<Self>) -> TwsPairControls {
        cx.observe(&app::core(cx), |_, _, cx| cx.notify()).detach();
        let stream = cx.new(|cx| SideVolume::new(Side::Stream, cx));
        TwsPairControls { id, stream, added: None }
    }
}

impl Render for TwsPairControls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let core = app::core(cx);
        let Some(snap) = core.read(cx).snap().cloned() else { return div().into_any_element() };
        let Some(o) = pair_output(&snap).cloned() else { return div().into_any_element() };
        let pair = o.tws.unwrap_or_default();
        if self.added.as_ref().is_none_or(|(a, _)| *a != o.address) {
            let side = Side::Added(o.address.clone());
            self.added = Some((o.address.clone(), cx.new(|cx| SideVolume::new(side, cx))));
        }
        let added = self.added.as_ref().map(|(_, e)| e.clone()).expect("set above");
        let stream_name = multi::stream_address(&snap).map(|a| name_of(&snap, &a));
        let stream_row = (
            stream_name.unwrap_or_else(|| t("ui.dev.multi_waiting")),
            SideVolume::view(&self.stream, snap.stream.volume, window, cx),
        );
        let added_row = (name_of(&snap, &o.address), SideVolume::view(&added, o.volume, window, cx));
        let (left, right) = if pair.swap { (added_row, stream_row) } else { (stream_row, added_row) };
        let row = |side: String, (name, slider): (String, AnyElement)| {
            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .gap(theme::S2)
                        .min_w_0()
                        .child(div().flex_none().font_weight(FontWeight::SEMIBOLD).child(side))
                        .child(div().min_w_0().truncate().text_color(p.text_2).child(name)),
                )
                .child(slider)
        };
        let id = self.id;
        let check = |key: &str, label: String, on: bool, set: fn(bool) -> Method| {
            ui::check(format!("{id}-{key}"), label, on, false, move |v, _, cx| app::send(set(*v), cx))
        };
        let checks = div()
            .flex()
            .flex_wrap()
            .gap_x(theme::S4)
            .gap_y(theme::S2)
            .child(check("linked", t("ui.dev.multi_volume_together"), pair.linked, |v| Method::OutputsTws {
                swap: None,
                mono: None,
                shift_us: None,
                linked: Some(v),
            }))
            .child(check("swap", t("ui.dev.multi_swap"), pair.swap, |v| Method::OutputsTws {
                swap: Some(v),
                mono: None,
                shift_us: None,
                linked: None,
            }))
            .child(check("mono", t("ui.dev.auracast_mono"), pair.mono, |v| Method::OutputsTws {
                swap: None,
                mono: Some(v),
                shift_us: None,
                linked: None,
            }));
        let no_volume = o.volume.is_none() && o.state == "playing";
        div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .min_w_0()
            .child(row(t("ui.dev.auracast_slot_left"), left))
            .child(row(t("ui.dev.auracast_slot_right"), right))
            .children(no_volume.then(|| ui::hint(t!("ui.dev.multi_no_volume", name_of(&snap, &o.address)), cx)))
            .child(checks)
            .into_any_element()
    }
}

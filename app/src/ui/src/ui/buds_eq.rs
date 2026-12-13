//! The headphones' own settings beyond noise control, outside Home: their
//! equalizer as a section of the Equalizer dialog ([`HeadphoneEq`]), and
//! connecting to two devices at once in the device's other settings
//! ([`multipoint_toggle`]). Both show only while the device streams and its
//! headphones offer them. Every value shows as the headphones report it: a
//! change shows once they confirm it. While another app controls the
//! headphones every control shows, disabled.
//!
//! The decisions (what shows, labels, gains) are in `ui_model::view::buds`,
//! tested there; this module draws them.

use std::time::{Duration, Instant};

use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Entity, FontWeight, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, WeakEntity, Window, div, px,
};
use ipc::{EqBand, Method, StreamStatus};
use ui_model::i18n::t;
use ui_model::view::buds::{
    self as model, EqChoice, EqDialog, clamp_gain, eq_band_label, eq_gain_text, gains_with, reset_gains,
};
use ui_model::view::multi::stream_address;

use crate::app;
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, ButtonKind};

/// How long gains sent stay on the sliders while the earbuds have not
/// confirmed them yet (then the sliders show what they report)
const CONFIRM_WAIT: Duration = Duration::from_secs(3);

/// The stream's status while it plays on the device at `address`
fn stream_of(address: &str, cx: &App) -> Option<StreamStatus> {
    let snap = app::core(cx).read(cx).snap()?;
    stream_address(snap).filter(|a| a.eq_ignore_ascii_case(address)).map(|_| snap.stream.clone())
}

/// Connecting to two devices at once, as the headphones report it
pub fn multipoint_toggle(address: &str, cx: &App) -> Option<AnyElement> {
    let s = stream_of(address, cx)?;
    let on = model::multipoint(&s)?;
    Some(
        ui::toggle(
            "multipoint",
            t("ui.home.multipoint"),
            None,
            on,
            ui_model::view::stream::read_only_buds(&s),
            |on: &bool, _, cx| app::send(Method::StreamSetMultipoint { on: *on }, cx),
            cx,
        )
        .into_any_element(),
    )
}

/// The headphones' own equalizer in the Equalizer dialog: their presets
/// and Custom in a list, the custom bands' sliders below while Custom is
/// in force or chosen (at once without presets)
pub struct HeadphoneEq {
    address: String,
    /// Custom was chosen in the list (the headphones switch once a band moves)
    custom: bool,
    controls: Entity<EqControls>,
    _core: Subscription,
}

impl HeadphoneEq {
    pub fn new(address: String, window: &mut Window, cx: &mut Context<Self>) -> HeadphoneEq {
        let core = app::core(cx);
        let sub = cx.observe(&core, |_, _, cx| cx.notify());
        let controls = cx.new(|cx| EqControls::new(window, cx));
        HeadphoneEq { address, custom: false, controls, _core: sub }
    }
}

impl Render for HeadphoneEq {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(row) = stream_of(&self.address, cx).and_then(|s| model::eq_row(&s)) else {
            self.custom = false;
            return div();
        };
        let p = *cx.palette();
        let label = t("eq.headphones");
        let mut head = div().flex().flex_wrap().items_center().justify_between().gap(theme::S3).child(
            div()
                .flex()
                .flex_col()
                .gap(theme::S1)
                .flex_1()
                .min_w(px(200.))
                .child(div().font_weight(FontWeight::SEMIBOLD).child(label.clone()))
                .child(ui::hint(t("eq.headphones_hint"), cx)),
        );
        let sliders = row.edit && (row.choices.is_empty() || self.custom || row.current == Some(EqChoice::Custom));
        if !row.choices.is_empty() {
            let mut list: Vec<ui::Choice<Option<EqChoice>>> =
                row.choices.into_iter().map(|(c, name)| ui::Choice::new(Some(c), name)).collect();
            if row.current.is_none() {
                list.insert(0, ui::Choice::new(None, t("ui.codec.none")).disabled(true));
            }
            let this = cx.entity().downgrade();
            head = head.child(div().min_w(px(160.)).child(ui::select_labelled(
                "headphone-eq",
                label,
                &row.current,
                list,
                row.disabled,
                move |choice: &Option<EqChoice>, _, cx| {
                    let custom = *choice == Some(EqChoice::Custom);
                    let _ = this.update(cx, |this, cx| {
                        this.custom = custom;
                        cx.notify();
                    });
                    if let Some(EqChoice::Preset(preset)) = *choice {
                        app::send(Method::StreamSetEqPreset { preset }, cx);
                    }
                },
            )));
        }
        div()
            .flex()
            .flex_col()
            .gap(theme::S4)
            .pt(theme::S4)
            .border_t_1()
            .border_color(p.border)
            .child(head)
            .when(sliders, |d| d.child(self.controls.clone()))
    }
}

/// One band's slider and the gain it holds while dragged
struct BandSlider {
    state: Entity<SliderState>,
    held: Option<i32>,
    _subscription: Subscription,
}

/// The custom bands' sliders and Reset (in the dialog)
pub struct EqControls {
    /// What the dialog shows (the earbuds' report, the last one once gone)
    shown: Option<EqDialog>,
    /// The bands the sliders were made for
    bands: Vec<EqBand>,
    sliders: Vec<BandSlider>,
    /// Gains sent and not confirmed yet, and since when
    pending: Option<(Vec<i16>, Instant)>,
    _core: Subscription,
}

impl EqControls {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> EqControls {
        let core = app::core(cx);
        let sub = cx.observe(&core, |_, _, cx| cx.notify());
        EqControls { shown: None, bands: Vec::new(), sliders: Vec::new(), pending: None, _core: sub }
    }

    fn status(cx: &App) -> StreamStatus {
        app::core(cx).read(cx).snap().map(|s| s.stream.clone()).unwrap_or_default()
    }

    /// A slider for each band, made again when the bands change
    fn make_sliders(&mut self, bands: &[EqBand], cx: &mut Context<Self>) {
        self.sliders = bands
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let state = cx.new(|_| {
                    SliderState::new()
                        .min(f32::from(b.min))
                        .max(f32::from(b.max))
                        .step(f32::from(b.step.max(1)))
                        .default_value(f32::from(clamp_gain(b, 0)))
                });
                let sub = cx.subscribe(&state, move |this: &mut Self, _, ev: &SliderEvent, cx| match ev {
                    SliderEvent::Change(v) => {
                        if let Some(s) = this.sliders.get_mut(i) {
                            s.held = Some(v.end().round() as i32);
                        }
                        cx.notify();
                    }
                    SliderEvent::Release(_) => this.let_go(i, cx),
                });
                BandSlider { state, held: None, _subscription: sub }
            })
            .collect();
        self.bands = bands.to_vec();
    }

    /// The gains the sliders show: the ones sent until the earbuds confirm
    /// them (or a few seconds pass), else the ones they report
    fn gains(&self, d: &EqDialog) -> Vec<i16> {
        match &self.pending {
            Some((g, at)) if g.len() == d.gains.len() && at.elapsed() < CONFIRM_WAIT => g.clone(),
            _ => d.gains.clone(),
        }
    }

    fn let_go(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(held) = self.sliders.get_mut(i).and_then(|s| s.held.take()) else {
            cx.notify();
            return;
        };
        let Some(d) = self.shown.clone() else { return };
        let gains = gains_with(&self.gains(&d), &d.bands, i, held);
        if d.disabled || gains == self.gains(&d) {
            cx.notify();
            return;
        }
        self.send(gains, cx);
    }

    fn send(&mut self, gains: Vec<i16>, cx: &mut Context<Self>) {
        self.pending = Some((gains.clone(), Instant::now()));
        app::send(Method::StreamSetEqGains { gains }, cx);
        cx.notify();
        // Back to the report once the wait is over
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(CONFIRM_WAIT).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn reset(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.shown.clone() else { return };
        let gains = reset_gains(&d.bands);
        if !d.disabled && gains != self.gains(&d) {
            self.send(gains, cx);
        }
    }

    fn band(&self, i: usize, b: &EqBand, gain: i32, disabled: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let s = &self.sliders[i];
        // Keep the slider on what it shows unless it is being dragged
        if s.held.is_none() && s.state.read(cx).value().end().round() as i32 != gain {
            s.state.update(cx, |st, cx| st.set_value(gain as f32, window, cx));
        }
        let shown = s.held.unwrap_or(gain);
        let pal = *cx.palette();
        let dim = |on: gpui_kit::Hsla| if disabled { pal.disabled_text } else { on };
        let freq = eq_band_label(b, i);
        let value = eq_gain_text(shown as i16, b.step);
        div()
            .flex()
            .flex_col()
            .items_center()
            .gap(theme::S2)
            .flex_1()
            .min_w(px(44.))
            .max_w(px(96.))
            .child(div().text_size(theme::FS_SMALL).text_color(dim(pal.text)).child(value.clone()))
            .child(
                Slider::new(&s.state)
                    .vertical()
                    .flex_none()
                    .h(px(160.))
                    .disabled(disabled)
                    .accessibility_label(format!("{freq}, {value}")),
            )
            .child(div().text_size(theme::FS_SMALL).text_color(dim(pal.text_2)).child(freq))
            .into_any_element()
    }
}

impl Render for EqControls {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let status = EqControls::status(cx);
        self.shown = model::eq_dialog(&status, self.shown.as_ref());
        let Some(d) = self.shown.clone() else { return div() };
        if self.bands != d.bands {
            let bands = d.bands.clone();
            self.make_sliders(&bands, cx);
        }
        // Confirmed: the report shows from now on
        if self.pending.as_ref().is_some_and(|(g, at)| *g == d.gains || at.elapsed() >= CONFIRM_WAIT) {
            self.pending = None;
        }
        let gains = self.gains(&d);
        let mut bands = div().flex().items_end().justify_center().gap(theme::S1).w_full();
        for (i, b) in d.bands.iter().enumerate() {
            let gain = i32::from(gains.get(i).copied().unwrap_or(0));
            bands = bands.child(self.band(i, b, gain, d.disabled, window, cx));
        }
        let this = cx.entity().downgrade();
        let at_zero = gains == reset_gains(&d.bands);
        div().flex().flex_col().gap(theme::S4).child(bands).child(
            div().flex().justify_end().child(
                ui::button("eq-reset", t("eq.reset"), ButtonKind::Default)
                    .small()
                    .disabled(d.disabled || at_zero)
                    .on_click(move |_, _, cx| {
                        let _ = this.update(cx, |this, cx| this.reset(cx));
                    }),
            ),
        )
    }
}

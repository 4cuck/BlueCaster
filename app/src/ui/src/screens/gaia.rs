//! Developer > Tools > GAIA: the equalizer and noise control of headphones
//! with a Qualcomm chip, over their GAIA service. While shown it keeps the
//! core's GAIA session (gaia.watch); everything shows as the headphones
//! report it. Two choices decide what plays: whose equalizer (BlueCaster's,
//! the headphones', both) and whose noise control (BlueCaster's own or
//! this tool's).
//!
//! Every button is the same size; the one in force is the accent one.

use std::time::{Duration, Instant};

use gpui_kit::component::Disableable as _;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, IntoElement, ParentElement as _, Render,
    Styled as _, Subscription, WeakEntity, Window, div, px,
};
use ipc::{GaiaBand, GaiaState, Method};
use ui_model::i18n::t;

use crate::app;
use crate::theme::{self, ActivePalette as _};
use crate::ui::dialog::{self, Question};
use crate::ui::{self, BannerKind, ButtonKind, Choice};

/// How often the session is asked for (the core ends it after 6 s)
const WATCH: Duration = Duration::from_secs(2);
/// Gains sent stay on the sliders this long while not confirmed yet
const CONFIRM_WAIT: Duration = Duration::from_secs(3);
/// Every button's width
const BUTTON_W: f32 = 104.;
/// The user preset id
const USER_SET: u8 = 0x3F;

struct BandSlider {
    state: Entity<SliderState>,
    held: Option<i32>,
    _sub: Subscription,
}

pub struct Gaia {
    sliders: Vec<BandSlider>,
    /// The bands the sliders were made for (their frequencies)
    made_for: Vec<u32>,
    pending: Option<(Vec<i16>, Instant)>,
    /// A noise control mode was tried once already: no more asking
    modes_confirmed: bool,
    _core: Subscription,
}

impl Gaia {
    pub fn new(_window: &mut Window, cx: &mut Context<Self>) -> Gaia {
        let core = app::core(cx);
        let sub = cx.observe(&core, |_, _, cx| cx.notify());
        // The session lives while this tool is shown
        cx.spawn(async move |this: WeakEntity<Gaia>, cx: &mut AsyncApp| {
            loop {
                if this.update(cx, |_, cx| app::send(Method::GaiaWatch, cx)).is_err() {
                    return;
                }
                cx.background_executor().timer(WATCH).await;
            }
        })
        .detach();
        Gaia { sliders: Vec::new(), made_for: Vec::new(), pending: None, modes_confirmed: false, _core: sub }
    }

    fn state(cx: &App) -> (Option<GaiaState>, ipc::GaiaSettings) {
        let snap = app::core(cx).read(cx).snap();
        (snap.and_then(|s| s.gaia.clone()), snap.map(|s| s.settings.gaia.clone()).unwrap_or_default())
    }

    fn make_sliders(&mut self, bands: &[GaiaBand], step: i16, cx: &mut Context<Self>) {
        self.sliders = bands
            .iter()
            .enumerate()
            .map(|(i, b)| {
                let state = cx.new(|_| {
                    SliderState::new()
                        .min(-120.)
                        .max(120.)
                        .step(f32::from(step.max(1)))
                        .default_value(f32::from(b.gain))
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
                BandSlider { state, held: None, _sub: sub }
            })
            .collect();
        self.made_for = bands.iter().map(|b| b.hz).collect();
    }

    /// The gains shown: the ones sent until confirmed, else the report
    fn gains(&self, g: &GaiaState) -> Vec<i16> {
        match &self.pending {
            Some((p, at)) if p.len() == g.bands.len() && at.elapsed() < CONFIRM_WAIT => p.clone(),
            _ => g.bands.iter().map(|b| b.gain).collect(),
        }
    }

    fn let_go(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(held) = self.sliders.get_mut(i).and_then(|s| s.held.take()) else { return };
        let (Some(g), _) = Self::state(cx) else { return };
        let mut gains = self.gains(&g);
        let Some(slot) = gains.get_mut(i) else { return };
        *slot = held.clamp(-120, 120) as i16;
        self.pending = Some((gains.clone(), Instant::now()));
        app::send(Method::GaiaSetGains { gains }, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(CONFIRM_WAIT).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    fn equalizer(&mut self, g: &GaiaState, s: &ipc::GaiaSettings, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let source = ui::segmented(
            "gaia-eq-source",
            &s.eq_source,
            vec![
                Choice::new("bluecaster".to_string(), t("gaia.source_bluecaster")),
                Choice::new("headphones".to_string(), t("gaia.source_headphones")),
                Choice::new("both".to_string(), t("gaia.source_both")),
            ],
            |v: &String, _, cx| set_eq_source(v.clone(), cx),
        );
        let off = s.eq_source == "bluecaster";
        let mut card = ui::section(t("gaia.equalizer"), None, cx)
            .child(labelled(t("gaia.eq_source"), source.into_any_element(), cx))
            .child(ui::hint(t(source_hint(&s.eq_source)), cx));
        // With the headphones' microphone on, LE Audio plays in a call or
        // game context where the headphones may skip their own equalizer
        let mic_on = app::core(cx).read(cx).snap().is_some_and(|s| s.stream.voice.is_some());
        if g.le && mic_on {
            card = card.child(ui::banner(
                BannerKind::Info,
                None,
                Some(div().child(t("gaia.eq_mic_note")).into_any_element()),
                None,
                None,
                cx,
            ));
        }
        if g.status != "ready" {
            return card;
        }
        if !g.eq {
            return card.child(ui::muted(t("gaia.no_eq"), cx));
        }
        if !g.presets.is_empty() {
            let buttons = g.presets.iter().map(|p| {
                let id = p.id;
                fixed_button(
                    ("gaia-preset", usize::from(id)),
                    preset_name(id),
                    g.preset == Some(id),
                    off,
                    move |_, cx| {
                        app::send(Method::GaiaSetPreset { preset: id }, cx);
                    },
                )
            });
            card = card
                .child(labelled(t("gaia.presets"), button_row(buttons), cx))
                .child(ui::hint(t("gaia.presets_hint"), cx));
        }
        if !g.bands.is_empty() {
            let buttons = g.user_presets.iter().enumerate().map(|(i, name)| {
                fixed_button(("gaia-user", i), user_preset_name(i, name), false, off, move |_, cx| {
                    app::send(Method::GaiaSetUserPreset { index: i as u8 }, cx);
                })
            });
            card = card.child(labelled(t("gaia.user_presets"), button_row(buttons), cx));
            card = card.child(self.bands(g, off, window, cx));
        }
        card
    }

    fn bands(&mut self, g: &GaiaState, disabled: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.made_for != g.bands.iter().map(|b| b.hz).collect::<Vec<_>>() {
            self.make_sliders(&g.bands, g.step, cx);
        }
        if self.pending.as_ref().is_some_and(|(p, at)| {
            *p == g.bands.iter().map(|b| b.gain).collect::<Vec<_>>() || at.elapsed() >= CONFIRM_WAIT
        }) {
            self.pending = None;
        }
        let gains = self.gains(g);
        let pal = *cx.palette();
        let mut row = div().flex().items_end().justify_center().gap(theme::S1).w_full();
        for (i, b) in g.bands.iter().enumerate() {
            let s = &self.sliders[i];
            let gain = i32::from(gains.get(i).copied().unwrap_or(0));
            if s.held.is_none() && s.state.read(cx).value().end().round() as i32 != gain {
                s.state.update(cx, |st, cx| st.set_value(gain as f32, window, cx));
            }
            let shown = s.held.unwrap_or(gain);
            let freq = if b.hz >= 1000 { format!("{}k", f64::from(b.hz) / 1000.) } else { b.hz.to_string() };
            let value = format!("{:+.1}", f64::from(shown) / 10.);
            let dim = |c| if disabled { pal.disabled_text } else { c };
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(theme::S2)
                    .flex_1()
                    .min_w(px(40.))
                    .max_w(px(80.))
                    .child(div().text_size(theme::FS_SMALL).text_color(dim(pal.text)).child(value.clone()))
                    .child(
                        Slider::new(&s.state)
                            .vertical()
                            .flex_none()
                            .h(px(160.))
                            .disabled(disabled)
                            .accessibility_label(format!("{} Hz, {value} dB", b.hz)),
                    )
                    .child(div().text_size(theme::FS_SMALL).text_color(dim(pal.text_2)).child(freq)),
            );
        }
        let user = g.preset == Some(USER_SET);
        div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .child(ui::hint(t(if user { "gaia.bands_in_force" } else { "gaia.bands_hint" }), cx))
            .child(row)
            .into_any_element()
    }

    fn noise(&self, g: &GaiaState, s: &ipc::GaiaSettings, cx: &mut Context<Self>) -> Div {
        let source = ui::segmented(
            "gaia-anc-source",
            &s.anc_source,
            vec![
                Choice::new("bluecaster".to_string(), t("gaia.source_bluecaster")),
                Choice::new("gaia".to_string(), t("gaia.source_gaia")),
            ],
            |v: &String, _, cx| {
                let v = v.clone();
                app::save_settings(move |s| s.gaia.anc_source = v, cx);
            },
        );
        let off = s.anc_source == "bluecaster";
        let card = ui::section(t("gaia.noise"), None, cx)
            .child(labelled(t("gaia.anc_source"), source.into_any_element(), cx))
            .child(ui::hint(t(if off { "gaia.anc_source_bluecaster_hint" } else { "gaia.anc_source_gaia_hint" }), cx));
        if g.status != "ready" {
            return card;
        }
        if !g.anc {
            return card.child(ui::muted(t("gaia.no_anc"), cx));
        }
        // Not every mode the headphones report is one of their own: a wrong
        // one can whistle loudly
        let card = card.child(ui::banner(
            BannerKind::Warn,
            Some(t("gaia.anc_caution_title").into()),
            Some(div().child(t("gaia.anc_caution")).into_any_element()),
            None,
            None,
            cx,
        ));
        let mut modes: Vec<AnyElement> = Vec::new();
        modes.push(fixed_button("gaia-anc-auto", t("gaia.auto"), g.anc_choice.is_none(), off, |_, cx| {
            app::send(Method::GaiaSetAncMode { mode: None }, cx);
        }));
        let this = cx.entity().downgrade();
        let confirmed = self.modes_confirmed;
        for m in 1..=g.anc_modes {
            let on = g.anc_choice == Some(m);
            let this = this.clone();
            modes.push(fixed_button(("gaia-anc-mode", usize::from(m)), m.to_string(), on, off, move |window, cx| {
                if confirmed {
                    app::send(Method::GaiaSetAncMode { mode: Some(m) }, cx);
                } else {
                    confirm_mode(this.clone(), m, window, cx);
                }
            }));
        }
        let anc_on = g.anc_on.unwrap_or(false);
        let anc = fixed_button("gaia-anc", t("gaia.anc"), anc_on, off || g.anc_on.is_none(), move |_, cx| {
            app::send(Method::GaiaSetAnc { on: !anc_on }, cx);
        });
        let now = match (g.anc_mode, g.anc_on) {
            (Some(m), Some(on)) => {
                format!("{} {m} · {}", t("gaia.mode_now"), t(if on { "gaia.anc_on" } else { "gaia.anc_off" }))
            }
            (Some(m), None) => format!("{} {m}", t("gaia.mode_now")),
            _ => String::new(),
        };
        card.child(labelled(t("gaia.modes"), button_row(modes.into_iter()), cx))
            .child(labelled(t("gaia.anc_switch"), button_row(std::iter::once(anc)), cx))
            .when(!now.is_empty(), |d| d.child(ui::muted(now, cx)))
    }
}

/// The equalizer source chosen: saved (the core turns the other equalizer
/// off while the headphones are connected here)
fn set_eq_source(v: String, cx: &mut App) {
    app::save_settings(move |s| s.gaia.eq_source = v, cx);
}

/// The first noise control mode tried: asked first, since a mode that is not
/// a regular one can whistle loudly
fn confirm_mode(this: WeakEntity<Gaia>, mode: u8, window: &mut Window, cx: &mut App) {
    dialog::ask(
        Question::new(t("gaia.mode_dialog_title")).confirm(t("gaia.mode_dialog_confirm")).warn(),
        |_, _| div().child(t("gaia.mode_dialog_text")).into_any_element(),
        move |_, cx| {
            let _ = this.update(cx, |g, cx| {
                g.modes_confirmed = true;
                cx.notify();
            });
            app::send(Method::GaiaSetAncMode { mode: Some(mode) }, cx);
        },
        window,
        cx,
    );
}

/// The built-in presets Qualcomm names; others show as "Preset N"
fn preset_name(id: u8) -> String {
    const KEYS: [&str; 10] = [
        "gaia.preset_off",
        "gaia.preset_rock",
        "gaia.preset_pop",
        "gaia.preset_classical",
        "gaia.preset_techno",
        "gaia.preset_rnb",
        "gaia.preset_ambient",
        "gaia.preset_metal",
        "gaia.preset_funk",
        "gaia.preset_speech",
    ];
    KEYS.get(usize::from(id)).map_or_else(|| ui_model::i18n::tf("gaia.preset_n", &[u32::from(id).into()]), |k| t(k))
}

/// The fixed user presets, in the core's order (GaiaState::user_presets)
fn user_preset_name(index: usize, core_name: &str) -> String {
    const KEYS: [&str; 7] = [
        "gaia.user_balance",
        "gaia.user_pop",
        "gaia.user_rock",
        "gaia.user_vocal",
        "gaia.user_live",
        "gaia.user_classical",
        "gaia.user_bass",
    ];
    KEYS.get(index).map_or_else(|| core_name.to_owned(), |k| t(k))
}

fn source_hint(source: &str) -> &'static str {
    match source {
        "bluecaster" => "gaia.eq_source_bluecaster_hint",
        "headphones" => "gaia.eq_source_headphones_hint",
        _ => "gaia.eq_source_both_hint",
    }
}

/// A row's label, then its control
fn labelled(label: String, control: AnyElement, cx: &App) -> Div {
    div().flex().flex_col().gap(theme::S2).child(div().text_color(cx.palette().text_2).child(label)).child(control)
}

fn button_row(buttons: impl Iterator<Item = AnyElement>) -> AnyElement {
    div().flex().flex_wrap().gap(theme::S2).children(buttons).into_any_element()
}

/// A button of the one size every button here has; `on`: the one in force
fn fixed_button(
    id: impl Into<gpui_kit::ElementId>,
    label: impl Into<gpui_kit::SharedString>,
    on: bool,
    disabled: bool,
    click: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    div()
        .w(px(BUTTON_W))
        .flex_none()
        .child(
            ui::button(id, label, if on { ButtonKind::Strong } else { ButtonKind::Default })
                .w_full()
                .disabled(disabled)
                .on_click(move |_, window, cx| click(window, cx)),
        )
        .into_any_element()
}

impl Render for Gaia {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (g, settings) = Self::state(cx);
        let status = g.as_ref().map_or("connecting", |g| g.status.as_str());
        let mut head = ui::section(t("gaia.title"), None, cx).child(ui::hint(t("gaia.intro"), cx));
        if let Some(g) = g.as_ref().filter(|g| !g.device.is_empty()) {
            let link = t(if g.le { "gaia.link_le" } else { "gaia.link_classic" });
            head = head.child(ui::muted(format!("{} · {link}", g.device), cx));
        }
        let page = div().flex().flex_col().gap(theme::S4).w_full();
        let message = match status {
            "ready" => None,
            "no_device" => Some("gaia.no_device"),
            "unsupported" => Some("gaia.unsupported"),
            "taken" => Some("gaia.taken"),
            "taken_app" => Some("gaia.taken_app"),
            "lost" => Some("gaia.lost"),
            _ => Some("gaia.connecting"),
        };
        if let Some(m) = message {
            head = head.child(ui::muted(t(m), cx));
        }
        // The source switches show whatever the headphones answer: they are
        // what lets BlueCaster's own control free the headphones' channel
        let g = g.unwrap_or_else(|| GaiaState { status: "connecting".into(), ..GaiaState::default() });
        let eq = self.equalizer(&g, &settings, window, cx);
        let noise = self.noise(&g, &settings, cx);
        page.child(head).child(eq).child(noise)
    }
}

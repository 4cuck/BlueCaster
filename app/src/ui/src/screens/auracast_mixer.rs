//! The matrix mixers (Developer screen): which source speakers (columns FL
//! FR FC LFE BL BR SL SR) make each output, plus a delay and polarity per
//! output. Automatic from three levels (the LFE to the outputs marked full
//! range), or each gain by hand; named presets. Solo and mute per row and
//! column for listening tests (heard at once, not saved).
//! Auracast's (under the broadcast form, rows FL FR RL RR, auracast.*) and
//! the earbuds' of an LE Audio stream to a device (the TWS tab, rows FL FR,
//! tws.*: used once turned on, from the next connection). Every change is
//! saved and, while a stream runs with the mixer, heard at once.

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, AsyncWindowContext, Context, Div, Entity, Focusable as _,
    InteractiveElement as _, IntoElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled, Subscription, Task, WeakEntity, Window, div, px,
};
use ipc::{AuracastMix, AuracastMixState, AuracastSub, MediaEq, Method};
use ui_model::i18n::t;
use ui_model::view::auracast::{
    CROSSOVER_CHOICES, FULL_RANGE_DEFAULT, INPUT_NAMES, MAX_GAIN, MIX_SEND_MS, MixEq, OUTPUTS, SUB_LIMIT_CHOICES,
    UNUSED, Unit, WIDTH_CHOICES, WIDTH_SPLIT_CHOICES, can_save_preset, crossover_choice, delay_from, delay_in, flag,
    full_range, gain_text, heard, num, output_names, preset_label, rear_crossover_choice, rear_split_choice,
    rear_width_pair, set_flag, sub_cut_choice, sub_limit_choice, width_choice, width_pair, width_split_choice,
};

use crate::app;
use crate::theme::{self, ActivePalette as _};
use crate::ui::media_eq::{EqTarget, MediaEqEditor};
use crate::ui::{self, ButtonKind, Choice, IconName, dialog, icon};

/// A field of the mixer: what its text stands for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MixField {
    Cell(usize, usize),
    Delay(usize),
    Center,
    Lfe,
    Surround,
}

/// A switch of the mixer per input or output
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MixFlag {
    SoloIn,
    MuteIn,
    SoloOut,
    MuteOut,
    FullRange,
}

impl MixFlag {
    /// Its list in `mix`, the list's length and what a missing entry is
    fn of(self, mix: &mut AuracastMix) -> (&mut Vec<bool>, usize, &'static [bool]) {
        match self {
            MixFlag::SoloIn => (&mut mix.solo_in, INPUT_NAMES.len(), &[]),
            MixFlag::MuteIn => (&mut mix.mute_in, INPUT_NAMES.len(), &[]),
            MixFlag::SoloOut => (&mut mix.solo_out, 4, &[]),
            MixFlag::MuteOut => (&mut mix.mute_out, 4, &[]),
            MixFlag::FullRange => (&mut mix.full_range, 4, &FULL_RANGE_DEFAULT),
        }
    }

    fn get(self, mix: &AuracastMix, i: usize) -> bool {
        match self {
            MixFlag::SoloIn => flag(&mix.solo_in, i),
            MixFlag::MuteIn => flag(&mix.mute_in, i),
            MixFlag::SoloOut => flag(&mix.solo_out, i),
            MixFlag::MuteOut => flag(&mix.mute_out, i),
            MixFlag::FullRange => full_range(&mix.full_range, i),
        }
    }

    fn id(self) -> &'static str {
        match self {
            MixFlag::SoloIn => "mix-solo-in",
            MixFlag::MuteIn => "mix-mute-in",
            MixFlag::SoloOut => "mix-solo-out",
            MixFlag::MuteOut => "mix-mute-out",
            MixFlag::FullRange => "mix-full-range",
        }
    }
}

/// Whose mixer
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MixTarget {
    /// A broadcast's, four outputs
    Auracast,
    /// An LE Audio stream to a device's, two outputs
    Tws,
}

pub struct AuracastMixer {
    target: MixTarget,
    state: Option<AuracastMixState>,
    unit: Unit,
    preset: String,
    preset_name: Entity<InputState>,
    /// The grid's gains (4 rows of 8), each output's delay, the three levels
    fields: Vec<(MixField, Entity<InputState>)>,
    /// The broadcast's rear, whether it is 2.1 and whether it is on air
    /// (None: not shown)
    props: Option<(bool, AuracastSub, bool)>,
    /// Changes go out after a short pause (typing, dragging); an answer is
    /// taken only when nothing changed since it was asked
    edits: u64,
    timer: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

fn new_input(window: &mut Window, cx: &mut Context<AuracastMixer>) -> Entity<InputState> {
    cx.new(|cx| InputState::new(window, cx))
}

impl AuracastMixer {
    /// Auracast's mixer
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> AuracastMixer {
        Self::new_for(MixTarget::Auracast, window, cx)
    }

    pub fn new_for(target: MixTarget, window: &mut Window, cx: &mut Context<Self>) -> AuracastMixer {
        let preset_name = cx.new(|cx| InputState::new(window, cx).placeholder(t("ui.dev.auracast_mix_preset_name")));
        let mut subs = vec![cx.subscribe_in(&preset_name, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        })];
        let mut fields = Vec::new();
        let mut kinds: Vec<MixField> =
            (0..OUTPUTS).flat_map(|r| (0..INPUT_NAMES.len()).map(move |c| MixField::Cell(r, c))).collect();
        kinds.extend((0..OUTPUTS).map(MixField::Delay));
        kinds.extend([MixField::Center, MixField::Lfe, MixField::Surround]);
        for kind in kinds {
            let input = new_input(window, cx);
            // A field's value counts when it is left or Enter is pressed
            subs.push(cx.subscribe_in(&input, window, move |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                    this.commit(kind, window, cx);
                }
            }));
            fields.push((kind, input));
        }
        AuracastMixer {
            target,
            state: None,
            unit: Unit::Ms,
            preset: String::new(),
            preset_name,
            fields,
            props: None,
            edits: 0,
            timer: None,
            _subs: subs,
        }
    }

    /// The broadcast's rear, 2.1 and live; a change reads the mixer again
    pub fn set_props(&mut self, props: (bool, AuracastSub, bool), window: &mut Window, cx: &mut Context<Self>) {
        if self.props == Some(props) {
            return;
        }
        self.props = Some(props);
        let (rear, sub, _) = props;
        self.load(rear, sub, window, cx);
        cx.notify();
    }

    /// The broadcast's rear and 2.1
    fn layout(&self) -> Option<(bool, AuracastSub)> {
        self.props.map(|(rear, sub, _)| (rear, sub))
    }

    fn tws(&self) -> bool {
        self.target == MixTarget::Tws
    }

    /// The output rows: the earbuds' two, a broadcast's six, named after
    /// its layout ([`UNUSED`]: not sent, not shown)
    fn output_names(&self, sub: AuracastSub) -> Vec<&'static str> {
        let all = output_names(sub);
        if self.tws() { all[..2].to_vec() } else { all.to_vec() }
    }

    fn get_method(&self, rear: bool, sub: AuracastSub) -> Method {
        match self.target {
            MixTarget::Auracast => Method::AuracastMixGet { channels: None, rear: Some(rear), sub: Some(sub) },
            MixTarget::Tws => Method::TwsMixGet { channels: None },
        }
    }

    fn set_method(&self, mix: AuracastMix, (rear, sub): (bool, AuracastSub), enabled: Option<bool>) -> Method {
        match self.target {
            MixTarget::Auracast => Method::AuracastMixSet { mix, channels: None, rear: Some(rear), sub: Some(sub) },
            MixTarget::Tws => Method::TwsMixSet { mix, enabled, channels: None },
        }
    }

    fn load(&mut self, rear: bool, sub: AuracastSub, window: &mut Window, cx: &mut Context<Self>) {
        let task = app::request::<AuracastMixState>(self.get_method(rear, sub), cx);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            let Ok(st) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| this.take(st, window, cx));
        })
        .detach();
    }

    fn take(&mut self, st: AuracastMixState, window: &mut Window, cx: &mut Context<Self>) {
        self.state = Some(st);
        self.sync_fields(window, cx);
        cx.notify();
    }

    /// The mixer's state as last read (None until then)
    pub fn state(&self) -> Option<&AuracastMixState> {
        self.state.as_ref()
    }

    fn mix(&self) -> Option<&AuracastMix> {
        self.state.as_ref().map(|s| &s.mix)
    }

    fn cell(&self, row: usize, col: usize) -> f64 {
        let Some(st) = &self.state else { return 0. };
        let m = if st.mix.auto { &st.effective } else { &st.mix.matrix };
        m.get(row).and_then(|r| r.get(col)).copied().map_or(0., f64::from)
    }

    /// A field's text from the state
    fn text_of(&self, kind: MixField) -> String {
        let Some(mix) = self.mix() else { return String::new() };
        match kind {
            MixField::Cell(r, c) => gain_text(self.cell(r, c)),
            MixField::Delay(r) => delay_in(mix.delay_ms.get(r).copied().map_or(0., f64::from), self.unit),
            MixField::Center => ui_model::i18n::js_number(f64::from(mix.center_db)),
            MixField::Lfe => ui_model::i18n::js_number(f64::from(mix.lfe_db)),
            MixField::Surround => ui_model::i18n::js_number(f64::from(mix.surround_db)),
        }
    }

    /// The fields show the state, but for the one being typed in
    fn sync_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (kind, input) in self.fields.clone() {
            let text = self.text_of(kind);
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            if !focused && input.read(cx).value() != text.as_str() {
                input.update(cx, |s, cx| s.set_value(text, window, cx));
            }
        }
    }

    fn reset_field(&mut self, kind: MixField, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.text_of(kind);
        if let Some((_, input)) = self.fields.iter().find(|(k, _)| *k == kind) {
            input.update(cx, |s, cx| s.set_value(text, window, cx));
        }
    }

    fn commit(&mut self, kind: MixField, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mix) = self.mix().cloned() else { return };
        let Some((_, input)) = self.fields.iter().find(|(k, _)| *k == kind) else { return };
        let text = input.read(cx).value().to_string();
        if text == self.text_of(kind) {
            return;
        }
        let mut next = mix;
        let ok = match kind {
            MixField::Cell(r, c) => {
                if next.auto {
                    false
                } else if let Some(g) = num(&text, -MAX_GAIN, MAX_GAIN) {
                    if let Some(cell) = next.matrix.get_mut(r).and_then(|row| row.get_mut(c)) {
                        *cell = g as f32;
                    }
                    true
                } else {
                    false
                }
            }
            MixField::Delay(r) => match delay_from(&text, self.unit) {
                Some(ms) => {
                    if let Some(d) = next.delay_ms.get_mut(r) {
                        *d = ms as f32;
                    }
                    true
                }
                None => false,
            },
            MixField::Center | MixField::Lfe | MixField::Surround => match num(&text, -60., 12.) {
                Some(v) => {
                    let v = v as f32;
                    match kind {
                        MixField::Center => next.center_db = v,
                        MixField::Lfe => next.lfe_db = v,
                        _ => next.surround_db = v,
                    }
                    true
                }
                None => false,
            },
        };
        if ok {
            self.change(next, window, cx);
        } else {
            self.reset_field(kind, window, cx);
        }
    }

    fn change(&mut self, mix: AuracastMix, window: &mut Window, cx: &mut Context<Self>) {
        let layout = self.layout();
        let (Some(st), Some(layout)) = (self.state.as_mut(), layout) else { return };
        st.mix = mix.clone();
        self.edits += 1;
        let n = self.edits;
        self.sync_fields(window, cx);
        cx.notify();
        let method = self.set_method(mix, layout, None);
        self.timer = Some(cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            cx.background_executor().timer(Duration::from_millis(MIX_SEND_MS)).await;
            let Ok(task) = this.update(cx, |_, cx| app::run(app::request::<AuracastMixState>(method, cx), cx)) else {
                return;
            };
            let Some(r) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if n == this.edits {
                    this.take(r, window, cx);
                }
            });
        }));
    }

    /// As [`Self::change`], without a window: for settings that have no
    /// field of their own (the equalizers, the rear's width, the cut)
    fn send(&mut self, mix: AuracastMix, cx: &mut Context<Self>) {
        let layout = self.layout();
        let (Some(st), Some(layout)) = (self.state.as_mut(), layout) else { return };
        st.mix = mix.clone();
        self.edits += 1;
        let n = self.edits;
        cx.notify();
        let method = self.set_method(mix, layout, None);
        self.timer = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(MIX_SEND_MS)).await;
            let Ok(task) = this.update(cx, |_, cx| app::run(app::request::<AuracastMixState>(method, cx), cx)) else {
                return;
            };
            let Some(r) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                if n == this.edits {
                    this.state = Some(r);
                    cx.notify();
                }
            });
        }));
    }

    /// A broadcast output's equalizer (from its editor): heard at once, and
    /// saved with the mixer
    pub fn change_eq(&mut self, g: MixEq, eq: MediaEq, cx: &mut Context<Self>) {
        let Some(mut mix) = self.mix().cloned() else { return };
        g.set(&mut mix, eq);
        self.send(mix, cx);
    }

    fn set_eq_as_front(&mut self, g: MixEq, on: bool, cx: &mut Context<Self>) {
        let Some(mut mix) = self.mix().cloned() else { return };
        g.set_as_front(&mut mix, on);
        self.send(mix, cx);
    }

    /// A broadcast output's equalizer in a dialog
    pub(crate) fn open_eq(&mut self, g: MixEq, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        let editor = cx.new(|cx| MediaEqEditor::for_target(EqTarget::Mixer(this.downgrade(), g), window, cx));
        dialog::ask(
            dialog::Question::new(format!("{}: {}", t("eq.title"), t(g.key()))),
            move |_, cx| this.update(cx, |m, cx| m.eq_dialog_body(g, &editor, cx)).into_any_element(),
            |_, _| {},
            window,
            cx,
        );
    }

    /// One part of the settings in a dialog, opened from its block of the
    /// signal chain
    pub(crate) fn open_part(&mut self, part: MixPart, window: &mut Window, cx: &mut Context<Self>) {
        let this = cx.entity();
        let title = match &part {
            MixPart::Matrix => t("ui.dev.chain_matrix"),
            MixPart::Width { rear: false } => t("ui.dev.chain_width"),
            MixPart::Width { rear: true } => format!("{}: {}", t("ui.dev.chain_width"), t("ui.dev.mix_eq_rear")),
            MixPart::Crossover { rear: false } => t("ui.dev.auracast_mix_crossover"),
            MixPart::Crossover { rear: true } => {
                format!("{}: {}", t("ui.dev.auracast_mix_crossover"), t("ui.dev.mix_eq_rear"))
            }
            MixPart::Outputs(_) => t("ui.dev.chain_output"),
        };
        dialog::ask(
            dialog::Question::new(title),
            move |_, cx| this.update(cx, |m, cx| m.part_body(&part, cx)).into_any_element(),
            |_, _| {},
            window,
            cx,
        );
    }

    fn part_body(&mut self, part: &MixPart, cx: &mut Context<Self>) -> Div {
        let Some(st) = self.state.clone() else { return div() };
        let mix = &st.mix;
        let d = div().flex().flex_col().gap(theme::S3);
        match part {
            MixPart::Matrix => d.child(self.matrix_part(&st, cx)),
            MixPart::Width { rear: false } => {
                d.child(self.width_front_rows(mix, cx)).child(ui::hint(t("ui.dev.mix_width_hint"), cx))
            }
            MixPart::Width { rear: true } => {
                d.child(self.width_rear_rows(mix, cx)).child(ui::hint(t("ui.dev.mix_width_hint"), cx))
            }
            MixPart::Crossover { rear: true } => d.child(self.rear_crossover_rows(mix, cx)),
            MixPart::Crossover { rear: false } => d
                .child(self.crossover_rows(mix, cx))
                .when(st.sub != AuracastSub::None && !self.tws(), |d| d.child(self.sub_cut_rows(mix, cx))),
            MixPart::Outputs(lanes) => d.child(self.outputs_part(&st, lanes, cx)).child(self.unit_row(cx)),
        }
    }

    /// The delay and the polarity of `lanes`, a line each
    fn outputs_part(&self, st: &AuracastMixState, lanes: &[usize], cx: &mut Context<Self>) -> Div {
        let names = self.output_names(st.sub);
        let unit = match self.unit {
            Unit::Ms => t("ui.dev.auracast_mix_ms"),
            Unit::M => t("ui.dev.auracast_mix_m"),
        };
        let rows = lanes.iter().filter_map(|&r| {
            let out = *names.get(r)?;
            let invert = st.mix.invert.get(r).copied().unwrap_or(false);
            Some(
                ui::row()
                    .justify_start()
                    .gap(theme::S3)
                    .child(div().w(px(48.)).font_weight(gpui_kit::FontWeight::SEMIBOLD).child(out))
                    .child(div().child(t("ui.dev.auracast_mix_delay")))
                    .child(
                        Input::new(&self.input(MixField::Delay(r)))
                            .aria_label(SharedString::from(format!("{} {out}", t("ui.dev.auracast_mix_delay"))))
                            .w(px(96.)),
                    )
                    .child(div().text_color(cx.palette().text_2).child(unit.clone()))
                    .child(div().ml(theme::S4).child(t("ui.dev.auracast_mix_invert")))
                    .child(
                        Switch::new(("mix-part-invert", r))
                            .small()
                            .checked(invert)
                            .accessibility_label(SharedString::from(format!(
                                "{} {out}",
                                t("ui.dev.auracast_mix_invert")
                            )))
                            .on_change(
                                cx.listener(move |this, v: &bool, window, cx| this.set_invert(r, *v, window, cx)),
                            ),
                    ),
            )
        });
        div().flex().flex_col().gap(theme::S2).children(rows)
    }

    fn set_invert(&mut self, r: usize, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut mix) = self.mix().cloned() else { return };
        if let Some(x) = mix.invert.get_mut(r) {
            *x = on;
        }
        self.change(mix, window, cx);
    }

    /// The dialog's content: the rear's and the centre's may follow the
    /// fronts'; the subwoofer's has its cut above the editor
    fn eq_dialog_body(&mut self, g: MixEq, editor: &Entity<MediaEqEditor>, cx: &mut Context<Self>) -> Div {
        let Some(mix) = self.mix().cloned() else { return div() };
        let as_front = g.as_front(&mix);
        div()
            .flex()
            .flex_col()
            .gap(theme::S3)
            .when(g.may_follow_front(), |d| {
                d.child(ui::toggle(
                    "mix-eq-as-front",
                    t("ui.dev.mix_eq_as_front"),
                    Some(t("ui.dev.mix_eq_as_front_hint").into()),
                    as_front,
                    false,
                    cx.listener(move |this, v: &bool, _, cx| this.set_eq_as_front(g, *v, cx)),
                    cx,
                ))
            })
            .when(g == MixEq::Sub, |d| d.child(self.sub_cut_rows(&mix, cx)))
            .child(editor.clone())
    }

    /// The subwoofer's low pass, and whether it follows the fronts' high
    /// pass
    fn sub_cut_rows(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        let cut = sub_cut_choice(mix);
        let linked = mix.sub_crossover_hz <= 0.0;
        let this = cx.entity().downgrade();
        let select = ui::select_labelled(
            "mix-sub-cut",
            t("ui.dev.mix_sub_cut"),
            &cut,
            CROSSOVER_CHOICES.iter().map(|hz| Choice::new(*hz, format!("{hz} Hz"))).collect(),
            false,
            move |hz: &u32, _, cx| {
                let hz = *hz as f32;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        // Linked: both cuts move
                        let next = if mix.sub_crossover_hz <= 0.0 {
                            AuracastMix { crossover_hz: hz, ..mix }
                        } else {
                            AuracastMix { sub_crossover_hz: hz, ..mix }
                        };
                        m.send(next, cx);
                    }
                });
            },
        );
        div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .child(
                ui::row()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .gap(px(2.))
                            .child(t("ui.dev.mix_sub_cut"))
                            .child(ui::hint(t("ui.dev.mix_sub_cut_hint"), cx)),
                    )
                    .child(select),
            )
            .child(self.sub_limit_row(mix, cx))
            .child(ui::toggle(
                "mix-sub-cut-linked",
                t("ui.dev.mix_sub_cut_linked"),
                Some(t("ui.dev.mix_sub_cut_linked_hint").into()),
                linked,
                false,
                cx.listener(|this, v: &bool, _, cx| {
                    if let Some(mix) = this.mix().cloned() {
                        let sub = if *v { 0.0 } else { mix.crossover_hz.max(1.0) };
                        this.send(AuracastMix { sub_crossover_hz: sub, ..mix }, cx);
                    }
                }),
                cx,
            ))
    }

    /// The subwoofer's limiter: off or its ceiling
    fn sub_limit_row(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let choices = SUB_LIMIT_CHOICES
            .iter()
            .map(|db| Choice::new(*db, if *db == 0 { t("ui.state_off") } else { format!("{db} dB") }))
            .collect();
        let current = sub_limit_choice(mix);
        let select = ui::select_labelled(
            "mix-sub-limit",
            t("ui.dev.mix_sub_limit"),
            &current,
            choices,
            false,
            move |db: &i32, _, cx| {
                let db = *db as f32;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        m.send(AuracastMix { sub_limit_db: db, ..mix }, cx);
                    }
                });
            },
        );
        ui::row()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(t("ui.dev.mix_sub_limit"))
                    .child(ui::hint(t("ui.dev.mix_sub_limit_hint"), cx)),
            )
            .child(select)
    }

    /// The broadcast's equalizers, a line each (its editor in a dialog)
    fn eq_rows(&self, st: &AuracastMixState, cx: &mut Context<Self>) -> Div {
        let mix = &st.mix;
        let rows = MixEq::of_layout(st.rear, st.sub).into_iter().map(|g| {
            let value = if g.as_front(mix) {
                t("ui.dev.mix_eq_as_front")
            } else {
                t(if g.get(mix).enabled { "ui.state_on" } else { "ui.state_off" })
            };
            let this = cx.entity().downgrade();
            let open = ui::button(("mix-eq", g as usize), value, ButtonKind::Default)
                .icon(icon(IconName::ChevronRight))
                .on_click(move |_, window, cx| {
                    let _ = this.update(cx, |m, cx| m.open_eq(g, window, cx));
                });
            ui::cell(format!("{}: {}", t("ui.dev.mix_eq"), t(g.key())), None, open, cx)
        });
        ui::setting_cells(cx).children(rows.collect::<Vec<_>>())
    }

    /// TWS: turned on or off, from the next connection (a change on its way
    /// goes with it)
    fn set_enabled(&mut self, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(mix), Some(layout)) = (self.mix().cloned(), self.layout()) else { return };
        self.timer = None;
        self.edits += 1;
        let n = self.edits;
        if let Some(st) = self.state.as_mut() {
            st.enabled = on;
        }
        cx.notify();
        let task = app::run(app::request::<AuracastMixState>(self.set_method(mix, layout, Some(on)), cx), cx);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            let Some(r) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if n == this.edits {
                    this.take(r, window, cx);
                }
            });
        })
        .detach();
    }

    /// By hand, starting from the matrix that plays
    fn manual(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(st) = &self.state else { return };
        let mix = AuracastMix { auto: false, matrix: st.effective.clone(), ..st.mix.clone() };
        self.change(mix, window, cx);
    }

    fn choose_preset(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.preset = name.to_owned();
        let Some(p) = self.state.as_ref().and_then(|s| s.presets.iter().find(|x| x.name == name)).cloned() else {
            return;
        };
        if !p.builtin {
            self.preset_name.update(cx, |s, cx| s.set_value(p.name.clone(), window, cx));
        }
        // Solo and mute stay as they are (a preset has none)
        let mix = match self.mix().cloned() {
            Some(cur) => AuracastMix {
                solo_in: cur.solo_in,
                mute_in: cur.mute_in,
                solo_out: cur.solo_out,
                mute_out: cur.mute_out,
                ..p.mix
            },
            None => p.mix,
        };
        self.change(mix, window, cx);
    }

    /// Solo, mute or full range of input or output `i` turned on or off
    fn set_mix_flag(&mut self, f: MixFlag, i: usize, on: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mut mix) = self.mix().cloned() else { return };
        let (list, len, fill) = f.of(&mut mix);
        set_flag(list, len, fill, i, on);
        self.change(mix, window, cx);
    }

    /// The S and M buttons of input or output `i` (`name`)
    fn solo_mute(&self, (solo, mute): (MixFlag, MixFlag), i: usize, name: &str, cx: &mut Context<Self>) -> Div {
        let mut d = div().flex().justify_center().gap(px(2.));
        for (f, label, key) in [(solo, "S", "ui.dev.auracast_mix_solo"), (mute, "M", "ui.dev.auracast_mix_mute")] {
            let on = self.mix().is_some_and(|m| f.get(m, i));
            let what = SharedString::from(format!("{} {name}", t(key)));
            let b = Button::new((f.id(), i))
                .label(label)
                .xsmall()
                .compact()
                .toggled(on)
                .accessibility_label(what.clone())
                .tooltip(what);
            let b = match (on, f == solo) {
                (false, _) => b.outline(),
                (true, true) => b.primary(),
                (true, false) => b.danger(),
            };
            d = d.child(b.on_click(cx.listener(move |this, _, window, cx| this.set_mix_flag(f, i, !on, window, cx))));
        }
        d
    }

    fn save_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mix) = self.mix().cloned() else { return };
        let name = self.preset_name.read(cx).value().trim().to_owned();
        let method = match self.target {
            MixTarget::Auracast => Method::AuracastMixPresetSave { name: name.clone(), mix: mix.clone() },
            MixTarget::Tws => Method::TwsMixPresetSave { name: name.clone(), mix: mix.clone() },
        };
        let task = app::run(app::request::<AuracastMixState>(method, cx), cx);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            let Some(r) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.preset = name;
                this.take(AuracastMixState { mix, ..r }, window, cx);
            });
        })
        .detach();
    }

    fn delete_preset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mix) = self.mix().cloned() else { return };
        let name = self.preset.clone();
        let method = match self.target {
            MixTarget::Auracast => Method::AuracastMixPresetDelete { name },
            MixTarget::Tws => Method::TwsMixPresetDelete { name },
        };
        let task = app::run(app::request::<AuracastMixState>(method, cx), cx);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            let Some(r) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                this.preset.clear();
                this.take(AuracastMixState { mix, ..r }, window, cx);
            });
        })
        .detach();
    }

    /// 2.1: the crossover's frequency, and the main pair's full range
    fn crossover_rows(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let hz = crossover_choice(mix.crossover_hz);
        let freq = ui::select_labelled(
            "mix-crossover",
            t("ui.dev.auracast_mix_crossover"),
            &hz,
            CROSSOVER_CHOICES.iter().map(|hz| Choice::new(*hz, format!("{hz} Hz"))).collect(),
            false,
            move |hz: &u32, window, cx| {
                let hz = *hz as f32;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        m.change(AuracastMix { crossover_hz: hz, ..mix }, window, cx);
                    }
                });
            },
        );
        let full_range = ui::check(
            "mix-mains-full-range",
            t("ui.state_on"),
            mix.mains_full_range,
            false,
            cx.listener(|this, v: &bool, window, cx| {
                if let Some(mix) = this.mix().cloned() {
                    this.change(AuracastMix { mains_full_range: *v, ..mix }, window, cx);
                }
            }),
        )
        .tooltip(t("ui.dev.auracast_mix_mains_full_range_hint"));
        let lfe_only = ui::check(
            "mix-sub-lfe-only",
            t("ui.state_on"),
            mix.sub_lfe_only,
            false,
            cx.listener(|this, v: &bool, window, cx| {
                if let Some(mix) = this.mix().cloned() {
                    this.change(AuracastMix { sub_lfe_only: *v, ..mix }, window, cx);
                }
            }),
        )
        .tooltip(t("ui.dev.auracast_mix_sub_lfe_only_hint"));
        ui::setting_cells(cx)
            .child(ui::cell(t("ui.dev.auracast_mix_crossover"), None, freq, cx))
            .child(ui::cell(t("ui.dev.auracast_mix_mains_full_range"), None, full_range, cx))
            .child(ui::cell(t("ui.dev.auracast_mix_sub_lfe_only"), None, lfe_only, cx))
    }

    /// 5.1: the rear's high pass: the fronts', the full range, or its own
    fn rear_crossover_rows(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let current = rear_crossover_choice(mix);
        let mut choices = vec![
            Choice::new(0i32, t("ui.dev.mix_rear_crossover_as_front")),
            Choice::new(-1i32, t("ui.dev.chain_full")),
        ];
        choices.extend(CROSSOVER_CHOICES.iter().map(|hz| Choice::new(*hz as i32, format!("{hz} Hz"))));
        let select = ui::select_labelled(
            "mix-rear-crossover",
            t("ui.dev.auracast_mix_crossover"),
            &current,
            choices,
            false,
            move |v: &i32, window, cx| {
                let v = *v as f32;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        m.change(AuracastMix { rear_crossover_hz: v, ..mix }, window, cx);
                    }
                });
            },
        );
        ui::setting_cells(cx).child(ui::cell(t("ui.dev.auracast_mix_crossover"), None, select, cx))
    }

    /// The stereo width after the matrix: the front pair's, and the rear's
    /// when `rear`
    fn width_rows(&self, mix: &AuracastMix, rear: bool, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .when(!rear, |d| d.child(self.width_front_rows(mix, cx)))
            .when(rear, |d| d.child(self.width_table(mix, cx)))
            .child(ui::hint(t("ui.dev.mix_width_hint"), cx))
    }

    /// The front pair's selects: its width below and above its split, and
    /// the split
    fn width_front_cells(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> [AnyElement; 3] {
        // The selects borrow their values: kept here while the rows are made
        let (low_pct, high_pct) = (width_choice(&mix.width, 0), width_choice(&mix.width, 1));
        let split_hz = width_split_choice(mix.width_split_hz);
        let on_width = |i: usize| {
            let this = cx.entity().downgrade();
            move |p: &u32, window: &mut Window, cx: &mut gpui_kit::App| {
                let p = *p;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        let mut w = width_pair(&mix.width);
                        w[i] = p as f32 / 100.0;
                        m.change(AuracastMix { width: w.to_vec(), ..mix }, window, cx);
                    }
                });
            }
        };
        let low = ui::select_labelled(
            "mix-width-low",
            t("ui.dev.mix_width_low"),
            &low_pct,
            width_percents(),
            false,
            on_width(0),
        );
        let high = ui::select_labelled(
            "mix-width-high",
            t("ui.dev.mix_width_high"),
            &high_pct,
            width_percents(),
            false,
            on_width(1),
        );
        let this = cx.entity().downgrade();
        let split = ui::select_labelled(
            "mix-width-split",
            t("ui.dev.mix_width_split"),
            &split_hz,
            width_splits(),
            false,
            move |hz: &u32, window, cx| {
                let hz = *hz as f32;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        m.change(AuracastMix { width_split_hz: hz, ..mix }, window, cx);
                    }
                });
            },
        );
        [low.into_any_element(), high.into_any_element(), split.into_any_element()]
    }

    /// The front pair's width below and above its split, and the split
    fn width_front_rows(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        let [low, high, split] = self.width_front_cells(mix, cx);
        ui::setting_cells(cx)
            .child(ui::cell(t("ui.dev.mix_width_low"), None, low, cx))
            .child(ui::cell(t("ui.dev.mix_width_high"), None, high, cx))
            .child(ui::cell(t("ui.dev.mix_width_split"), None, split, cx))
    }

    /// The rear pair's toggle (as the front's) and selects (greyed out
    /// while it is as the front's)
    fn width_rear_cells(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> (AnyElement, [AnyElement; 3]) {
        let rear_pct = rear_width_pair(mix).map(|w| width_choice(&[w], 0));
        let rear_as_front = mix.width_rear.is_empty();
        let split_hz = rear_split_choice(mix);
        let on_rear = |i: usize| {
            let this = cx.entity().downgrade();
            move |p: &u32, _: &mut Window, cx: &mut gpui_kit::App| {
                let p = *p;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        let mut w = rear_width_pair(&mix);
                        w[i] = p as f32 / 100.0;
                        m.send(AuracastMix { width_rear: w.to_vec(), ..mix }, cx);
                    }
                });
            }
        };
        let toggle = ui::check(
            "mix-width-rear-as-front",
            t("ui.state_on"),
            rear_as_front,
            false,
            cx.listener(|this, v: &bool, _, cx| {
                if let Some(mix) = this.mix().cloned() {
                    let (w, split) =
                        if *v { (Vec::new(), 0.0) } else { (width_pair(&mix.width).to_vec(), mix.width_split_hz) };
                    this.send(AuracastMix { width_rear: w, width_rear_split_hz: split, ..mix }, cx);
                }
            }),
        );
        let low = ui::select_labelled(
            "mix-width-rear-low",
            t("ui.dev.mix_width_rear_low"),
            &rear_pct[0],
            width_percents(),
            rear_as_front,
            on_rear(0),
        );
        let high = ui::select_labelled(
            "mix-width-rear-high",
            t("ui.dev.mix_width_rear_high"),
            &rear_pct[1],
            width_percents(),
            rear_as_front,
            on_rear(1),
        );
        let this = cx.entity().downgrade();
        let split = ui::select_labelled(
            "mix-width-rear-split",
            t("ui.dev.mix_width_rear_split"),
            &split_hz,
            width_splits(),
            rear_as_front,
            move |hz: &u32, _, cx| {
                let hz = *hz as f32;
                let _ = this.update(cx, |m, cx| {
                    if let Some(mix) = m.mix().cloned() {
                        m.send(AuracastMix { width_rear_split_hz: hz, ..mix }, cx);
                    }
                });
            },
        );
        (toggle.into_any_element(), [low.into_any_element(), high.into_any_element(), split.into_any_element()])
    }

    /// The rear pair's width: as the front's, or its own below and above a
    /// split of its own
    fn width_rear_rows(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        let rear_as_front = mix.width_rear.is_empty();
        let (toggle, [low, high, split]) = self.width_rear_cells(mix, cx);
        ui::setting_cells(cx).child(ui::cell(t("ui.dev.mix_width_rear_as_front"), None, toggle, cx)).when(
            !rear_as_front,
            |d| {
                d.child(ui::cell(t("ui.dev.mix_width_rear_low"), None, low, cx))
                    .child(ui::cell(t("ui.dev.mix_width_rear_high"), None, high, cx))
                    .child(ui::cell(t("ui.dev.mix_width_rear_split"), None, split, cx))
            },
        )
    }

    /// Both pairs' widths as one table: a line each (the rear's with "as
    /// the front" after its selects, which it greys out)
    fn width_table(&self, mix: &AuracastMix, cx: &mut Context<Self>) -> Div {
        const LABEL: f32 = 64.;
        const COLUMN: f32 = 150.;
        let front = self.width_front_cells(mix, cx);
        let (toggle, rear) = self.width_rear_cells(mix, cx);
        let line = |name: String, cells: [AnyElement; 3]| {
            div()
                .flex()
                .items_center()
                .gap(theme::S4)
                .child(div().w(px(LABEL)).child(name))
                .children(cells.into_iter().map(|c| div().w(px(COLUMN)).child(c)))
        };
        let head = div()
            .flex()
            .gap(theme::S4)
            .child(div().w(px(LABEL)))
            .child(div().w(px(COLUMN)).child(t("ui.dev.mix_width_low")))
            .child(div().w(px(COLUMN)).child(t("ui.dev.mix_width_high")))
            .child(div().w(px(COLUMN)).child(t("ui.dev.mix_width_split")));
        ui::setting_cells(cx).child(
            div().flex().flex_col().gap(theme::S2).child(head).child(line(t("ui.dev.mix_eq_front"), front)).child(
                line(t("ui.dev.mix_eq_rear"), rear).child(
                    div().flex().items_center().gap(theme::S2).child(toggle).child(t("ui.dev.mix_width_rear_as_front")),
                ),
            ),
        )
    }

    fn input(&self, kind: MixField) -> Entity<InputState> {
        self.fields.iter().find(|(k, _)| *k == kind).map(|(_, i)| i.clone()).expect("every field has an input")
    }

    /// The matrix: auto with its levels, or the grid by hand; each output's
    /// delay and polarity
    fn matrix_part(&self, st: &AuracastMixState, cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let mix = &st.mix;
        let unit_label = match self.unit {
            Unit::Ms => t("ui.dev.auracast_mix_ms"),
            Unit::M => t("ui.dev.auracast_mix_m"),
        };
        fn absent<E: Styled>(on: bool, d: E) -> E {
            if on { d } else { d.opacity(0.4) }
        }
        // The columns share the card's width: the gains and the delay grow and
        // shrink together between a least and a most, the names keep theirs.
        // The header's cells take the same widths as the rows', so they line
        // up; below the least width the grid scrolls sideways, with a scrollbar.
        // The least widths are also the flex bases: in the scroll area the grid
        // is as wide as its content, which would otherwise be the fields'
        // natural width. At the window's default size the grid fits (without
        // the full range column).
        // The fields' own padding is too wide for a gain such as -0.707 at
        // the least width
        const CELL_PX: gpui_kit::Pixels = px(4.);
        fn name_col<E: Styled>(d: E) -> E {
            d.w(px(40.)).flex_none()
        }
        fn gain_col<E: Styled>(d: E) -> E {
            d.flex_grow(1.).flex_shrink(1.).flex_basis(px(48.)).min_w(px(48.)).max_w(px(72.))
        }
        fn delay_col<E: Styled>(d: E) -> E {
            d.flex_grow(1.).flex_shrink(1.).flex_basis(px(64.)).min_w(px(64.)).max_w(px(88.))
        }
        fn invert_col<E: Styled>(d: E) -> E {
            d.w(px(64.)).flex_none()
        }
        fn full_col<E: Styled>(d: E) -> E {
            d.w(px(80.)).flex_none()
        }
        fn sm_col<E: Styled>(d: E) -> E {
            d.w(px(40.)).flex_none()
        }
        let in_heard = |c: usize| heard(&mix.solo_in, &mix.mute_in, c);
        let out_heard = |r: usize| heard(&mix.solo_out, &mix.mute_out, r);
        // The LFE's outputs: auto without a subwoofer (one takes it then)
        let show_full = mix.auto && st.sub == AuracastSub::None;
        let head_cell = |text: SharedString| gain_col(div()).text_center().text_color(p.text_2).child(text);
        let output_names = self.output_names(st.sub);
        let column_sm: Vec<Div> = INPUT_NAMES
            .iter()
            .enumerate()
            .map(|(c, name)| {
                absent(
                    st.present.get(c).copied().unwrap_or(false),
                    gain_col(self.solo_mute((MixFlag::SoloIn, MixFlag::MuteIn), c, name, cx)),
                )
            })
            .collect();
        let grid = div()
            .flex()
            .flex_col()
            .min_w(px(40. + 8. * 48. + 64. + 64. + 40. + if show_full { 84. } else { 0. } + 11. * 4.))
            .gap(px(2.))
            .text_size(theme::FS_SMALL)
            .child(
                // The headings sit on the line above the S/M buttons; the
                // delay's unit goes on the S/M line, under its name. A heading a little wider
                // than its column (Ausgang, Verzögerung) reaches into the gap
                // beside it instead of being cut
                div()
                    .flex()
                    .items_end()
                    .gap(px(4.))
                    .child(
                        name_col(div()).whitespace_nowrap().text_color(p.text_2).child(t("ui.dev.auracast_mix_output")),
                    )
                    .children(INPUT_NAMES.iter().enumerate().map(|(c, name)| {
                        absent(st.present.get(c).copied().unwrap_or(false) && in_heard(c), head_cell((*name).into()))
                    }))
                    .child(
                        delay_col(div())
                            .text_center()
                            .whitespace_nowrap()
                            .text_color(p.text_2)
                            .child(t("ui.dev.auracast_mix_delay")),
                    )
                    .child(
                        invert_col(div())
                            .truncate()
                            .text_center()
                            .text_color(p.text_2)
                            .child(t("ui.dev.auracast_mix_invert")),
                    )
                    .when(show_full, |d| {
                        d.child(
                            full_col(div())
                                .truncate()
                                .text_center()
                                .text_color(p.text_2)
                                .child(t("ui.dev.auracast_mix_full_range")),
                        )
                    })
                    .child(sm_col(div())),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .child(name_col(div()))
                    .children(column_sm)
                    .child(delay_col(div()).text_center().text_color(p.text_2).child(format!("({unit_label})")))
                    .child(invert_col(div()))
                    .when(show_full, |d| d.child(full_col(div())))
                    .child(sm_col(div())),
            )
            .children(output_names.iter().enumerate().filter(|(_, out)| **out != UNUSED).map(|(r, out)| {
                let row_on = r < 2 || st.rear;
                let sm = self.solo_mute((MixFlag::SoloOut, MixFlag::MuteOut), r, out, cx);
                let cells = INPUT_NAMES.iter().enumerate().map(|(c, inp)| {
                    let on = self.cell(r, c) != 0.;
                    let input = Input::new(&self.input(MixField::Cell(r, c)))
                        .readonly(mix.auto)
                        .aria_label(SharedString::from(format!("{inp} → {out}")))
                        .w_full()
                        .px(CELL_PX)
                        .text_size(theme::FS_SMALL)
                        .when(on, |i| i.border_color(p.accent_fill))
                        .when(mix.auto, |i| i.bg(p.surface_2));
                    absent(
                        st.present.get(c).copied().unwrap_or(false) && in_heard(c) && out_heard(r),
                        gain_col(div())
                            .id(("mix-cell", r * 8 + c))
                            .on_click(cx.listener(|this, ev: &gpui_kit::ClickEvent, window, cx| {
                                if ev.click_count() == 2 && this.mix().is_some_and(|m| m.auto) {
                                    this.manual(window, cx);
                                }
                            }))
                            .child(input),
                    )
                });
                let invert = mix.invert.get(r).copied().unwrap_or(false);
                let lfe_here = full_range(&mix.full_range, r);
                absent(
                    row_on,
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(absent(out_heard(r), name_col(div()).text_center().child(*out)))
                        .children(cells)
                        .child(
                            delay_col(div()).child(
                                Input::new(&self.input(MixField::Delay(r)))
                                    .aria_label(SharedString::from(format!("{} {out}", t("ui.dev.auracast_mix_delay"))))
                                    .w_full()
                                    .px(CELL_PX)
                                    .text_size(theme::FS_SMALL),
                            ),
                        )
                        .child(
                            invert_col(div()).flex().justify_center().child(
                                Switch::new(("mix-invert", r))
                                    .small()
                                    .checked(invert)
                                    .accessibility_label(SharedString::from(format!(
                                        "{} {out}",
                                        t("ui.dev.auracast_mix_invert")
                                    )))
                                    .on_change(cx.listener(move |this, v: &bool, window, cx| {
                                        this.set_invert(r, *v, window, cx)
                                    })),
                            ),
                        )
                        .when(show_full, |d| {
                            d.child(
                                full_col(div()).flex().justify_center().child(
                                    Switch::new(("mix-full-range", r))
                                        .small()
                                        .checked(lfe_here)
                                        .accessibility_label(SharedString::from(format!(
                                            "{} {out}",
                                            t("ui.dev.auracast_mix_full_range")
                                        )))
                                        .on_change(cx.listener(move |this, v: &bool, window, cx| {
                                            this.set_mix_flag(MixFlag::FullRange, r, *v, window, cx)
                                        })),
                                ),
                            )
                        })
                        .child(sm_col(sm)),
                )
            }));

        let level = |label: String, kind: MixField, cx: &gpui_kit::App| {
            ui::cell(label.clone(), None, Input::new(&self.input(kind)).aria_label(label).w(px(80.)), cx)
        };
        let auto = ui::check(
            "mix-auto",
            t("ui.state_on"),
            mix.auto,
            false,
            cx.listener(|this, v: &bool, window, cx| {
                if *v {
                    if let Some(mix) = this.mix().cloned() {
                        this.change(AuracastMix { auto: true, ..mix }, window, cx);
                    }
                } else {
                    this.manual(window, cx);
                }
            }),
        )
        .tooltip(t("ui.dev.auracast_mix_auto_hint"));
        div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .child(
                ui::setting_cells(cx)
                    .child(ui::cell(t("ui.dev.auracast_mix_auto"), None, auto, cx))
                    .when(mix.auto, |d| {
                        let normalize = ui::check(
                            "mix-normalize",
                            t("ui.state_on"),
                            mix.normalize,
                            false,
                            cx.listener(|this, v: &bool, window, cx| {
                                if let Some(mix) = this.mix().cloned() {
                                    this.change(AuracastMix { normalize: *v, ..mix }, window, cx);
                                }
                            }),
                        );
                        d.child(level(t("ui.dev.auracast_mix_center"), MixField::Center, cx))
                            .child(level(t("ui.dev.auracast_mix_lfe"), MixField::Lfe, cx))
                            .child(level(t("ui.dev.auracast_mix_surround"), MixField::Surround, cx))
                            .child(ui::cell(t("ui.dev.auracast_mix_normalize"), None, normalize, cx))
                    })
                    .child(self.unit_row(cx)),
            )
            .child(div().id("mix-scroll").py(theme::S2).child(grid).overflow_x_scrollbar())
            .child(ui::hint(t("ui.dev.auracast_mix_solo_hint"), cx))
            .when(show_full, |d| d.child(ui::hint(t("ui.dev.auracast_mix_full_range_hint"), cx)))
    }

    /// The new preset's name, Save, and Delete for a preset of one's own
    fn preset_tools(&self, can_save: bool, selected_mine: bool, cx: &mut Context<Self>) -> Div {
        ui::inline()
            .w_full()
            .flex_nowrap()
            .child(Input::new(&self.preset_name).aria_label(t("ui.dev.auracast_mix_preset_name")).flex_1())
            .child(
                ui::button("mix-save", t("ui.dev.auracast_mix_save"), ButtonKind::Default)
                    .icon(icon(IconName::Checkmark))
                    .disabled(!can_save)
                    .on_click(cx.listener(|this, _, window, cx| this.save_preset(window, cx))),
            )
            .when(selected_mine, |d| {
                d.child(
                    ui::button("mix-delete", t("ui.dev.auracast_mix_delete"), ButtonKind::Danger)
                        .icon(icon(IconName::Delete))
                        .on_click(cx.listener(|this, _, window, cx| this.delete_preset(window, cx))),
                )
            })
    }

    /// The delays' unit
    fn unit_row(&self, cx: &mut Context<Self>) -> Div {
        let this = cx.entity().downgrade();
        let unit = ui::segmented(
            "mix-unit",
            &self.unit,
            vec![Choice::new(Unit::Ms, t("ui.dev.auracast_mix_ms")), Choice::new(Unit::M, t("ui.dev.auracast_mix_m"))],
            move |v: &Unit, window, cx| {
                let v = *v;
                let _ = this.update(cx, |m, cx| {
                    m.unit = v;
                    m.sync_fields(window, cx);
                    cx.notify();
                });
            },
        );
        ui::cell(t("ui.dev.auracast_mix_unit"), None, unit, cx)
    }

    /// A broadcast without a matrix (stereo, mono, split): the fronts' EQ
    /// and, but for mono, their stereo width after the usual downmix; None
    /// until the state is read
    pub fn plain_section(&mut self, mono: bool, cx: &mut Context<Self>) -> Option<Div> {
        let st = self.state.clone()?;
        Some(
            ui::section(t("ui.dev.auracast_plain"), None, cx)
                .child(ui::hint(t("ui.dev.auracast_plain_hint"), cx))
                .child(self.eq_rows(&st, cx))
                .when(!mono, |d| {
                    d.child(self.width_front_rows(&st.mix, cx)).child(ui::hint(t("ui.dev.mix_width_hint"), cx))
                }),
        )
    }

    /// The mixer's section with `children` (the broadcast's own settings) at
    /// the top of the frame; None until its state is read
    pub fn section(&mut self, children: Vec<AnyElement>, cx: &mut Context<Self>) -> Option<Div> {
        let st = self.state.clone()?;
        let mix = &st.mix;
        let builtin: Vec<&str> = st.presets.iter().filter(|p| p.builtin).map(|p| p.name.as_str()).collect();
        let preset_name = self.preset_name.read(cx).value().to_string();
        let can_save = can_save_preset(&preset_name, &builtin);
        let selected_mine = st.presets.iter().any(|p| p.name == self.preset && !p.builtin);

        let mut presets = vec![Choice::new(String::new(), t("ui.dev.auracast_mix_preset_pick")).disabled(true)];
        presets.extend(st.presets.iter().map(|p| {
            let group = if p.builtin { t("ui.dev.auracast_mix_builtin") } else { t("ui.dev.auracast_mix_mine") };
            Choice::new(p.name.clone(), preset_label(&p.name, p.builtin)).group(group)
        }));
        let this = cx.entity().downgrade();
        let preset_select = ui::select_labelled(
            "mix-preset",
            t("ui.dev.auracast_mix_preset"),
            &self.preset,
            presets,
            false,
            move |v: &String, window, cx| {
                let v = v.clone();
                let _ = this.update(cx, |m, cx| m.choose_preset(&v, window, cx));
            },
        );

        let tws = self.tws();
        let live_hint = match (tws, st.live) {
            (false, true) => t("ui.dev.auracast_mix_live"),
            (false, false) => t("ui.dev.auracast_mix_next"),
            (true, true) => t("ui.dev.tws_mix_live"),
            (true, false) => t("ui.dev.tws_mix_next"),
        };
        let enabled_row = tws.then(|| {
            ui::toggle(
                "mix-enabled",
                t("ui.dev.tws_mix_enabled"),
                Some(t("ui.dev.tws_mix_enabled_hint").into()),
                st.enabled,
                false,
                cx.listener(|this, v: &bool, window, cx| this.set_enabled(*v, window, cx)),
                cx,
            )
        });
        let title = if tws { t("ui.dev.tws_mix") } else { t("ui.dev.auracast_mix") };
        let section = ui::section(title, None, cx)
            .children(children)
            .children(enabled_row)
            .child(ui::hint(live_hint, cx))
            .child(
                ui::setting_cells(cx).child(ui::cell(t("ui.dev.auracast_mix_preset"), None, preset_select, cx)).child(
                    ui::cell(
                        t("ui.dev.auracast_mix_preset_name"),
                        None,
                        self.preset_tools(can_save, selected_mine, cx),
                        cx,
                    )
                    // The name takes the rest of the line
                    .flex_1()
                    .min_w(px(320.)),
                ),
            )
            .child(self.matrix_part(&st, cx))
            .child(self.width_rows(
                mix,
                st.rear && matches!(st.sub, AuracastSub::None | AuracastSub::Surround) && !tws,
                cx,
            ))
            .when(st.sub != AuracastSub::None, |d| d.child(self.crossover_rows(mix, cx)))
            .when(!tws, |d| d.child(self.eq_rows(&st, cx)))
            .when(!st.rear && !tws, |d| d.child(ui::hint(t("ui.dev.auracast_mix_no_rear"), cx)));
        Some(section)
    }
}

/// A part of the mixer's settings that a block of the signal chain opens
#[derive(Clone, PartialEq, Debug)]
pub(crate) enum MixPart {
    Matrix,
    /// A pair's width: the front's, or the rear's
    Width {
        rear: bool,
    },
    /// The fronts' high pass and the subwoofer's low pass, or (`rear`)
    /// 5.1's rear's high pass
    Crossover {
        rear: bool,
    },
    /// The delay and the polarity of these outputs
    Outputs(Vec<usize>),
}

fn width_percents() -> Vec<Choice<u32>> {
    WIDTH_CHOICES.iter().map(|p| Choice::new(*p, format!("{p} %"))).collect()
}

fn width_splits() -> Vec<Choice<u32>> {
    WIDTH_SPLIT_CHOICES.iter().map(|hz| Choice::new(*hz, format!("{hz} Hz"))).collect()
}

#[cfg(test)]
mod interaction_tests;

//! Developer > Tools > Bit rate test (issue #897): the A2DP stream that
//! plays steps through bit rates (rate_test.start), each for a while, and
//! the table shows the drops of each, the first seconds apart from steady
//! playback (Snapshot.rate_test). The steps come from the core's plan for
//! the stream (rate_test.plan), or the field. The results copy as a text
//! table for an issue; the log has the same.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Div, Entity, FontWeight, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use ipc::{Method, RateTestPlan, RateTestState, Snapshot};
use ui_model::i18n::t;
use ui_model::view::rate_test::{
    COLUMNS, LONG_SECS, LONG_SECS_DEFAULT, STEP_SECS, STEP_SECS_DEFAULT, parse_steps, row_cells, secs_label, status,
    steps_fit, steps_hint,
};

use crate::app::{self, NoticeKind};
use crate::core::Core;
use crate::host;
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, ButtonKind, Choice, IconName, icon};

pub struct RateTest {
    core: Entity<Core>,
    steps: Entity<InputState>,
    step_secs: u32,
    long_secs: u32,
    /// The plan for the stream that plays, and what it was asked for (the
    /// stream's codec, rate and packet size); Err: the core's reason
    plan: Option<Result<RateTestPlan, String>>,
    plan_for: String,
    busy: bool,
    _subs: Vec<Subscription>,
}

/// What the plan depends on: the A2DP stream's codec, rate and packet size
fn plan_key(snap: &Snapshot) -> String {
    match &snap.stream.info {
        Some(i) if snap.stream.state == ipc::StreamState::Streaming => {
            format!("{}/{}/{}", i.codec, i.sample_rate, i.details.as_ref().map_or(0, |d| d.mtu))
        }
        _ => String::new(),
    }
}

impl RateTest {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> RateTest {
        let core = app::core(cx);
        let steps = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![
            cx.observe(&core, |this, _, cx| this.refresh_plan(cx)),
            cx.subscribe(&steps, |_, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        let mut this = RateTest {
            core,
            steps,
            step_secs: STEP_SECS_DEFAULT,
            long_secs: LONG_SECS_DEFAULT,
            plan: None,
            plan_for: "-".into(),
            busy: false,
            _subs: subs,
        };
        this.refresh_plan(cx);
        this
    }

    fn state(&self, cx: &App) -> Option<RateTestState> {
        self.core.read(cx).snap().and_then(|s| s.rate_test.clone())
    }

    /// Asks for the plan again when the stream changed; the steps field
    /// takes its steps
    fn refresh_plan(&mut self, cx: &mut Context<Self>) {
        let key = self.core.read(cx).snap().map(plan_key).unwrap_or_default();
        if key == self.plan_for {
            cx.notify();
            return;
        }
        self.plan_for = key;
        let task = app::request::<RateTestPlan>(Method::RateTestPlan, cx);
        cx.spawn(async move |this: WeakEntity<RateTest>, cx: &mut AsyncApp| {
            let result = task.await.map_err(|e| app::error_text(&e));
            let _ = this.update(cx, |this, cx| {
                this.plan = Some(result);
                cx.notify();
            });
        })
        .detach();
    }

    /// The steps typed, checked against the plan: Ok(None) for the plan's
    fn typed_steps(&self, cx: &App) -> Result<Option<Vec<u32>>, String> {
        let text = self.steps.read(cx).value().to_string();
        let steps = parse_steps(&text).map_err(|_| t("rate_test.bad_steps"))?;
        match (&steps, &self.plan) {
            (Some(s), Some(Ok(p))) if !steps_fit(p, s) => Err(t("rate_test.bad_steps")),
            _ => Ok(steps),
        }
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        let Ok(steps) = self.typed_steps(cx) else { return };
        self.busy = true;
        cx.notify();
        let method = Method::RateTestStart { steps, step_secs: self.step_secs, long_secs: self.long_secs };
        let task = app::run(app::request::<RateTestState>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<RateTest>, cx: &mut AsyncApp| {
            task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn stop(&mut self, cx: &mut Context<Self>) {
        self.busy = true;
        cx.notify();
        let task = app::run(app::request::<serde_json::Value>(Method::RateTestStop, cx), cx);
        cx.spawn(async move |this: WeakEntity<RateTest>, cx: &mut AsyncApp| {
            task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    fn copy(&mut self, cx: &mut Context<Self>) {
        if let Some(s) = self.state(cx) {
            host::copy_text(s.text, cx);
            app::notify(t("rate_test.copied"), NoticeKind::Info, cx);
        }
    }

    fn controls(&self, running: bool, cx: &mut Context<Self>) -> Div {
        let plan = self.plan.as_ref().and_then(|p| p.as_ref().ok());
        let typed = self.typed_steps(cx);
        let error = typed.as_ref().err().map(|e| SharedString::from(e.clone()));
        let off = running || self.busy || plan.is_none();
        let field = div().w(px(320.)).child(
            Input::new(&self.steps).aria_label(t("rate_test.steps")).font_family(theme::FONT_MONO).disabled(off),
        );
        let this = cx.weak_entity();
        let step_choices = STEP_SECS.iter().map(|&s| Choice::new(s, secs_label(s))).collect();
        let step = ui::select("rate-test-step-secs", &self.step_secs, step_choices, off, move |v: &u32, _, cx| {
            let v = *v;
            let _ = this.update(cx, |this, cx| {
                this.step_secs = v;
                cx.notify();
            });
        });
        let this = cx.weak_entity();
        let long_choices = LONG_SECS.iter().map(|&s| Choice::new(s, secs_label(s))).collect();
        let long = ui::select("rate-test-long-secs", &self.long_secs, long_choices, off, move |v: &u32, _, cx| {
            let v = *v;
            let _ = this.update(cx, |this, cx| {
                this.long_secs = v;
                cx.notify();
            });
        });
        let button = if running {
            ui::button("rate-test-stop", t("receiver.stop"), ButtonKind::Default)
                .disabled(self.busy)
                .on_click(cx.listener(|this, _, _, cx| this.stop(cx)))
        } else {
            ui::button("rate-test-start", t("receiver.start"), ButtonKind::Strong)
                .disabled(off || typed.is_err())
                .on_click(cx.listener(|this, _, _, cx| this.start(cx)))
        };
        let hint = plan.map(|p| SharedString::from(steps_hint(p)));
        div()
            .flex()
            .flex_col()
            .gap(theme::S3)
            .child(ui::field_stacked(t("rate_test.steps"), hint, error, field, cx))
            .child(ui::setting_cells(cx).child(ui::cell(t("rate_test.step_time"), None, step, cx)).child(ui::cell(
                t("rate_test.long_run"),
                None,
                long,
                cx,
            )))
            .child(div().flex().child(button))
    }

    fn results(&self, s: &RateTestState, cx: &mut Context<Self>) -> Div {
        let p = *cx.palette();
        let running = s.running();
        let cell = |text: String| div().flex_1().min_w(px(64.)).child(text);
        let head = div()
            .flex()
            .gap(theme::S2)
            .py(theme::S1)
            .font_weight(FontWeight::SEMIBOLD)
            .children(COLUMNS.iter().map(|k| cell(t(k))));
        let last = s.rows.len().saturating_sub(1);
        let body = s.rows.iter().enumerate().map(|(i, r)| {
            let cells = row_cells(s.unit, r, running && i == last);
            div()
                .flex()
                .gap(theme::S2)
                .py(theme::S1)
                .border_t_1()
                .border_color(p.border)
                .font_family(theme::FONT_MONO)
                .children(cells.into_iter().map(cell))
        });
        let copy = ui::button("rate-test-copy", t("rate_test.copy"), ButtonKind::Subtle)
            .icon(icon(IconName::Copy))
            .disabled(running || s.text.is_empty())
            .on_click(cx.listener(|this, _, _, cx| this.copy(cx)));
        ui::section(format!("{} · {}", t("rate_test.results"), s.codec), Some(copy.into_any_element()), cx)
            .child(ui::alert("rate-test-status", status(s), false).child(status(s)))
            .child(div().flex().flex_col().child(head).children(body))
            .child(ui::hint(t("rate_test.columns_hint"), cx))
    }
}

impl Render for RateTest {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = self.state(cx);
        let running = state.as_ref().is_some_and(RateTestState::running);
        let mut head = ui::section(t("ui.dev.rate_test"), None, cx);
        match &self.plan {
            Some(Ok(p)) => head = head.child(ui::muted(p.codec.clone(), cx)),
            Some(Err(e)) => head = head.child(ui::muted(e.clone(), cx)),
            None => {}
        }
        let head = head.child(self.controls(running, cx));
        div()
            .flex()
            .flex_col()
            .gap(theme::S4)
            .w_full()
            .child(head)
            .when_some(state, |d, s| d.child(self.results(&s, cx)))
    }
}

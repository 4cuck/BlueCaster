//! Developer > TWS: the shift between the left and the right earbud of the
//! LE Audio stream that plays, set by ear. Not a setting: how far apart
//! the earbuds start differs from one stream to the next, so it is back at
//! 0 when the stream is set up again (the core's, which says so).

use std::time::{Duration, Instant};

use gpui_kit::component::Disableable as _;
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription,
    Task, WeakEntity, Window, div, px,
};
use ipc::{LeStreamInfo, Method, Snapshot, StreamState};
use ui_model::i18n::t;
use ui_model::t;

use crate::app;
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, ButtonKind};

/// Either way (us)
const MAX: i32 = 100_000;
/// The slider's step and the fine buttons' (us): the ear notices a few
const FINE: i32 = 100;
/// Requests while dragging at most this often
const EVERY: Duration = Duration::from_millis(100);

/// The LE Audio stream to a device that plays
fn playing_le(snap: &Snapshot) -> Option<&LeStreamInfo> {
    let s = &snap.stream;
    let le = s.info.as_ref()?.le.as_ref()?;
    (s.state == StreamState::Streaming && s.broadcast.is_none()).then_some(le)
}

/// Its shift (us; positive: the left channel later, the sound
/// moves to the right)
fn in_force(snap: &Snapshot) -> Option<i32> {
    playing_le(snap).map(|le| le.channel_shift_us)
}

/// `v` in the slider's steps
fn steps(v: i32) -> i32 {
    (f64::from(v) / f64::from(FINE)).round() as i32
}

/// "Left +5.0 ms", "Left +6.25 ms" between the slider's steps; 0: "0 ms"
fn text(v: i32) -> String {
    let ms = f64::from(v.abs()) / 1000.0;
    let ms = if v % FINE == 0 { format!("{ms:.1}") } else { format!("{ms:.2}") };
    match v {
        0 => "0 ms".to_owned(),
        1.. => t!("ui.dev.shift_left", ms),
        _ => t!("ui.dev.shift_right", ms),
    }
}

/// The size of `v` in the codec's frames ("1.0 frames"); without a stream
/// (`frame` 0) none
fn frames_text(v: i32, frame: i32) -> String {
    let n = if frame > 0 { f64::from(v.abs()) / f64::from(frame) } else { 0.0 };
    t!("ui.dev.shift_frames", format!("{n:.1}"))
}

pub struct ChannelShift {
    slider: Entity<SliderState>,
    /// What was set here, until the core says the same
    held: Option<i32>,
    last_sent: Option<Instant>,
    pending: Option<Task<()>>,
    release: Option<Task<()>>,
    _subs: Vec<Subscription>,
}

impl ChannelShift {
    pub fn new(cx: &mut Context<Self>) -> ChannelShift {
        let slider =
            cx.new(|_| SliderState::new().min(steps(-MAX) as f32).max(steps(MAX) as f32).step(1.0).default_value(0.0));
        let subs = vec![
            cx.observe(&app::core(cx), |_, _, cx| cx.notify()),
            cx.subscribe(&slider, |this: &mut Self, _, ev: &SliderEvent, cx| match ev {
                SliderEvent::Change(v) => this.set(v.end().round() as i32 * FINE, cx),
                SliderEvent::Release(_) => {}
            }),
        ];
        ChannelShift { slider, held: None, last_sent: None, pending: None, release: None, _subs: subs }
    }

    fn shown(&self, cx: &gpui_kit::App) -> Option<i32> {
        let now = app::core(cx).read(cx).snap().and_then(in_force)?;
        Some(self.held.unwrap_or(now))
    }

    fn set(&mut self, v: i32, cx: &mut Context<Self>) {
        let v = v.clamp(-MAX, MAX);
        self.held = Some(v);
        cx.notify();
        // The core's value again once its answer is in: a stream set up
        // meanwhile is at 0
        self.release = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |this, cx| {
                this.held = None;
                cx.notify();
            });
        }));
        let go = move |this: &mut ChannelShift, cx: &mut Context<Self>| {
            this.last_sent = Some(cx.background_executor().now());
            // A failure shows as the slider coming back
            drop(app::request::<serde_json::Value>(Method::StreamSetChannelShift { shift_us: v }, cx));
        };
        self.pending = None;
        let now = cx.background_executor().now();
        let since = self.last_sent.map_or(Duration::MAX, |t| now.saturating_duration_since(t));
        let Some(wait) = EVERY.checked_sub(since).filter(|w| !w.is_zero()) else {
            go(self, cx);
            return;
        };
        self.pending = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| go(this, cx));
        }));
    }
}

impl Render for ChannelShift {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let shown = self.shown(cx);
        let off = shown.is_none();
        let v = shown.unwrap_or(0);
        if self.slider.read(cx).value().end().round() as i32 != steps(v) {
            self.slider.update(cx, |s, cx| s.set_value(steps(v) as f32, window, cx));
        }
        let p = *cx.palette();
        let label = t("ui.dev.shift");
        let step = |id: &'static str, text: String, by: i32, cx: &mut Context<Self>| {
            // A whole frame that no longer fits is no frame: not cut short
            let no = off || by == 0 || (by.abs() > FINE && (v + by).abs() > MAX);
            ui::button(id, text, ButtonKind::Default).disabled(no).on_click(cx.listener(move |this, _, _, cx| {
                if let Some(v) = this.shown(cx) {
                    this.set(v + by, cx);
                }
            }))
        };
        let reset = ui::button("channel-shift-reset", t("ui.dev.shift_reset"), ButtonKind::Default)
            .disabled(v == 0)
            .on_click(cx.listener(|this, _, _, cx| this.set(0, cx)));
        // Earbuds that start out of step are often whole frames apart
        let frame = app::core(cx).read(cx).snap().and_then(playing_le).map_or(0, |le| le.frame_us as i32);
        let frame_less = step("channel-shift-frame-less", t!("ui.dev.shift_frame", "\u{2212}1"), -frame, cx);
        let frame_more = step("channel-shift-frame-more", t!("ui.dev.shift_frame", "+1"), frame, cx);
        let less = step("channel-shift-less", "\u{2212}0.1".into(), -FINE, cx);
        let more = step("channel-shift-more", "+0.1".into(), FINE, cx);
        // The same sound on both sides: the centre is easy to hear
        let mono = app::core(cx).read(cx).snap().and_then(playing_le).is_some_and(|le| le.mono);
        let mono = ui::check("channel-shift-mono", t("ui.dev.auracast_mono"), mono, off, |on, _, cx| {
            app::send(Method::StreamSetMono { mono: *on }, cx);
        });
        let actions = div().flex().items_center().gap(theme::S4).child(mono).child(reset);
        ui::section(label.clone(), Some(actions.into_any_element()), cx)
            .child(ui::hint(t(if off { "ui.dev.shift_off" } else { "ui.dev.shift_hint" }), cx))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme::S3)
                    .child(frame_less)
                    .child(less)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(Slider::new(&self.slider).disabled(off).accessibility_label(label)),
                    )
                    .child(more)
                    .child(frame_more)
                    // Wide enough for both sides' texts: the slider keeps
                    // its width
                    .child(
                        div()
                            .w(px(170.))
                            .text_right()
                            .text_color(p.text_2)
                            .child(text(v))
                            .child(div().text_size(theme::FS_SMALL).child(frames_text(v, frame))),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::TestAppContext;

    use super::*;
    use crate::testing::{Harness, snapshot};

    #[test]
    fn a_whole_frame_is_shown_as_it_is() {
        assert_eq!(text(6250), t!("ui.dev.shift_left", "6.25"));
        assert_eq!(text(-6300), t!("ui.dev.shift_right", "6.3"));
        assert_eq!(text(0), "0 ms");
        assert_eq!(frames_text(-6250, 6250), t!("ui.dev.shift_frames", "1.0"));
        assert_eq!(frames_text(15_000, 10_000), t!("ui.dev.shift_frames", "1.5"));
        assert_eq!(frames_text(0, 0), t!("ui.dev.shift_frames", "0.0"));
        assert_eq!((steps(MAX), steps(-6250)), (1000, -63));
    }

    #[gpui_kit::test]
    fn the_shift_is_the_running_le_streams_and_at_zero_for_the_next(cx: &mut TestAppContext) {
        let mut h = Harness::start(cx, snapshot());
        let shift = cx.update(|cx| cx.new(ChannelShift::new));
        // Nothing plays
        assert_eq!(cx.read(|cx| shift.read(cx).shown(cx)), None);
        let stream = |us: i32| {
            serde_json::json!({
                "codec": "LC3", "bitrate_kbps": 192, "sample_rate": 48000, "channels": 2, "source_sample_rate": 48000,
                "source_channels": 2, "source_bits": 32, "requested_codec": null, "requested_in_use": false,
                "le": {"preset": "48_4_2", "frame_us": 10000, "octets": 120, "cis": 2, "devices": 1,
                       "low_latency": false, "summary": "", "channel_shift_us": us}})
        };
        h.edit(cx, |s| {
            s["stream"]["state"] = serde_json::json!("streaming");
            s["stream"]["info"] = stream(0);
        });
        assert_eq!(cx.read(|cx| shift.read(cx).shown(cx)), Some(0));
        // Set by ear: sent in us, within the range
        cx.update(|cx| shift.update(cx, |s, cx| s.set(140_000, cx)));
        h.settle(cx);
        assert!(h.methods().iter().any(|m| m == "stream.set_channel_shift"));
        h.edit(cx, |s| s["stream"]["info"] = stream(-5300));
        cx.update(|cx| shift.update(cx, |s, _| s.held = None));
        assert_eq!(cx.read(|cx| shift.read(cx).shown(cx)), Some(-5300));
        // The stream set up anew
        h.edit(cx, |s| s["stream"]["info"] = stream(0));
        assert_eq!(cx.read(|cx| shift.read(cx).shown(cx)), Some(0));
    }
}

//! Measurements (Developer screen): the test signal that streams of the
//! test tone play (measure.set_signal; the CLI's --test-signal), and WAV
//! files of it saved in the user's BlueCaster folder (`measurements`) to
//! play through any player or record on another device. The form's rules
//! are in ui_model::view::measure, the samples in test_signal.
//!
//! Below them: the spectrum of what the stream sends (measure.spectrum, 10
//! times a second while it streams) with a sonogram of the last seconds;
//! its bands and FFT length are chosen there, and it can be off (nothing
//! asked, the core keeps no samples). With a recorder chosen (a recording
//! device of Windows: a microphone at the headphones, measure.record) the
//! output shows below the input, with their difference and the delay.
//!
//! The Developer screen makes it with `cx.new(|cx| Measure::new(window, cx))`.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncWindowContext, Context, Entity, IntoElement, ParentElement as _, Render,
    SharedString, Styled as _, WeakEntity, Window, div, px, relative,
};
use ipc::{
    AudioDevice, HeadsetMicMode, MeasureAnalysis, MeasureMic, MeasureRecorder, MeasureSecondOutput, MeasureSpectrum,
    Method, Profile, StreamState,
};
use test_signal::{Channels, Signal};
use ui_model::i18n::t;
use ui_model::t;
use ui_model::view::measure::{
    DIFF_RANGE_DB, DifferenceHold, LEVELS, SONOGRAM_ROWS, SPECTRUM_BANDS, SPECTRUM_DEFAULT_BANDS,
    SPECTRUM_DEFAULT_FFT_LEN, SPECTRUM_FFT_LENS, SPECTRUM_KEY_MARKS_HZ, SPECTRUM_MARKS_HZ, WAV_DEFAULT_RATE,
    WAV_DEFAULT_SECONDS, WAV_FOLDER, WAV_RATES, WAV_SECONDS, axis_hz, build, db_field, default_params, diff_y,
    fft_resolution, fields, freq_x, hz_field, kinds, level_of, level_y, params_of, saves_wav, scope_xy, sonogram_row,
    sonogram_runs, takes_level, wav_name,
};
use ui_model::view::measure_summary::{
    DEFAULT_EDGE_DB, EDGE_DBS, Stat, SummaryAcc, codec_band, edge_text, hz_short, log_line as summary_log_line,
};

use crate::app;
use crate::host;
use crate::theme::{self, ActivePalette as _};
use crate::ui::charts::{Mark, ViewBox, plot};
use crate::ui::{self, BannerKind, ButtonKind, Choice, IconName, icon};

/// The microphone pre-gain's steps (dB; pipeline::mic_monitor's range)
fn pipeline_gain_steps() -> impl Iterator<Item = i8> {
    (-12..=30).step_by(2)
}

/// The monitor's level steps (dB)
const MONITOR_STEPS: [i8; 12] = [-30, -24, -18, -15, -12, -9, -6, -3, 0, 3, 6, 12];

/// How often the spectrum is asked for
const SPECTRUM_EVERY: Duration = Duration::from_millis(100);

/// How the spectrum is analysed: kept while the app runs (the tab is made
/// again each time it opens)
#[derive(Clone, Copy, PartialEq)]
struct Analysis {
    on: bool,
    bands: u32,
    fft_len: u32,
    /// The output less the input shows (with a recorder)
    diff: bool,
    /// The XY scopes show
    xy: bool,
    /// Where the summary's band ends (dB under its middle)
    edge_db: u32,
}

static ANALYSIS: Mutex<Analysis> = Mutex::new(Analysis {
    on: true,
    bands: SPECTRUM_DEFAULT_BANDS,
    fft_len: SPECTRUM_DEFAULT_FFT_LEN,
    diff: true,
    xy: true,
    edge_db: DEFAULT_EDGE_DB,
});

fn analysis() -> Analysis {
    *ANALYSIS.lock().unwrap_or_else(|e| e.into_inner())
}

fn set_analysis(change: impl FnOnce(&mut Analysis)) {
    change(&mut ANALYSIS.lock().unwrap_or_else(|e| e.into_inner()));
}

/// Parameter fields a kind has at most (sweep: from, to, seconds)
const MAX_FIELDS: usize = 3;

pub struct Measure {
    /// The signal the core plays for the test tone (its text), once known
    current: Option<String>,
    /// The stream streaming plays the signal (measure.playing), once known
    playing: Option<bool>,
    /// measure.play is under way
    switching: bool,
    kind: &'static str,
    params: Vec<Entity<InputState>>,
    level: Option<i32>,
    channels: Channels,
    swap: bool,
    invert: bool,
    mono: bool,
    /// profile.set_headset_mic is under way
    mic_switching: bool,
    /// The microphone turned on here: its profile and the settings it had,
    /// put back when it is turned off or the tab closes (the switch is for
    /// the measurement, not a setting of the profile)
    mic_restore: Option<(String, MicSettings)>,
    rate: u32,
    seconds: u32,
    saving: bool,
    /// The last analysis (None: none yet, or off) and each side's sonogram
    /// rows, newest first
    analysis: Option<MeasureAnalysis>,
    sonogram_in: VecDeque<Vec<f32>>,
    sonogram_out: VecDeque<Vec<f32>>,
    sonogram_mic: VecDeque<Vec<f32>>,
    /// The headset microphone's monitor, recording and pre-gain as the
    /// core last said, a change of them under way, and the loudest RMS
    /// seen since it opened (dBFS)
    mic_tools: MeasureMic,
    mic_tools_busy: bool,
    mic_loudest: Option<f32>,
    /// The recording devices to choose from, the one recording (its id),
    /// and measure.record under way
    recorders: Vec<AudioDevice>,
    /// Windows' output devices, for the second output, and the one chosen
    outputs: Vec<AudioDevice>,
    second: Option<String>,
    second_switching: bool,
    /// Windows' devices as last read (read again when they change)
    audio_key: String,
    recorder: Option<String>,
    recorder_switching: bool,
    /// The output less the input, band by band, as seen so far
    hold: DifferenceHold,
    /// The summary's averages since the settings (their fingerprint) last
    /// changed, when that was, and when the log last had a line of it
    summary: SummaryAcc,
    settings_key: String,
    summary_since: Instant,
    logged_at: Instant,
    /// The recorder's own delay (ms), taken off the measured one
    recorder_ms: Entity<InputState>,
    /// The last WAV saved (its path), or why it was not
    saved: Option<Result<String, String>>,
}

impl Measure {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Measure {
        let params: Vec<Entity<InputState>> = (0..MAX_FIELDS)
            .map(|_| {
                let input = cx.new(|cx| InputState::new(window, cx));
                cx.subscribe(&input, |_: &mut Measure, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        cx.notify();
                    }
                })
                .detach();
                input
            })
            .collect();
        let recorder_ms = cx.new(|cx| InputState::new(window, cx).default_value("0"));
        cx.subscribe(&recorder_ms, |_: &mut Measure, _, ev: &InputEvent, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        })
        .detach();
        let this = Measure {
            current: None,
            playing: None,
            switching: false,
            kind: "tone",
            params,
            level: None,
            channels: Channels::Both,
            swap: false,
            invert: false,
            mono: false,
            mic_switching: false,
            mic_restore: None,
            rate: WAV_DEFAULT_RATE,
            seconds: WAV_DEFAULT_SECONDS,
            saving: false,
            analysis: None,
            sonogram_in: VecDeque::new(),
            sonogram_out: VecDeque::new(),
            sonogram_mic: VecDeque::new(),
            mic_tools: MeasureMic { monitor_db: -6, ..MeasureMic::default() },
            mic_tools_busy: false,
            mic_loudest: None,
            recorders: Vec::new(),
            outputs: Vec::new(),
            second: None,
            second_switching: false,
            audio_key: crate::ui::audio_devices_key(app::core(cx).read(cx).snap()),
            recorder: None,
            recorder_switching: false,
            hold: DifferenceHold::default(),
            summary: SummaryAcc::default(),
            settings_key: String::new(),
            summary_since: Instant::now(),
            logged_at: Instant::now(),
            recorder_ms,
            saved: None,
        };
        // The form starts as the core's signal
        let task = app::request::<String>(Method::MeasureSignal, cx);
        cx.spawn_in(window, async move |this: WeakEntity<Measure>, cx: &mut AsyncWindowContext| {
            let Ok(text) = task.await else { return };
            let _ = this.update_in(cx, |this, window, cx| {
                if let Ok(s) = Signal::parse(&text) {
                    this.show(&s, window, cx);
                }
                this.current = Some(text);
                cx.notify();
            });
        })
        .detach();
        this.refresh_playing(cx);
        this.read_recorders(cx);
        // The microphone's state is the stream's; a device plugged in or
        // out shows in the list of recorders
        cx.observe(&app::core(cx), |this: &mut Measure, core, cx| {
            let key = crate::ui::audio_devices_key(core.read(cx).snap());
            if key != this.audio_key {
                this.audio_key = key;
                this.read_recorders(cx);
            }
            cx.notify();
        })
        .detach();
        // The recorder and the second output end with the tab: no
        // microphone left open, no speaker left playing the signal
        cx.on_release(|this: &mut Measure, cx| {
            app::request::<serde_json::Value>(Method::MeasureRecord { device: None }, cx).detach();
            app::request::<serde_json::Value>(Method::MeasureSecondOutput { device: None }, cx).detach();
            // Nor the microphone left in the headphones or recording
            let level_db = this.mic_tools.monitor_db;
            app::request::<serde_json::Value>(Method::MeasureMicMonitor { on: false, level_db }, cx).detach();
            app::request::<serde_json::Value>(Method::MeasureMicRecord { on: false }, cx).detach();
            if let Some(back) = this.mic_restore.take().and_then(|kept| put_back(&kept, cx)) {
                app::request::<serde_json::Value>(back, cx).detach();
            }
        })
        .detach();
        // The spectrum while the tab shows (the task ends with it)
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            loop {
                cx.background_executor().timer(SPECTRUM_EVERY).await;
                let Ok(task) = this.update(cx, |_, cx| {
                    let a = analysis();
                    a.on.then(|| {
                        let method = Method::MeasureSpectrum { bands: a.bands, fft_len: a.fft_len };
                        app::request::<MeasureAnalysis>(method, cx)
                    })
                }) else {
                    break;
                };
                let got = match task {
                    Some(task) => task.await.ok(),
                    None => None,
                };
                if this.update(cx, |this, cx| this.take_analysis(got, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        this
    }

    /// The recording devices and the output devices
    fn read_recorders(&self, cx: &mut Context<Self>) {
        let inputs = app::request::<Vec<AudioDevice>>(Method::AudioInputDevices, cx);
        let outputs = app::request::<Vec<AudioDevice>>(Method::AudioDevices, cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let inputs = inputs.await.ok();
            let outputs = outputs.await.ok();
            let _ = this.update(cx, |this, cx| {
                if let Some(list) = inputs {
                    this.recorders = list;
                }
                if let Some(list) = outputs {
                    this.outputs = list;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Also play the signal on `id` (None: stop)
    fn set_second(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.second_switching = true;
        self.second = id.clone();
        cx.notify();
        let method = Method::MeasureSecondOutput { device: id };
        let task = app::run(app::request::<Option<MeasureSecondOutput>>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let done = task.await;
            let _ = this.update(cx, |this, cx| {
                this.second_switching = false;
                this.second = done.flatten().map(|o| o.id);
                cx.notify();
            });
        })
        .detach();
    }

    /// The output device the signal also plays on
    fn second_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let choices: Vec<Choice<String>> = std::iter::once(Choice::new(String::new(), t("ui.dev.measure_second_off")))
            .chain(self.outputs.iter().map(|d| Choice::new(d.id.clone(), d.name.clone())))
            .collect();
        let value = self.second.clone().unwrap_or_default();
        let select = ui::select("measure-second", &value, choices, self.second_switching, move |id: &String, _, cx| {
            let id = (!id.is_empty()).then(|| id.clone());
            let _ = this.update(cx, |this, cx| this.set_second(id, cx));
        });
        let ended =
            self.analysis.as_ref().and_then(|a| a.second.as_ref()).is_some_and(|s| s.ended).then(|| {
                ui::banner(BannerKind::Warn, Some(t("ui.dev.measure_second_ended").into()), None, None, None, cx)
            });
        div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .child(ui::field(
                t("ui.dev.measure_second"),
                Some(t("ui.dev.measure_second_hint").into()),
                None,
                select,
                cx,
            ))
            .children(ended)
            .into_any_element()
    }

    fn take_analysis(&mut self, a: Option<MeasureAnalysis>, cx: &mut Context<Self>) {
        if a.is_none() && self.analysis.is_none() {
            return;
        }
        let answered = a.is_some();
        let a = a.unwrap_or_default();
        push_row(&mut self.sonogram_in, a.input.as_ref());
        push_row(&mut self.sonogram_out, a.output.as_ref());
        push_row(&mut self.sonogram_mic, a.mic.as_ref());
        match &a.mic {
            Some(m) => {
                let loudest = self.mic_loudest.map_or(m.rms_left, |l| l.max(m.rms_left));
                self.mic_loudest = Some(loudest);
            }
            None if answered => self.mic_loudest = None,
            None => {}
        }
        if answered && !self.mic_tools_busy {
            self.mic_tools = a.mic_tools.clone();
        }
        if let (Some(i), Some(o)) = (&a.input, &a.output) {
            self.hold.take(i, o);
        }
        if answered {
            self.follow_settings(cx);
            if a.input.is_some() {
                self.summary.take(&a);
            }
            if self.summary.takes > 0 && self.logged_at.elapsed() >= LOG_EVERY {
                self.log_summary(cx);
            }
        }
        // The second output as the core has it (stopped there: the
        // stream's own source chosen, say)
        if answered && !self.second_switching {
            self.second = a.second.as_ref().map(|s| s.id.clone());
        }
        // Recording since before the tab opened
        if self.recorder.is_none()
            && !self.recorder_switching
            && let Some(r) = &a.recorder
        {
            self.recorder = Some(r.id.clone());
        }
        self.analysis = Some(a);
        cx.notify();
    }

    /// What the measurement depends on, as text: a change starts the
    /// averages again. One line each, for the log.
    fn settings_lines(&self, cx: &App) -> Vec<String> {
        let a = analysis();
        let st = app::core(cx).read(cx).snap().map(|s| s.stream.clone()).unwrap_or_default();
        let name = |list: &[AudioDevice], id: &Option<String>| {
            id.as_ref().map_or_else(
                || "off".to_string(),
                |id| {
                    list.iter()
                        .find(|d| &d.id == id)
                        .map_or_else(|| "a device no longer listed".to_string(), |d| d.name.clone())
                },
            )
        };
        let stream = match (&st.info, st.state) {
            (Some(i), StreamState::Streaming) => {
                // (An adaptive bit rate changes by itself: not a setting)
                let kbps = if i.abr { "adaptive".to_string() } else { format!("{} kbps", i.bitrate_kbps) };
                let mut text = format!(
                    "{} {} Hz {} ch {kbps}, {}",
                    i.codec,
                    i.sample_rate,
                    i.channels,
                    st.profile.as_deref().unwrap_or("broadcast")
                );
                if let Some(le) = &i.le {
                    text.push_str(&format!(", {}", le.summary));
                }
                if let Some(v) = &st.voice {
                    text.push_str(&format!(", voice {} {} {} Hz", v.link, v.codec, v.rate));
                }
                text
            }
            _ => format!("{:?}", st.state),
        };
        let recorder = self.analysis.as_ref().and_then(|a| a.recorder.as_ref());
        vec![
            format!("signal: {}", self.current.as_deref().unwrap_or("?")),
            format!("plays in the stream: {}", if self.playing == Some(true) { "yes" } else { "no" }),
            format!("stream: {stream}"),
            format!(
                "recorder: {}{}",
                name(&self.recorders, &self.recorder),
                recorder.map_or_else(String::new, |r| format!(", {} Hz {} ch", r.rate, r.channels))
            ),
            format!("second output: {}", name(&self.outputs, &self.second)),
            format!("analysis: {} bands, FFT {}", a.bands, a.fft_len),
        ]
    }

    /// The settings changed: the averages start again (the log gets the
    /// last of them and the new settings)
    fn follow_settings(&mut self, cx: &mut Context<Self>) {
        let lines = self.settings_lines(cx);
        let key = lines.join("\n");
        if key == self.settings_key {
            return;
        }
        let first = self.settings_key.is_empty();
        self.settings_key = key;
        self.restart(if first { "start" } else { "settings changed" }, lines, cx);
    }

    /// The averages and the held difference from now on; the log gets the
    /// last summary and the settings with `why`
    fn restart(&mut self, why: &str, settings: Vec<String>, cx: &mut Context<Self>) {
        if self.summary.takes > 0 {
            self.log_summary(cx);
        }
        self.summary.clear();
        self.hold.clear();
        self.summary_since = Instant::now();
        self.logged_at = Instant::now();
        let mut lines = vec![format!("=== {why}")];
        lines.extend(settings.into_iter().map(|l| format!("  {l}")));
        lines.push(format!("  recorder delay: {} ms", self.recorder_delay(cx)));
        append_log(lines, cx);
    }

    fn log_summary(&mut self, cx: &mut Context<Self>) {
        self.logged_at = Instant::now();
        let st = app::core(cx).read(cx).snap().map(|s| s.stream.clone()).unwrap_or_default();
        let line =
            summary_log_line(&self.summary, codec_band(&st).as_ref(), self.recorder_delay(cx), analysis().edge_db);
        append_log(vec![format!("summary: {line}")], cx);
    }

    /// The recorder's delay typed in (0 when none or no number)
    fn recorder_delay(&self, cx: &App) -> f64 {
        self.recorder_ms.read(cx).value().trim().replace(',', ".").parse::<f64>().unwrap_or(0.0)
    }

    /// The summary: the averages since the settings last changed, as
    /// rows of a label and its value (one line each)
    fn summary_view(&mut self, cx: &mut Context<Self>) -> gpui_kit::Div {
        let p = cx.palette();
        let a = analysis();
        let acc = &self.summary;
        let st = app::core(cx).read(cx).snap().map(|s| s.stream.clone()).unwrap_or_default();
        let none = || "—".to_string();
        let mut rows: Vec<(String, String)> = Vec::new();
        let delay = acc.delay_ms.mean();
        rows.push((
            t("ui.dev.measure_sum_delay"),
            delay.map_or_else(none, |m| {
                t!(
                    "ui.dev.measure_sum_delay_value",
                    format!("{m:.1}"),
                    format!("{:.1}", acc.delay_ms.sd()),
                    acc.delay_ms.n
                )
            }),
        ));
        let rec = self.recorder_delay(cx);
        if rec != 0.0 {
            let net = delay.map_or_else(none, |m| t!("ui.dev.measure_sum_ms", format!("{:.1}", m - rec)));
            rows.push((t("ui.dev.measure_sum_delay_net"), net));
        }
        rows.push((
            t("ui.dev.measure_sum_codec"),
            codec_band(&st).map_or_else(
                || t("ui.dev.measure_sum_no_stream"),
                |c| t!("ui.dev.measure_sum_codec_value", c.label, hz_short(c.high_hz)),
            ),
        ));
        let r = acc.response(a.edge_db);
        rows.push((
            t!("ui.dev.measure_sum_band", a.edge_db),
            r.map_or_else(none, |r| format!("{} – {}", edge_text(r.low, true), edge_text(r.high, false))),
        ));
        rows.push((
            t("ui.dev.measure_sum_ripple"),
            r.map_or_else(none, |r| format!("+{:.1} / {:.1} dB", r.plus_db, r.minus_db)),
        ));
        let db = |s: &Stat| s.mean().map_or_else(none, |v| format!("{v:+.1} dB"));
        rows.push((t("ui.dev.measure_sum_gain"), db(&acc.gain_db)));
        rows.push((t("ui.dev.measure_sum_balance"), db(&acc.balance_db)));
        rows.push((
            t("ui.dev.measure_sum_correlation"),
            acc.out_correlation.mean().map_or_else(none, |c| format!("{c:+.2}")),
        ));
        rows.push((
            t("ui.dev.measure_sum_lag"),
            acc.out_lag_ms.mean().map_or_else(none, |l| {
                t!("ui.dev.measure_sum_lag_value", format!("{l:+.3}"), format!("{:+.0}", l * 360.0))
            }),
        ));
        rows.push((
            t("ui.dev.measure_sum_takes"),
            t!(
                "ui.dev.measure_sum_takes_value",
                acc.takes,
                format!("{:.0}", self.summary_since.elapsed().as_secs_f32())
            ),
        ));
        let table = div().flex().flex_col().gap(theme::S1).text_size(theme::FS_SMALL).children(rows.into_iter().map(
            |(label, value)| {
                // A long label or value wraps (the column is narrow)
                div()
                    .flex()
                    .gap(theme::S2)
                    .child(div().w(px(SUMMARY_LABEL_W)).flex_none().text_color(p.text_2).child(label))
                    .child(div().flex_1().min_w_0().child(value))
            },
        ));
        // The recorder's delay and the edge, then again and the log
        let this = cx.weak_entity();
        let edges = EDGE_DBS.iter().map(|&d| Choice::new(d, format!("−{d} dB"))).collect();
        let edge = ui::select("measure-edge", &a.edge_db, edges, false, move |d: &u32, _, cx| {
            let d = *d;
            set_analysis(|a| a.edge_db = d);
            let _ = this.update(cx, |_, cx| cx.notify());
        });
        let restart = ui::button("measure-summary-restart", t("ui.dev.measure_summary_restart"), ButtonKind::Subtle)
            .icon(icon(IconName::ArrowReset))
            .on_click(cx.listener(|this, _, _, cx| {
                let lines = this.settings_lines(cx);
                this.restart("started again by hand", lines, cx);
                cx.notify();
            }));
        let log = ui::button("measure-summary-log", t("ui.dev.measure_summary_log"), ButtonKind::Subtle).on_click(
            |_, _, cx| {
                let (_, dir) = ui_host::logging::local_stamp();
                host::open_folder(&dir.display().to_string(), cx);
            },
        );
        let delay_input = Input::new(&self.recorder_ms).aria_label(t("ui.dev.measure_recorder_delay")).w(px(64.));
        let labelled = |label: String, control: AnyElement| {
            div()
                .flex()
                .items_center()
                .gap(theme::S2)
                .text_size(theme::FS_SMALL)
                .child(div().w(px(SUMMARY_LABEL_W)).flex_none().text_color(p.text_2).child(label))
                .child(control)
        };
        let controls = div()
            .flex()
            .flex_col()
            .gap(theme::S2)
            .child(labelled(t("ui.dev.measure_recorder_delay"), delay_input.into_any_element()))
            .child(labelled(t("ui.dev.measure_sum_edge"), edge.into_any_element()))
            .child(div().flex().gap(theme::S2).child(restart).child(log));
        titled(t("ui.dev.measure_summary"), p).child(table).child(controls)
    }

    /// Record from `id` (None: stop)
    fn set_recorder(&mut self, id: Option<String>, cx: &mut Context<Self>) {
        self.recorder_switching = true;
        self.recorder = id.clone();
        self.sonogram_out.clear();
        self.hold.clear();
        cx.notify();
        let task = app::run(app::request::<Option<MeasureRecorder>>(Method::MeasureRecord { device: id }, cx), cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let done = task.await;
            let _ = this.update(cx, |this, cx| {
                this.recorder_switching = false;
                if done.is_none() {
                    this.recorder = None;
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn spectrum_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let p = *cx.palette();
        let a = analysis();
        let section = ui::section(t("ui.dev.measure_spectrum"), None, cx)
            .child(self.analysis_row(a, cx))
            .child(self.recorder_row(cx));
        if !a.on {
            return section.child(ui::hint(t("ui.dev.measure_spectrum_off"), cx)).into_any_element();
        }
        let an = self.analysis.clone().unwrap_or_default();
        let ended = an.recorder.as_ref().is_some_and(|r| r.ended).then(|| {
            ui::banner(BannerKind::Warn, Some(t("ui.dev.measure_recorder_ended").into()), None, None, None, cx)
        });
        let delay = (an.input.is_some() && an.output.is_some()).then(|| {
            let text = match (an.delay_ms, an.delay_match) {
                (Some(ms), Some(m)) => t!("ui.dev.measure_delay", format!("{ms:.1}"), format!("{m:.2}")),
                _ => t("ui.dev.measure_delay_none"),
            };
            div().child(text)
        });
        let input = match &an.input {
            Some(s) => side_view(t("ui.dev.measure_input"), s, &self.sonogram_in, a, false, &p),
            None => titled(t("ui.dev.measure_input"), &p).child(ui::hint(t("ui.dev.measure_spectrum_none"), cx)),
        };
        let output = match (&an.output, &self.recorder) {
            (Some(s), _) => Some(side_view(t("ui.dev.measure_output"), s, &self.sonogram_out, a, false, &p)),
            (None, Some(_)) => {
                Some(titled(t("ui.dev.measure_output"), &p).child(ui::hint(t("ui.dev.measure_output_waiting"), cx)))
            }
            (None, None) => None,
        };
        // Shown while it is on (by hand), whatever plays: the bands keep
        // what they showed last
        let diff = (a.diff && self.recorder.is_some()).then(|| {
            let bands: Vec<f32> = match self.hold.bands_hz() {
                [] => an.input.as_ref().or(an.output.as_ref()).map(|s| s.bands_hz.clone()).unwrap_or_default(),
                held => held.to_vec(),
            };
            diff_view(&bands, self.hold.levelled().as_ref(), &p)
        });
        // The XY scopes right of their side; under them, right of the
        // difference, the summary (below everything without either)
        // The headset microphone below them, on the same bands, its
        // statistics in the column right of it (a mono microphone has no
        // XY scope); the rows above keep that column so the bands line up
        let mic = an.mic.as_ref().map(|s| side_view(t("ui.dev.measure_mic_side"), s, &self.sonogram_mic, a, true, &p));
        let mic_row = mic.map(|m| side_by_side(m, Some(self.mic_stats_view(&an, &p, cx))));
        let keep_column = || (mic_row.is_some()).then(|| div());
        let xy_in =
            if a.xy { Some(xy_view(t("ui.dev.measure_xy_input"), an.input.as_ref(), &p)) } else { keep_column() };
        let xy_out = if a.xy && output.is_some() {
            Some(xy_view(t("ui.dev.measure_xy_output"), an.output.as_ref(), &p))
        } else {
            keep_column()
        };
        let summary = self.summary_view(cx);
        let beside = a.xy && diff.is_some();
        let (diff_row, summary_below) = match diff {
            Some(d) if beside => (Some(side_by_side(d, Some(summary))), None),
            d => (d.map(|d| side_by_side(d, None)), Some(summary)),
        };
        section
            .children(ended)
            .children(delay)
            .child(side_by_side(input, xy_in))
            .children(output.map(|o| side_by_side(o, xy_out)))
            .children(mic_row)
            .children(diff_row)
            .children(summary_below)
            .child(ui::hint(t("ui.dev.measure_spectrum_hint"), cx))
            .children(a.xy.then(|| ui::hint(t("ui.dev.measure_xy_hint"), cx)))
            .child(ui::hint(t("ui.dev.measure_summary_hint"), cx))
            .into_any_element()
    }

    /// The recording device the output comes from
    fn recorder_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let choices: Vec<Choice<String>> =
            std::iter::once(Choice::new(String::new(), t("ui.dev.measure_recorder_off")))
                .chain(self.recorders.iter().map(|d| Choice::new(d.id.clone(), d.name.clone())))
                .collect();
        let value = self.recorder.clone().unwrap_or_default();
        let select =
            ui::select("measure-recorder", &value, choices, self.recorder_switching, move |id: &String, _, cx| {
                let id = (!id.is_empty()).then(|| id.clone());
                let _ = this.update(cx, |this, cx| this.set_recorder(id, cx));
            });
        ui::field(t("ui.dev.measure_recorder"), Some(t("ui.dev.measure_recorder_hint").into()), None, select, cx)
            .into_any_element()
    }

    /// The spectrum on or off, its bands and FFT length
    fn analysis_row(&mut self, a: Analysis, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let on = ui::check("measure-analyse", t("ui.dev.measure_analyse"), a.on, false, move |v: &bool, _, cx| {
            let v = *v;
            set_analysis(|a| a.on = v);
            let _ = this.update(cx, |this, cx| {
                this.analysis = None;
                this.sonogram_in.clear();
                this.sonogram_out.clear();
                cx.notify();
            });
        });
        let this = cx.weak_entity();
        let band_choices = SPECTRUM_BANDS.iter().map(|&b| Choice::new(b, t!("ui.dev.measure_bands_n", b))).collect();
        let bands = ui::select("measure-bands", &a.bands, band_choices, !a.on, move |b: &u32, _, cx| {
            let b = *b;
            set_analysis(|a| a.bands = b);
            let _ = this.update(cx, |_, cx| cx.notify());
        });
        let this = cx.weak_entity();
        let fft_choices = SPECTRUM_FFT_LENS.iter().map(|&n| Choice::new(n, t!("ui.dev.measure_fft_n", n))).collect();
        let fft = ui::select("measure-fft", &a.fft_len, fft_choices, !a.on, move |n: &u32, _, cx| {
            let n = *n;
            set_analysis(|a| a.fft_len = n);
            let _ = this.update(cx, |_, cx| cx.notify());
        });
        let this = cx.weak_entity();
        let diff =
            ui::check("measure-diff", t("ui.dev.measure_difference_on"), a.diff, !a.on, move |v: &bool, _, cx| {
                let v = *v;
                set_analysis(|a| a.diff = v);
                let _ = this.update(cx, |_, cx| cx.notify());
            });
        let this = cx.weak_entity();
        let xy = ui::check("measure-xy", t("ui.dev.measure_xy_on"), a.xy, !a.on, move |v: &bool, _, cx| {
            let v = *v;
            set_analysis(|a| a.xy = v);
            let _ = this.update(cx, |_, cx| cx.notify());
        });
        ui::row()
            .justify_start()
            .gap(theme::S4)
            .child(on)
            .child(bands)
            .child(fft)
            .child(diff)
            .child(xy)
            .into_any_element()
    }

    /// The headset microphone of the stream's profile on (mode On) for the
    /// measurement, or off: the profile's own settings put back when it was
    /// turned on here, muted otherwise (its mode kept)
    fn set_mic(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(p) = Self::stream_profile(cx) else { return };
        let now = MicSettings::of(&p);
        let (here, other) = match self.mic_restore.take() {
            Some((name, kept)) if name == p.name => (Some(kept), None),
            kept => (None, kept),
        };
        // A profile left on by an earlier stream gets its settings back
        if let Some(back) = other.and_then(|kept| put_back(&kept, cx)) {
            app::request::<serde_json::Value>(back, cx).detach();
        }
        let method = if on {
            self.mic_restore = kept_for_on(&now, here).map(|kept| (p.name.clone(), kept));
            Method::ProfileSetHeadsetMic { name: Some(p.name.clone()), mode: HeadsetMicMode::On }
        } else {
            here.and_then(|kept| put_back(&(p.name.clone(), kept), cx))
                .unwrap_or(Method::ProfileSetHeadsetMic { name: Some(p.name.clone()), mode: HeadsetMicMode::Off })
        };
        self.mic_switching = true;
        cx.notify();
        let task = app::run(app::request::<serde_json::Value>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            task.await;
            let _ = this.update(cx, |this, cx| {
                this.mic_switching = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// The microphone's statistics, in the column right of its spectrum
    fn mic_stats_view(&self, an: &MeasureAnalysis, p: &theme::Palette, cx: &App) -> gpui_kit::Div {
        let voice = app::core(cx).read(cx).snap().and_then(|s| s.stream.voice.clone());
        let mic = an.mic.as_ref();
        let tools = &self.mic_tools;
        let codec = voice.as_ref().map_or_else(
            || "—".to_owned(),
            |v| {
                let name = ui_model::view::stream::voice_codec_name(&v.codec);
                let frame =
                    if v.frame_us > 0 { format!(" · {} ms", v.frame_us as f32 / 1000.0) } else { String::new() };
                format!("{name} · {}{frame}", ui_model::codecdetails::khz(v.rate))
            },
        );
        let level = mic.map_or_else(
            || "—".to_owned(),
            |m| {
                let loudest = self.mic_loudest.unwrap_or(m.rms_left);
                t!("ui.dev.measure_mic_level_value", format!("{:.1}", m.rms_left), format!("{loudest:.1}"))
            },
        );
        let frames = tools.frames.map_or_else(
            || "—".to_owned(),
            |f| {
                let all = (f.decoded + f.concealed).max(1);
                let share = format!("{:.1} %", f.concealed as f64 * 100.0 / all as f64);
                t!("ui.dev.measure_mic_frames_value", f.decoded.to_string(), f.concealed.to_string(), share)
            },
        );
        let late = tools.frames.map_or_else(|| "—".to_owned(), |f| f.late.to_string());
        let rows = [
            (t("ui.dev.measure_mic_codec"), codec),
            (t("ui.dev.measure_mic_level"), level),
            (t("ui.dev.measure_mic_frames"), frames),
            (t("ui.dev.measure_mic_late"), late),
            (t("ui.dev.measure_mic_gain"), format!("{:+} dB", tools.gain_db)),
        ];
        // As the summary's table: the label left of its value
        titled(t("ui.dev.measure_mic_stats"), p).child(
            div().flex().flex_col().gap(theme::S1).text_size(theme::FS_SMALL).children(rows.into_iter().map(
                |(label, value)| {
                    div()
                        .flex()
                        .gap(theme::S2)
                        .child(div().w(px(SUMMARY_LABEL_W)).flex_none().text_color(p.text_2).child(label))
                        .child(div().flex_1().min_w_0().child(value))
                },
            )),
        )
    }

    /// The stream's profile (the device whose microphone runs)
    fn stream_profile(cx: &App) -> Option<Profile> {
        let snap = app::core(cx).read(cx).snap()?;
        let name = snap.stream.profile.as_ref()?;
        snap.profiles.iter().find(|p| &p.name == name).cloned()
    }

    /// The device's microphone pre-gain saved (and in force at once)
    fn set_mic_gain(&mut self, db: i8, cx: &mut Context<Self>) {
        let Some(p) = Self::stream_profile(cx) else { return };
        if p.mic_gain_db == db {
            return;
        }
        self.mic_tools.gain_db = db;
        self.mic_tools_busy = true;
        cx.notify();
        let profile = ui_model::profile::normalize_profile(&Profile { mic_gain_db: db, ..p.clone() });
        let method = Method::ProfileSave { profile: Box::new(profile), original_name: Some(p.name.clone()) };
        let task = app::run(app::request::<serde_json::Value>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            task.await;
            let _ = this.update(cx, |this, cx| {
                this.mic_tools_busy = false;
                cx.notify();
            });
        })
        .detach();
    }

    /// The monitor on or off, at `level_db`
    fn set_mic_monitor(&mut self, on: bool, level_db: i8, cx: &mut Context<Self>) {
        self.mic_tools.monitor = on;
        self.mic_tools.monitor_db = level_db;
        self.mic_tools_tool(Method::MeasureMicMonitor { on, level_db }, cx);
    }

    /// A recording of the microphone starts or ends
    fn mic_record(&mut self, on: bool, cx: &mut Context<Self>) {
        self.mic_tools.recording_on = on;
        self.mic_tools_tool(Method::MeasureMicRecord { on }, cx);
    }

    fn mic_tools_tool(&mut self, method: Method, cx: &mut Context<Self>) {
        self.mic_tools_busy = true;
        cx.notify();
        let task = app::run(app::request::<MeasureMic>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let got = task.await;
            let _ = this.update(cx, |this, cx| {
                this.mic_tools_busy = false;
                if let Some(m) = got {
                    this.mic_tools = m;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The microphone's pre-gain, monitor and recording
    fn mic_tools_rows(&mut self, open: bool, cx: &mut Context<Self>) -> [AnyElement; 3] {
        let tools = self.mic_tools.clone();
        let busy = self.mic_tools_busy;
        let profile = Self::stream_profile(cx);
        // The pre-gain: the device's (shown as saved, else as in force)
        let gain = profile.as_ref().map_or(tools.gain_db, |p| p.mic_gain_db);
        let this = cx.weak_entity();
        let gain_choices = (pipeline_gain_steps()).map(|db| Choice::new(db, format!("{db:+} dB"))).collect();
        let gain_select =
            ui::select("measure-mic-gain", &gain, gain_choices, busy || profile.is_none(), move |db: &i8, _, cx| {
                let db = *db;
                let _ = this.update(cx, |this, cx| this.set_mic_gain(db, cx));
            });
        let gain_row = ui::field(
            t("ui.dev.measure_mic_gain"),
            Some(t("ui.dev.measure_mic_gain_hint").into()),
            None,
            gain_select,
            cx,
        )
        .into_any_element();
        // The monitor and its level
        let this = cx.weak_entity();
        let level = tools.monitor_db;
        let monitor = ui::check(
            "measure-mic-monitor",
            t("ui.dev.measure_mic_monitor"),
            tools.monitor,
            busy || !open,
            move |v: &bool, _, cx| {
                let v = *v;
                let _ = this.update(cx, |this, cx| this.set_mic_monitor(v, level, cx));
            },
        );
        let this = cx.weak_entity();
        let on = tools.monitor;
        let level_choices = MONITOR_STEPS.iter().map(|&db| Choice::new(db, format!("{db:+} dB"))).collect();
        let level_select =
            ui::select("measure-mic-monitor-level", &level, level_choices, busy, move |db: &i8, _, cx| {
                let db = *db;
                let _ = this.update(cx, |this, cx| this.set_mic_monitor(on, db, cx));
            });
        let monitor_row = div()
            .flex()
            .flex_col()
            .gap(theme::S1)
            .child(ui::row().justify_start().gap(theme::S4).child(monitor).child(level_select))
            .child(ui::hint(t("ui.dev.measure_mic_monitor_hint"), cx))
            .into_any_element();
        // The recording
        let button = if tools.recording_on {
            ui::button("measure-mic-record-stop", t("ui.dev.measure_mic_record_stop"), ButtonKind::Default)
                .icon(icon(IconName::MicOff))
                .disabled(busy)
                .on_click(cx.listener(|this, _, _, cx| this.mic_record(false, cx)))
        } else {
            ui::button("measure-mic-record", t("ui.dev.measure_mic_record"), ButtonKind::Default)
                .icon(icon(IconName::Mic))
                .disabled(busy || !open)
                .on_click(cx.listener(|this, _, _, cx| this.mic_record(true, cx)))
        };
        let recorded = tools.recording.as_ref().map(|name| {
            div().child(t!("ui.dev.measure_mic_recorded", name.clone(), format!("{:.1}", tools.recorded_s)))
        });
        let record_row = div()
            .flex()
            .flex_col()
            .gap(theme::S1)
            .child(ui::row().justify_start().gap(theme::S2).child(button).children(recorded))
            .child(ui::hint(t("ui.dev.measure_mic_record_hint"), cx))
            .into_any_element();
        [gain_row, monitor_row, record_row]
    }

    fn mic_section(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let (streaming, voice) = app::core(cx)
            .read(cx)
            .snap()
            .map(|s| (s.stream.state == StreamState::Streaming, s.stream.voice.clone()))
            .unwrap_or((false, None));
        let status = match &voice {
            Some(v) => t!("ui.dev.measure_mic_open", v.codec.to_uppercase(), ui_model::codecdetails::khz(v.rate)),
            None if streaming => t("ui.dev.measure_mic_closed"),
            None => t("ui.dev.measure_mic_no_stream"),
        };
        let button = if voice.is_some() {
            ui::button("measure-mic-off", t("ui.dev.measure_mic_off"), ButtonKind::Default)
                .icon(icon(IconName::MicOff))
                .disabled(self.mic_switching)
                .on_click(cx.listener(|this, _, _, cx| this.set_mic(false, cx)))
        } else {
            ui::button("measure-mic-on", t("ui.dev.measure_mic_on"), ButtonKind::Strong)
                .icon(icon(IconName::Mic))
                .disabled(self.mic_switching || !streaming)
                .on_click(cx.listener(|this, _, _, cx| this.set_mic(true, cx)))
        };
        let [gain, monitor, record] = self.mic_tools_rows(voice.is_some(), cx);
        ui::section(t("ui.dev.measure_mic"), None, cx)
            .child(ui::row().justify_start().gap(theme::S2).child(button).child(div().child(status)))
            .child(ui::hint(t("ui.dev.measure_mic_hint"), cx))
            .child(gain)
            .child(monitor)
            .child(record)
            .into_any_element()
    }

    /// Whether the stream plays the signal, as the core says
    fn refresh_playing(&self, cx: &mut Context<Self>) {
        let task = app::request::<bool>(Method::MeasurePlaying, cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let Ok(playing) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.playing = Some(playing);
                cx.notify();
            });
        })
        .detach();
    }

    /// The form's signal in place of the stream's source (`on`; chosen
    /// first), or that source back
    fn play(&mut self, on: bool, cx: &mut Context<Self>) {
        let chosen = if on { self.signal(cx).ok() } else { None };
        if on && chosen.is_none() {
            return;
        }
        self.switching = true;
        cx.notify();
        let set = chosen.map(|s| {
            app::run(app::request::<String>(Method::MeasureSetSignal { signal: Some(s.to_string()) }, cx), cx)
        });
        let this = cx.weak_entity();
        cx.spawn(async move |_: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let text = match set {
                Some(task) => match task.await {
                    Some(text) => Some(text),
                    None => {
                        let _ = this.update(cx, |this, cx| {
                            this.switching = false;
                            cx.notify();
                        });
                        return;
                    }
                },
                None => None,
            };
            let Ok(task) = this.update(cx, |_, cx| app::run(app::request::<bool>(Method::MeasurePlay { on }, cx), cx))
            else {
                return;
            };
            // (Refused: the stream reconnects, say; what plays is asked)
            let _ = task.await;
            let _ = this.update(cx, |this, cx| {
                this.switching = false;
                if text.is_some() {
                    this.current = text;
                }
                this.refresh_playing(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// The form as `s`
    fn show(&mut self, s: &Signal, window: &mut Window, cx: &mut Context<Self>) {
        let (kind, params) = params_of(s);
        self.set_kind(kind, Some(params), window, cx);
        self.level = level_of(s);
        self.channels = s.channels;
        (self.swap, self.invert, self.mono) = (s.swap, s.invert, s.mono);
    }

    /// Another kind: its fields with `params` or their defaults
    fn set_kind(
        &mut self,
        kind: &'static str,
        params: Option<Vec<String>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.kind = kind;
        let params = params.unwrap_or_else(|| default_params(kind));
        for (i, input) in self.params.iter().enumerate() {
            let v = params.get(i).cloned().unwrap_or_default();
            input.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        cx.notify();
    }

    fn values(&self, cx: &App) -> Vec<String> {
        self.params.iter().map(|i| i.read(cx).value().to_string()).collect()
    }

    /// The form's signal, or why it is not one
    fn signal(&self, cx: &App) -> Result<Signal, String> {
        build(self.kind, &self.values(cx), self.level, self.channels).map(|s| Signal {
            swap: self.swap,
            invert: self.invert,
            mono: self.mono,
            ..s
        })
    }

    /// Streams of the test tone play `s` (None: the plain test tone)
    fn choose(&mut self, s: Option<Signal>, cx: &mut Context<Self>) {
        let method = Method::MeasureSetSignal { signal: s.map(|s| s.to_string()) };
        let task = app::run(app::request::<String>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let Some(text) = task.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.current = Some(text);
                cx.notify();
            });
        })
        .detach();
    }

    /// Saves the form's signal as a WAV file in the user's folder
    fn save(&mut self, cx: &mut Context<Self>) {
        let Ok(s) = self.signal(cx) else { return };
        let (rate, seconds) = (self.rate, self.seconds);
        self.saving = true;
        self.saved = None;
        cx.notify();
        let dir = ui_host::logging::paths::user_config_dir().join(WAV_FOLDER);
        let path = dir.join(wav_name(&s, rate, seconds));
        let write = cx.background_executor().spawn(async move {
            std::fs::create_dir_all(&dir)
                .and_then(|()| std::fs::write(&path, test_signal::wav(&s, rate, f64::from(seconds))))
                .map(|()| path.display().to_string())
                .map_err(|e| {
                    // The log gets the kind of error, not the user's path
                    tracing::warn!("measurements: WAV not saved: {:?}", e.kind());
                    format!("{}: {e}", path.display())
                })
        });
        cx.spawn(async move |this: WeakEntity<Measure>, cx: &mut gpui_kit::AsyncApp| {
            let result = write.await;
            let _ = this.update(cx, |this, cx| {
                this.saving = false;
                this.saved = Some(result);
                cx.notify();
            });
        })
        .detach();
    }

    fn signal_section(&mut self, signal: &Result<Signal, String>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let kind_choices =
            kinds().into_iter().map(|k| Choice::new(k, t(&format!("ui.dev.measure_kind_{k}")))).collect();
        let kind = ui::select("measure-kind", &self.kind, kind_choices, false, move |k: &&'static str, window, cx| {
            let k = *k;
            let _ = this.update(cx, |this, cx| this.set_kind(k, None, window, cx));
        });
        let mut section = ui::section(t("ui.dev.measure_signal"), None, cx).child(ui::field(
            t("ui.dev.measure_kind"),
            Some(t(&format!("ui.dev.measure_kind_{}_hint", self.kind)).into()),
            None,
            kind,
            cx,
        ));
        for (i, (key, _)) in fields(self.kind).iter().enumerate() {
            let input = Input::new(&self.params[i]).aria_label(t(&format!("ui.dev.measure_{key}"))).w(px(120.));
            section = section.child(ui::field(t(&format!("ui.dev.measure_{key}")), None, None, input, cx));
        }
        let this = cx.weak_entity();
        let level_choices = LEVELS
            .iter()
            .map(|l| {
                let label: SharedString = match l {
                    Some(db) => format!("{db} dBFS").into(),
                    None => t("ui.dev.measure_level_default").into(),
                };
                Choice::new(*l, label)
            })
            .collect();
        let level = ui::select(
            "measure-level",
            &self.level,
            level_choices,
            !takes_level(self.kind),
            move |l: &Option<i32>, _, cx| {
                let l = *l;
                let _ = this.update(cx, |this, cx| {
                    this.level = l;
                    cx.notify();
                });
            },
        );
        let this = cx.weak_entity();
        let channel_choices =
            Channels::ALL.into_iter().map(|c| Choice::new(c, t(&format!("ui.dev.measure_ch_{}", c.name())))).collect();
        let channels = ui::select(
            "measure-channels",
            &self.channels,
            channel_choices,
            !takes_level(self.kind),
            move |c: &Channels, _, cx| {
                let c = *c;
                let _ = this.update(cx, |this, cx| {
                    this.channels = c;
                    cx.notify();
                });
            },
        );
        let text = match signal {
            Ok(s) => {
                div().font_family(theme::FONT_MONO).text_size(theme::FS_SMALL).child(s.to_string()).into_any_element()
            }
            Err(e) => ui::banner(BannerKind::Error, Some(e.clone().into()), None, None, None, cx).into_any_element(),
        };
        let current = self.current.clone().unwrap_or_default();
        let chosen = signal.as_ref().ok().map(|s| s.to_string());
        let unchanged = chosen.is_none() || chosen.as_deref() == Some(current.as_str());
        let use_it = |id: &'static str, key: &str, cx: &mut Context<Self>| {
            ui::button(id, t(key), ButtonKind::Default).icon(icon(IconName::Play)).disabled(unchanged).on_click(
                cx.listener(|this, _, _, cx| {
                    let s = this.signal(cx).ok();
                    this.choose(s, cx);
                }),
            )
        };
        // Playing in the headphones: the form's changes go to them, the
        // stop gives the stream its source back
        let playing = self.playing == Some(true);
        let play = if playing {
            ui::row()
                .justify_start()
                .gap(theme::S2)
                .child(
                    ui::button("measure-stop", t("ui.dev.measure_stop"), ButtonKind::Strong)
                        .icon(icon(IconName::Stop))
                        .disabled(self.switching)
                        .on_click(cx.listener(|this, _, _, cx| this.play(false, cx))),
                )
                .child(use_it("measure-apply", "ui.dev.measure_apply", cx))
        } else {
            ui::row().justify_start().gap(theme::S2).child(
                ui::button("measure-play", t("ui.dev.measure_play"), ButtonKind::Strong)
                    .icon(icon(IconName::Headphones))
                    .disabled(self.switching || signal.is_err())
                    .on_click(cx.listener(|this, _, _, cx| this.play(true, cx))),
            )
        };
        let buttons = (!playing).then(|| {
            ui::row().justify_start().gap(theme::S2).child(use_it("measure-use", "ui.dev.measure_use", cx)).child(
                ui::button("measure-tone", t("ui.dev.measure_plain_tone"), ButtonKind::Default)
                    .icon(icon(IconName::ArrowReset))
                    .disabled(current == Signal::default().to_string() || self.current.is_none())
                    .on_click(cx.listener(|this, _, _, cx| this.choose(None, cx))),
            )
        });
        section
            .child(ui::field(t("ui.dev.measure_level"), None, None, level, cx))
            .child(ui::field(t("ui.dev.measure_channels"), None, None, channels, cx))
            .child(self.options(cx))
            .child(ui::hint(t("ui.dev.measure_options_hint"), cx))
            .child(div().my(theme::S2).child(text))
            .child(play)
            .child(ui::hint(t("ui.dev.measure_play_hint"), cx))
            .children(buttons)
            .child(self.second_row(cx))
            .when_some(self.current.clone(), |d, c| d.child(ui::hint(t!("ui.dev.measure_current", c), cx)))
            .child(ui::hint(t("ui.dev.measure_signal_hint"), cx))
            .into_any_element()
    }

    /// Swap, antiphase and mono (in that order)
    fn options(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let switch = |id: &'static str, key: &str, on: bool, set: fn(&mut Measure, bool)| {
            let this = this.clone();
            ui::check(id, t(key), on, false, move |v: &bool, _, cx| {
                let v = *v;
                let _ = this.update(cx, |this, cx| {
                    set(this, v);
                    cx.notify();
                });
            })
        };
        ui::row()
            .justify_start()
            .gap(theme::S4)
            .child(switch("measure-swap", "ui.dev.measure_swap", self.swap, |m, v| m.swap = v))
            .child(switch("measure-invert", "ui.dev.measure_invert", self.invert, |m, v| m.invert = v))
            .child(switch("measure-mono", "ui.dev.measure_mono", self.mono, |m, v| m.mono = v))
            .into_any_element()
    }

    fn wav_section(&mut self, signal: &Result<Signal, String>, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.weak_entity();
        let rate_choices = WAV_RATES.iter().map(|&r| Choice::new(r, ui_model::codecdetails::khz(r))).collect();
        let rate = ui::select("measure-rate", &self.rate, rate_choices, false, move |r: &u32, _, cx| {
            let r = *r;
            let _ = this.update(cx, |this, cx| {
                this.rate = r;
                cx.notify();
            });
        });
        let this = cx.weak_entity();
        let seconds_choices = WAV_SECONDS.iter().map(|&s| Choice::new(s, t!("ui.dev.measure_seconds_n", s))).collect();
        let seconds = ui::select("measure-length", &self.seconds, seconds_choices, false, move |s: &u32, _, cx| {
            let s = *s;
            let _ = this.update(cx, |this, cx| {
                this.seconds = s;
                cx.notify();
            });
        });
        let save = ui::button("measure-save", t("ui.dev.measure_save"), ButtonKind::Default)
            .icon(icon(IconName::ArrowDownload))
            .disabled(signal.is_err() || self.saving || !saves_wav(self.kind))
            .on_click(cx.listener(|this, _, _, cx| this.save(cx)));
        let saved = self.saved.clone().map(|r| match r {
            Ok(path) => {
                let reveal = path.clone();
                ui::row()
                    .justify_start()
                    .gap(theme::S2)
                    .child(div().font_family(theme::FONT_MONO).text_size(theme::FS_SMALL).child(path))
                    .child(
                        ui::button("measure-show", t("ui.dev.measure_show"), ButtonKind::Subtle)
                            .icon(icon(IconName::FolderOpen))
                            .on_click(move |_, _, cx| host::reveal_path(&reveal, cx)),
                    )
                    .into_any_element()
            }
            Err(e) => ui::banner(BannerKind::Error, Some(e.into()), None, None, None, cx).into_any_element(),
        });
        ui::section(t("ui.dev.measure_wav"), None, cx)
            .child(ui::field(t("ui.dev.measure_rate"), None, None, rate, cx))
            .child(ui::field(t("ui.dev.measure_length"), None, None, seconds, cx))
            .child(ui::row().justify_start().child(save))
            .children(saved)
            .child(ui::hint(t("ui.dev.measure_wav_hint"), cx))
            .into_any_element()
    }
}

/// A profile's headset microphone settings that the microphone switch
/// changes: the mode and the mute
#[derive(Debug, Clone, PartialEq)]
struct MicSettings {
    headset_mic: String,
    muted: bool,
}

impl MicSettings {
    fn of(p: &Profile) -> Self {
        Self { headset_mic: p.headset_mic.clone(), muted: p.mic_muted }
    }

    /// As the switch's On leaves a profile: mode On, not muted
    fn is_on(&self) -> bool {
        self.headset_mic == HeadsetMicMode::On.as_str() && !self.muted
    }
}

/// The settings to put back after the switch's On, given the profile's
/// settings `now` and those kept by an earlier On: the kept ones while the
/// profile is still on, `now` when they differ from On, nothing when the
/// profile was on already
fn kept_for_on(now: &MicSettings, kept: Option<MicSettings>) -> Option<MicSettings> {
    if now.is_on() { kept } else { Some(now.clone()) }
}

/// profile.save giving profile `name` back the settings `kept`. None when
/// the profile is gone or has changed since the switch's On: the user has
/// set it otherwise, and that stays.
fn put_back((name, kept): &(String, MicSettings), cx: &App) -> Option<Method> {
    let snap = app::core(cx).read(cx).snap()?;
    let p = snap.profiles.iter().find(|p| &p.name == name)?;
    if !MicSettings::of(p).is_on() {
        return None;
    }
    let profile = ui_model::profile::normalize_profile(&Profile {
        headset_mic: kept.headset_mic.clone(),
        mic_muted: kept.muted,
        ..p.clone()
    });
    Some(Method::ProfileSave { profile: Box::new(profile), original_name: Some(name.clone()) })
}

/// A side's newest sonogram row (none: its rows cleared)
fn push_row(rows: &mut VecDeque<Vec<f32>>, s: Option<&MeasureSpectrum>) {
    match s {
        Some(s) => {
            // Other bands: the rows before do not fit
            if rows.front().is_some_and(|row| row.len() != s.left.len()) {
                rows.clear();
            }
            rows.push_front(sonogram_row(s));
            rows.truncate(SONOGRAM_ROWS);
        }
        None => rows.clear(),
    }
}

/// A block of the spectrum with its title
fn titled(title: String, p: &theme::Palette) -> gpui_kit::Div {
    div().flex().flex_col().gap(theme::S2).child(div().text_size(theme::FS_SMALL).text_color(p.text_2).child(title))
}

/// The frequency marks of a grid of bands: the usual ones and the codec
/// limits (12 / 16 / 22 kHz)
/// Marks as (Hz, place from the left 0..1)
type Marks = Vec<(f32, f64)>;

fn marks_x(bands_hz: &[f32]) -> (Marks, Marks) {
    let at = |list: &[f32]| list.iter().filter_map(|&hz| freq_x(bands_hz, hz).map(|x| (hz, x))).collect();
    (at(&SPECTRUM_MARKS_HZ), at(&SPECTRUM_KEY_MARKS_HZ))
}

/// The marks' lines: the usual ones dashed, the codec limits solid in their colour
fn mark_lines(marks: &[(f32, f64)], keys: &[(f32, f64)], p: &theme::Palette) -> Vec<Mark> {
    let v = |x: f64, color, dashed| Mark::Line { points: vec![(x, 0.0), (x, 1.0)], color, width: 1.0, dashed };
    marks.iter().map(|&(_, x)| v(x, p.border, true)).chain(keys.iter().map(|&(_, x)| v(x, p.bad, false))).collect()
}

/// The box a frequency's label is placed in
const MARK_LABEL_W: f32 = 80.0;
/// A label's gap to its line when it stands beside it
const MARK_LABEL_GAP: f32 = 3.0;

/// Where a label stands against its line
#[derive(Clone, Copy)]
enum Anchor {
    Left,
    Centre,
    Right,
}

/// The labels of the usual marks (centred on their lines), and under them
/// the codec limits'. Those are close together (12 / 16 / 22 kHz are a few
/// per cent of the width apart), so the first ends at its line, the last
/// starts at it and only the ones between are centred.
fn label_rows(marks: &[(f32, f64)], keys: &[(f32, f64)], p: &theme::Palette) -> [gpui_kit::Div; 2] {
    let row = |at: &[(f32, f64)], color, anchor: &dyn Fn(usize) -> Anchor| {
        div().relative().h(px(LABELS_H)).w_full().text_size(theme::FS_SMALL).text_color(color).children(
            at.iter().enumerate().map(|(i, &(hz, x))| {
                let label = div().absolute().w(px(MARK_LABEL_W)).flex().whitespace_nowrap().child(axis_hz(hz));
                let label = match anchor(i) {
                    Anchor::Left => label.left(px(-MARK_LABEL_W)).justify_end().pr(px(MARK_LABEL_GAP)),
                    Anchor::Centre => label.left(px(-MARK_LABEL_W / 2.0)).justify_center(),
                    Anchor::Right => label.left(px(0.)).justify_start().pl(px(MARK_LABEL_GAP)),
                };
                div().absolute().left(relative(x as f32)).w(px(0.)).child(label)
            }),
        )
    };
    let last = keys.len().saturating_sub(1);
    let key_anchor = |i: usize| match i {
        _ if keys.len() == 1 => Anchor::Centre,
        0 => Anchor::Left,
        i if i == last => Anchor::Right,
        _ => Anchor::Centre,
    };
    [row(marks, p.text_2, &|_| Anchor::Centre), row(keys, p.bad_text, &key_anchor)]
}

/// One side: its readout, spectrum (L blue, R orange, peak green) and sonogram
fn side_view(
    title: String,
    s: &MeasureSpectrum,
    sonogram: &VecDeque<Vec<f32>>,
    a: Analysis,
    mono: bool,
    p: &theme::Palette,
) -> gpui_kit::Div {
    let p = *p;
    let n = s.bands_hz.len().max(1) as f64;
    let line = |levels: &[f32], color| Mark::Line {
        points: levels.iter().enumerate().map(|(i, &db)| ((i as f64 + 0.5) / n, level_y(db))).collect(),
        color,
        width: 1.5,
        dashed: false,
    };
    let (marks, keys) = marks_x(&s.bands_hz);
    let mut lines: Vec<Mark> = [-20.0, -40.0, -60.0, -80.0]
        .iter()
        .map(|&db| Mark::Line {
            points: vec![(0.0, level_y(db)), (1.0, level_y(db))],
            color: p.border,
            width: 1.0,
            dashed: true,
        })
        .collect();
    // A mono side (the microphone): one line, and what lies above half
    // its rate shaded (the grid is the stream's)
    if mono && let Some(x) = freq_x(&s.bands_hz, s.rate as f32 / 2.0) {
        let mut fill = p.surface_2;
        fill.a = 0.8;
        lines.insert(0, Mark::Rect { x, y: 0.0, w: 1.0 - x, h: 1.0, fill, stroke: None });
    }
    lines.extend(mark_lines(&marks, &keys, &p));
    if !mono {
        lines.push(line(&s.right, p.warn));
    }
    lines.push(line(&s.left, p.accent_fill));
    if let Some(x) = freq_x(&s.bands_hz, s.peak_hz) {
        lines.push(Mark::Line { points: vec![(x, 0.0), (x, 1.0)], color: p.good, width: 1.0, dashed: false });
    }
    let chart = div().h(px(CHART_H)).w_full().child(plot(ViewBox::new(0.0, 0.0, 1.0, 1.0), lines, None).size_full());
    let [labels, key_labels] = label_rows(&marks, &keys, &p);
    // The sonogram: newest at the top, neighbours of one strength as one cell
    let rows = SONOGRAM_ROWS as f64;
    let cells: Vec<Mark> = sonogram
        .iter()
        .enumerate()
        .flat_map(|(row, levels)| {
            sonogram_runs(levels).into_iter().map(move |(at, len, v)| {
                let mut fill = p.accent_fill;
                fill.a = v.powf(1.5);
                Mark::Rect { x: at as f64, y: row as f64, w: len as f64, h: 1.0, fill, stroke: None }
            })
        })
        .chain(keys.iter().map(|&(_, x)| Mark::Line {
            points: vec![(x * n, 0.0), (x * n, rows)],
            color: p.bad,
            width: 1.0,
            dashed: false,
        }))
        .collect();
    let sonogram = div()
        .mt(px(SONOGRAM_GAP))
        .h(px(SONOGRAM_H))
        .w_full()
        .bg(p.surface_2)
        .child(plot(ViewBox::new(0.0, 0.0, n, rows), cells, None).size_full());
    let (bin_hz, window_ms) = fft_resolution(s.rate, a.fft_len);
    let rms = if mono {
        t!("ui.dev.measure_mic_rms", db_field(s.rms_left))
    } else {
        t!("ui.dev.measure_rms", db_field(s.rms_left), db_field(s.rms_right))
    };
    let readout = readout([
        t!("ui.dev.measure_peak", hz_field(s.peak_hz), db_field(s.peak_db)),
        rms,
        ui_model::codecdetails::khz(s.rate),
        t!("ui.dev.measure_resolution", format!("{bin_hz:.1}"), format!("{window_ms:.0}")),
    ]);
    titled(title, &p)
        .child(readout)
        .child(div().flex().flex_col().h(px(PLOT_H)).child(chart).child(labels).child(key_labels).child(sonogram))
}

/// A readout's parts side by side, wrapping between parts when the column
/// is narrow (none is cut off)
fn readout<const N: usize>(parts: [String; N]) -> gpui_kit::Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(theme::S4)
        .text_size(theme::FS_SMALL)
        .children(parts.into_iter().map(|part| div().whitespace_nowrap().child(part)))
}

/// A side's spectrum, its frequencies and sonogram, as tall as its XY scope
const CHART_H: f32 = 160.0;
const LABELS_H: f32 = 16.0;
const SONOGRAM_GAP: f32 = 8.0;
const SONOGRAM_H: f32 = 120.0;
const PLOT_H: f32 = CHART_H + 2.0 * LABELS_H + SONOGRAM_GAP + SONOGRAM_H;

/// A block across the width and one in the column at its right (the XY
/// scope, the summary), as wide as the scope
fn side_by_side(left: gpui_kit::Div, right: Option<gpui_kit::Div>) -> gpui_kit::Div {
    div()
        .flex()
        .items_start()
        .gap(theme::S6)
        .w_full()
        .child(div().flex_1().min_w_0().child(left))
        .children(right.map(|r| div().flex_none().w(px(PLOT_H)).child(r)))
}

/// The measurement's summary (to come): its place kept
/// The summary's labels, left of their values
const SUMMARY_LABEL_W: f32 = 130.0;
/// The measurements' log in the logs' day folder
const MEASURE_LOG: &str = "measure.log";
/// A line of the summary goes to the log this often
const LOG_EVERY: Duration = Duration::from_secs(10);

/// Appends `lines` (each with the time) to the measurements' log, off the
/// window's thread
fn append_log(lines: Vec<String>, cx: &mut App) {
    let (stamp, dir) = ui_host::logging::local_stamp();
    cx.background_executor()
        .spawn(async move {
            use std::io::Write as _;
            let text: String = lines.iter().map(|l| format!("{stamp}  {l}\r\n")).collect();
            let result = std::fs::create_dir_all(&dir).and_then(|()| {
                std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(dir.join(MEASURE_LOG))?
                    .write_all(text.as_bytes())
            });
            if let Err(e) = result {
                tracing::warn!("measurements: the log was not written: {:?}", e.kind());
            }
        })
        .detach();
}

/// A side's XY scope: left across, right up, its last 20 ms as one trace,
/// zoomed on the loudest point; the channels' correlation under it
fn xy_view(title: String, s: Option<&MeasureSpectrum>, p: &theme::Palette) -> gpui_kit::Div {
    let guide =
        |a: (f64, f64), b: (f64, f64), color| Mark::Line { points: vec![a, b], color, width: 1.0, dashed: true };
    let mut marks = vec![
        guide((0.5, 0.0), (0.5, 1.0), p.border),
        guide((0.0, 0.5), (1.0, 0.5), p.border),
        // One sound (up to the right) and antiphase (down to the right)
        guide((0.0, 1.0), (1.0, 0.0), p.good),
        guide((0.0, 0.0), (1.0, 1.0), p.bad),
    ];
    let (points, zoom) = s.map(|s| scope_xy(&s.scope)).unwrap_or_default();
    if points.len() > 1 {
        marks.push(Mark::Line { points, color: p.accent_fill, width: 1.0, dashed: false });
    }
    // Fixed widths: the numbers do not move
    let correlation = s.and_then(|s| s.correlation).map_or_else(|| format!("{:>5}", "—"), |c| format!("{c:+5.2}"));
    let text = t!("ui.dev.measure_xy_readout", correlation, format!("{zoom:.0}"));
    titled(title, p).child(readout([text])).child(
        div().size(px(PLOT_H)).bg(p.surface_2).child(plot(ViewBox::new(0.0, 0.0, 1.0, 1.0), marks, None).size_full()),
    )
}

/// Output less input (levelled): L blue, R orange, 0 dB solid
fn diff_view(bands_hz: &[f32], d: Option<&ui_model::view::measure::Difference>, p: &theme::Palette) -> gpui_kit::Div {
    let n = bands_hz.len().max(1) as f64;
    // A line for each run of bands compared
    let lines = |v: &[Option<f32>], color| -> Vec<Mark> {
        let mut out = Vec::new();
        let mut run: Vec<(f64, f64)> = Vec::new();
        for (i, d) in v.iter().enumerate() {
            match d {
                Some(db) => run.push(((i as f64 + 0.5) / n, diff_y(*db))),
                None if !run.is_empty() => {
                    out.push(Mark::Line { points: std::mem::take(&mut run), color, width: 1.5, dashed: false })
                }
                None => {}
            }
        }
        if !run.is_empty() {
            out.push(Mark::Line { points: run, color, width: 1.5, dashed: false });
        }
        out
    };
    let (marks, keys) = marks_x(bands_hz);
    let step = DIFF_RANGE_DB / 3.0;
    let mut all: Vec<Mark> = [-2.0, -1.0, 0.0, 1.0, 2.0]
        .iter()
        .map(|&k: &f32| {
            let y = diff_y(k * step);
            let zero = k == 0.0;
            Mark::Line {
                points: vec![(0.0, y), (1.0, y)],
                color: if zero { p.border_strong } else { p.border },
                width: 1.0,
                dashed: !zero,
            }
        })
        .collect();
    all.extend(mark_lines(&marks, &keys, p));
    if let Some(d) = d {
        all.extend(lines(&d.right, p.warn));
        all.extend(lines(&d.left, p.accent_fill));
    }
    let chart = div().h(px(140.)).w_full().child(plot(ViewBox::new(0.0, 0.0, 1.0, 1.0), all, None).size_full());
    let [labels, key_labels] = label_rows(&marks, &keys, p);
    let offset = d.map_or_else(|| "—".to_string(), |d| db_field(d.offset_db).trim().to_string());
    titled(t!("ui.dev.measure_difference", offset, format!("{step:.0}")), p)
        .child(chart)
        .child(labels)
        .child(key_labels)
}

impl Render for Measure {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let signal = self.signal(cx);
        let a = self.signal_section(&signal, cx);
        let spectrum = self.spectrum_section(cx);
        let mic = self.mic_section(cx);
        let b = self.wav_section(&signal, cx);
        div().flex().flex_col().gap(theme::S4).child(a).child(spectrum).child(mic).child(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mic(headset_mic: &str, muted: bool) -> MicSettings {
        MicSettings { headset_mic: headset_mic.into(), muted }
    }

    #[test]
    fn on_keeps_the_profiles_own_settings() {
        // Auto, Off and a muted profile get their own settings back
        for now in [mic("auto", false), mic("auto", true), mic("off", false), mic("on", true)] {
            assert_eq!(kept_for_on(&now, None), Some(now.clone()));
        }
        // A profile that was on already has nothing to put back
        assert_eq!(kept_for_on(&mic("on", false), None), None);
    }

    #[test]
    fn a_second_on_keeps_the_first_settings() {
        // On again while the profile is still on (the microphone closed in
        // between): the settings from before the first On stay
        assert_eq!(kept_for_on(&mic("on", false), Some(mic("off", false))), Some(mic("off", false)));
        // The profile changed since (set elsewhere, or the first On failed):
        // its settings now are the ones to put back
        assert_eq!(kept_for_on(&mic("auto", true), Some(mic("off", false))), Some(mic("auto", true)));
    }
}

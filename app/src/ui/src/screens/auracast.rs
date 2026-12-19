//! Auracast (Developer screen): broadcasts the test tone, the system audio,
//! an output device's sound or a recording device to every receiver nearby
//! that joins (stream.start_broadcast; the core refuses it while developer
//! mode is off), at a volume of its own (the stream's, which can follow the
//! Windows volume). The broadcast is a stream like any other: Stop and the
//! status follow the core's stream, the choices outlive the view (one set
//! per core connection).

use std::time::Duration;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, AsyncWindowContext, Context, Entity, EntityId, Global,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, StatefulInteractiveElement as _,
    Styled as _, Subscription, Task, WeakEntity, Window, div, px,
};
use ipc::{AudioDevice, AuracastReceiverCandidate, AuracastReceiverStatus, AuracastReceivers, Method, StreamStatus};
use ui_model::i18n::t;
use ui_model::t;
use ui_model::view::auracast::{
    Arrangement, Channels, Choices, DeviceNames, Latency, MAX_BIGS, PairMode, Quality, ReceiverPick, SOURCE_SETTLE_MS,
    Session, SingleLayout, Source, SourceParams, arrangements, auracast_adapter_choices,
    auracast_assist_adapter_choices, followable, receiver_options, settled_source, show_adapter, source_of_info,
    source_options, source_params,
};

use crate::app;
use crate::core::Core;
use crate::screens::auracast_mixer::AuracastMixer;
use crate::theme::{self, ActivePalette as _};
use crate::ui::receivers::{OnPick, Picker, ReceiverList, RxRow};
use crate::ui::stream::VolumeControl;
use crate::ui::{self, ButtonKind, Choice, IconName, icon};

/// The choices and the broadcast asked for here, one set per core
/// connection: they follow the stream while no view shows them
pub struct AuracastSession {
    choices: Choices,
    s: Session,
    /// The names of the devices listed so far, for a chosen one that is gone
    names: DeviceNames,
    /// The last broadcast started was asked for (auracast.last_start)
    restored: bool,
    _follow: Subscription,
}

struct Sessions {
    core: EntityId,
    session: Entity<AuracastSession>,
}

impl Global for Sessions {}

fn stream_of(core: &Entity<Core>, cx: &App) -> StreamStatus {
    core.read(cx).snap().map(|s| s.stream.clone()).unwrap_or_default()
}

fn session(core: &Entity<Core>, cx: &mut App) -> Entity<AuracastSession> {
    if let Some(s) = cx.try_global::<Sessions>().filter(|s| s.core == core.entity_id()) {
        return s.session.clone();
    }
    let session = cx.new(|cx| {
        let follow = cx.observe(core, |this: &mut AuracastSession, core, cx| {
            let st = stream_of(&core, cx);
            let before = this.s.clone();
            this.s.follow(&st);
            if this.s != before {
                cx.notify();
            }
        });
        AuracastSession {
            choices: Choices::default(),
            s: Session::default(),
            names: DeviceNames::new(),
            restored: false,
            _follow: follow,
        }
    });
    cx.set_global(Sessions { core: core.entity_id(), session: session.clone() });
    session
}

pub struct Auracast {
    core: Entity<Core>,
    session: Entity<AuracastSession>,
    name: Entity<InputState>,
    code: Entity<InputState>,
    mixer: Entity<AuracastMixer>,
    /// The broadcast's volume (the stream's), off while none is live
    volume: Entity<VolumeControl>,
    /// Windows' devices to broadcast from, read again when they change
    outputs: Vec<AudioDevice>,
    inputs: Vec<AudioDevice>,
    audio_key: String,
    settle: Option<Task<()>>,
    /// What the broadcast played when last looked at (its stream info)
    seen_source: Option<ipc::SourceInfo>,
    /// The saved LE Audio devices to choose receivers from, and what the
    /// broadcast's receivers do (auracast.receivers, read every second)
    candidates: Vec<AuracastReceiverCandidate>,
    live_receivers: Vec<AuracastReceiverStatus>,
    /// The receivers chosen, or those of the broadcast running: state,
    /// outputs, own volume, Reconnect
    rx_list: Entity<ReceiverList>,
    _poll: Task<()>,
    _subs: Vec<Subscription>,
}

/// The broadcast's level the core starts at (0..127)
const FULL_VOLUME: u8 = 127;

/// How often the receivers are read again
const RECEIVERS_POLL: Duration = Duration::from_secs(1);

impl Auracast {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Auracast {
        let core = app::core(cx);
        let session = session(&core, cx);
        let c = session.read(cx).choices.clone();
        let name = cx.new(|cx| InputState::new(window, cx).default_value(c.name.clone()));
        let code = cx.new(|cx| {
            InputState::new(window, cx).default_value(c.code.clone()).placeholder(t("ui.dev.auracast_code_none"))
        });
        let mixer = cx.new(|cx| AuracastMixer::new(window, cx));
        // Set before the broadcast too: the core starts at full volume
        let volume = cx.new(|cx| VolumeControl::new(true, window, cx).with_preset(FULL_VOLUME));
        // At the level the core keeps (the last broadcast's)
        {
            let task = app::request::<u8>(Method::AuracastVolume, cx);
            let v = volume.downgrade();
            cx.spawn(async move |_, cx: &mut AsyncApp| {
                if let Ok(level) = task.await {
                    let _ = v.update(cx, |v, cx| v.set_preset(level, cx));
                }
            })
            .detach();
        }
        let audio_key = ui::audio_devices_key(core.read(cx).snap());
        let subs = vec![
            cx.observe(&core, |this: &mut Self, core, cx| {
                let key = ui::audio_devices_key(core.read(cx).snap());
                if key != this.audio_key {
                    this.audio_key = key;
                    this.read_devices(cx);
                }
                this.follow_source(cx);
            }),
            cx.observe_in(&core, window, |this, _, window, cx| this.sync_mixer(window, cx)),
            cx.observe_in(&session, window, |this, _, window, cx| this.sync_mixer(window, cx)),
            cx.observe(&mixer, |_, _, cx| cx.notify()),
            cx.subscribe(&name, |this, input, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    let v = input.read(cx).value().to_string();
                    this.set(cx, move |c| c.name = v);
                }
            }),
            cx.subscribe(&code, |this, input, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    let v = input.read(cx).value().to_string();
                    this.set(cx, move |c| c.code = v);
                }
            }),
        ];
        let poll = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok(task) =
                    this.update(cx, |_, cx| app::request::<AuracastReceivers>(Method::AuracastReceivers, cx))
                else {
                    return;
                };
                if let Ok(r) = task.await {
                    let gone = this
                        .update(cx, |this, cx| {
                            if this.candidates != r.candidates || this.live_receivers != r.live {
                                this.candidates = r.candidates;
                                this.live_receivers = r.live;
                                cx.notify();
                            }
                        })
                        .is_err();
                    if gone {
                        return;
                    }
                }
                cx.background_executor().timer(RECEIVERS_POLL).await;
            }
        });
        let mut this = Auracast {
            core,
            session,
            name,
            code,
            mixer,
            volume,
            outputs: Vec::new(),
            inputs: Vec::new(),
            audio_key,
            settle: None,
            seen_source: None,
            candidates: Vec::new(),
            live_receivers: Vec::new(),
            rx_list: cx.new(|_| ReceiverList::new("auracast-rx", false)),
            _poll: poll,
            _subs: subs,
        };
        this.sync_mixer(window, cx);
        this.read_devices(cx);
        this.read_follow(cx);
        this.restore(window, cx);
        this
    }

    /// The form as the last broadcast started had it (kept by the core
    /// across restarts), once per core connection and unless changed here
    /// already; "follow" stays as the core keeps it
    fn restore(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.session.read(cx).restored {
            return;
        }
        self.session.update(cx, |s, _| s.restored = true);
        let task = app::request::<Option<Method>>(Method::AuracastLastStart, cx);
        cx.spawn_in(window, async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
            let Ok(Some(last)) = task.await else { return };
            let Some(mut c) = Choices::from_start(&last) else { return };
            let name = match &last {
                Method::StreamStartBroadcast { source_id: Some(id), source_name: Some(n), .. } => {
                    Some((id.clone(), n.clone()))
                }
                _ => None,
            };
            let _ = this.update_in(cx, |this, window, cx| {
                let untouched = {
                    let now = &this.session.read(cx).choices;
                    *now == Choices { follow: now.follow, ..Choices::default() }
                };
                if !untouched {
                    return;
                }
                this.session.update(cx, |s, cx| {
                    c.follow = s.choices.follow;
                    if let Some((id, n)) = name {
                        s.names.entry(id).or_insert(n);
                    }
                    s.choices = c.clone();
                    cx.notify();
                });
                this.name.update(cx, |i, cx| i.set_value(c.name.clone(), window, cx));
                this.code.update(cx, |i, cx| i.set_value(c.code.clone(), window, cx));
                this.sync_mixer(window, cx);
            });
        })
        .detach();
    }

    fn stream(&self, cx: &App) -> StreamStatus {
        stream_of(&self.core, cx)
    }

    /// Windows' output and recording devices; their names are kept for a
    /// chosen one that disappears
    fn read_devices(&mut self, cx: &mut Context<Self>) {
        let outputs = app::request::<Vec<AudioDevice>>(Method::AudioDevices, cx);
        let inputs = app::request::<Vec<AudioDevice>>(Method::AudioInputDevices, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let outputs = outputs.await.ok();
            let inputs = inputs.await.ok();
            let _ = this.update(cx, |this, cx| {
                this.session.update(cx, |s, _| {
                    for d in outputs.iter().chain(inputs.iter()).flatten() {
                        s.names.insert(d.id.clone(), d.name.clone());
                    }
                });
                if let Some(list) = outputs {
                    this.outputs = list;
                }
                if let Some(list) = inputs {
                    this.inputs = list;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The core keeps "follow" between broadcasts and windows: the switch shows it
    fn read_follow(&mut self, cx: &mut Context<Self>) {
        let task = app::request::<bool>(Method::AuracastFollowVolume, cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Ok(follow) = task.await {
                let _ = this.update(cx, |this, cx| this.set(cx, |c| c.follow = follow));
            }
        })
        .detach();
    }

    /// The source as the core takes it
    fn params_of(&self, source: &Source, cx: &App) -> SourceParams {
        source_params(source, &self.outputs, &self.inputs, &self.session.read(cx).names)
    }

    fn set(&mut self, cx: &mut Context<Self>, patch: impl FnOnce(&mut Choices)) {
        self.session.update(cx, |s, cx| {
            patch(&mut s.choices);
            cx.notify();
        });
    }

    /// The mixer shows with a matrix, its fronts' EQ and width without; it
    /// reads its state again when the rear or the broadcast's state changes
    fn sync_mixer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let st = self.stream(cx);
        let s = self.session.read(cx);
        let live = s.s.live(&st);
        let rear = !s.choices.matrix() || s.choices.rear != PairMode::Off;
        let props = if s.choices.mixed() {
            (rear, s.choices.sub(), live && !s.s.asking)
        } else {
            (false, ipc::AuracastSub::None, false)
        };
        self.mixer.update(cx, |m, cx| m.set_props(props, window, cx));
        self.volume.update(cx, |v, cx| v.set_off(!live, cx));
        cx.notify();
    }

    fn start_stop(&mut self, cx: &mut Context<Self>) {
        let st = self.stream(cx);
        let session = self.session.clone();
        if session.read(cx).s.live(&st) {
            let task = app::run(app::request::<serde_json::Value>(Method::StreamStop, cx), cx);
            cx.spawn(async move |_, cx: &mut AsyncApp| {
                task.await;
                session.update(cx, |s, cx| {
                    s.s.mine = false;
                    cx.notify();
                });
            })
            .detach();
            return;
        }
        let sent = self.params_of(&session.read(cx).choices.source, cx);
        let request = session.update(cx, |s, cx| {
            s.s.asking = true;
            s.s.failed = None;
            s.s.on_air = false;
            s.s.mine = true;
            cx.notify();
            s.choices.start_request(sent)
        });
        // At the level set on the slider
        let mut request = request;
        if let Method::StreamStartBroadcast { volume, .. } = &mut request {
            *volume = self.volume.read(cx).preset();
        }
        let task = app::run(app::request::<serde_json::Value>(request, cx), cx);
        let core = self.core.clone();
        cx.spawn(async move |_, cx: &mut AsyncApp| {
            let ok = task.await.is_some();
            session.update(cx, |s, cx| {
                if !ok {
                    s.s.mine = false;
                }
                s.s.asking = false;
                let st = stream_of(&core, cx);
                s.s.follow(&st);
                cx.notify();
            });
        })
        .detach();
    }

    /// The quality or the latency (`patch`): the running broadcast takes it
    /// in place (auracast.set_quality); not taken (a start or stop under
    /// way), the choice goes back
    fn change_quality(&mut self, patch: Box<dyn FnOnce(&mut Choices)>, cx: &mut Context<Self>) {
        let before = self.session.read(cx).choices.clone();
        self.set(cx, patch);
        let st = self.stream(cx);
        let s = self.session.read(cx);
        if !s.s.live(&st) || s.choices.quality_request() == before.quality_request() {
            return;
        }
        let task = app::run(app::request::<bool>(s.choices.quality_request(), cx), cx);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if task.await.unwrap_or(false) {
                return;
            }
            let _ = this.update(cx, |this, cx| {
                this.set(cx, |c| {
                    (c.quality, c.latency) = (before.quality, before.latency);
                    (c.front_quality, c.rear_quality) = (before.front_quality, before.rear_quality);
                });
            });
        })
        .detach();
    }

    /// The source: the running broadcast switches to it in place
    fn change_source(&mut self, source: Source, cx: &mut Context<Self>) {
        let before = self.session.read(cx).choices.source.clone();
        let chosen = source.clone();
        self.set(cx, |c| c.source = chosen);
        let st = self.stream(cx);
        if !self.session.read(cx).s.live(&st) {
            return;
        }
        let sent = self.params_of(&source, cx);
        let sent_before = self.params_of(&before, cx);
        let task = app::run(app::request::<bool>(sent.set_source_request(), cx), cx);
        self.settle = Some(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let taken = task.await.unwrap_or(false);
            if !taken {
                // Not taken (a start or stop under way): the broadcast keeps its source
                let _ = this.update(cx, |this, cx| {
                    if this.session.read(cx).choices.source == source {
                        this.set(cx, |c| c.source = before);
                    }
                });
                return;
            }
            // A source that cannot be captured: the broadcast goes on with
            // the one before, which its stream info then still names
            cx.background_executor().timer(Duration::from_millis(SOURCE_SETTLE_MS)).await;
            let _ = this.update(cx, |this, cx| {
                let st = this.stream(cx);
                let s = this.session.read(cx);
                let info = st.info.as_ref().and_then(|i| i.source.as_ref());
                let back = settled_source(
                    s.s.live(&st),
                    &s.choices.source,
                    (&source, &sent),
                    (&before, &sent_before),
                    info,
                    &this.outputs,
                    &this.inputs,
                );
                if let Some(back) = back {
                    this.set(cx, |c| c.source = back);
                }
            });
        }));
    }

    /// The broadcast's source changed from elsewhere (the measurements'
    /// test signal and back): the choice shows what plays
    fn follow_source(&mut self, cx: &mut Context<Self>) {
        let st = self.stream(cx);
        let live = self.session.read(cx).s.live(&st);
        let info = st.info.as_ref().and_then(|i| i.source.clone()).filter(|_| live);
        if info == self.seen_source {
            return;
        }
        self.seen_source = info.clone();
        if let Some(playing) = source_of_info(info.as_ref(), &self.outputs, &self.inputs)
            && playing != self.session.read(cx).choices.source
        {
            self.set(cx, |c| c.source = playing);
        }
    }

    /// Follow the Windows volume: kept for the next broadcast, taken by the running one
    fn change_follow(&mut self, follow: bool, cx: &mut Context<Self>) {
        self.set(cx, |c| c.follow = follow);
        app::send(Method::AuracastSetFollowVolume { follow }, cx);
    }
}

/// A line with its label and a few choices side by side
fn choice<T: Clone + PartialEq + 'static>(
    id: &'static str,
    label: String,
    value: &T,
    disabled: bool,
    options: Vec<(T, String)>,
    on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    ui::row().child(div().child(label)).child(ui::segmented(
        id,
        value,
        options.into_iter().map(|(v, l)| Choice::new(v, l).disabled(disabled)).collect(),
        on_change,
    ))
}

/// A pair of matrix outputs: how it is sent, and its rate
#[allow(clippy::too_many_arguments)]
fn pair_row(
    id: &'static str,
    label: String,
    mode: PairMode,
    rate: Quality,
    disabled: bool,
    rate_disabled: bool,
    on_mode: impl Fn(&PairMode, &mut Window, &mut App) + 'static,
    on_rate: impl Fn(&Quality, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let modes = [
        (PairMode::Stereo, "ui.dev.auracast_pair_stereo"),
        (PairMode::Separate, "ui.dev.auracast_pair_separate"),
        (PairMode::Subgroups, "ui.dev.auracast_pair_subgroups"),
        (PairMode::Off, "ui.dev.auracast_pair_off"),
    ];
    ui::row().child(div().child(label)).child(
        div()
            .flex()
            .flex_wrap()
            .justify_end()
            .gap(theme::S2)
            .child(ui::segmented(
                SharedString::from(format!("{id}-mode")),
                &mode,
                modes.into_iter().map(|(v, k)| Choice::new(v, t(k)).disabled(disabled)).collect(),
                on_mode,
            ))
            .child(ui::select_labelled(
                SharedString::from(format!("{id}-rate")),
                t("ui.dev.auracast_quality"),
                &rate,
                quality_choices(),
                rate_disabled || mode == PairMode::Off,
                on_rate,
            )),
    )
}

/// The latencies, each with its presentation delay
fn latency_choices() -> Vec<Choice<Latency>> {
    Latency::ALL
        .into_iter()
        .map(|l| {
            let name = match l {
                Latency::Normal => t("ui.dev.auracast_latency_normal"),
                Latency::Low => t("ui.dev.auracast_latency_low"),
                Latency::Lowest => t("ui.dev.auracast_latency_lowest"),
            };
            Choice::new(l, format!("{name} ({})", t!("ui.dev.auracast_ms", l.delay_ms())))
        })
        .collect()
}

/// The broadcast configurations, each with its rate and bitrate per channel
fn quality_choices() -> Vec<Choice<Quality>> {
    Quality::ALL
        .into_iter()
        .map(|q| {
            let name = match q {
                Quality::Hq124 => t("ui.dev.auracast_hq124"),
                Quality::Hq => t("ui.dev.auracast_hq"),
                Quality::Hq80 => t("ui.dev.auracast_hq80"),
                Quality::Mq => t("ui.dev.auracast_mq"),
                Quality::Sq => t("ui.dev.auracast_sq"),
                Quality::Lq => t("ui.dev.auracast_lq"),
            };
            Choice::new(q, format!("{name} · {}", t!("ui.dev.auracast_kbps", q.kbps())))
        })
        .collect()
}

impl Render for Auracast {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = *cx.palette();
        let st = self.stream(cx);
        let Some(snap) = self.core.read(cx).snap().cloned() else { return div().into_any_element() };
        let (c, s) = {
            let x = self.session.read(cx);
            (x.choices.clone(), x.s.clone())
        };
        let live = s.live(&st);
        let locked = s.locked(&st);
        let (name_error, code_error) = (c.name_error(), c.code_error());
        let session = self.session.downgrade();
        let set = move |patch: Box<dyn FnOnce(&mut Choices)>, cx: &mut App| {
            let _ = session.update(cx, |s, cx| {
                patch(&mut s.choices);
                cx.notify();
            });
        };
        let set = std::rc::Rc::new(set);
        // A row per place: its outputs, its receiver's list (the state of
        // the one chosen as its label while the broadcast runs), its
        // volume and buttons; a set's other earbuds under it
        let rows = self.receiver_rows(&c, locked, live, &set);
        let allowed = snap.settings.dev_debug.auracast_control_receivers.clone();
        let apart = snap.settings.dev_debug.auracast_set_volume_apart;
        let sync = snap.settings.dev_debug.auracast_sync_master_volume;
        self.rx_list.update(cx, |l, cx| {
            l.set_apart(apart, cx);
            l.set_sync(sync, cx);
            l.set(rows, live, cx);
            l.set_allowed(&allowed, cx);
        });

        let start = ui::button(
            "auracast-start",
            if live { t("receiver.stop") } else { t("receiver.start") },
            if live { ButtonKind::Danger } else { ButtonKind::Strong },
        )
        .icon(icon(if live { IconName::Stop } else { IconName::Play }))
        .loading(s.asking)
        .disabled(c.start_disabled(live))
        .on_click(cx.listener(|this, _, _, cx| this.start_stop(cx)));

        // The adapter the broadcast goes on: offered while several adapters
        // are on WinUSB, or while one is chosen (to go back to the current one)
        let chosen = snap.settings.auracast_adapter_id.clone();
        let adapters = &snap.adapter.adapters;
        let adapter = show_adapter(adapters, &chosen).then(|| {
            let (value, options) = auracast_adapter_choices(adapters, &chosen, &snap.settings.adapter_labels);
            ui::cell(
                t("ui.dev.auracast_adapter"),
                None,
                ui::select_wide(
                    "auracast-adapter",
                    t("ui.dev.auracast_adapter"),
                    &value,
                    options.into_iter().map(|(v, l)| Choice::new(v, l)).collect(),
                    locked,
                    |v: &String, _, cx| {
                        let v = v.clone();
                        app::save_settings(move |s| s.auracast_adapter_id = v, cx);
                    },
                ),
                cx,
            )
            .w(ui::CELL_COLUMN)
        });
        // The adapter the receivers are reached through: a second one keeps
        // the broadcast's air free and reaches receivers it cannot
        let assist_chosen = snap.settings.auracast_assist_adapter_id.clone();
        let assist_adapter = show_adapter(adapters, &assist_chosen).then(|| {
            let (value, options) =
                auracast_assist_adapter_choices(adapters, &assist_chosen, &snap.settings.adapter_labels);
            ui::cell(
                t("ui.dev.auracast_assist_adapter"),
                Some(t("ui.dev.auracast_assist_adapter_hint").into()),
                ui::select_wide(
                    "auracast-assist-adapter",
                    t("ui.dev.auracast_assist_adapter"),
                    &value,
                    options.into_iter().map(|(v, l)| Choice::new(v, l)).collect(),
                    locked,
                    |v: &String, _, cx| {
                        let v = v.clone();
                        app::save_settings(move |s| s.auracast_assist_adapter_id = v, cx);
                    },
                ),
                cx,
            )
            .w(ui::CELL_COLUMN)
        });

        let status = s.status(&st).map(|(text, bad)| {
            let summary =
                live.then(|| st.info.as_ref().and_then(|i| i.le.as_ref()).map(|l| l.summary.clone())).flatten();
            div()
                .flex()
                .flex_col()
                .gap(theme::S1)
                .when(bad, |d| d.text_color(p.bad_text))
                .child(text)
                .when_some(summary.filter(|x| !x.is_empty()), |d, sum| d.child(ui::muted(sum, cx)))
        });

        let (this_q, this_l) = (cx.entity().downgrade(), cx.entity().downgrade());
        let quality_locked = s.quality_locked(&st);
        let set_ch = set.clone();
        let sources = {
            let names = &self.session.read(cx).names;
            let received = ui_model::view::developer::a2dp_sink(&snap.settings);
            source_options(&c.source, &self.outputs, &self.inputs, names, received)
                .into_iter()
                .map(|o| {
                    let choice = Choice::new(o.value, o.label);
                    match o.group {
                        Some(g) => choice.group(g),
                        None => choice,
                    }
                })
                .collect()
        };
        let this = cx.entity().downgrade();
        let this_follow = this.clone();
        let form = ui::section(t("ui.dev.auracast"), Some(start.into_any_element()), cx)
            // Where it goes: the adapter, the name and the password
            .child(
                ui::setting_cells(cx)
                    .children(adapter)
                    .children(assist_adapter)
                    .child(
                        ui::cell(
                            t("ui.dev.auracast_name"),
                            name_error.map(Into::into),
                            Input::new(&self.name).aria_label(t("ui.dev.auracast_name")).disabled(locked).w_full(),
                            cx,
                        )
                        .w(ui::CELL_COLUMN),
                    )
                    .child(
                        ui::cell(
                            t("ui.dev.auracast_code"),
                            code_error.map(Into::into),
                            Input::new(&self.code).aria_label(t("ui.dev.auracast_code")).disabled(locked).w_full(),
                            cx,
                        )
                        .w(ui::CELL_COLUMN),
                    ),
            )
            // How it sounds: the quality, the latency and the channels
            .child(
                ui::setting_cells(cx)
                    .child(
                        ui::cell(
                            t("ui.dev.auracast_quality"),
                            None,
                            ui::select_wide(
                                "auracast-quality",
                                t("ui.dev.auracast_quality"),
                                &c.quality,
                                quality_choices(),
                                quality_locked || c.matrix(),
                                move |v: &Quality, _, cx| {
                                    let v = *v;
                                    let _ = this_q.update(cx, |this, cx| {
                                        this.change_quality(Box::new(move |c| c.quality = v), cx)
                                    });
                                },
                            ),
                            cx,
                        )
                        .w(ui::CELL_COLUMN),
                    )
                    .when(c.two_halves(), |d| {
                        let this = cx.entity().downgrade();
                        d.child(
                            ui::cell(
                                t(c.single.second_quality_key()),
                                None,
                                ui::select_wide(
                                    "auracast-rear-quality",
                                    t(c.single.second_quality_key()),
                                    &c.rear_quality,
                                    quality_choices(),
                                    quality_locked,
                                    move |v: &Quality, _, cx| {
                                        let v = *v;
                                        let _ = this.update(cx, |this, cx| {
                                            this.change_quality(Box::new(move |c| c.rear_quality = v), cx)
                                        });
                                    },
                                ),
                                cx,
                            )
                            .w(ui::CELL_COLUMN),
                        )
                    })
                    .child(
                        ui::cell(
                            t("ui.dev.auracast_latency"),
                            None,
                            ui::select_wide(
                                "auracast-latency",
                                t("ui.dev.auracast_latency"),
                                &c.latency,
                                latency_choices(),
                                quality_locked,
                                move |v: &Latency, _, cx| {
                                    let v = *v;
                                    let _ = this_l.update(cx, |this, cx| {
                                        this.change_quality(Box::new(move |c| c.latency = v), cx)
                                    });
                                },
                            ),
                            cx,
                        )
                        .w(ui::CELL_COLUMN),
                    )
                    .child(ui::cell(
                        t("ui.dev.auracast_channels"),
                        None,
                        ui::segmented(
                            "auracast-channels",
                            &c.channels,
                            [
                                (Channels::Stereo, t("ui.dev.auracast_stereo")),
                                (Channels::Mono, t("ui.dev.auracast_mono")),
                                (Channels::Split, t("ui.dev.auracast_split")),
                                (Channels::Matrix, t("ui.dev.auracast_matrix")),
                                (Channels::Single, t("ui.dev.auracast_single")),
                            ]
                            .into_iter()
                            .map(|(v, l)| Choice::new(v, l).disabled(locked))
                            .collect(),
                            move |v: &Channels, _, cx| {
                                let v = *v;
                                set_ch(Box::new(move |c| c.set_channels(v)), cx);
                            },
                        ),
                        cx,
                    ))
                    .when(c.channels == Channels::Single, |d| {
                        let set_single = set.clone();
                        d.child(ui::cell(
                            t("ui.dev.auracast_single_layout"),
                            None,
                            ui::select_labelled(
                                "auracast-single",
                                t("ui.dev.auracast_single_layout"),
                                &c.single,
                                SingleLayout::ALL.into_iter().map(|v| Choice::new(v, t(v.label_key()))).collect(),
                                locked,
                                move |v: &SingleLayout, _, cx| {
                                    let v = *v;
                                    set_single(Box::new(move |c| c.single = v), cx);
                                },
                            ),
                            cx,
                        ))
                    })
                    .when(c.channels == Channels::Split, |d| {
                        let set_located = set.clone();
                        d.child(ui::cell(
                            t("ui.dev.auracast_split_located"),
                            None,
                            ui::check(
                                "auracast-split-located",
                                t("ui.state_on"),
                                c.split_located,
                                locked,
                                move |v: &bool, _, cx| {
                                    let v = *v;
                                    set_located(Box::new(move |c| c.split_located = v), cx);
                                },
                            ),
                            cx,
                        ))
                    }),
            )
            // What it plays and how loud
            .child(
                ui::setting_cells(cx)
                    .child(
                        ui::cell(
                            t("receiver.source"),
                            None,
                            ui::select_wide(
                                "auracast-source",
                                t("receiver.source"),
                                &c.source,
                                sources,
                                s.source_locked(&st),
                                move |v: &Source, _, cx| {
                                    let v = v.clone();
                                    let _ = this.update(cx, |this, cx| this.change_source(v, cx));
                                },
                            ),
                            cx,
                        )
                        .w(ui::CELL_COLUMN),
                    )
                    .child(
                        ui::cell(t("ui.dev.auracast_volume"), None, div().w_full().child(self.volume.clone()), cx)
                            .w(ui::CELL_COLUMN),
                    )
                    .child(ui::cell(
                        t("ui.dev.auracast_sync_master_volume"),
                        None,
                        div()
                            .id("auracast-sync-volume")
                            .tooltip(crate::ui::stream::tip(t("ui.dev.auracast_sync_master_volume_hint")))
                            .child(ui::check(
                                "auracast-sync-volume-check",
                                t("ui.state_on"),
                                snap.settings.dev_debug.auracast_sync_master_volume,
                                false,
                                |v: &bool, _, cx| {
                                    let v = *v;
                                    app::save_settings(move |s| s.dev_debug.auracast_sync_master_volume = v, cx);
                                },
                            )),
                        cx,
                    ))
                    .child(ui::cell(
                        t("ui.dev.auracast_follow"),
                        None,
                        ui::check(
                            "auracast-follow",
                            t("ui.state_on"),
                            c.follow && followable(&c.source),
                            !followable(&c.source),
                            move |v: &bool, _, cx| {
                                let v = *v;
                                let _ = this_follow.update(cx, |this, cx| this.change_follow(v, cx));
                            },
                        )
                        .tooltip(t("ui.dev.auracast_follow_hint")),
                        cx,
                    )),
            )
            .children(status);

        let receivers = self.receivers_section(&c, locked, &snap.settings.dev_debug, &set, cx);

        let mixer = c.mixed().then(|| {
            let bigs = c.bigs();
            let (set_fm, set_rm) = (set.clone(), set.clone());
            let (this_fr, this_rr) = (cx.entity().downgrade(), cx.entity().downgrade());
            // The rates change while it streams (auracast.set_quality), the
            // pairs' modes need a new broadcast
            let rate_locked = s.quality_locked(&st);
            let pairs: Vec<AnyElement> = vec![
                pair_row(
                    "auracast-front",
                    t("ui.dev.auracast_front"),
                    c.front,
                    c.front_quality,
                    locked,
                    rate_locked,
                    move |v, _, cx| {
                        let v = *v;
                        set_fm(Box::new(move |c| c.front = v), cx);
                    },
                    move |v, _, cx| {
                        let v = *v;
                        let _ = this_fr
                            .update(cx, |this, cx| this.change_quality(Box::new(move |c| c.front_quality = v), cx));
                    },
                )
                .into_any_element(),
                pair_row(
                    "auracast-rear",
                    t("ui.dev.auracast_rear"),
                    c.rear,
                    c.rear_quality,
                    locked,
                    rate_locked,
                    move |v, _, cx| {
                        let v = *v;
                        set_rm(Box::new(move |c| c.rear = v), cx);
                    },
                    move |v, _, cx| {
                        let v = *v;
                        let _ = this_rr
                            .update(cx, |this, cx| this.change_quality(Box::new(move |c| c.rear_quality = v), cx));
                    },
                )
                .into_any_element(),
            ];
            let mut children = if c.matrix() { pairs } else { Vec::new() };
            children.push(ui::hint(t("ui.dev.auracast_speakers_hint"), cx).into_any_element());
            if c.matrix() && bigs == 0 {
                children
                    .push(ui::hint(t("ui.dev.auracast_pairs_off_hint"), cx).text_color(p.bad_text).into_any_element());
            }
            if bigs > MAX_BIGS {
                children.push(
                    div()
                        .flex()
                        .items_center()
                        .gap(theme::S1)
                        .text_size(theme::FS_SMALL)
                        .text_color(p.warn_text)
                        .child(t!("ui.dev.auracast_bigs_hint", bigs, MAX_BIGS))
                        .into_any_element(),
                );
            }
            self.mixer.update(cx, |m, cx| m.section(children, cx))
        });
        // Without a matrix: the fronts' EQ and width after the downmix
        let mono = c.channels == Channels::Mono;
        let plain = (!c.mixed()).then(|| self.mixer.update(cx, |m, cx| m.plain_section(mono, cx)));
        let plain_chain = (!c.mixed()).then_some(mono);
        // The signal chain above the mixer, while it shows
        let chain = self.mixer.read(cx).state().cloned().map(|st| {
            ui::section(t("ui.dev.chain"), None, cx)
                .child(ui::hint(
                    t(if plain_chain.is_some() { "ui.dev.chain_hint" } else { "ui.dev.chain_auracast_hint" }),
                    cx,
                ))
                .child(ui::signal_chain::auracast_chain(&st, self.mixer.downgrade(), plain_chain, cx))
        });

        div()
            .flex()
            .flex_col()
            .gap(theme::S4)
            .child(ui::hint(t("ui.dev.auracast_intro"), cx))
            .child(form)
            .child(receivers)
            .children(chain)
            .children(mixer.flatten())
            .children(plain.flatten())
            .into_any_element()
    }
}

impl Auracast {
    /// [`ReceiverList`]'s rows for the places of the broadcast (see render)
    fn receiver_rows(
        &self,
        c: &Choices,
        locked: bool,
        live: bool,
        set: &std::rc::Rc<impl Fn(Box<dyn FnOnce(&mut Choices)>, &mut App) + 'static>,
    ) -> Vec<RxRow> {
        let kept = |a: &str| self.candidates.iter().find(|x| x.address.eq_ignore_ascii_case(a)).and_then(|x| x.volume);
        let status = |a: &str| {
            live.then(|| self.live_receivers.iter().find(|r| r.address.eq_ignore_ascii_case(a)).cloned()).flatten()
        };
        let options = receiver_options(&self.candidates);
        let names: std::rc::Rc<Vec<(String, String)>> =
            std::rc::Rc::new(self.candidates.iter().map(|c| (c.address.clone(), c.name.clone())).collect());
        let mut rows = Vec::new();
        let mut shown: Vec<String> = Vec::new();
        for slot in c.slots() {
            let pick = c.receiver_of(&slot);
            let address = pick.map(|r| r.address.clone()).unwrap_or_default();
            let st = (!address.is_empty()).then(|| status(&address)).flatten();
            let mut choices = options.clone();
            // One chosen before that is no longer listed (removed, no BASS)
            if !address.is_empty() && !choices.iter().any(|(v, _)| *v == address) {
                let name = pick.map(|r| r.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| address.clone());
                choices.push((address.clone(), name));
            }
            let (set_r, names, key) = (set.clone(), names.clone(), slot.key);
            let on_pick: OnPick = std::rc::Rc::new(move |v: &str, cx: &mut App| {
                let pick = (!v.is_empty()).then(|| ReceiverPick {
                    address: v.to_owned(),
                    name: names.iter().find(|(a, _)| a == v).map(|(_, n)| n.clone()).unwrap_or_default(),
                });
                set_r(Box::new(move |c| c.set_receiver(key, pick)), cx);
            });
            rows.push(RxRow {
                address: address.clone(),
                name: pick.map(|r| r.name.clone()).unwrap_or_default(),
                // A set's earbud plays its own side: the set's place shows that one
                channels: st
                    .as_ref()
                    .filter(|s| !s.channels.is_empty())
                    .map(|s| s.channels.clone())
                    .unwrap_or_else(|| slot.channels.iter().map(|x| (*x).to_owned()).collect()),
                volume: st.as_ref().and_then(|s| s.volume).or_else(|| kept(&address)),
                status: st,
                pick: Some(Picker { key: key.to_owned(), value: address.clone(), choices, locked, on_pick }),
            });
            if address.is_empty() {
                continue;
            }
            shown.push(address.to_ascii_uppercase());
            // Its set's other earbuds, each a receiver of its own
            if live {
                for m in self
                    .live_receivers
                    .iter()
                    .filter(|r| r.set_of.as_deref().is_some_and(|h| h.eq_ignore_ascii_case(&address)))
                {
                    shown.push(m.address.to_ascii_uppercase());
                    rows.push(RxRow::live(m, kept(&m.address)));
                }
            }
        }
        // Any other the broadcast has (5.1's second adapter, ...)
        if live {
            for r in self.live_receivers.iter().filter(|r| !shown.contains(&r.address.to_ascii_uppercase())) {
                rows.push(RxRow::live(r, kept(&r.address)));
            }
        }
        rows
    }

    /// The receivers an Auracast assistant tells: who plays what, a saved
    /// device for each place, and what each does while the broadcast runs
    fn receivers_section(
        &self,
        c: &Choices,
        locked: bool,
        debug: &ipc::DevDebug,
        set: &std::rc::Rc<impl Fn(Box<dyn FnOnce(&mut Choices)>, &mut App) + 'static>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = *cx.palette();
        let offered = arrangements(c.channels, c.single);
        let mut section = ui::section(t("ui.dev.auracast_receivers"), None, cx)
            .child(ui::hint(t("ui.dev.auracast_receivers_hint"), cx));
        if offered.len() > 1 {
            let set_a = set.clone();
            section = section.child(choice(
                "auracast-arrangement",
                t("ui.dev.auracast_arrangement"),
                &c.arrangement(),
                locked,
                offered.iter().map(|a| (*a, t(a.label_key()))).collect(),
                move |v: &Arrangement, _, cx| {
                    let v = *v;
                    set_a(Box::new(move |c| c.arrangement = v), cx);
                },
            ));
        }
        // A row per place: its receiver chosen on it
        section = section.child(self.rx_list.clone());
        if let Some(e) = c.receiver_error() {
            section = section.child(ui::hint(e, cx).text_color(p.bad_text));
        }
        let set_l = set.clone();
        let mut toggles = Vec::new();
        toggles.push(ui::toggle(
            "auracast-leave-receivers",
            t("ui.dev.auracast_leave_receivers"),
            Some(t("ui.dev.auracast_leave_receivers_hint").into()),
            c.leave_receivers,
            locked,
            move |v: &bool, _, cx| {
                let v = *v;
                set_l(Box::new(move |c| c.leave_receivers = v), cx);
            },
            cx,
        ));
        // A setting, not part of the broadcast: the next BIG takes it
        toggles.push(ui::toggle(
            "auracast-big-interleaved",
            t("ui.dev.auracast_big_interleaved"),
            Some(t("ui.dev.auracast_big_interleaved_hint").into()),
            debug.auracast_big_interleaved,
            locked,
            |v: &bool, _, cx| {
                let v = *v;
                app::save_settings(move |s| s.dev_debug.auracast_big_interleaved = v, cx);
            },
            cx,
        ));
        toggles.push(ui::toggle(
            "auracast-set-volume-together",
            t("ui.dev.auracast_set_volume_together"),
            Some(t("ui.dev.auracast_set_volume_together_hint").into()),
            !debug.auracast_set_volume_apart,
            false,
            |v: &bool, _, cx| {
                let apart = !*v;
                app::save_settings(move |s| s.dev_debug.auracast_set_volume_apart = apart, cx);
            },
            cx,
        ));
        toggles.push(ui::toggle(
            "auracast-check-receivers",
            t("ui.dev.auracast_check_receivers"),
            Some(t("ui.dev.auracast_check_receivers_hint").into()),
            debug.auracast_check_receivers,
            locked,
            |v: &bool, _, cx| {
                let v = *v;
                app::save_settings(move |s| s.dev_debug.auracast_check_receivers = v, cx);
            },
            cx,
        ));
        // Read when the BIG sends slowly: changes while it runs
        toggles.push(ui::toggle(
            "auracast-keep-big",
            t("ui.dev.auracast_keep_big"),
            Some(t("ui.dev.auracast_keep_big_hint").into()),
            debug.auracast_keep_big_with_links,
            false,
            |v: &bool, _, cx| {
                let v = *v;
                app::save_settings(move |s| s.dev_debug.auracast_keep_big_with_links = v, cx);
            },
            cx,
        ));
        // Two equal columns: no hint wraps on a full screen
        section = section.child(
            div()
                .grid()
                .grid_cols(2)
                .gap_x(theme::S6)
                .children(toggles.into_iter().map(|t| t.mx(px(0.)).mt(px(0.)).px(px(0.)))),
        );
        section.into_any_element()
    }
}

#[cfg(test)]
mod interaction_tests;

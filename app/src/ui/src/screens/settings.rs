//! Settings: the general ones only, one topic per tab: General (language,
//! theme, startup, notifications), Keyboard shortcuts, Updates, Advanced
//! (developer mode, the settings folder, backup). (A device's buttons and
//! remembered volume are on Audio Devices; LE Audio and its GMAP low latency
//! are chosen per profile.)

use std::rc::Rc;

use gpui_kit::component::{Disableable as _, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Entity, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement, KeyDownEvent, ParentElement as _, Render, SharedString, Styled as _, Task, Window, div, px,
};
use ipc::{BackupInfo, HotkeyAction, Method, Msg, Settings as CoreSettings, Snapshot, UpdateState};
use ui_model::i18n::{LANGUAGES, t, tm};
use ui_model::links::LINKS;
use ui_model::t;

use crate::app::{self, NoticeKind};
use crate::core::Core;
use crate::host::{self, HostState, UpdatePhase, UpdateUnavailable};
use crate::screens::shortcut_keys;
use crate::theme;
use crate::theme::ActivePalette as _;
use crate::ui::dialog::{self, Extra, Question};
use crate::ui::{self, BannerKind, ButtonKind, Choice, IconName, icon};

/// The theme, here and on the setup's last step
pub fn theme_choice(settings: &CoreSettings, cx: &App) -> gpui_kit::Div {
    let choices = vec![
        Choice::new("system".to_owned(), t("settings.theme_system")),
        Choice::new("light".to_owned(), t("settings.theme_light")),
        Choice::new("dark".to_owned(), t("settings.theme_dark")),
    ];
    ui::setting_row(cx).child(div().child(t("settings.theme"))).child(ui::segmented(
        "theme",
        &settings.theme,
        choices,
        |v: &String, _, cx| {
            let v = v.clone();
            app::save_settings(move |s| s.theme = v, cx);
        },
    ))
}

/// The order of the saved devices on Home, in the side list and in Audio
/// Devices
fn device_order_choice(settings: &CoreSettings, cx: &App) -> gpui_kit::Div {
    let choices = vec![
        Choice::new("name".to_owned(), t("settings.device_order_name")),
        Choice::new("added".to_owned(), t("settings.device_order_added")),
    ];
    let value = if settings.device_order == "added" { "added" } else { "name" }.to_owned();
    ui::setting_row(cx).child(div().child(t("settings.device_order"))).child(ui::segmented(
        "device-order",
        &value,
        choices,
        |v: &String, _, cx| {
            let v = v.clone();
            app::save_settings(move |s| s.device_order = v, cx);
        },
    ))
}

/// When the low battery notice comes, here and on the setup's last step
pub fn battery_low_choice(settings: &CoreSettings, cx: &App) -> impl IntoElement + use<> {
    let mut choices: Vec<Choice<u8>> =
        [20u8, 10, 5].into_iter().map(|p| Choice::new(p, t!("ui.settings.battery_low_below", p))).collect();
    choices.push(Choice::new(0, t("ui.settings.battery_low_never")));
    ui::field(
        t("ui.settings.battery_low"),
        Some(t("ui.settings.battery_low_hint").into()),
        None,
        ui::select_labelled(
            "battery-low",
            t("ui.settings.battery_low"),
            &settings.battery_low_percent,
            choices,
            false,
            |v: &u8, _, cx| {
                let v = *v;
                app::save_settings(move |s| s.battery_low_percent = v, cx);
            },
        ),
        cx,
    )
}

/// A tab of Settings
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    /// Appearance, startup, notifications
    General,
    Shortcuts,
    Updates,
    /// Developer mode, the settings folder, backup, reset, the setup
    Advanced,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::General, Tab::Shortcuts, Tab::Updates, Tab::Advanced];

    fn name(self) -> String {
        match self {
            Tab::General => t("ui.settings.general"),
            Tab::Shortcuts => t("ui.settings.shortcuts"),
            Tab::Updates => t("ui.settings.updates"),
            Tab::Advanced => t("ui.settings.advanced"),
        }
    }

    fn icon(self) -> IconName {
        match self {
            Tab::General => IconName::Settings,
            Tab::Shortcuts => IconName::Keyboard,
            Tab::Updates => IconName::ArrowSync,
            Tab::Advanced => IconName::Wrench,
        }
    }
}

/// Where the flyout opens from
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FlyoutFrom {
    None,
    Tray,
    Quick,
}

pub struct Settings {
    core: Entity<Core>,
    host: Entity<HostState>,
    tab: Tab,
    /// Shortcut keys: the row that waits for a key press
    recording: Option<HotkeyAction>,
    /// Takes the key press while a row records
    key_focus: FocusHandle,
}

impl Settings {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Settings {
        let core = app::core(cx);
        let host = host::state(cx);
        cx.observe(&core, |_, _, cx| cx.notify()).detach();
        cx.observe(&host, |_, _, cx| cx.notify()).detach();
        // The update notice opens the Updates tab, also while Settings shows
        cx.observe(&app::state(cx), |this: &mut Settings, _, cx| this.open_asked_updates(cx)).detach();
        let key_focus = cx.focus_handle();
        // A click elsewhere ends the recording
        cx.on_blur(&key_focus, window, |this: &mut Settings, _, cx| {
            if this.recording.take().is_some() {
                cx.notify();
            }
        })
        .detach();
        let mut this = Settings { core, host, tab: Tab::General, recording: None, key_focus };
        // Asked for before this screen was made
        let me = cx.weak_entity();
        window.defer(cx, move |_, cx| {
            let _ = me.update(cx, |this, cx| this.open_asked_updates(cx));
        });
        // For looking at one screen: open another tab first
        if let Some(name) = crate::demo::settings_tab() {
            this.tab = match name.as_str() {
                "shortcuts" => Tab::Shortcuts,
                "updates" => Tab::Updates,
                "advanced" => Tab::Advanced,
                _ => Tab::General,
            };
        }
        this
    }

    fn open_asked_updates(&mut self, cx: &mut Context<Self>) {
        if app::state(cx).update(cx, |s, _| s.take_settings_updates()) {
            self.select_tab(Tab::Updates, cx);
        }
    }

    fn select_tab(&mut self, tab: Tab, cx: &mut Context<Self>) {
        self.tab = tab;
        // A row that waits for a key stops waiting on another tab
        self.recording = None;
        cx.notify();
    }

    /// A key pressed while a shortcut row records: Esc ends the recording, a
    /// shortcut is saved, any other key is ignored
    fn on_record_key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(action) = self.recording else { return };
        cx.stop_propagation();
        let k = &e.keystroke;
        let m = &k.modifiers;
        if k.key == "escape" && !(m.control || m.alt || m.shift || m.platform) {
            self.recording = None;
            cx.notify();
            return;
        }
        let Some(spec) = shortcut_keys::spec_of(k) else { return };
        self.recording = None;
        cx.notify();
        app::save_settings(
            move |s| {
                s.hotkeys.insert(action.as_str().to_owned(), spec);
            },
            cx,
        );
    }

    /// One shortcut row: the key (a click records another), the button
    /// that removes it, what keeps it from working
    fn shortcut_row(
        &self,
        action: HotkeyAction,
        s: &CoreSettings,
        failed: &[String],
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = action.as_str();
        let saved = s.hotkeys.get(name).filter(|k| !k.is_empty());
        let recording = self.recording == Some(action);
        let (label, kind) = match saved {
            _ if recording => (t("ui.settings.key_recording"), ButtonKind::Strong),
            Some(k) => (shortcut_keys::key_label(k), ButtonKind::Default),
            None => (t("ui.settings.key_set"), ButtonKind::Default),
        };
        let record = ui::button(SharedString::from(format!("key-{name}")), label, kind).on_click(cx.listener(
            move |this, _, window, cx| {
                this.recording = if this.recording == Some(action) { None } else { Some(action) };
                this.key_focus.focus(window, cx);
                cx.notify();
            },
        ));
        let clear = saved.filter(|_| !recording).map(|_| {
            ui::icon_button(
                SharedString::from(format!("key-clear-{name}")),
                IconName::Dismiss,
                t("ui.settings.key_clear"),
            )
            .on_click(move |_, _, cx| {
                app::save_settings(
                    move |s| {
                        s.hotkeys.remove(name);
                    },
                    cx,
                );
            })
        });
        let hint = if recording {
            Some(t("ui.settings.key_recording_hint"))
        } else if action == HotkeyAction::Resync {
            Some(t("ui.settings.resync_key_hint"))
        } else {
            None
        };
        let error = if recording || saved.is_none() {
            None
        } else if let Some(first) = shortcut_keys::earlier_with_same_key(&s.hotkeys, action) {
            Some(t!("ui.settings.key_in_use_here", shortcut_keys::action_label(first)))
        } else {
            failed.iter().any(|f| f == name).then(|| t("ui.settings.key_in_use"))
        };
        ui::field(
            shortcut_keys::action_label(action),
            hint.map(SharedString::from),
            error.map(SharedString::from),
            // A row without the remove button keeps its room: the keys line up
            ui::inline().flex_nowrap().child(record).map(|d| match clear {
                Some(c) => d.child(c),
                None => d.child(div().flex_none().w(px(30.))),
            }),
            cx,
        )
    }

    fn check_now(&mut self, cx: &mut Context<Self>) {
        let task = app::request::<UpdateState>(Method::AppCheckUpdate, cx);
        cx.spawn(async move |_, cx: &mut AsyncApp| match task.await {
            Ok(u) if u.available.is_none() => {
                cx.update(|cx| app::notify(t!("update.uptodate", &u.current_version), NoticeKind::Info, cx));
            }
            Ok(_) => {}
            // A failed check stays in the section (UpdateState.error) with the
            // link to the releases page; other failures (no core) are a notice
            Err(e) if e.code != "update.failed" => {
                cx.update(|cx| app::notify(app::error_text(&e), NoticeKind::Error, cx));
            }
            Err(_) => {}
        })
        .detach();
    }

    fn quit(window: &mut Window, cx: &mut App) {
        dialog::ask(
            Question::new(t("ui.settings.quit")).confirm(t("ui.settings.quit")).danger(),
            |_, _| div().child(t("ui.settings.quit_confirm")).into_any_element(),
            |_, cx| {
                let quit = app::request::<serde_json::Value>(Method::AppQuit, cx);
                cx.spawn(async move |cx: &mut AsyncApp| {
                    let Err(e) = quit.await else { return };
                    // A core that runs as a service stays: app.close closes
                    // the window and the tray icon instead
                    cx.update(|cx| {
                        if e.code == "ipc.not_in_service" {
                            app::send(Method::AppClose, cx);
                        } else {
                            app::notify(app::error_text(&e), NoticeKind::Error, cx);
                        }
                    });
                })
                .detach();
            },
            window,
            cx,
        );
    }

    fn appearance(&self, s: &CoreSettings, cx: &App) -> impl IntoElement + use<> {
        let language =
            if LANGUAGES.iter().any(|(code, _)| *code == s.language) { s.language.clone() } else { "en".into() };
        let languages = LANGUAGES.iter().map(|(code, name)| Choice::new((*code).to_owned(), *name)).collect();
        ui::section(t("ui.settings.appearance"), None, cx)
            .child(ui::field(
                t("settings.language"),
                None,
                None,
                ui::select("language", &language, languages, false, |v: &String, _, cx| {
                    let v = v.clone();
                    app::save_settings(move |s| s.language = v, cx);
                }),
                cx,
            ))
            .child(theme_choice(s, cx))
            .child(device_order_choice(s, cx))
    }

    fn startup(&self, snap: &Snapshot, cx: &App) -> impl IntoElement + use<> {
        let s = &snap.settings;
        let from = if s.flyout_with_quick_settings {
            FlyoutFrom::Quick
        } else if s.tray_click_opens_window {
            FlyoutFrom::None
        } else {
            FlyoutFrom::Tray
        };
        let hint: Vec<String> = [
            (from != FlyoutFrom::Tray).then(|| t("ui.settings.flyout_from_hint")),
            (!host::mica()).then(|| t("ui.settings.flyout_from_win11")),
        ]
        .into_iter()
        .flatten()
        .collect();
        let hint = (!hint.is_empty()).then(|| SharedString::from(hint.join(" ")));
        ui::section(t("ui.settings.startup"), None, cx)
            // The service add-on starts with Windows whatever this says: on
            // and not changeable while connected to it
            .child(ui::toggle(
                "start-with-windows",
                t("settings.start_with_windows"),
                None,
                s.start_with_windows || snap.service_mode,
                snap.service_mode,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.start_with_windows = v, cx);
                },
                cx,
            ))
            // At logon: on starts BlueCaster with --background (only the tray
            // icon), off opens the window; it applies only with Windows
            .child(ui::toggle(
                "start-minimized",
                t("ui.settings.start_minimized"),
                Some(t("ui.settings.start_minimized_logon").into()),
                s.start_minimized,
                !s.start_with_windows || snap.service_mode,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.start_minimized = v, cx);
                },
                cx,
            ))
            .child(ui::toggle(
                "minimize-to-tray",
                t("settings.minimize_to_tray"),
                None,
                s.minimize_to_tray,
                false,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.minimize_to_tray = v, cx);
                },
                cx,
            ))
            // Off the tray icon, the icon's click opens the main window.
            // Quick Settings are Windows 11's, as Mica is
            .child(ui::field(
                t("ui.settings.flyout_from"),
                hint,
                None,
                ui::select(
                    "flyout-from",
                    &from,
                    vec![
                        Choice::new(FlyoutFrom::None, t("ui.settings.flyout_from_none")),
                        Choice::new(FlyoutFrom::Tray, t("ui.settings.flyout_from_tray")),
                        Choice::new(FlyoutFrom::Quick, t("ui.settings.flyout_from_quick")).disabled(!host::mica()),
                    ],
                    false,
                    |v: &FlyoutFrom, _, cx| {
                        let v = *v;
                        app::save_settings(
                            move |s| {
                                s.tray_click_opens_window = v != FlyoutFrom::Tray;
                                s.flyout_with_quick_settings = v == FlyoutFrom::Quick;
                            },
                            cx,
                        );
                    },
                ),
                cx,
            ))
    }

    fn notifications(&self, s: &CoreSettings, cx: &App) -> impl IntoElement + use<> {
        ui::section(t("ui.settings.notifications"), None, cx)
            .child(ui::toggle(
                "notify-connected",
                t("ui.settings.notify_connected"),
                None,
                s.notify_connected,
                false,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.notify_connected = v, cx);
                },
                cx,
            ))
            .child(battery_low_choice(s, cx))
    }

    /// Shortcut keys: a row per action, those of the earbuds' noise control
    /// under a heading of their own, where they can work
    /// ([`shortcut_keys::noise_keys_shown`])
    fn shortcuts(&self, snap: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (s, failed) = (&snap.settings, &snap.hotkeys_failed);
        let (noise, general): (Vec<HotkeyAction>, Vec<HotkeyAction>) =
            HotkeyAction::ALL.into_iter().partition(|a| a.is_noise());
        let mut section = ui::section(t("ui.settings.shortcuts"), None, cx)
            .id("shortcut-keys")
            .track_focus(&self.key_focus)
            .on_key_down(cx.listener(Self::on_record_key));
        for a in general {
            section = section.child(self.shortcut_row(a, s, failed, cx));
        }
        if !shortcut_keys::noise_keys_shown(s.developer_mode, &s.hotkeys, &snap.stream) {
            return section;
        }
        section =
            section.child(div().pt(theme::S2).font_weight(FontWeight::SEMIBOLD).child(t("ui.home.noise_control")));
        // Another app holds the earbuds' control channel: the keys reach
        // nothing until it lets go
        if ui_model::view::stream::read_only_buds(&snap.stream) {
            section = section.child(ui::hint(t("ui.settings.noise_keys_other_app"), cx));
        }
        for a in noise {
            section = section.child(self.shortcut_row(a, s, failed, cx));
        }
        section
    }

    fn updates(&self, snap: &Snapshot, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (s, update) = (&snap.settings, &snap.update);
        let phase = self.host.read(cx).update.clone();
        let check = ui::button("check-update", t("update.check"), ButtonKind::Default)
            .icon(icon(IconName::ArrowSync))
            .loading(update.checking)
            .disabled(update.checking)
            .on_click(cx.listener(|this, _, _, cx| this.check_now(cx)));
        let failed = (!update.checking).then_some(update.error.as_ref()).flatten();
        ui::section(t("ui.settings.updates"), Some(check.into_any_element()), cx)
            .when_some(failed, |d, message| d.child(update_check_failed(message, cx)))
            .when_some(update.available.as_ref(), |d, u| {
                let can_install = matches!(phase, UpdatePhase::Idle | UpdatePhase::Failed { .. });
                let unavailable = matches!(phase, UpdatePhase::Unavailable { .. });
                let (manifest, url) = (u.manifest_url.clone(), u.url.clone());
                let mb = |bytes: u64| format!("{:.1}", bytes as f64 / 1_048_576.);
                let progress = match &phase {
                    UpdatePhase::Unavailable { reason: UpdateUnavailable::Portable } => t("ui.update.portable"),
                    UpdatePhase::Unavailable { reason: UpdateUnavailable::Unsigned } => t("ui.update.unsigned"),
                    UpdatePhase::Idle => String::new(),
                    UpdatePhase::Downloading { version, downloaded, total } => {
                        let version = if version.is_empty() { &u.version } else { version };
                        let size = match total {
                            Some(total) => format!("{} / {} MB", mb(*downloaded), mb(*total)),
                            None => format!("{} MB", mb(*downloaded)),
                        };
                        t!("ui.update.downloading", version, size)
                    }
                    UpdatePhase::Waiting { version } => t!("ui.update.waiting", version),
                    UpdatePhase::Installing { version } => t!("ui.update.installing", version),
                    UpdatePhase::Failed { code, .. } => t!("ui.update.failed", code),
                };
                let body = div()
                    .flex()
                    .flex_col()
                    .gap(theme::S1)
                    .child(t!("ui.settings.update_available", &u.version, &update.current_version))
                    .when(!progress.is_empty(), |d| d.child(ui::hint(progress, cx)));
                let actions = ui::inline()
                    .when(can_install, |d| {
                        d.child(
                            ui::button("install-update", t("ui.update.install"), ButtonKind::Strong)
                                .icon(icon(IconName::ArrowSync))
                                .on_click(move |_, _, cx| host::update_install(&manifest, cx)),
                        )
                    })
                    .child(
                        ui::button(
                            "open-download",
                            t("ui.settings.open_download"),
                            if unavailable { ButtonKind::Strong } else { ButtonKind::Default },
                        )
                        .icon(icon(IconName::Open))
                        .on_click(move |_, _, cx| host::open_url(&url, cx)),
                    );
                d.child(ui::banner(
                    BannerKind::Info,
                    Some(t("update.available_title").into()),
                    Some(body.into_any_element()),
                    Some(actions.into_any_element()),
                    None,
                    cx,
                ))
            })
            .child(ui::toggle(
                "check-updates",
                t("settings.check_updates_on_startup"),
                None,
                s.check_updates_on_startup,
                false,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.check_updates_on_startup = v, cx);
                },
                cx,
            ))
            .child(ui::toggle(
                "include-prereleases",
                t("settings.include_prereleases"),
                None,
                s.include_prereleases,
                false,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.include_prereleases = v, cx);
                },
                cx,
            ))
    }

    fn advanced(&self, snap: &Snapshot, cx: &App) -> impl IntoElement + use<> {
        let config_dir = snap.config_dir.clone();
        ui::section(t("ui.settings.advanced"), None, cx)
            .child(ui::toggle(
                "developer-mode",
                t("ui.settings.developer_mode"),
                Some(t("ui.settings.developer_mode_hint").into()),
                snap.settings.developer_mode,
                false,
                |v, _, cx| {
                    let v = *v;
                    app::save_settings(move |s| s.developer_mode = v, cx);
                },
                cx,
            ))
            // A core that runs as a service keeps its folder protected
            .when(!snap.service_mode, |d| {
                d.child(
                    ui::setting_row(cx)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(t("ui.settings.config_folder"))
                                .child(ui::hint(config_dir.clone(), cx).font_family(theme::FONT_MONO)),
                        )
                        .child(
                            ui::button("open-config", t("ui.settings.open_config_folder"), ButtonKind::Default)
                                .icon(icon(IconName::FolderOpen))
                                .on_click(move |_, _, cx| host::open_folder(&config_dir, cx)),
                        ),
                )
                .child(
                    ui::setting_row(cx)
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .flex_1()
                                .min_w_0()
                                .child(t("ui.settings.backup"))
                                .child(ui::hint(t("ui.settings.backup_hint"), cx)),
                        )
                        .child(
                            ui::inline()
                                .child(
                                    ui::button("backup", t("ui.settings.backup_button"), ButtonKind::Default)
                                        .icon(icon(IconName::ArrowDownload))
                                        .on_click(|_, window, cx| ask_backup(window, cx)),
                                )
                                .child(
                                    ui::button("restore", t("ui.settings.restore_button"), ButtonKind::Default)
                                        .icon(icon(IconName::ArrowReset))
                                        .on_click(|_, _, cx| pick_restore(cx)),
                                ),
                        ),
                )
                .child(
                    ui::setting_row(cx).child(div().child(t("ui.settings.reset_all"))).child(
                        ui::button("reset-all", t("ui.settings.reset_button"), ButtonKind::Danger)
                            .icon(icon(IconName::Delete))
                            .on_click(|_, window, cx| ask_reset(window, cx)),
                    ),
                )
            })
            .child(
                ui::setting_row(cx).child(div().child(t("ui.setup.title"))).child(
                    ui::button("run-setup", t("ui.settings.run_setup"), ButtonKind::Default)
                        .icon(icon(IconName::Play))
                        .on_click(|_, _, cx| app::state(cx).update(cx, |s, cx| s.set_setup_active(true, cx))),
                ),
            )
    }
}

impl Render for Settings {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(snap) = self.core.read(cx).snap().cloned() else { return div().into_any_element() };
        let tabs = Tab::ALL.into_iter().map(|tab| Choice::new(tab, tab.name()).icon(tab.icon())).collect();
        let panel = div().flex().flex_col().gap(theme::S4);
        let panel = match self.tab {
            Tab::General => panel
                .child(self.appearance(&snap.settings, cx))
                .child(self.startup(&snap, cx))
                .child(self.notifications(&snap.settings, cx)),
            Tab::Shortcuts => panel.child(self.shortcuts(&snap, cx)),
            Tab::Updates => panel.child(self.updates(&snap, cx)),
            Tab::Advanced => panel.child(self.advanced(&snap, cx)),
        };
        ui::page("settings", t("settings.header"))
            .child(ui::tab_bar(
                "settings-tabs",
                &self.tab,
                tabs,
                cx.listener(|this, tab: &Tab, _, cx| this.select_tab(*tab, cx)),
            ))
            .child(panel)
            // Quit shows under every tab
            .child(
                div().flex().child(
                    ui::button("quit", t("ui.settings.quit"), ButtonKind::Danger)
                        .icon(icon(IconName::Power))
                        .on_click(|_, window, cx| Settings::quit(window, cx)),
                ),
            )
            .into_any_element()
    }
}

/// The file name the Save As dialog suggests for a backup
const BACKUP_FILE_NAME: &str = "BlueCaster-backup.zip";

/// A small hint under an option in a dialog, aligned with its label
fn option_hint(key: &str, cx: &App) -> gpui_kit::Div {
    div().ml(px(28.)).mb(theme::S2).text_size(theme::FS_SMALL).text_color(cx.palette().text_2).child(t(key))
}

/// Settings > Back up: whether the pairings go in, then where the file goes
fn ask_backup(window: &mut Window, cx: &mut App) {
    let pairings = cx.new(|_| false);
    let busy = dialog::busy_state(cx);
    let shown = pairings.clone();
    dialog::ask_run(
        |_, _| Question::new(t("ui.settings.backup_title")).confirm(t("ui.settings.backup_save")),
        busy,
        move |_, cx| {
            let on = *shown.read(cx);
            let set = shown.clone();
            div()
                .flex()
                .flex_col()
                .gap(theme::S3)
                .child(div().child(t("ui.settings.backup_text")))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::S1)
                        .child(ui::check(
                            "backup-pairings",
                            t("ui.settings.backup_pairings"),
                            on,
                            false,
                            move |v, window, cx| {
                                let v = *v;
                                set.update(cx, |b, cx| {
                                    *b = v;
                                    cx.notify();
                                });
                                window.refresh();
                            },
                        ))
                        .child(option_hint("ui.settings.backup_pairings_hint", cx)),
                )
                .into_any_element()
        },
        move |_, cx| save_backup(*pairings.read(cx), cx),
        window,
        cx,
    );
}

/// Asks where the backup goes, then has the core write it -> whether it
/// was saved (the dialog stays after a cancel or a failure)
fn save_backup(pairings: bool, cx: &mut App) -> Task<bool> {
    let pick = host::pick_backup_save_path(BACKUP_FILE_NAME, cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let path = match pick.await {
            Ok(Some(p)) => p,
            Ok(None) => return false,
            Err(e) => {
                cx.update(|cx| app::notify(t!("error.backup_failed", e), NoticeKind::Error, cx));
                return false;
            }
        };
        let call = Method::SettingsBackup { path: path.display().to_string(), pairings };
        let task = cx.update(|cx| app::request::<BackupInfo>(call, cx));
        match task.await {
            Ok(_) => {
                cx.update(|cx| app::notify(t("ui.settings.backup_saved"), NoticeKind::Info, cx));
                true
            }
            Err(e) => {
                cx.update(|cx| app::notify(app::error_text(&e), NoticeKind::Error, cx));
                false
            }
        }
    })
}

/// Settings > Restore: the file first, then what is in it and what happens
fn pick_restore(cx: &mut App) {
    let pick = host::pick_backup_open_path(cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let path = match pick.await {
            Ok(Some(p)) => p.display().to_string(),
            Ok(None) => return,
            Err(e) => {
                cx.update(|cx| app::notify(t!("ui.settings.restore_failed", e), NoticeKind::Error, cx));
                return;
            }
        };
        let task = cx.update(|cx| app::request::<BackupInfo>(Method::SettingsInspectBackup { path: path.clone() }, cx));
        match task.await {
            Ok(info) => cx.update(|cx| {
                let Some(window) = cx.active_window().or_else(|| cx.windows().into_iter().next()) else { return };
                let _ = window.update(cx, |_, window, cx| ask_restore(path, info, window, cx));
            }),
            Err(e) => cx.update(|cx| app::notify(app::error_text(&e), NoticeKind::Error, cx)),
        }
    })
    .detach();
}

/// What restoring the backup `info` at `path` replaces, and Restore
fn ask_restore(path: String, info: BackupInfo, window: &mut Window, cx: &mut App) {
    dialog::ask(
        Question::new(t("ui.settings.restore_title")).confirm(t("ui.settings.restore_confirm")).warn(),
        move |_, _| {
            let pairings = if info.pairings {
                t("ui.settings.restore_pairings_in")
            } else {
                t("ui.settings.restore_pairings_out")
            };
            div()
                .flex()
                .flex_col()
                .gap(theme::S3)
                .child(div().child(t!("ui.settings.restore_made", &info.created, &info.app_version)))
                .child(div().child(pairings))
                .child(div().child(t("ui.settings.restart_note")))
                .into_any_element()
        },
        move |_, cx| {
            let task = app::request::<serde_json::Value>(Method::SettingsRestore { path: path.clone() }, cx);
            restarting(task, false, cx);
        },
        window,
        cx,
    );
}

/// Settings > Reset all: what goes, with a backup offered first
fn ask_reset(window: &mut Window, cx: &mut App) {
    let mut question =
        Question::new(t("ui.settings.reset_title")).confirm(t("ui.settings.reset_button")).danger().warn();
    question.extra = Some(Extra {
        label: t("ui.settings.reset_backup_first").into(),
        icon: Some(IconName::ArrowDownload),
        on_click: Rc::new(|window, cx| {
            window.close_dialog(cx);
            window.defer(cx, ask_backup);
        }),
    });
    dialog::ask(
        question,
        |_, _| {
            div()
                .flex()
                .flex_col()
                .gap(theme::S3)
                .child(div().child(t("ui.settings.reset_text")))
                .child(div().child(t("ui.settings.restart_note")))
                .into_any_element()
        },
        |_, cx| {
            let task = app::request::<serde_json::Value>(Method::SettingsReset, cx);
            restarting(task, true, cx);
        },
        window,
        cx,
    );
}

/// The core restarts after a restore or reset: a notice, or the error.
/// `reset`: the window's own remembered choices go too.
fn restarting(task: Task<Result<serde_json::Value, ipc::ErrorInfo>>, reset: bool, cx: &mut App) {
    cx.spawn(async move |cx: &mut AsyncApp| match task.await {
        Ok(_) => cx.update(|cx| {
            if reset {
                crate::ui_state::reset();
            }
            app::notify(t("ui.settings.restarting"), NoticeKind::Info, cx);
        }),
        Err(e) => cx.update(|cx| app::notify(app::error_text(&e), NoticeKind::Error, cx)),
    })
    .detach();
}

/// A failed update check (update.error) and the way out: the releases page
pub fn update_check_failed(message: &Msg, cx: &App) -> impl IntoElement + use<> {
    let text = tm(Some(message));
    let text = if text.is_empty() { t("update.error") } else { text };
    let body: AnyElement = div().child(text).into_any_element();
    let open = ui::button("open-releases", t("ui.update.open_releases"), ButtonKind::Default)
        .icon(icon(IconName::Open))
        .on_click(|_, _, cx| host::open_url(LINKS.releases, cx));
    ui::banner(BannerKind::Error, Some(t("update.check").into()), Some(body), Some(open.into_any_element()), None, cx)
}

#[cfg(test)]
mod interaction_tests;

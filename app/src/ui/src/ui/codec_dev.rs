//! A codec's own developer overrides, in a tab of its settings on Codecs
//! (developer mode): AAC's encoder switches, LDAC's and LHDC V5's ABR, LE
//! Audio's presets. Overrides every codec takes stay on Developer > Codecs.
//! While one is set, the codec's settings button and its Developer tab
//! show it in the warning colour.

use gpui_kit::TestSupportExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, Entity, InteractiveElement as _, IntoElement as _, ParentElement as _, Styled as _, Window,
    div, px,
};
use ipc::Settings;
use ui_model::i18n::t;
use ui_model::le_presets;
use ui_model::t;
use ui_model::view::developer::{CodecOverrides, MEDIA_PRESETS, MIC_PRESETS, codec_overridden, codec_overrides};

use super::Choice;
use crate::app;
use crate::theme::{self, ActivePalette as _};

/// The tabs of a codec's settings dialog
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsTab {
    #[default]
    Settings,
    Developer,
}

/// The codec's settings have a Developer tab: developer mode, and the
/// codec has overrides of its own
pub fn has_tab(card: &str, s: &Settings) -> bool {
    s.developer_mode && codec_overrides(card).is_some()
}

/// The tabs over the settings of `card` (None: no Developer tab). The
/// Developer tab's name is in the warning colour, with a dot, while one of
/// its overrides is set.
pub fn tabs(
    card: &str,
    current: SettingsTab,
    s: &Settings,
    on_select: impl Fn(SettingsTab, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Option<AnyElement> {
    if !has_tab(card, s) {
        return None;
    }
    let warn = cx.palette().warn_text;
    let set = codec_overridden(card, s);
    let name = t("ui.nav.developer");
    let developer = if set {
        Tab::new()
            .aria_label(name.clone())
            .child(div().text_color(warn).child(name))
            .suffix(div().size(px(6.)).rounded_full().bg(warn).ml(theme::S1))
    } else {
        Tab::new().label(name)
    };
    let index = usize::from(current == SettingsTab::Developer);
    let bar = TabBar::new("codec-tab-bar")
        .underline()
        .selected_index(index)
        .child(Tab::new().label(t("ui.nav.settings")))
        .child(developer)
        .on_click(move |i: &usize, window, cx| {
            on_select(if *i == 1 { SettingsTab::Developer } else { SettingsTab::Settings }, window, cx);
        });
    Some(div().id("codec-settings-tabs").test_support().child(bar).into_any_element())
}

/// An LC3 preset as a list shows it: "48 kHz · 10 ms · 96 kbps · music
/// (48_4_1)"; Game Mode's note last, after the name ("48 kHz · Game Mode
/// (game_48) · vendor codec, experimental"): a long line is cut at its end
pub fn preset_label(name: &str) -> String {
    match le_presets::find(name) {
        Some(p) if p.note_key().is_some() => format!(
            "{} \u{b7} {} ({name}) \u{b7} {}",
            p.label(),
            t(p.kind_key()),
            p.note_key().map(t).unwrap_or_default()
        ),
        Some(p) => format!("{} \u{b7} {} ({name})", p.label(), t(p.kind_key())),
        None => name.to_owned(),
    }
}

/// A switch saved straight into the settings
fn toggle(id: &'static str, key: &str, hint: Option<&str>, value: bool, set: fn(&mut Settings, bool), cx: &App) -> Div {
    super::toggle(
        id,
        t(key),
        hint.map(|h| t(h).into()),
        value,
        false,
        move |v, _, cx| {
            let v = *v;
            app::save_settings(move |s| set(s, v), cx);
        },
        cx,
    )
}

/// The Developer tab of `card`'s settings. `bitrate`: the encoder's bit
/// rate field of a card with a bit rate range, kept by the dialog so what
/// is typed stays. `entry`: the LE Audio
/// headphones the tab was opened for: LC3's tab then shows their own
/// presets and the ones every device takes as two titled groups.
pub fn panel(
    card: &str,
    s: &Settings,
    bitrate: Option<&Entity<InputState>>,
    entry: Option<&ui_model::profile::AudioEntry>,
    cx: &App,
) -> Div {
    let (o, d) = (&s.dev_overrides, &s.dev_debug);
    let body = div().flex().flex_col().gap(theme::S3).child(super::hint(t("ui.codecs.dev_hint"), cx));
    // The encoder's bit rate, first: the codecs whose encoders take any rate
    let body = match (bitrate, ui_model::view::developer::bitrate_range(card)) {
        (Some(input), Some((min, max))) => body.child(super::field(
            t("ui.dev.bitrate"),
            Some(t!("ui.dev.bitrate_hint", min, max).into()),
            None,
            div().w(px(140.)).child(Input::new(input).aria_label(t("ui.dev.bitrate"))),
            cx,
        )),
        _ => body,
    };
    match codec_overrides(card) {
        Some(CodecOverrides::Aac) => body
            .child(toggle(
                "dev-aac-latm-v0",
                "ui.dev.aac_latm_v0",
                Some("ui.dev.aac_latm_v0_hint"),
                o.aac_latm_v0,
                |s, v| s.dev_overrides.aac_latm_v0 = v,
                cx,
            ))
            .child(toggle(
                "dev-aac-config-bitrate0",
                "ui.dev.aac_config_bitrate0",
                Some("ui.dev.aac_config_bitrate0_hint"),
                o.aac_config_bitrate0,
                |s, v| s.dev_overrides.aac_config_bitrate0 = v,
                cx,
            ))
            .child(toggle(
                "dev-aac-no-peak",
                "ui.dev.aac_no_peak",
                None,
                o.aac_no_peak,
                |s, v| s.dev_overrides.aac_no_peak = v,
                cx,
            ))
            .child(toggle(
                "dev-aac-no-afterburner",
                "ui.dev.aac_no_afterburner",
                None,
                o.aac_no_afterburner,
                |s, v| s.dev_overrides.aac_no_afterburner = v,
                cx,
            )),
        Some(CodecOverrides::Abr) => body.child(toggle(
            "dev-abr-extended",
            "ui.dev.abr_extended",
            Some("ui.dev.abr_extended_hint"),
            o.abr_extended,
            |s, v| s.dev_overrides.abr_extended = v,
            cx,
        )),
        Some(CodecOverrides::Le) => {
            let presets = |names: &[&str]| -> Vec<Choice<String>> {
                std::iter::once(Choice::new(String::new(), t("codec.auto")))
                    .chain(names.iter().map(|n| Choice::new((*n).to_owned(), preset_label(n))))
                    .collect()
            };
            let select = |id: &'static str, key: &str, value: &str, names: &[&str], set: fn(&mut Settings, String)| {
                super::field(
                    t(key),
                    None,
                    None,
                    super::select_labelled(
                        id,
                        t(key),
                        &value.to_owned(),
                        presets(names),
                        false,
                        move |v: &String, _, cx| {
                            let v = v.clone();
                            app::save_settings(move |s| set(s, v), cx);
                        },
                    ),
                    cx,
                )
            };
            let everyone = div()
                .flex()
                .flex_col()
                .gap(theme::S3)
                .child(select(
                    "dev-le-media-preset",
                    "ui.dev.le_media_preset",
                    &d.le_media_preset,
                    &MEDIA_PRESETS,
                    |s, v| {
                        s.dev_debug.le_media_preset = v;
                    },
                ))
                .child(select("dev-le-mic-preset", "ui.dev.le_mic_preset", &d.le_mic_preset, &MIC_PRESETS, |s, v| {
                    s.dev_debug.le_mic_preset = v;
                }))
                // Both presets: the media one with the Game context next to
                // the microphone's (issue #743)
                .child(super::toggle(
                    "dev-le-game-context",
                    t("ui.dev.le_game_context"),
                    Some(t("ui.dev.le_game_context_hint").into()),
                    d.le_game_context,
                    d.le_media_preset.trim().is_empty() || d.le_mic_preset.trim().is_empty(),
                    |v: &bool, _, cx| {
                        let v = *v;
                        app::save_settings(move |s| s.dev_debug.le_game_context = v, cx);
                    },
                    cx,
                ))
                // Without LC3 LL: the Game context next to the microphone
                // for one stereo headset of any chip, not only Qualcomm's
                // (issue #799)
                .child(super::toggle(
                    "dev-le-mic-game-any-chip",
                    t("ui.dev.le_mic_game_any_chip"),
                    Some(t("ui.dev.le_mic_game_any_chip_hint").into()),
                    d.le_mic_game_any_chip,
                    false,
                    |v: &bool, _, cx| {
                        let v = *v;
                        app::save_settings(move |s| s.dev_debug.le_mic_game_any_chip = v, cx);
                    },
                    cx,
                ))
                // Game Mode (vendor codec, experimental): a build with the
                // le-game-codec feature only
                .when(cfg!(feature = "le-game-codec"), |el| {
                    el.child(super::toggle(
                        "dev-le-game-mode",
                        t("ui.dev.le_game_mode"),
                        Some(t("ui.dev.le_game_mode_hint").into()),
                        d.le_game_mode,
                        false,
                        |v: &bool, _, cx| {
                            let v = *v;
                            app::save_settings(move |s| s.dev_debug.le_game_mode = v, cx);
                        },
                        cx,
                    ))
                });
            let body = body.child(super::hint(t("ui.codecs.dev_le_hint"), cx));
            match entry.filter(|e| e.le_audio) {
                // Theirs, then everyone's: each group under its own title
                Some(e) => body
                    .child(
                        super::section(t!("ui.codecs.dev_le_device_title", e.name.clone()), None, cx)
                            .child(super::hint(t("ui.codecs.dev_le_device_hint"), cx))
                            .child(device_le_rows(e, cx)),
                    )
                    .child(
                        super::section(t("ui.codecs.dev_le_all_title"), None, cx)
                            .child(super::hint(t("ui.codecs.dev_le_all_hint"), cx))
                            .child(everyone),
                    ),
                None => body.child(everyone),
            }
        }
        Some(CodecOverrides::Opus) | None => body,
    }
}

/// Game Mode's own settings, in its card's settings (no Developer tab
/// there: the card itself is offered in developer mode only): how many ISO
/// intervals a frame may be sent in, and how long the headphones hold it
/// before playing. A stream that plays takes them at once.
pub fn game_settings(s: &Settings, cx: &App) -> Vec<Div> {
    let d = &s.dev_debug;
    vec![game_flush_timeout(d.le_game_flush_timeout, cx), game_presentation(d.le_game_presentation_ms, cx)]
}

/// Game Mode's flush timeout: Auto (the default) or 1..=4 ISO intervals
/// (the latency one adds depends on the form: 5 ms, or 6.25 ms for earbuds
/// of one channel each, so the choices name the count only)
fn game_flush_timeout(value: u8, cx: &App) -> Div {
    let auto = ipc::LE_GAME_FLUSH_TIMEOUT_DEFAULT.to_string();
    let choices: Vec<Choice<u8>> = std::iter::once(Choice::new(0u8, t!("ui.dev.le_game_ft_auto", auto)))
        .chain((1..=4u8).map(|ft| Choice::new(ft, ft.to_string())))
        .collect();
    super::field(
        t("ui.dev.le_game_ft"),
        Some(t("ui.dev.le_game_ft_hint").into()),
        None,
        super::select_labelled("dev-le-game-ft", t("ui.dev.le_game_ft"), &value, choices, false, |v: &u8, _, cx| {
            let v = *v;
            app::save_settings(move |s| s.dev_debug.le_game_flush_timeout = v, cx);
        }),
        cx,
    )
}

/// Game Mode's presentation delay: Auto (the preset's: 10 ms, 13 for true
/// wireless) or another. One the headphones do not take becomes their
/// nearest (5: their shortest, most name 5.4 ms or more)
fn game_presentation(value: u8, cx: &App) -> Div {
    let choices: Vec<Choice<u8>> = std::iter::once(Choice::new(0u8, t!("ui.dev.le_game_ft_auto", "10/13")))
        .chain([5, 6, 8, 10, 13, 16, 20, 25, 30, 40].map(|ms: u8| Choice::new(ms, ms.to_string())))
        .collect();
    super::field(
        t("ui.dev.le_game_pd"),
        Some(t("ui.dev.le_game_pd_hint").into()),
        None,
        super::select_labelled("dev-le-game-pd", t("ui.dev.le_game_pd"), &value, choices, false, |v: &u8, _, cx| {
            let v = *v;
            app::save_settings(move |s| s.dev_debug.le_game_presentation_ms = v, cx);
        }),
        cx,
    )
}

/// The presets of the headphones of `entry` in LC3's Developer tab, kept in
/// their profile and taken before the ones every device takes (music, music
/// while the microphone runs, the microphone; the Game context next to the
/// microphone). Offered: what the headphones allowed at their last stream,
/// else every preset.
fn device_le_rows(entry: &ui_model::profile::AudioEntry, cx: &App) -> Div {
    // No profile yet: Auto everywhere (the first choice makes one)
    let p = entry.profile.clone().unwrap_or_else(ui_model::profile::new_profile);
    let (sinks, mics, _) = le_presets::choices(&entry.device);
    let presets = |names: &[&str], value: &str| -> Vec<Choice<String>> {
        let mut list: Vec<Choice<String>> = std::iter::once(Choice::new(String::new(), t("codec.auto")))
            .chain(names.iter().map(|n| Choice::new((*n).to_owned(), preset_label(n))))
            .collect();
        // One saved that the headphones no longer list stays shown
        if !value.is_empty() && !names.contains(&value) {
            list.push(Choice::new(value.to_owned(), preset_label(value)));
        }
        list
    };
    let select = |id: &'static str, key: &str, value: &str, names: &[&str], set: fn(&mut ipc::Profile, String)| {
        let entry = entry.clone();
        super::field(
            t(key),
            None,
            None,
            super::select_labelled(
                id,
                t(key),
                &value.to_owned(),
                presets(names, value),
                false,
                move |v: &String, _, cx| {
                    let v = v.clone();
                    crate::screens::codecs::save_entry(&entry, move |p| set(p, v), cx).detach();
                },
            ),
            cx,
        )
    };
    // Greyed until both presets are set, as the switch every device takes
    let game = {
        let entry = entry.clone();
        super::toggle(
            "dev-le-device-call-game",
            t("ui.dev.le_game_context"),
            Some(t("ui.dev.le_game_context_hint").into()),
            p.le_call_game,
            p.le_call_preset.is_empty() || p.le_mic_preset.is_empty(),
            move |v, _, cx| {
                let v = *v;
                crate::screens::codecs::save_entry(&entry, move |p| p.le_call_game = v, cx).detach();
            },
            cx,
        )
    };
    div()
        .flex()
        .flex_col()
        .gap(theme::S3)
        .child(select("dev-le-device-preset", "ui.dev.le_media_preset", &p.le_preset, &sinks, |p, v| p.le_preset = v))
        .child(select(
            "dev-le-device-call-preset",
            "ui.codecs.dev_le_device_call_preset",
            &p.le_call_preset,
            &sinks,
            |p, v| p.le_call_preset = v,
        ))
        .child(select("dev-le-device-mic-preset", "ui.dev.le_mic_preset", &p.le_mic_preset, &mics, |p, v| {
            p.le_mic_preset = v
        }))
        .child(game)
}

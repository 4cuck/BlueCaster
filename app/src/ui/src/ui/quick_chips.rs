//! The headphones' quick buttons under a device's ring (Home's card, the
//! flyout) and beside the EQ button in the sidebar: noise control (a click
//! goes to the next mode the headphones offer, as their own button does),
//! connecting to two devices at once, and crossfeed (developer mode). Each
//! shows only while it applies: the first two while the device streams and
//! its headphones offer them. They look like the EQ and microphone buttons.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::{AnyElement, App, Hsla, IntoElement as _, SharedString, Styled as _};
use ipc::{Method, NoiseMode, StreamStatus};
use ui_model::i18n::t;
use ui_model::profile::AudioEntry;
use ui_model::view::buds;
use ui_model::view::multi::stream_address;
use ui_model::view::stream::{next_noise, noise_choices, read_only_buds};

use crate::app;
use crate::theme::ActivePalette as _;
use crate::ui::stream::{CHIP_H, CHIP_W};

/// The stream's status while it plays on the device at `address`
fn stream_of(address: &str, cx: &App) -> Option<StreamStatus> {
    let snap = app::core(cx).read(cx).snap()?;
    stream_address(snap).filter(|a| a.eq_ignore_ascii_case(address)).map(|_| snap.stream.clone())
}

/// An icon drawn as the EQ button's: thin strokes on a 20 px grid
fn drawn(paths: &str) -> gpui_kit::component::Icon {
    let svg = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 20 20'><g fill='none' stroke='black' \
         stroke-width='1.1' stroke-linecap='round' stroke-linejoin='round'>{paths}</g></svg>"
    );
    gpui_kit::component::Icon::default().data(svg.as_bytes())
}

fn noise_icon(mode: Option<NoiseMode>) -> gpui_kit::component::Icon {
    drawn(match mode {
        // A thick wall around the ear: nothing comes in
        Some(NoiseMode::NoiseCancellation) => {
            "<circle cx='10' cy='10' r='6.2' stroke-width='2.6'/><circle cx='10' cy='10' r='2' fill='black'/>"
        }
        // No wall, sound waves coming in from both sides
        Some(NoiseMode::Transparency) => {
            "<circle cx='10' cy='10' r='2' fill='black'/><path d='M6.6 7a4.2 4.2 0 0 0 0 6M13.4 7a4.2 4.2 0 0 1 0 \
             6M4 4.6a7.6 7.6 0 0 0 0 10.8M16 4.6a7.6 7.6 0 0 1 0 10.8'/>"
        }
        Some(NoiseMode::Adaptive) => "<circle cx='10' cy='10' r='6.5'/><path d='M7.6 13 10 7l2.4 6M8.5 11h3'/>",
        _ => "<circle cx='10' cy='10' r='6.5'/><path d='M5.4 14.6 14.6 5.4'/>",
    })
}

/// A phone and a laptop
fn multipoint_icon() -> gpui_kit::component::Icon {
    drawn("<rect x='1.5' y='4' width='6' height='12' rx='1.2'/><path d='M9.5 5h8.5v7.5h-8.5zM8.5 15h10.5'/>")
}

/// Left and right crossing over
fn crossfeed_icon() -> gpui_kit::component::Icon {
    drawn("<path d='M3 6.5c6 0 8 7 14 7M3 13.5c6 0 8-7 14-7'/>")
}

/// One round button in the EQ button's style: lit (accent) while `lit`
fn chip(
    id: String,
    icon: gpui_kit::component::Icon,
    lit: bool,
    disabled: bool,
    label: String,
    on_click: impl Fn(&mut App) + 'static,
    cx: &App,
) -> AnyElement {
    let p = *cx.palette();
    let (line, color): (Hsla, Hsla) = if lit { (p.accent_fill, p.accent_fill) } else { (p.border_strong, p.text_2) };
    Button::new(SharedString::from(id))
        .ghost()
        .xsmall()
        .icon(icon.xsmall().text_color(color))
        .accessibility_label(label.clone())
        .tooltip(label)
        .w(CHIP_W)
        .h(CHIP_H)
        .rounded_full()
        .border_1()
        .border_color(line)
        .disabled(disabled)
        .on_click(move |_, _, cx| {
            on_click(cx);
            cx.refresh_windows();
        })
        .into_any_element()
}

/// "Noise control: Noise cancellation"; a click asks for the next mode
fn noise_chip(entry: &AudioEntry, s: &StreamStatus, cx: &App) -> Option<AnyElement> {
    let (choices, current) = noise_choices(s);
    if choices.is_empty() {
        return None;
    }
    let state =
        choices.iter().find(|(m, _)| Some(*m) == current).map_or_else(|| t("ui.codec.none"), |(_, l)| l.clone());
    let next = next_noise(s);
    Some(chip(
        format!("noise-chip-{}", entry.key),
        noise_icon(current),
        current.is_some_and(|m| m != NoiseMode::Off),
        next.is_none(),
        format!("{}: {state}", t("ui.home.noise_control")),
        move |cx| {
            if let Some(mode) = next {
                app::send(Method::StreamSetNoiseControl { mode }, cx);
            }
        },
        cx,
    ))
}

fn on_off(on: bool) -> String {
    t(if on { "ui.state_on" } else { "ui.state_off" })
}

/// Connecting to two devices at once, on or off
fn multipoint_chip(entry: &AudioEntry, s: &StreamStatus, cx: &App) -> Option<AnyElement> {
    let on = buds::multipoint(s)?;
    Some(chip(
        format!("multipoint-chip-{}", entry.key),
        multipoint_icon(),
        on,
        read_only_buds(s),
        format!("{}: {}", t("ui.home.multipoint_tip"), on_off(on)),
        move |cx| app::send(Method::StreamSetMultipoint { on: !on }, cx),
        cx,
    ))
}

/// The device's crossfeed on or off (developer mode)
fn crossfeed_chip(entry: &AudioEntry, cx: &App) -> Option<AnyElement> {
    let (on, toggle) = crate::ui::crossfeed::quick(entry, cx)?;
    Some(chip(
        format!("crossfeed-chip-{}", entry.key),
        crossfeed_icon(),
        on,
        false,
        format!("{}: {}", t("ui.dev.crossfeed"), on_off(on)),
        toggle,
        cx,
    ))
}

/// The buttons that apply to `entry` now, in their order; empty: none
pub fn quick_chips(entry: &AudioEntry, cx: &App) -> Vec<AnyElement> {
    let s = stream_of(&entry.address, cx);
    let mut out = Vec::new();
    if let Some(s) = &s {
        out.extend(noise_chip(entry, s, cx));
        out.extend(multipoint_chip(entry, s, cx));
    }
    out.extend(crossfeed_chip(entry, cx));
    out
}

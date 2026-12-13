//! Crossfeed (issue #699, developer mode): each device's own, chosen on
//! Audio Devices beside the EQ and switched on or off with a quick button
//! (ui::quick_chips) on Home's card, in the flyout and the sidebar. A
//! stream of the device takes a change at once.

use gpui_kit::{AnyElement, App, IntoElement as _, Task, Window};
use ipc::{Crossfeed, CrossfeedSetting, Device};
use ui_model::i18n::t;
use ui_model::profile::{AudioEntry, audio_entries, codecs_entries, device_key};

use crate::app;
use crate::screens::codecs::save_entry;
use crate::ui::{self, Choice, dialog};

/// The presets, strongest first
fn choices() -> Vec<Choice<Crossfeed>> {
    vec![
        Choice::new(Crossfeed::Off, t("ui.dev.crossfeed_off")),
        Choice::new(Crossfeed::VeryStrong, t("ui.dev.crossfeed_very_strong")),
        Choice::new(Crossfeed::Strong, t("ui.dev.crossfeed_strong")),
        Choice::new(Crossfeed::Default, t("ui.dev.crossfeed_default")),
        Choice::new(Crossfeed::ChuMoy, t("ui.dev.crossfeed_chu_moy")),
        Choice::new(Crossfeed::JanMeier, t("ui.dev.crossfeed_jan_meier")),
    ]
}

/// Developer > Features > Crossfeed, in developer mode
fn developer(cx: &App) -> bool {
    app::core(cx).read(cx).snap().is_some_and(|s| ui_model::view::developer::feature(&s.settings, |f| f.crossfeed))
}

/// Saves a device's crossfeed. True once saved.
fn save(entry: &AudioEntry, c: CrossfeedSetting, cx: &App) -> Task<bool> {
    let task = save_entry(entry, move |p| p.crossfeed = c, cx);
    cx.spawn(async move |_: &mut gpui_kit::AsyncApp| task.await.is_some())
}

/// The setting with the list's choice: Off turns it off and keeps the preset
fn chosen(cur: CrossfeedSetting, v: Crossfeed) -> CrossfeedSetting {
    match v {
        Crossfeed::Off => CrossfeedSetting { enabled: false, ..cur },
        p => CrossfeedSetting { enabled: true, preset: p },
    }
}

/// The setting switched on or off, its preset kept
fn switched(cur: CrossfeedSetting, on: bool) -> CrossfeedSetting {
    CrossfeedSetting { enabled: on, ..cur }
}

/// Audio Devices' More settings: the device's crossfeed with its hint
/// (developer mode only). A device with a classic and an LE Audio side has
/// one card: the value of the side shown (else the other's), saved for both
/// (the side that streams takes it), as Swap L/R is.
pub fn device_field(device: &Device, cx: &App) -> Option<AnyElement> {
    if !developer(cx) {
        return None;
    }
    let own = device_key(&device.address, device.le_audio);
    let mut sides: Vec<AudioEntry> = codecs_entries(app::core(cx).read(cx).snap()?)
        .into_iter()
        .filter(|e| e.address.eq_ignore_ascii_case(&device.address) && !e.device.hearing_aid)
        .collect();
    // The side shown first
    sides.sort_by_key(|e| e.key != own);
    let cur = sides.iter().find_map(|e| e.profile.as_ref()).map(|p| p.crossfeed).unwrap_or_default();
    let value = cur.in_force().unwrap_or(Crossfeed::Off);
    if sides.is_empty() {
        return None;
    }
    let id = ("crossfeed", own.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b))));
    Some(
        ui::field(
            t("ui.dev.crossfeed"),
            Some(t("ui.dev.crossfeed_hint").into()),
            None,
            ui::select(id, &value, choices(), false, move |v: &Crossfeed, _, cx| {
                for e in &sides {
                    save(e, chosen(cur, *v), cx).detach();
                }
            }),
            cx,
        )
        .into_any_element(),
    )
}

/// What plays for the device of `key` (Off without a profile)
pub fn in_force_of(key: &str, cx: &App) -> Crossfeed {
    app::core(cx)
        .read(cx)
        .snap()
        .and_then(|s| audio_entries(s).into_iter().find(|e| e.key == key))
        .and_then(|e| e.profile)
        .and_then(|p| p.crossfeed.in_force())
        .unwrap_or(Crossfeed::Off)
}

/// The device's crossfeed in a dialog (Developer > TWS's signal chain)
pub fn open_dialog(key: String, window: &mut Window, cx: &mut App) {
    dialog::ask(
        dialog::Question::new(t("ui.dev.crossfeed")),
        move |_, cx| field_of(key.clone(), cx).unwrap_or_else(|| gpui_kit::div().into_any_element()),
        |_, _| {},
        window,
        cx,
    );
}

/// The list of the device of `key`
fn field_of(key: String, cx: &App) -> Option<AnyElement> {
    let entry = audio_entries(app::core(cx).read(cx).snap()?).into_iter().find(|e| e.key == key)?;
    let cur = entry.profile.as_ref().map(|p| p.crossfeed).unwrap_or_default();
    let value = cur.in_force().unwrap_or(Crossfeed::Off);
    let id = ("crossfeed", key.bytes().fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(usize::from(b))));
    Some(
        ui::field(
            t("ui.dev.crossfeed"),
            Some(t("ui.dev.crossfeed_hint").into()),
            None,
            ui::select(id, &value, choices(), false, move |v: &Crossfeed, _, cx| {
                save(&entry, chosen(cur, *v), cx).detach();
            }),
            cx,
        )
        .into_any_element(),
    )
}

/// A quick button's click
pub type Click = Box<dyn Fn(&mut App)>;

/// The quick button's state and its click (developer mode): on or off, the
/// preset kept
pub fn quick(entry: &AudioEntry, cx: &App) -> Option<(bool, Click)> {
    if !developer(cx) {
        return None;
    }
    let entry = entry.clone();
    let cur = entry.profile.as_ref().map(|p| p.crossfeed).unwrap_or_default();
    Some((cur.enabled, Box::new(move |cx: &mut App| save(&entry, switched(cur, !cur.enabled), cx).detach())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_keeps_the_preset() {
        let cur = CrossfeedSetting { enabled: true, preset: Crossfeed::JanMeier };
        let off = chosen(cur, Crossfeed::Off);
        assert_eq!(off, CrossfeedSetting { enabled: false, preset: Crossfeed::JanMeier });
        assert_eq!(switched(off, true), cur);
        assert_eq!(chosen(off, Crossfeed::ChuMoy), CrossfeedSetting { enabled: true, preset: Crossfeed::ChuMoy });
        // Never chosen: the switch turns on Default
        assert_eq!(switched(CrossfeedSetting::default(), true).in_force(), Some(Crossfeed::Default));
    }
}

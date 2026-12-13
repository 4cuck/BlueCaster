//! A device's channels on Audio Devices: left and right swapped (classic
//! and LE Audio), and, for a member of an LE Audio set, what an earbud
//! plays while the other one is
//! gone (Auto: its own side, as planned; Left; Right; Mono, the default). Kept in its
//! profile (`le_swap_channels`, `le_alone_channel`); a stream of it takes a
//! change in place, from the next frame.

use gpui_kit::{AnyElement, App, IntoElement as _, ParentElement as _, Styled as _, div};
use ipc::{Device, Profile};
use ui_model::i18n::t;
use ui_model::profile::{AudioEntry, audio_entries, device_key, dual_mode_on, twin_of};

use super::Choice;
use crate::app;
use crate::screens::codecs::save_entry;
use crate::theme;

/// What an earbud left alone plays, as `le_alone_channel` keeps it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AloneChannel {
    Auto,
    Left,
    Right,
    Mono,
}

impl AloneChannel {
    pub const ALL: [AloneChannel; 4] =
        [AloneChannel::Auto, AloneChannel::Left, AloneChannel::Right, AloneChannel::Mono];

    /// The profile's choice: "" and anything unknown are mono, as the core
    /// reads them
    pub fn of(p: Option<&Profile>) -> AloneChannel {
        match p.map(|p| p.le_alone_channel.as_str()) {
            Some("auto") => AloneChannel::Auto,
            Some("left") => AloneChannel::Left,
            Some("right") => AloneChannel::Right,
            _ => AloneChannel::Mono,
        }
    }

    /// As saved: mono, the default, as none
    pub fn saved(self) -> &'static str {
        match self {
            AloneChannel::Auto => "auto",
            AloneChannel::Left => "left",
            AloneChannel::Right => "right",
            AloneChannel::Mono => "",
        }
    }

    fn label(self) -> String {
        t(match self {
            AloneChannel::Auto => "ui.profile.le_alone_auto",
            AloneChannel::Left => "ui.profile.le_alone_left",
            AloneChannel::Right => "ui.profile.le_alone_right",
            AloneChannel::Mono => "ui.profile.le_alone_mono",
        })
    }
}

/// The earbud whose microphone is used, as `le_mic_side` keeps it
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MicSide {
    Auto,
    Left,
    Right,
}

impl MicSide {
    pub const ALL: [MicSide; 3] = [MicSide::Auto, MicSide::Left, MicSide::Right];

    /// The profile's choice: "" and anything unknown are Auto, as the core
    /// reads them
    pub fn of(p: Option<&Profile>) -> MicSide {
        match p.map(|p| p.le_mic_side.as_str()) {
            Some("left") => MicSide::Left,
            Some("right") => MicSide::Right,
            _ => MicSide::Auto,
        }
    }

    /// As saved: Auto, the default, as none
    pub fn saved(self) -> &'static str {
        match self {
            MicSide::Auto => "",
            MicSide::Left => "left",
            MicSide::Right => "right",
        }
    }

    fn label(self) -> String {
        t(match self {
            MicSide::Auto => "ui.mic_side_auto",
            MicSide::Left => "ui.mic_side_left",
            MicSide::Right => "ui.mic_side_right",
        })
    }
}

/// Audio Devices: which earbud's microphone is used, under the microphone's
/// adjustments (LE Audio only; in Both modes the LE Audio side's; developer
/// mode only, as the core uses it). Headphones with one microphone play on
/// as before.
pub fn mic_side_field(device: &Device, disabled: bool, cx: &App) -> Option<AnyElement> {
    if !app::core(cx).read(cx).snap()?.settings.developer_mode {
        return None;
    }
    let le = if device.le_audio { Some(device.clone()) } else { other_side(device, cx) };
    let le = le.filter(|d| d.le_audio && !d.hearing_aid)?;
    let key = device_key(&le.address, true);
    let side = MicSide::of(entry_of(&key, cx)?.profile.as_ref());
    let choices = MicSide::ALL.iter().map(|&c| Choice::new(c, c.label()).disabled(disabled)).collect();
    // One line, the choice under its label when narrow
    Some(
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(theme::S2)
            // As a nav_line, which it stands under
            .px(theme::S2)
            .min_h(gpui_kit::px(40.))
            .child(t("ui.mic_side"))
            .child(super::segmented("mic-side", &side, choices, move |v: &MicSide, _, cx| {
                let v = *v;
                save(&key, move |p| p.le_mic_side = v.saved().to_owned(), cx);
            }))
            .into_any_element(),
    )
}

fn entry_of(key: &str, cx: &App) -> Option<AudioEntry> {
    let snap = app::core(cx).read(cx).snap()?;
    audio_entries(snap).into_iter().find(|e| e.key == key)
}

/// Saves the change into the device's profile (made when it has none yet)
fn save(key: &str, edit: impl FnOnce(&mut Profile) + 'static, cx: &mut App) {
    if let Some(e) = entry_of(key, cx) {
        save_entry(&e, edit, cx).detach();
    }
}

/// A member of a coordinated set: seen as one in a scan, or the other
/// members learned at a connection
fn in_set(device: &Device) -> bool {
    device.le_audio_set || !device.set_addresses.is_empty()
}

/// In Both modes, the other side of `device` (its classic or LE Audio
/// entry of the same address)
fn other_side(device: &Device, cx: &App) -> Option<Device> {
    let snap = app::core(cx).read(cx).snap()?;
    if !dual_mode_on(&snap.settings) {
        return None;
    }
    twin_of(&snap.devices, &device.address, device.le_audio).cloned()
}

/// The device's channel settings for its dialog: the crossfeed (developer
/// mode), left and right swapped (classic and LE Audio; in Both modes saved
/// for both sides, the one that streams takes it), and what an earbud alone
/// plays (an LE Audio set only)
pub fn le_channels(device: &Device, cx: &App) -> Vec<AnyElement> {
    let key = device_key(&device.address, device.le_audio);
    let other = other_side(device, cx);
    let le = if device.le_audio { Some(device.clone()) } else { other.clone() };
    let le_key = le.as_ref().map(|d| device_key(&d.address, true));
    let profile = entry_of(&key, cx).and_then(|e| e.profile);
    let le_profile = le_key.as_ref().and_then(|k| entry_of(k, cx)).and_then(|e| e.profile);
    let swapped = profile.as_ref().is_some_and(|p| p.le_swap_channels);
    let alone = AloneChannel::of(le_profile.as_ref());
    let swap = {
        let keys: Vec<String> =
            std::iter::once(key.clone()).chain(other.as_ref().map(|d| device_key(&d.address, d.le_audio))).collect();
        super::toggle(
            "le-swap-channels",
            t("ui.profile.le_swap_channels"),
            None,
            swapped,
            false,
            move |v: &bool, _, cx| {
                let v = *v;
                for k in &keys {
                    save(k, move |p| p.le_swap_channels = v, cx);
                }
            },
            cx,
        )
    };
    let key = le_key.unwrap_or(key);
    let choices = AloneChannel::ALL.iter().map(|&c| Choice::new(c, c.label())).collect();
    // Only a set has an earbud that can be left alone
    let alone_field = le.as_ref().is_some_and(in_set).then(|| {
        super::field(
            t("ui.profile.le_alone_channel"),
            Some(t("ui.profile.le_alone_channel_hint").into()),
            None,
            div().w(gpui_kit::px(170.)).child(super::select_labelled(
                "le-alone-channel",
                t("ui.profile.le_alone_channel"),
                &alone,
                choices,
                false,
                move |v: &AloneChannel, _, cx| {
                    let v = *v;
                    save(&key, move |p| p.le_alone_channel = v.saved().to_owned(), cx);
                },
            )),
            cx,
        )
        .into_any_element()
    });
    super::crossfeed::device_field(device, cx)
        .into_iter()
        .chain(std::iter::once(swap.into_any_element()))
        .chain(alone_field)
        .collect()
}

/// Audio Devices: the device's other settings (crossfeed, channels) as a
/// line that opens them in a dialog, beside the microphone adjustments'
/// line; no value (there are too many to sum up)
pub fn channels_line(device: &Device, cx: &App) -> gpui_kit::Stateful<gpui_kit::Div> {
    let d = device.clone();
    super::nav_line(
        "device-more-settings",
        t("ui.profile.more_settings"),
        "",
        false,
        move |_, window, cx| {
            let d = d.clone();
            super::dialog::ask(
                super::dialog::Question::new(t("ui.profile.more_settings")),
                move |_, cx| {
                    div()
                        .flex()
                        .flex_col()
                        .gap(theme::S3)
                        .children(le_channels(&d, cx))
                        .children(super::buds_eq::multipoint_toggle(&d.address, cx))
                        .into_any_element()
                },
                |_, _| {},
                window,
                cx,
            );
        },
        cx,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_or_empty_choice_is_mono_and_mono_is_saved_as_none() {
        let mut p = ui_model::profile::new_profile();
        assert_eq!(AloneChannel::of(Some(&p)), AloneChannel::Mono);
        assert_eq!(AloneChannel::of(None), AloneChannel::Mono);
        for c in AloneChannel::ALL {
            p.le_alone_channel = c.saved().to_owned();
            assert_eq!(AloneChannel::of(Some(&p)), c);
        }
        p.le_alone_channel = "both".into();
        assert_eq!(AloneChannel::of(Some(&p)), AloneChannel::Mono);
        assert_eq!(AloneChannel::Mono.saved(), "");
    }

    #[test]
    fn an_unknown_microphone_side_is_auto_and_auto_is_saved_as_none() {
        let mut p = ui_model::profile::new_profile();
        assert_eq!(MicSide::of(None), MicSide::Auto);
        for c in MicSide::ALL {
            p.le_mic_side = c.saved().to_owned();
            assert_eq!(MicSide::of(Some(&p)), c);
        }
        p.le_mic_side = "both".into();
        assert_eq!(MicSide::of(Some(&p)), MicSide::Auto);
        assert_eq!(MicSide::Auto.saved(), "");
    }

    const ADDR: &str = "0A:00:00:00:00:02";

    #[test]
    fn only_a_set_member_can_be_left_alone() {
        let mut d = le_device(true);
        assert!(!in_set(&d));
        d.set_addresses = vec!["0A:00:00:00:00:03".into()];
        assert!(in_set(&d));
        d.set_addresses.clear();
        d.le_audio_set = true;
        assert!(in_set(&d));
    }

    fn le_device(le_audio: bool) -> Device {
        serde_json::from_value(serde_json::json!({
            "address": ADDR, "name": "Test Buds", "saved": true, "audio": true, "le_audio": le_audio
        }))
        .unwrap()
    }

    #[gpui_kit::test]
    fn a_change_is_saved_into_the_le_devices_profile(cx: &mut gpui_kit::TestAppContext) {
        use crate::testing::{Harness, device, profile, snapshot};
        let mut s = snapshot();
        // LE Audio devices are listed with LE Audio on (developer mode)
        s["settings"]["developer_mode"] = serde_json::json!(true);
        s["settings"]["le_audio_experimental"] = serde_json::json!(true);
        let mut d = device(ADDR, "Test Buds");
        d["le_audio"] = serde_json::json!(true);
        s["devices"] = serde_json::json!([d]);
        s["profiles"] =
            serde_json::json!([profile("Test Buds", ADDR, "Test Buds", serde_json::json!({"le_audio": true}))]);
        let mut h = Harness::start(cx, s);
        let key = device_key(ADDR, true);
        cx.update(|cx| {
            assert!(!le_channels(&le_device(true), cx).is_empty());
            // A classic device swaps its channels too; no earbud left alone.
            // The crossfeed (developer mode) is the device's whichever side
            // is shown: here the LE Audio side's profile
            assert_eq!(le_channels(&le_device(false), cx).len(), 2);
            save(&key, |p| p.le_swap_channels = true, cx);
        });
        h.settle(cx);
        let saved = h.last_saved();
        assert_eq!(saved["le_swap_channels"], serde_json::json!(true));
        assert_eq!(saved["le_alone_channel"], serde_json::json!(""));
    }
}

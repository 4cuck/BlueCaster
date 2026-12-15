//! The receivers of the running Auracast broadcast, on the Auracast screen
//! and in the tray flyout: what each does, a button per output it plays
//! that makes it say that output (Windows' voice, played on that BIS only),
//! its own volume (VCP, auracast.set_receiver_volume: kept per speaker and
//! set at each connection) and Reconnect (auracast.reconnect_receiver).

use base64::Engine as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{App, AppContext as _, AsyncApp, Div, ParentElement as _, SharedString, Styled as _, div, px};
use ipc::{AuracastReceiverStatus, Method};
use ui_model::i18n::t;
use ui_model::view::auracast::{channel_label, receiver_status_text};

use crate::app::{self, NoticeKind};
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, ButtonKind};

/// How much a receiver's volume moves per click (%)
const VOLUME_STEP: i16 = 5;

/// The receivers, one row each. `live`: the broadcast runs (the buttons
/// work); `stacked`: the buttons under the state (the narrow flyout), else
/// beside it. `id`: the ids' prefix, one per place.
pub fn receiver_rows(list: &[AuracastReceiverStatus], live: bool, stacked: bool, id: &str, cx: &App) -> Div {
    let p = *cx.palette();
    let rows = list.iter().enumerate().map(|(ix, r)| {
        let bad = matches!(r.phase.as_str(), "failed" | "not_found" | "no_bass");
        let playing = r.phase == "playing";
        // Not while it is being reached already
        let busy = matches!(r.phase.as_str(), "waiting" | "looking" | "connecting");
        let channels = r.channels.iter().enumerate().map(|(cx_ix, ch)| {
            let label = channel_label(ch);
            let (channel, text) = (ch.clone(), label.clone());
            ui::button(SharedString::from(format!("{id}-say-{ix}-{cx_ix}")), label, ButtonKind::Default)
                .disabled(!live)
                .tooltip(if playing {
                    t("ui.dev.auracast_rx_say_hint")
                } else {
                    t("ui.dev.auracast_rx_say_not_playing")
                })
                .on_click(move |_, _, cx| say(channel.clone(), text.clone(), cx))
        });
        let address = r.address.clone();
        let again = ui::button(
            SharedString::from(format!("{id}-again-{ix}")),
            t("ui.dev.auracast_rx_again"),
            ButtonKind::Default,
        )
        .disabled(!live || busy)
        .tooltip(t("ui.dev.auracast_rx_again_hint"))
        .on_click(move |_, _, cx| {
            let m = Method::AuracastReconnectReceiver { address: address.clone() };
            app::run(app::request::<bool>(m, cx), cx).detach();
        });
        // Its own volume (VCP), a step at a time: kept for its next broadcasts
        let volume = r.volume.map(|now| {
            let step = |delta: i16, name: &str| {
                let address = r.address.clone();
                let next = (i16::from(now) + delta).clamp(0, 100) as u8;
                ui::button(
                    SharedString::from(format!("{id}-vol-{name}-{ix}")),
                    if delta < 0 { "−" } else { "+" },
                    ButtonKind::Default,
                )
                .disabled(!live || next == now)
                .tooltip(if delta < 0 { t("ui.dev.auracast_rx_quieter") } else { t("ui.dev.auracast_rx_louder") })
                .on_click(move |_, _, cx| {
                    let m = Method::AuracastSetReceiverVolume { address: address.clone(), volume: next };
                    app::run(app::request::<bool>(m, cx), cx).detach();
                })
            };
            div()
                .flex()
                .items_center()
                .gap(theme::S1)
                .child(step(-VOLUME_STEP, "down"))
                .child(div().min_w(px(40.)).text_center().child(format!("{now}%")))
                .child(step(VOLUME_STEP, "up"))
        });
        let buttons =
            div().flex().flex_wrap().items_center().gap(theme::S1).children(channels).children(volume).child(again);
        let text = div().min_w_0().when(bad, |d| d.text_color(p.bad_text)).child(receiver_status_text(r));
        if stacked {
            div().flex().flex_col().gap(theme::S1).child(text).child(buttons)
        } else {
            div().flex().items_center().gap(theme::S2).child(text.flex_1()).child(buttons.flex_none().justify_end())
        }
    });
    div().flex().flex_col().gap(theme::S2).text_size(theme::FS_SMALL).children(rows)
}

/// The receiver of `channel` says `text`: spoken by Windows' voice of the
/// app's language, played once on that output in place of its audio
fn say(channel: String, text: String, cx: &mut App) {
    let lang = ui_model::i18n::lang().to_string();
    let spoken = cx.background_spawn(async move { win_sys::speech::speak(&text, &lang) });
    cx.spawn(async move |cx: &mut AsyncApp| match spoken.await {
        Ok(s) => {
            let bytes: Vec<u8> = s.samples.iter().flat_map(|v| v.to_le_bytes()).collect();
            let pcm = base64::engine::general_purpose::STANDARD.encode(bytes);
            let m = Method::AuracastAnnounce { channel, rate: s.rate, pcm };
            cx.update(|cx| app::run(app::request::<bool>(m, cx), cx).detach());
        }
        Err(e) => {
            tracing::warn!("auracast: the channel was not spoken: {e}");
            cx.update(|cx| app::notify(t("ui.dev.auracast_rx_say_failed"), NoticeKind::Error, cx));
        }
    })
    .detach();
}

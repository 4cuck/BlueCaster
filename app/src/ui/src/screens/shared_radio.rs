//! Share with Windows (developer mode, Intel adapters on WinUSB): on or
//! off, the adapter, the BLE peripherals Windows may use on it (found by a
//! scan, or typed), and where the shared radio is. On Tools > Peripherals,
//! beside BlueCaster's own keyboards and mice. The rules are in
//! ui_model::view::shared_radio.

use gpui_kit::component::Disableable as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, AsyncApp, Context, Div, Entity, FontWeight, IntoElement, ParentElement as _, Render,
    Styled as _, WeakEntity, Window, div, px,
};
use ipc::{Method, NearbyLeDevice, Settings, Snapshot};
use ui_model::i18n::t;
use ui_model::t;
use ui_model::view::shared_radio::{
    SHARED_RADIO_MAX_PEERS, SHARED_SCAN_SECONDS, adapter_choices, adapter_ok, can_add_found, can_add_typed, found_line,
    found_title, is_listed, link_for, listed_nearby, peer_line, peer_title, peers_full, peers_heading,
    selected_adapter, shared_radio_banner, shared_radio_offered, shared_radio_shown, unique_choices, with_peer,
    without_peer,
};

use crate::app;
use crate::core::Core;
use crate::screens::adapter::key_id;
use crate::screens::diagnostics::sharing_panel::sharing_banner;
use crate::theme::{self, ActivePalette as _};
use crate::ui::{self, ButtonKind, Choice, IconName, icon};

/// Share with Windows: a change of its settings, with the adapter it opens
/// (the first on WinUSB until one is chosen: the core needs one)
fn save_shared(patch: impl FnOnce(&mut Settings), cx: &App) {
    let Some(snap) = app::core(cx).read(cx).snap() else { return };
    let adapter = selected_adapter(&snap.settings, &adapter_choices(&snap.adapter.adapters));
    app::save_settings(
        move |s| {
            s.shared_radio_adapter = adapter;
            patch(s);
        },
        cx,
    );
}

/// Share with Windows: a peripheral added to the end of the list (nothing
/// when it is listed already or the list is full)
fn add_shared_peer(address: String, name: String, cx: &App) {
    let Some(peers) = app::core(cx).read(cx).snap().map(|s| s.settings.shared_radio_peers.clone()) else { return };
    if let Some(next) = with_peer(&peers, &address, &name) {
        save_shared(move |s| s.shared_radio_peers = next, cx);
    }
}

pub struct SharedRadio {
    core: Entity<Core>,
    shared_input: Entity<InputState>,
    shared_scanning: bool,
    shared_found: Option<Vec<NearbyLeDevice>>,
}

impl SharedRadio {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> SharedRadio {
        let core = app::core(cx);
        cx.observe(&core, |_, _, cx| cx.notify()).detach();
        let shared_input = cx.new(|cx| InputState::new(window, cx).placeholder("00:11:22:33:44:55"));
        cx.subscribe_in(&shared_input, window, |this: &mut SharedRadio, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => cx.notify(),
            InputEvent::PressEnter { .. } => this.add_typed_peer(window, cx),
            _ => {}
        })
        .detach();
        SharedRadio { core, shared_input, shared_scanning: false, shared_found: None }
    }

    /// Share with Windows: a scan for BLE advertisers beside the classic stack
    fn scan_shared(&mut self, cx: &mut Context<Self>) {
        if self.shared_scanning {
            return;
        }
        self.shared_scanning = true;
        cx.notify();
        let method = Method::SharedRadioScan { seconds: SHARED_SCAN_SECONDS };
        let task = app::run(app::request::<Vec<NearbyLeDevice>>(method, cx), cx);
        cx.spawn(async move |this: WeakEntity<SharedRadio>, cx: &mut AsyncApp| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.shared_scanning = false;
                if let Some(found) = found {
                    this.shared_found = Some(listed_nearby(found));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The typed address added to the list, and the box emptied; nothing
    /// while it is no address, listed already or the list is full
    fn add_typed_peer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.shared_input.read(cx).value().to_string();
        let addable = self.core.read(cx).snap().is_some_and(|s| can_add_typed(&s.settings.shared_radio_peers, &typed));
        if addable {
            add_shared_peer(typed, String::new(), cx);
            self.shared_input.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Share with Windows (experimental), in developer mode with Features >
    /// Peripherals, on a WinUSB adapter: on or off, the adapter, the BLE peripherals Windows may use
    /// on it (found by a scan, or typed), and where the shared radio is
    fn section(&self, snap: &Snapshot, cx: &mut Context<Self>) -> Option<Div> {
        let s = &snap.settings;
        let peers = &s.shared_radio_peers;
        let choices = adapter_choices(&snap.adapter.adapters);
        // Not in force without the feature (the tool may show for keyboards
        // and mice alone): nothing to set up
        if !shared_radio_offered(s) {
            return None;
        }
        if !shared_radio_shown(true, !choices.is_empty(), peers.len()) {
            // No adapter it can use: say why instead of showing nothing
            return Some(
                ui::section(t("ui.adapter.shared_radio"), None, cx)
                    .child(ui::hint(t("ui.adapter.shared_needs_intel"), cx)),
            );
        }
        let p = *cx.palette();
        let selected = selected_adapter(s, &choices);
        let full = peers_full(peers);
        let status = snap.adapter.shared_radio.as_ref();

        let toggle = ui::toggle(
            "shared-radio",
            t("ui.adapter.shared_on"),
            Some(t("ui.adapter.shared_hint").into()),
            s.shared_radio_enabled,
            !s.shared_radio_enabled && !adapter_ok(&choices, &selected),
            |v, _, cx| {
                let v = *v;
                save_shared(move |s| s.shared_radio_enabled = v, cx);
            },
            cx,
        );
        // The saved adapter, also while it is not on WinUSB (unplugged)
        let mut options: Vec<Choice<String>> =
            unique_choices(&choices).into_iter().map(|c| Choice::new(c.value, c.label)).collect();
        if !selected.is_empty() && !options.iter().any(|c| c.value.eq_ignore_ascii_case(&selected)) {
            options.push(Choice::new(selected.clone(), selected.clone()));
        }
        let adapter_select = ui::select("shared-adapter", &selected, options, false, |v: &String, _, cx| {
            let v = v.clone();
            save_shared(move |s| s.shared_radio_adapter = v, cx);
        });
        let scan = ui::button(
            "shared-scan",
            if self.shared_scanning { t("ui.adapter.shared_scanning") } else { t("ui.adapter.shared_scan") },
            ButtonKind::Default,
        )
        .icon(icon(IconName::Search))
        .loading(self.shared_scanning)
        .disabled(self.shared_scanning || full)
        .on_click(cx.listener(|this, _, _, cx| this.scan_shared(cx)));
        let line = |text: String| {
            div().text_size(theme::FS_SMALL).text_color(p.text_2).font_family(theme::FONT_MONO).child(text)
        };
        let entry = |title: String, under: String| {
            div().flex().flex_col().flex_1().min_w_0().child(div().child(ui::text(title))).child(line(under))
        };
        let listed = peers.iter().map(|peer| {
            let address = peer.address.clone();
            ui::row().child(entry(peer_title(peer), peer_line(peer, link_for(status, &peer.address)))).child(
                ui::icon_button(
                    key_id("shared-remove", &peer.address),
                    IconName::Delete,
                    t!("ui.adapter.shared_remove", peer_title(peer)),
                )
                .on_click(move |_, _, cx| {
                    let address = address.clone();
                    save_shared(move |s| s.shared_radio_peers = without_peer(&s.shared_radio_peers, &address), cx);
                }),
            )
        });
        let found = self.shared_found.as_ref().map(|found| {
            if found.is_empty() {
                return ui::hint(t("ui.adapter.shared_found_none"), cx);
            }
            div().flex().flex_col().child(ui::hint(t("ui.adapter.shared_found"), cx)).children(found.iter().map(|d| {
                let added = is_listed(peers, &d.address);
                let (address, name) = (d.address.clone(), d.name.clone());
                ui::row().child(entry(found_title(d), found_line(d))).child(
                    ui::button(
                        key_id("shared-add", &d.address),
                        if added { t("ui.adapter.shared_added") } else { t("ui.adapter.shared_add") },
                        ButtonKind::Default,
                    )
                    .icon(icon(if added { IconName::Checkmark } else { IconName::Add }))
                    .disabled(!can_add_found(peers, d))
                    .on_click(move |_, _, cx| add_shared_peer(address.clone(), name.clone(), cx)),
                )
            }))
        });
        let typed = self.shared_input.read(cx).value().to_string();
        let typed_error = (!typed.trim().is_empty() && ui_model::format::parse_address(&typed).is_none())
            .then(|| t("error.invalid_address_format").into());
        let typed_field = ui::field_stacked(
            t("ui.adapter.shared_peer"),
            None,
            typed_error,
            div()
                .flex()
                .items_center()
                .gap(theme::S2)
                .child(
                    div().w(px(240.)).child(
                        Input::new(&self.shared_input)
                            .font_family(theme::FONT_MONO)
                            .aria_label(t("ui.adapter.shared_peer")),
                    ),
                )
                .child(
                    ui::button("shared-add-typed", t("ui.adapter.shared_add"), ButtonKind::Default)
                        .icon(icon(IconName::Add))
                        .disabled(!can_add_typed(peers, &typed))
                        .on_click(cx.listener(|this, _, window, cx| this.add_typed_peer(window, cx))),
                ),
            cx,
        );

        Some(
            ui::section(t("ui.adapter.shared_radio"), None, cx)
                .child(toggle)
                .children(shared_radio_banner(s, status).map(|b| sharing_banner(b, cx)))
                .child(ui::field(t("ui.adapter.shared_adapter"), None, None, adapter_select, cx))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(theme::S3)
                        .pt(theme::S2)
                        .child(div().font_weight(FontWeight::SEMIBOLD).child(peers_heading(peers)))
                        .child(scan),
                )
                .when(peers.is_empty(), |d| d.child(ui::hint(t("ui.adapter.shared_none"), cx)))
                .child(div().flex().flex_col().children(listed))
                .when(full, |d| d.child(ui::hint(t!("ui.adapter.shared_full", SHARED_RADIO_MAX_PEERS), cx)))
                .children(found)
                .child(typed_field),
        )
    }
}

impl Render for SharedRadio {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(snap) = self.core.read(cx).snap().cloned() else { return div() };
        self.section(&snap, cx).unwrap_or_else(div)
    }
}

#[cfg(test)]
mod interaction_tests;

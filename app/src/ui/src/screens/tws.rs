//! Developer > TWS: the matrix mixer of a stream to a device's two outputs
//! (FL FR; tws.*), LE Audio or Classic (A2DP). Off until turned on, then a stream started
//! from then on takes it instead of the fixed downmix; while one runs with
//! it, a change is heard at once. The device's own channel settings (Audio
//! Devices) apply after it. Above it, the signal chain as blocks (see
//! [`crate::ui::signal_chain`]), then the shift between the earbuds of the
//! stream that plays ([`crate::ui::channel_shift`]), matrix or not.

use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, ParentElement as _, Render, Styled as _, Subscription, Window, div,
};
use ipc::StreamState;
use ui_model::i18n::t;

use crate::app;
use crate::core::Core;
use crate::screens::auracast_mixer::{AuracastMixer, MixTarget};
use crate::theme;
use crate::ui;
use crate::ui::channel_shift::ChannelShift;

pub struct Tws {
    core: Entity<Core>,
    mixer: Entity<AuracastMixer>,
    shift: Entity<ChannelShift>,
    _subs: Vec<Subscription>,
}

impl Tws {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Tws {
        let core = app::core(cx);
        let mixer = cx.new(|cx| AuracastMixer::new_for(MixTarget::Tws, window, cx));
        let subs = vec![
            cx.observe_in(&core, window, |this, _, window, cx| this.sync(window, cx)),
            cx.observe(&mixer, |_, _, cx| cx.notify()),
        ];
        let shift = cx.new(ChannelShift::new);
        let mut this = Tws { core, mixer, shift, _subs: subs };
        this.sync(window, cx);
        this
    }

    /// The mixer is read again when a stream starts or stops (whether a
    /// change is heard at once)
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let live = self.core.read(cx).snap().is_some_and(|s| s.stream.state == StreamState::Streaming);
        self.mixer.update(cx, |m, cx| m.set_props((false, ipc::AuracastSub::None, live), window, cx));
    }
}

impl Render for Tws {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let section = self.mixer.update(cx, |m, cx| m.section(Vec::new(), cx));
        let chain = ui::signal_chain::signal_chain(
            self.mixer.read(cx).state(),
            self.core.read(cx).snap(),
            self.mixer.downgrade(),
            cx,
        );
        let chain = ui::section(t("ui.dev.chain"), None, cx).child(ui::hint(t("ui.dev.chain_hint"), cx)).child(chain);
        div().flex().flex_col().gap(theme::S4).child(chain).child(self.shift.clone()).children(section)
    }
}

//! Tabs that wrapped when the window narrowed join one row again when it
//! grows, as Tools' tabs on a display scaled to 150 %

use gpui_kit::test::{TestQueryExt as _, TestWindowExt as _};
use gpui_kit::{AnyWindowHandle, AppContext as _, Context, Render, TestAppContext, size};

use super::*;
use crate::testing::{Harness, snapshot};

/// Tools' tabs in Japanese, with every tool turned on
const NAMES: [&str; 9] = [
    "周辺機器",
    "Auracast",
    "TWS",
    "対向受信テスト",
    "チップ",
    "測定",
    "A2DP シンク",
    "追加のヘッドホン",
    "PC オーディオリンク",
];

struct Tools;

impl Render for Tools {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let mut choices: Vec<Choice<usize>> = NAMES.iter().enumerate().map(|(i, n)| Choice::new(i, *n)).collect();
        choices.push(Choice::new(NAMES.len(), "ツールの選択").icon(IconName::Settings));
        // As the Tools page: the tabs in a row of their own, in the page's column
        page("tools", "ツール").child(div().flex().flex_col().gap(theme::S4).child(div().flex().child(segmented(
            "tool",
            &0usize,
            choices,
            |_, _, _| {},
        ))))
    }
}

/// How many rows the tabs take, by their tops
fn rows(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle) -> usize {
    h.on(cx, w, |window, _| {
        let mut tops: Vec<i32> =
            window.find_all_by_role(Role::Tab).iter().map(|t| f32::from(t.bounds().origin.y).round() as i32).collect();
        tops.dedup();
        tops.len()
    })
}

/// The next frame as the platform delivers it: what a bar asked to redraw
/// runs before it is drawn
fn frame(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle) {
    h.on(cx, w, |window, cx| {
        window.simulate_next_frame(cx);
        window.render_frame(cx);
    });
}

fn resize(h: &mut Harness, cx: &mut TestAppContext, w: AnyWindowHandle, width: f32) {
    cx.simulate_window_resize(w, size(px(width), px(900.)));
    // A bar decides from what it measured in the frame before
    for _ in 0..6 {
        frame(h, cx, w);
    }
}

#[gpui_kit::test]
fn wrapped_tabs_join_one_row_when_the_window_is_maximized(cx: &mut TestAppContext) {
    let mut h = Harness::start(cx, snapshot());
    let (w, _) = h.open_sized(cx, (2560., 900.), |_, cx| cx.new(|_| Tools));
    cx.simulate_window_scale_factor_change(w, 1.5);
    resize(&mut h, cx, w, 2560.);
    assert_eq!(h.on(cx, w, |window, _| window.find_all_by_role(Role::Tab).len()), NAMES.len() + 1);
    assert_eq!(rows(&mut h, cx, w), 1, "wide: one row");

    for narrow in [420., 500., 580., 660., 740.] {
        resize(&mut h, cx, w, narrow);
        let wrapped = rows(&mut h, cx, w);
        assert!(wrapped > 1, "at {narrow}: the tabs wrap");
        // Maximized: straight back to the full width
        resize(&mut h, cx, w, 2560.);
        assert_eq!(rows(&mut h, cx, w), 1, "maximized again after {narrow}: one row");
    }
}

#[gpui_kit::test]
fn tabs_settle_on_one_layout_at_a_fractional_scale(cx: &mut TestAppContext) {
    let mut h = Harness::start(cx, snapshot());
    let (w, _) = h.open_sized(cx, (2560., 900.), |_, cx| cx.new(|_| Tools));
    cx.simulate_window_scale_factor_change(w, 1.75);
    // Narrowing and widening across where one row stops fitting, in steps
    // that are not whole device pixels
    let widths: Vec<f32> = (0..120).map(|i| 600. + 7.3 * i as f32).collect();
    // The sum a pixel or two over the bar's own layout, and under it
    for off in [2., -2.] {
        ONE_ROW_OFF.set(off);
        for width in widths.iter().chain(widths.iter().rev()) {
            resize(&mut h, cx, w, *width);
            let settled = rows(&mut h, cx, w);
            for _ in 0..3 {
                frame(&mut h, cx, w);
                assert_eq!(rows(&mut h, cx, w), settled, "at {width}, off by {off}: the tabs stay as they are");
            }
        }
    }
}

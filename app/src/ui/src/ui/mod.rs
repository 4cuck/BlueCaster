//! The controls the screens are made of: the component library's buttons,
//! switches, menus and dialogs in Windows 11's shapes (theme.rs), and the
//! lines and cards the screens share: [`button`], [`icon_button`],
//! [`toggle`], [`check`], [`segmented`], [`select`], [`field`], [`section`],
//! [`banner`], [`nav_line`] and [`help_tip`].

pub mod buds_eq;
pub mod cable_notes;
pub mod capture_picker;
pub mod channel_shift;
pub mod charts;
pub mod codec_cards;
pub mod codec_details;
pub mod codec_dev;
pub mod crossfeed;
pub mod device_picker;
pub mod device_settings;
pub mod device_switcher;
pub mod dialog;
pub mod hearing_aid;
pub mod icons;
pub mod import_pairings;
pub mod input_source;
pub mod le_channels;
pub mod media_eq;
pub mod mic_processing;
pub mod mixer;
pub mod paired_devices;
pub mod pairing_dialog;
pub mod quick_chips;
pub mod receivers;
pub mod signal_chain;
pub mod stream;
pub mod tws_pair;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::TestSupportExt as _;
use gpui_kit::accesskit::Live;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::{Disableable as _, Icon, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, DispatchPhase, Div, ElementId, FontWeight, InputEvent as _, InteractiveElement as _,
    IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _, Pixels, Point,
    RenderOnce, Role, ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Text,
    Toggled, Window, canvas, div, point, px,
};

pub use icons::IconName;

use crate::theme::{self, ActivePalette as _};

/// A Fluent icon (20 px grid); takes the text colour
pub fn icon(name: IconName) -> Icon {
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20" fill="currentColor"><path d="{}"/></svg>"#,
        name.path()
    );
    Icon::default().data(svg.as_bytes())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonKind {
    /// Windows' standard button
    #[default]
    Default,
    /// No fill until hovered (links to pages, less important actions)
    Subtle,
    Danger,
    /// The accent colour: the one thing to do next
    Strong,
}

/// A button with its text; add `.icon(icon(..))`, `.loading(busy)`,
/// `.disabled(..)` and `.on_click(..)` as needed
pub fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, kind: ButtonKind) -> Button {
    let b = Button::new(id).label(label);
    match kind {
        ButtonKind::Default => b,
        ButtonKind::Subtle => b.ghost(),
        ButtonKind::Danger => b.danger(),
        ButtonKind::Strong => b.primary(),
    }
}

/// Icon-only button: the label is for screen readers and the tooltip
pub fn icon_button(id: impl Into<ElementId>, name: IconName, label: impl Into<SharedString>) -> Button {
    let label = label.into();
    Button::new(id).ghost().icon(icon(name)).accessibility_label(label.clone()).tooltip(label)
}

/// One choice of a [`select`] or [`segmented`]
#[derive(Debug, Clone, PartialEq)]
pub struct Choice<T> {
    pub value: T,
    pub label: SharedString,
    pub icon: Option<IconName>,
    pub disabled: bool,
    /// A select's choices with the same group (next to each other) go under
    /// one heading
    pub group: Option<SharedString>,
    /// What is wrong with it: shown on it in `.1`'s colour, the text as its
    /// tooltip, in the list and on the list's button once chosen
    pub warn: Option<(SharedString, gpui_kit::Hsla)>,
}

impl<T> Choice<T> {
    pub fn new(value: T, label: impl Into<SharedString>) -> Choice<T> {
        Choice { value, label: label.into(), icon: None, disabled: false, group: None, warn: None }
    }

    /// Marks it wrong: `text` says why, the entry in `color`
    pub fn warn(mut self, text: impl Into<SharedString>, color: gpui_kit::Hsla) -> Self {
        self.warn = Some((text.into(), color));
        self
    }

    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn group(mut self, group: impl Into<SharedString>) -> Self {
        self.group = Some(group.into());
        self
    }
}

/// A drop-down list: the chosen value on a button, the choices in a menu
/// with a check mark on the chosen one
pub fn select<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    value: &T,
    choices: Vec<Choice<T>>,
    disabled: bool,
    on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    select_named(id.into(), None, value, choices, disabled, false, on_change)
}

/// A [`select`] with a name for screen readers,
/// for a list without a visible label of its own beside it: it is announced
/// as "<label>: <the chosen value>"
pub fn select_labelled<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: &T,
    choices: Vec<Choice<T>>,
    disabled: bool,
    on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    select_named(id.into(), Some(label.into()), value, choices, disabled, false, on_change)
}

/// A [`select_labelled`] as wide as its place (a column of
/// [`setting_cells`])
pub fn select_wide<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: &T,
    choices: Vec<Choice<T>>,
    disabled: bool,
    on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    select_named(id.into(), Some(label.into()), value, choices, disabled, true, on_change)
}

fn select_named<T: Clone + PartialEq + 'static>(
    id: ElementId,
    label: Option<SharedString>,
    value: &T,
    choices: Vec<Choice<T>>,
    disabled: bool,
    wide: bool,
    on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let chosen = choices.iter().find(|c| c.value == *value);
    let current = chosen.map(|c| c.label.clone()).unwrap_or_default();
    let warn = chosen.and_then(|c| c.warn.clone());
    let name = label.map(|l| if current.is_empty() { l } else { format!("{l}: {current}").into() });
    let value = value.clone();
    let on_change = Rc::new(on_change);
    // The menu opens on the press itself; the click handler does nothing but
    // tell assistive technology that the list can be pressed
    let button = Button::new(id).label(current).dropdown_caret(true).disabled(disabled).on_click(|_, _, _| {});
    let button = if wide { button.w_full() } else { button };
    // What is wrong with the one chosen: in its colour, why as its tooltip
    // (no line of its own under the list to widen or move the page)
    let button = match warn {
        Some((why, color)) => button.text_color(color).tooltip(why),
        None => button,
    };
    let button = match name {
        Some(name) => button.accessibility_label(name),
        None => button,
    };
    button.dropdown_menu(move |menu, window, _| {
        // Not a narrow strip under a wide button. A list taller than the
        // window scrolls (the menu scrolls by itself only past 20 entries):
        // the flyout is short, and its device list long
        let tall = window.viewport_size().height * 0.7;
        let mut menu = menu.min_w(px(160.)).scrollable(true).max_h(tall.min(px(450.)));
        // Nor wider than a long name (an audio device's) leaves readable
        menu = menu.max_w(px(480.));
        let mut group: Option<SharedString> = None;
        for c in &choices {
            if c.group != group {
                group = c.group.clone();
                menu = menu.separator();
                if let Some(g) = &group {
                    menu = menu.label(g.clone());
                }
            }
            let (v, on_change) = (c.value.clone(), on_change.clone());
            let chosen = c.value == value;
            let mut item = menu_choice_warn(c.label.clone(), chosen, c.disabled, c.warn.clone());
            if let Some(i) = c.icon {
                item = item.icon(icon(i));
            }
            // The value it has chosen again changes nothing (as a list in a
            // browser): the flyout's device list would start its stream again
            menu = menu.item(item.on_click(move |_: &ClickEvent, window, cx| {
                if !chosen {
                    on_change(&v, window, cx);
                }
            }));
        }
        menu
    })
}

// The menu reports each of its entries as highlighted or not, and for
// assistive technology that leaves an entry nothing to press. The entries
// below carry their text in a node of their own that can be chosen or
// pressed; the press lands on the entry, which runs its handler and closes
// the menu, and the menu draws the check mark.

/// A menu entry that is one of several options, `chosen` with a check mark;
/// add `.icon(..)` and `.on_click(..)`
pub fn menu_choice(label: SharedString, chosen: bool, disabled: bool) -> PopupMenuItem {
    menu_choice_warn(label, chosen, disabled, None)
}

/// A [`menu_choice`] marked wrong: in `warn`'s colour, its text the tooltip
pub fn menu_choice_warn(
    label: SharedString,
    chosen: bool,
    disabled: bool,
    warn: Option<(SharedString, gpui_kit::Hsla)>,
) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        div()
            .id("choice")
            .when_some(warn.clone(), |d, (why, color)| d.text_color(color).tooltip(stream::tip(why)))
            .test_support()
            .role(Role::MenuItemRadio)
            .aria_label(label.clone())
            .aria_toggled(if chosen { Toggled::True } else { Toggled::False })
            .when(disabled, |d| d.a11y_synthetic_children(|b| b.parent_node().set_disabled()))
            .flex_1()
            // The entry does not shrink with its menu: a width of its own
            .max_w(px(420.))
            .truncate()
            .child(label.clone())
    })
    .checked(chosen)
    .disabled(disabled)
}

/// A menu entry that does something; add `.on_click(..)`
pub fn menu_command(label: SharedString, disabled: bool) -> PopupMenuItem {
    PopupMenuItem::element(move |_, _| {
        div()
            .id("command")
            .test_support()
            .role(Role::MenuItem)
            .aria_label(label.clone())
            .when(disabled, |d| d.a11y_synthetic_children(|b| b.parent_node().set_disabled()))
            // Tells assistive technology that the entry can be pressed: the
            // press itself goes on to the entry
            .on_click(|_, _, _| {})
            .flex_1()
            .child(label.clone())
    })
    .disabled(disabled)
}

#[cfg(test)]
mod page_tests;
#[cfg(test)]
mod select_tests;
#[cfg(test)]
mod tabs_tests;

/// A few choices side by side, one chosen. When they do not fit on one row,
/// they wrap into even rows of equal cells instead of scrolling
pub fn segmented<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    value: &T,
    choices: Vec<Choice<T>>,
    on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    WrapTabs::new(TabsLook::Segmented, id, value, choices, on_change)
}

/// A page's tabs, each with its icon before its name (Diagnostics,
/// Developer). Tabs that do not fit on one row wrap like [`segmented`]
pub fn tab_bar<T: Clone + PartialEq + 'static>(
    id: impl Into<ElementId>,
    current: &T,
    tabs: Vec<Choice<T>>,
    on_select: impl Fn(&T, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    WrapTabs::new(TabsLook::Underline, id, current, tabs, on_select)
}

#[derive(Clone, Copy, PartialEq)]
enum TabsLook {
    /// Choices in a well, the chosen one raised ([`segmented`])
    Segmented,
    /// A page's tabs, the chosen one underlined ([`tab_bar`])
    Underline,
}

impl TabsLook {
    /// The bar's padding on each side and the gap between its tabs, as the
    /// library lays out one row
    fn spacing(self) -> (f32, f32) {
        match self {
            TabsLook::Segmented => (4., 2.),
            TabsLook::Underline => (0., 16.),
        }
    }
}

#[cfg(test)]
thread_local! {
    /// How far the summed one-row width is off, as on a display at a
    /// fractional scale (the test platform measures text exactly)
    static ONE_ROW_OFF: Cell<f32> = const { Cell::new(0.) };
}

/// What a [`WrapTabs`] measured in the frame before: its own width, and
/// each tab's width on one row
#[derive(Default)]
struct TabsFit {
    width: Cell<Pixels>,
    items: RefCell<Vec<Pixels>>,
    /// The one-row bar's scrolling: how far its tabs reach past its end
    scroll: ScrollHandle,
    /// The width the one-row bar needed when its tabs last did not fit, as
    /// the bar itself laid them out. Kept while the tabs are wrapped, to
    /// join them again only once they fit
    overflow: Cell<Option<Pixels>>,
    /// The tabs were wrapped in the frame before
    wrapped: Cell<bool>,
}

impl TabsFit {
    /// The width all tabs need on one row, summed from each tab's width. At
    /// a fractional display scale this can be a pixel or two off the bar's
    /// own layout, so it only decides when the bar has not measured itself
    fn one_row(&self, look: TabsLook) -> Option<Pixels> {
        let items = self.items.borrow();
        if items.is_empty() || items.iter().any(|w| *w <= px(0.)) {
            return None;
        }
        let (pad, gap) = look.spacing();
        let sum: f32 = items.iter().map(|w| f32::from(*w)).sum();
        #[cfg(not(test))]
        let off = 0.;
        #[cfg(test)]
        let off = ONE_ROW_OFF.get();
        Some(px(sum + 2. * pad + gap * (items.len() as f32 - 1.) + off))
    }

    fn widest(&self) -> Pixels {
        self.items.borrow().iter().copied().fold(px(0.), Pixels::max)
    }
}

type TabsClick = Rc<dyn Fn(usize, &mut Window, &mut App)>;

#[derive(IntoElement)]
struct WrapTabs {
    look: TabsLook,
    id: ElementId,
    selected: usize,
    items: Vec<(SharedString, Option<IconName>, bool)>,
    on_click: TabsClick,
}

impl WrapTabs {
    fn new<T: Clone + PartialEq + 'static>(
        look: TabsLook,
        id: impl Into<ElementId>,
        value: &T,
        choices: Vec<Choice<T>>,
        on_change: impl Fn(&T, &mut Window, &mut App) + 'static,
    ) -> Self {
        let selected = choices.iter().position(|c| c.value == *value).unwrap_or(0);
        let values: Vec<T> = choices.iter().map(|c| c.value.clone()).collect();
        WrapTabs {
            look,
            id: id.into(),
            selected,
            items: choices.into_iter().map(|c| (c.label, c.icon, c.disabled)).collect(),
            on_click: Rc::new(move |index, window, cx| {
                if let Some(v) = values.get(index) {
                    on_change(v, window, cx);
                }
            }),
        }
    }
}

/// Rows and columns for `n` cells at least `cell` wide, `gap` apart, in
/// `width`: as few rows as fit, the cells spread evenly over them (9 in two
/// rows: 5 and 4, not 8 and 1)
fn tabs_grid(n: usize, cell: Pixels, gap: f32, width: Pixels) -> (usize, usize) {
    let fit = ((f32::from(width) + gap) / (f32::from(cell) + gap)).floor().max(1.) as usize;
    let rows = n.div_ceil(fit.min(n).max(1));
    (rows, n.div_ceil(rows))
}

impl RenderOnce for WrapTabs {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        use gpui_kit::base::ElementExt as _;
        use gpui_kit::component::ActiveTheme as _;

        let look = self.look;
        let fit: Rc<TabsFit> =
            window.use_keyed_state(format!("{}-fit", self.id), cx, |_, _| Rc::new(TabsFit::default())).read(cx).clone();
        let n = self.items.len();
        if fit.items.borrow().len() != n {
            fit.items.borrow_mut().resize(n, px(0.));
            fit.overflow.set(None);
        }
        // A refresh asked for while drawing is lost: draw the view again next frame
        let view = window.current_view();
        let redraw = move |window: &mut Window| window.on_next_frame(move |_, cx| cx.notify(view));

        // Each tab measured on one row, out of sight: the next frame decides
        // from these whether the tabs still fit
        let measure = div()
            .absolute()
            .top_0()
            .left_0()
            // Clipped to nothing: hidden, but still laid out and measured
            .h_0()
            .overflow_hidden()
            .flex()
            .children(self.items.iter().enumerate().map(|(ix, (label, i, _))| {
                let fit = fit.clone();
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap_1()
                    .text_sm()
                    .whitespace_nowrap()
                    .map(|d| match look {
                        TabsLook::Segmented => d
                            .when_some(*i, |d, i| d.child(icon(i).small()))
                            .child(div().px(px(12.)).child(label.clone())),
                        TabsLook::Underline => d
                            .when_some(*i, |d, i| d.child(div().flex().pl(theme::S2).child(icon(i))))
                            .child(label.clone()),
                    })
                    .on_prepaint(move |bounds, window, _| {
                        let mut items = fit.items.borrow_mut();
                        if items.get(ix).is_some_and(|w| (*w - bounds.size.width).abs() > px(0.5)) {
                            items[ix] = bounds.size.width;
                            // Other tabs (language, display scale): what the bar measured is out of date
                            fit.overflow.set(None);
                            redraw(window);
                        }
                    })
            }));
        // On one row the tabs wrap once the bar's own layout runs past its end.
        // Wrapped, they join again once one row fits: as the bar measured
        // when it ran past, or else as summed. One row, the bar is only as
        // wide as its tabs, so a sum a pixel over that would wrap and join
        // them again every frame
        let width = fit.width.get();
        let row = if fit.wrapped.get() { fit.overflow.get().or_else(|| fit.one_row(look)) } else { fit.overflow.get() };
        let wrap = n > 1 && width > px(0.) && row.is_some_and(|row| width + px(0.5) < row);
        fit.wrapped.set(wrap);
        let record_width = {
            let fit = fit.clone();
            move |bounds: gpui_kit::Bounds<Pixels>, window: &mut Window, _: &mut App| {
                let now = bounds.size.width;
                if !wrap {
                    let past = fit.scroll.max_offset().x;
                    let overflow = (past > px(0.5)).then(|| now + past);
                    let changed = match (fit.overflow.get(), overflow) {
                        (Some(was), Some(is)) => (was - is).abs() > px(0.5),
                        (was, is) => was.is_some() != is.is_some(),
                    };
                    fit.overflow.set(overflow);
                    if changed {
                        redraw(window);
                    }
                }
                if (fit.width.get() - now).abs() > px(0.5) {
                    fit.width.set(now);
                    redraw(window);
                }
            }
        };
        let on_click = self.on_click.clone();
        let base = div().relative().min_w_0().max_w_full();

        if !wrap {
            let bar = TabBar::new(self.id.clone())
                .map(|b| match look {
                    TabsLook::Segmented => b.segmented(),
                    TabsLook::Underline => b.underline(),
                })
                // Until it is measured, a bar too narrow scrolls rather than
                // reaching past the window's edge
                .min_w_0()
                .max_w_full()
                .when(look == TabsLook::Underline, |b| b.flex_1())
                .track_scroll(&fit.scroll)
                .selected_index(self.selected)
                .children(self.items.into_iter().map(|(label, i, disabled)| {
                    let tab = Tab::new().label(label).disabled(disabled);
                    match (i, look) {
                        (Some(i), TabsLook::Segmented) => tab.prefix(icon(i).small()),
                        // The prefix sits outside the tab's padding: the icon gets its own
                        (Some(i), TabsLook::Underline) => {
                            tab.prefix(div().flex().items_center().pl(theme::S2).child(icon(i)))
                        }
                        (None, _) => tab,
                    }
                }))
                .on_click(move |index: &usize, window, cx| on_click(*index, window, cx));
            return base.flex().child(bar).child(measure).on_prepaint(record_width).into_any_element();
        }

        let theme = cx.theme();
        let (fg, active_fg, muted, pill, line, border) = (
            theme.tab_foreground,
            theme.tab_active_foreground,
            theme.muted_foreground,
            theme.background,
            theme.primary,
            theme.border,
        );
        let radius = theme.radius_lg;
        let inner_radius = (radius - px(2.)).max(px(0.));
        // Room around each tab in a cell: the bar's gap, split between neighbours
        let (pad, gap) = look.spacing();
        let (rows, cols) = tabs_grid(n, fit.widest(), gap, width - px(2. * pad));
        // A hair under an even share, so rounding never pushes the last cell of a
        // row onto the next; growing makes up the rest
        let basis = gpui_kit::relative(1. / cols as f32 - 0.001);
        let cells = self.items.into_iter().enumerate().map(|(ix, (label, i, disabled))| {
            let chosen = ix == self.selected;
            let on_click = on_click.clone();
            let tab = gpui_kit::base::Tab::new(ix)
                .selected(chosen)
                .disabled(disabled)
                .set_position(ix + 1, n)
                .accessibility_label(label.clone())
                .on_click(move |_, window, cx| on_click(ix, window, cx))
                .flex()
                .items_center()
                .justify_center()
                .h(px(32.))
                .text_sm()
                .text_color(if disabled {
                    muted
                } else if chosen {
                    active_fg
                } else {
                    fg
                })
                .when(!disabled && !chosen, |d| d.hover(|s| s.text_color(active_fg)));
            let tab = match look {
                TabsLook::Segmented => tab.rounded(radius).child(
                    div()
                        .flex()
                        .flex_1()
                        .min_w_0()
                        .h(px(24.))
                        .px(px(12.))
                        .gap_1()
                        .items_center()
                        .justify_center()
                        .whitespace_nowrap()
                        .overflow_hidden()
                        .rounded(inner_radius)
                        .when(chosen, |d| d.bg(pill).shadow_xs())
                        .when_some(i, |d, i| d.child(icon(i).small()))
                        .child(label),
                ),
                TabsLook::Underline => tab
                    .gap_1()
                    .whitespace_nowrap()
                    .overflow_hidden()
                    .border_b_2()
                    .border_color(if chosen { line } else { gpui_kit::transparent_black() })
                    .when_some(i, |d, i| d.child(icon(i)))
                    .child(label),
            };
            div()
                .flex_grow(1.)
                .flex_shrink_0()
                .flex_basis(basis)
                .map(|d| match look {
                    TabsLook::Segmented => d.p(px(1.)),
                    TabsLook::Underline => d.px(px(gap / 2.)),
                })
                .child(tab)
        });
        let tabs = gpui_kit::base::Tabs::new(self.id)
            .flex()
            .flex_wrap()
            .map(|d| match look {
                TabsLook::Segmented => d.px(px(3.)).py(px(1.)).rounded(radius).bg(theme.tab_bar_segmented),
                // Cells reach half a gap past the edges, so the tabs line up with the page
                TabsLook::Underline => d.mx(px(-gap / 2.)),
            })
            .children(cells)
            // Empty cells fill the last row: its tabs stay as wide as the others
            .children((n..rows * cols).map(|_| div().flex_grow(1.).flex_shrink_0().flex_basis(basis)));
        // Wrapped, the tabs take the whole width they may have: measured by
        // their own width, the rows would keep the width they wrapped at and
        // never join again when the window grows
        base.w_full()
            .child(match look {
                TabsLook::Segmented => tabs.into_any_element(),
                TabsLook::Underline => div().border_b_1().border_color(border).child(tabs).into_any_element(),
            })
            .child(measure)
            .on_prepaint(record_width)
            .into_any_element()
    }
}

/// Text that assistive technology reads (plain text is only drawn)
pub fn text(s: impl Into<SharedString>) -> Text {
    let s = s.into();
    Text::new(child_id("text", &s), s)
}

thread_local! {
    /// How often each kind and words were given an id in the frame being
    /// drawn (see [`frame_drawn`])
    static IDS_GIVEN: RefCell<HashMap<(&'static str, SharedString), u64>> = RefCell::new(HashMap::new());
}

/// An id of an element known by its words: the same words again in one
/// frame get the next number, as assistive technology needs every element's
/// id to be its own; drawn in the same order, they get the same ids each
/// frame
fn child_id(kind: &'static str, words: &SharedString) -> ElementId {
    let n = IDS_GIVEN.with(|ids| {
        let mut ids = ids.borrow_mut();
        let n = ids.entry((kind, words.clone())).or_insert(0);
        *n += 1;
        *n - 1
    });
    ElementId::NamedChild(Arc::new(ElementId::NamedInteger(kind.into(), n)), words.clone())
}

/// Put once in a window's root: when the window's frame is painted (every
/// element made), the ids of [`child_id`] start again for the next frame
pub fn frame_drawn() -> impl IntoElement {
    canvas(|_, _, _| {}, |_, _, _, _| IDS_GIVEN.with(|ids| ids.borrow_mut().clear())).absolute().size_0()
}

/// Measures the width of its parent (put it in absolutely, at full size)
/// into `width`, and draws `view` again when that width changed. The view
/// is told after the frame: a notify or refresh while a frame is drawn is
/// lost, which left a grid on its fallback column count until something
/// else drew the window again.
pub fn measure_width(width: Rc<Cell<f32>>, view: gpui_kit::EntityId) -> impl IntoElement {
    canvas(
        move |bounds, window, _| {
            let w = f32::from(bounds.size.width);
            if (w - width.get()).abs() > 0.5 {
                width.set(w);
                window.on_next_frame(move |window, cx| {
                    cx.notify(view);
                    window.refresh();
                });
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

/// Secondary text under a label or in a card (`.hint`)
pub fn hint(s: impl Into<SharedString>, cx: &App) -> Div {
    // min_w_0: a long hint in a wrapping line wraps itself rather than
    // running over what is beside the line
    div().min_w_0().text_size(theme::FS_SMALL).text_color(cx.palette().text_2).child(text(s))
}

/// A section's label with its hint right after it, in one line that
/// wraps in a narrow window
pub fn label_hint(label: impl Into<SharedString>, hint_text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_baseline()
        .gap_x(theme::S3)
        .child(div().child(text(label)))
        // Narrower than the hint, the line puts it under the label and
        // wraps it there
        .child(hint(hint_text, cx))
}

/// Dimmed text (`.muted`)
pub fn muted(s: impl Into<SharedString>, cx: &App) -> Div {
    div().text_color(cx.palette().text_2).child(text(s))
}

/// Text in the monospace font (addresses, versions, log lines)
pub fn mono(text: impl Into<SharedString>) -> Div {
    div().font_family(theme::FONT_MONO).child(text.into())
}

/// A line of controls side by side that wraps (`.inline.wrap`)
pub fn inline() -> Div {
    div().flex().flex_wrap().items_center().gap(theme::S2)
}

/// A line of a card: its text on the left, the control on the right (`.row`)
pub fn row() -> Div {
    div().flex().items_center().justify_between().gap(theme::S4).min_h(px(40.))
}

/// A setting's line in a card: a [`row`] with a hairline above it from edge
/// to edge of the card, as the lines of Windows' Settings. It pulls itself
/// up by part of the card's gap: the hairline then has as much room above
/// it (the gap's rest) as below it (its padding), a line with a switch
/// 44 px from hairline to hairline.
pub fn setting_row(cx: &App) -> Div {
    row()
        .mx(-CARD_PAD)
        .mt(SETTING_PULL)
        .px(CARD_PAD)
        .pt(theme::S2)
        .min_h(px(36.))
        .border_t_1()
        .border_color(cx.palette().border)
}

/// How far a [`setting_row`] or [`setting_cells`] moves up into the card's
/// gap: what is left of the gap is as much as the padding under its hairline
const SETTING_PULL: Pixels = px(-4.);

/// A setting's line that is the first thing in its card (a card without a
/// heading): without the hairline, which would double the card's edge
pub fn first_row(line: Div) -> Div {
    line.border_t_0().mt_0().pt_0().min_h(px(36.))
}

/// A line's label and hint; `read`: the label is read out too (a switch
/// carries its label itself, other controls may not)
fn row_text(label: SharedString, hint_text: Option<SharedString>, read: bool, cx: &App) -> Div {
    let label = if read { div().child(text(label)) } else { div().child(label) };
    div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap(px(2.))
        .child(label)
        .when_some(hint_text, |d, h| d.child(hint(h, cx)))
}

/// A switch with its label and hint on the left (a setting's line). The
/// switch shows `checked`: the owner writes the new value and draws again.
pub fn toggle(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    hint_text: Option<SharedString>,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
    cx: &App,
) -> Div {
    let label = label.into();
    setting_row(cx)
        .child(row_text(label.clone(), hint_text, false, cx))
        .child(Switch::new(id).checked(checked).disabled(disabled).accessibility_label(label).on_change(on_change))
}

/// A small switch with its label after it, for options inside a line or a
/// dialog (every on/off option is a switch, issue #86)
pub fn check(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    checked: bool,
    disabled: bool,
    on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Switch {
    Switch::new(id).small().checked(checked).disabled(disabled).label(label.into()).on_change(on_change)
}

/// A labelled control with an optional hint and error: the label and hint
/// on the left and the control on the right, as a [`toggle`] (issue #86)
pub fn field(
    label: impl Into<SharedString>,
    hint_text: Option<SharedString>,
    error: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::S1)
        .child(setting_row(cx).child(row_text(label.into(), hint_text, true, cx)).child(control))
        .when_some(error, |d, e| d.child(field_error(e, cx)))
}

/// As [`field`] with the control below the label, for one that needs the width
pub fn field_stacked(
    label: impl Into<SharedString>,
    hint_text: Option<SharedString>,
    error: Option<SharedString>,
    control: impl IntoElement,
    cx: &App,
) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::S2)
        .child(div().child(text(label)))
        .child(control)
        .when_some(hint_text, |d, h| d.child(hint(h, cx)))
        .when_some(error, |d, e| d.child(field_error(e, cx)))
}

/// Several settings side by side in one line of a card (a hairline above
/// it, as a [`setting_row`]): each a [`cell`], wrapping on a narrow window
pub fn setting_cells(cx: &App) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_start()
        .gap_x(theme::S6)
        .gap_y(theme::S3)
        .mx(-CARD_PAD)
        .mt(SETTING_PULL)
        .px(CARD_PAD)
        .pt(theme::S2)
        .border_t_1()
        .border_color(cx.palette().border)
}

/// The width of a column of [`setting_cells`] lined up with the lines
/// above and below it
pub const CELL_COLUMN: Pixels = px(320.);

/// One setting of [`setting_cells`]: its label above its control, an error
/// under it
pub fn cell(label: impl Into<SharedString>, error: Option<SharedString>, control: impl IntoElement, cx: &App) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(theme::S1)
        .child(div().text_size(theme::FS_SMALL).text_color(cx.palette().text_2).child(label.into()))
        // A column: a list's popover wrapper stretches, so a wide list fills it
        .child(div().flex().flex_col().justify_center().min_h(px(32.)).child(control))
        .when_some(error, |d, e| d.child(field_error(e, cx)))
}

/// A field's error, told at once by a screen reader as it appears
fn field_error(message: SharedString, cx: &App) -> Stateful<Div> {
    alert(child_id("field-error", &message), message.clone(), true)
        .flex()
        .items_center()
        .gap(theme::S1)
        .text_size(theme::FS_SMALL)
        .text_color(cx.palette().bad_text)
        .child(icon(IconName::ErrorCircle).small())
        .child(message)
}

/// A region a screen reader reads out when it appears or its words change:
/// an error (`urgent`: at once) or a status, named by its words
pub fn alert(id: impl Into<ElementId>, words: impl Into<SharedString>, urgent: bool) -> Stateful<Div> {
    let live = if urgent { Live::Assertive } else { Live::Polite };
    div()
        .id(id)
        .role(if urgent { Role::Alert } else { Role::Status })
        .aria_label(words.into())
        .a11y_synthetic_children(move |b| b.parent_node().set_live(live))
}

/// A line that opens more settings: its name, its state, an arrow. The
/// whole line is the button. Without a hairline: it goes in a cell of a
/// line that has one (Audio Devices' output and input side by side).
pub fn nav_line(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    value: impl Into<SharedString>,
    disabled: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    cx: &App,
) -> gpui_kit::Stateful<Div> {
    let p = *cx.palette();
    let (label, value): (SharedString, SharedString) = (label.into(), value.into());
    row()
        .id(id)
        // A button for assistive technology, named "<label>: <value>"
        // ("<label>" without a value)
        .role(gpui_kit::Role::Button)
        .aria_label(if value.is_empty() { label.clone() } else { SharedString::from(format!("{label}: {value}")) })
        .flex_1()
        .px(theme::S2)
        .rounded(theme::RADIUS)
        .when(!disabled, |d| d.cursor_pointer().hover(|s| s.bg(p.surface_2)).on_click(on_click))
        .when(disabled, |d| d.text_color(p.disabled_text))
        .child(div().child(label))
        .child(
            div()
                .flex()
                .items_center()
                .gap(theme::S2)
                .text_color(if disabled { p.disabled_text } else { p.text_2 })
                .child(value)
                .child(icon(IconName::ChevronRight).small()),
        )
}

/// A card's padding; a line from edge to edge of the card goes this far out
pub const CARD_PAD: Pixels = theme::S3;

/// A card (`.card`): children one below the other
pub fn card(cx: &App) -> Div {
    let p = cx.palette();
    div()
        .flex()
        .flex_col()
        .gap(theme::S3)
        .p(CARD_PAD)
        .bg(p.surface)
        .border_1()
        .border_color(p.border)
        .rounded(theme::RADIUS_CARD)
}

/// A card section with a heading, and its actions at the heading's right
pub fn section(title: impl Into<SharedString>, actions: Option<AnyElement>, cx: &App) -> Div {
    card(cx).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(theme::S3)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::FS_LARGE)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(title.into()),
            )
            .when_some(actions, |d, a| d.child(a)),
    )
}

/// A screen: its heading, then its cards, scrolling as one
pub fn page(id: impl Into<ElementId>, title: impl Into<SharedString>) -> Page {
    Page { id: id.into(), title: title.into(), children: Vec::new(), scroll: None }
}

/// What [`page`] makes; add the cards with `.child(..)`
#[derive(IntoElement)]
pub struct Page {
    id: ElementId,
    title: SharedString,
    children: Vec<AnyElement>,
    scroll: Option<ScrollHandle>,
}

impl Page {
    /// Scrolls with `handle` (the screen's own, for a ScrollAnchor in it)
    /// instead of one the page keeps
    pub fn scroll(mut self, handle: ScrollHandle) -> Self {
        self.scroll = Some(handle);
        self
    }
}

impl gpui_kit::ParentElement for Page {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl RenderOnce for Page {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // The page keeps where it was scrolled to while it is shown
        let scroll = match self.scroll {
            Some(s) => s,
            None => window.use_keyed_state(self.id.clone(), cx, |_, _| ScrollHandle::new()).read(cx).clone(),
        };
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id(self.id)
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap(theme::S3)
                    .px(theme::S6)
                    .py(theme::S4)
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .child(reveal_presses(&scroll))
                    .child(
                        div()
                            .font_family(theme::FONT_DISPLAY)
                            .text_size(theme::FS_PAGE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(text(self.title)),
                    )
                    .children(self.children),
            )
            .vertical_scrollbar(&scroll);
        div().size_full().flex().flex_col().child(body)
    }
}

thread_local! {
    /// Where the pointer last moved to, in its window's coordinates
    static POINTER_AT: Cell<Option<Point<Pixels>>> = const { Cell::new(None) };
}

/// Lets a press assistive technology makes on a control scrolled out of
/// view reach it. Such a press arrives as a click at the control's centre,
/// outside the window: the scrolling element (`scroll`'s, which this is put
/// in) scrolls the control into view and the press goes to it there.
///
/// The pointer can be outside the page too: on Windows a press on the title
/// bar, its buttons or the window's edge comes as a press above or below
/// the page. That one is the pointer's own, at the place it last moved to,
/// and is left alone, or the window would not maximize or resize.
pub fn reveal_presses(scroll: &ScrollHandle) -> impl IntoElement {
    let scroll = scroll.clone();
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            window.on_mouse_event(|e: &MouseMoveEvent, phase, _, _| {
                if phase == DispatchPhase::Capture {
                    POINTER_AT.set(Some(e.position));
                }
            });
            let swallow_up = Rc::new(Cell::new(false));
            let (down_scroll, up_swallow) = (scroll.clone(), swallow_up.clone());
            window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture || e.button != MouseButton::Left {
                    return;
                }
                if POINTER_AT.get() == Some(e.position) {
                    return;
                }
                let Some(at) = revealed_at(&down_scroll, e.position, window) else { return };
                cx.stop_propagation();
                swallow_up.set(true);
                window.refresh();
                // Pressed once the frame with the new scroll position is drawn:
                // what runs on the next frame runs before that frame is drawn
                window.on_next_frame(move |window, _| {
                    window.on_next_frame(move |window, cx| press_at_now(window, at, cx));
                });
            });
            window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Capture && up_swallow.replace(false) {
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// A left click at `at`, as the platform delivers one
fn press_at_now(window: &mut Window, at: Point<Pixels>, cx: &mut App) {
    let modifiers = window.modifiers();
    let down =
        MouseDownEvent { button: MouseButton::Left, position: at, modifiers, click_count: 1, first_mouse: false };
    window.dispatch_event(down.to_platform_input(), cx);
    let up = MouseUpEvent { button: MouseButton::Left, position: at, modifiers, click_count: 1 };
    window.dispatch_event(up.to_platform_input(), cx);
}

/// For a press at `at` outside the window, over the element `scroll`
/// scrolls: scrolls it so that the place comes into view and says where it
/// is then (None: not such a press, or the place cannot be shown)
fn revealed_at(scroll: &ScrollHandle, at: Point<Pixels>, window: &Window) -> Option<Point<Pixels>> {
    let height = window.viewport_size().height;
    let view = scroll.bounds();
    let outside_window = at.y < px(0.) || at.y > height;
    if !outside_window || at.x < view.left() || at.x > view.right() {
        return None;
    }
    // A little room from the edge, as when the user scrolls to it
    let margin = px(48.).min(view.size.height / 2.);
    let to = if at.y > view.bottom() { view.bottom() - margin } else { view.top() + margin };
    let (offset, max) = (scroll.offset(), scroll.max_offset());
    let y = (offset.y + (to - at.y)).clamp(-max.y, px(0.));
    scroll.set_offset(point(offset.x, y));
    let shown = point(at.x, at.y + (y - offset.y));
    (shown.y >= view.top() && shown.y <= view.bottom() && shown.y <= height && shown.y >= px(0.)).then_some(shown)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BannerKind {
    Info,
    Warn,
    Error,
    Good,
}

/// What a click runs (a banner's close button)
pub type ClickHandler = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// A message in a card of its own: an icon, a title, text below it, then
/// buttons; `on_dismiss` adds a close button
pub fn banner(
    kind: BannerKind,
    title: Option<SharedString>,
    body: Option<AnyElement>,
    actions: Option<AnyElement>,
    on_dismiss: Option<(ElementId, ClickHandler)>,
    cx: &App,
) -> Stateful<Div> {
    let p = cx.palette();
    let (name, line, text) = banner_colors(kind, p);
    // An error is told at once, the others as a status when they appear; the
    // title names it (a banner without one is read by its text)
    let words = title.clone().unwrap_or_default();
    alert(child_id("banner", &words), words, kind == BannerKind::Error)
        .flex()
        .items_start()
        .gap(theme::S3)
        .p(theme::S3)
        .bg(p.surface)
        .border_1()
        .border_color(line)
        .rounded(theme::RADIUS_CARD)
        .child(div().text_color(text).pt(px(2.)).child(icon(name)))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(theme::S2)
                .when_some(title, |d, t| d.child(div().font_weight(FontWeight::SEMIBOLD).child(t)))
                .when_some(body, |d, b| d.child(b))
                .when_some(actions, |d, a| d.child(a)),
        )
        .when_some(on_dismiss, |d, (id, f)| {
            d.child(icon_button(id, IconName::Dismiss, ui_model::i18n::t("modal.close")).on_click(f))
        })
}

/// A [`banner`] in one line: its icon, its title and one button at the
/// right (a notice told in full elsewhere)
pub fn banner_line(kind: BannerKind, title: SharedString, action: AnyElement, cx: &App) -> Stateful<Div> {
    let p = cx.palette();
    let (name, line, text) = banner_colors(kind, p);
    alert(child_id("banner", &title), title.clone(), kind == BannerKind::Error)
        .flex()
        .items_center()
        .gap(theme::S3)
        .px(theme::S3)
        .py(theme::S1)
        .bg(p.surface)
        .border_1()
        .border_color(line)
        .rounded(theme::RADIUS_CARD)
        .child(div().text_color(text).child(icon(name)))
        .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().flex_none().child(action))
}

/// A banner's icon, its edge's colour and its icon's colour
fn banner_colors(kind: BannerKind, p: &theme::Palette) -> (IconName, gpui_kit::Hsla, gpui_kit::Hsla) {
    match kind {
        BannerKind::Info => (IconName::Info, p.border_strong, p.text_2),
        BannerKind::Warn => (IconName::Warning, p.warn_line, p.warn_text),
        BannerKind::Error => (IconName::ErrorCircle, p.bad_line, p.bad_text),
        BannerKind::Good => (IconName::CheckmarkCircle, p.good_line, p.good_text),
    }
}

/// What changes when Windows' audio devices change (a cable installed by
/// its own setup, a device plugged in or out), or a profile's source or
/// microphone output does (the core gave it a cable that came: the list read
/// before does not have it, issue #86). A view keeps the last one and reads
/// the devices again when it differs (not at first).
pub fn audio_devices_key(snap: Option<&ipc::Snapshot>) -> String {
    let Some(snap) = snap else { return String::new() };
    let mut key = snap.audio_endpoints.to_string();
    for p in &snap.profiles {
        key.push('\n');
        key.push_str(&p.audio_device_id);
        key.push('|');
        key.push_str(&p.mic_device_id);
    }
    key
}

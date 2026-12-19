//! Developer > TWS: the signal chain of a stream to a device (LE Audio or
//! Classic) as blocks in the order the audio goes through them (matrix, crossfeed,
//! playback EQ, stereo width, delay and polarity), each with a small
//! drawing of what its settings in force do. A block that changes nothing
//! is greyed. A click on a block opens its settings: the EQ its editor (the
//! streaming device's), the crossfeed a dialog to choose the device's preset, the
//! matrix, the width and the outputs their part of the mixer's settings.
//!
//! Developer > Auracast ([`auracast_chain`]): the broadcast's chain as a row
//! per group of outputs (front, rear, centre, subwoofer: EQ, crossover,
//! width, delay and polarity) under the matrix and the result: each group's
//! level over frequency with its EQ and crossover, and the front and the
//! subwoofer together. A click on a block opens its settings in a dialog.

use gpui_kit::TestSupportExt as _;
use gpui_kit::WeakEntity;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Div, ElementId, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};
use ipc::{AuracastMixState, AuracastSub, Crossfeed, MediaEq, Snapshot, StreamState};
use ui_model::eq::{GRAPH_RATE, response_curve};
use ui_model::i18n::t;
use ui_model::profile::audio_entries;
use ui_model::view::auracast::{
    MixEq, output_names, rear_split_choice, rear_width_pair, sub_cut_choice, width_pair, width_split_choice,
};
use ui_model::view::chain::{crossfeed_as_width, crossfeed_key, db_of, freq_pos, freqs, lr4, ms, percent, side_gain};

use crate::screens::auracast_mixer::{AuracastMixer, MixPart};
use crate::theme::{self, ActivePalette as _, Palette};
use crate::ui::charts::{Mark, ViewBox, plot};
use crate::ui::{crossfeed, media_eq};

/// The arrows' width between the blocks (so the columns line up)
const ARROW_PX: f32 = 16.0;

/// The drawing's size (its units)
const W: f64 = 100.0;
const H: f64 = 50.0;
/// The S-gain drawings: 0 at the bottom, 2 (200 %) at the top
const GAIN_MAX: f64 = 2.0;
/// The EQ drawing: ±12 dB
const EQ_DB: f64 = 12.0;
/// The outputs' delay bars: a log scale from this (ms) to the mixer's
/// longest delay, with marks at 1, 10 and 100 ms
const DELAY_MIN_MS: f64 = 0.1;
const DELAY_MAX_MS: f64 = 500.0;
const DELAY_MARKS_MS: [f64; 3] = [1.0, 10.0, 100.0];

/// Where a delay lies on the bars' scale (0 at none, 1 at the longest)
fn delay_pos(d: f64) -> f64 {
    ((1.0 + d.max(0.0) / DELAY_MIN_MS).ln() / (1.0 + DELAY_MAX_MS / DELAY_MIN_MS).ln()).clamp(0.0, 1.0)
}

/// The chain as a row of blocks (wrapping), from the TWS mixer's state and
/// the snapshot (crossfeed, the streaming profile's EQ)
pub fn signal_chain(
    st: Option<&AuracastMixState>,
    snap: Option<&Snapshot>,
    mixer: WeakEntity<AuracastMixer>,
    cx: &App,
) -> Div {
    let p = *cx.palette();
    let mixer_on = st.is_some_and(|s| s.enabled);
    let mut blocks: Vec<AnyElement> = Vec::new();
    let mut push = |b: AnyElement| {
        if !blocks.is_empty() {
            blocks.push(div().self_center().text_color(p.text_2).child("→").into_any_element());
        }
        blocks.push(b);
    };
    push(clickable("chain-matrix", matrix_block(st, mixer_on, 2, "FL FR", &p), &p, opens(&mixer, MixPart::Matrix)));
    // The streaming device's own crossfeed
    let streaming = streaming_key(snap);
    let xf = crossfeed_block(streaming.as_deref().map_or(Crossfeed::Off, |k| crossfeed::in_force_of(k, cx)), &p);
    push(match streaming.clone() {
        Some(key) => {
            clickable("chain-crossfeed", xf, &p, move |window, cx| crossfeed::open_dialog(key.clone(), window, cx))
        }
        None => xf.into_any_element(),
    });
    let eq = eq_block(snap, &p);
    push(match streaming_key(snap) {
        Some(key) => clickable("chain-eq", eq, &p, move |window, cx| media_eq::open_editor(key.clone(), window, cx)),
        None => eq.into_any_element(),
    });
    push(clickable("chain-width", width_block(st, mixer_on, &p), &p, opens(&mixer, MixPart::Width { rear: false })));
    push(clickable(
        "chain-output",
        output_block(st, mixer_on, &[(0, "FL"), (1, "FR")], &p),
        &p,
        opens(&mixer, MixPart::Outputs(vec![0, 1])),
    ));
    div().flex().flex_wrap().gap(theme::S2).children(blocks)
}

/// A block that opens its settings when clicked (its border lit under the
/// pointer)
fn clickable(
    id: impl Into<ElementId>,
    b: Div,
    p: &Palette,
    open: impl Fn(&mut Window, &mut App) + 'static,
) -> AnyElement {
    let hover = p.accent_fill;
    b.id(id)
        .cursor_pointer()
        .hover(move |s| s.border_color(hover).opacity(1.0))
        .on_click(move |_, window, cx| open(window, cx))
        .test_support()
        .into_any_element()
}

/// Opens `part` of the mixer's settings
fn opens(mixer: &WeakEntity<AuracastMixer>, part: MixPart) -> impl Fn(&mut Window, &mut App) + 'static {
    let mixer = mixer.clone();
    move |window, cx| {
        let part = part.clone();
        let _ = mixer.update(cx, |m, cx| m.open_part(part, window, cx));
    }
}

/// The device key of the entry whose profile streams now
fn streaming_key(snap: Option<&Snapshot>) -> Option<String> {
    let snap = snap.filter(|s| s.stream.state == StreamState::Streaming)?;
    let name = snap.stream.profile.as_ref()?;
    audio_entries(snap).into_iter().find(|e| e.profile.as_ref().is_some_and(|pr| &pr.name == name)).map(|e| e.key)
}

/// One block: its title, drawing and caption; greyed when `active` is not
fn block(title: String, marks: Vec<Mark>, caption: impl IntoElement, active: bool, p: &Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .flex_1()
        .min_w(px(160.))
        .p(theme::S2)
        .border_1()
        // One frame for all: the accent only under the pointer (a block that
        // opens its settings); one that changes nothing is greyed
        .border_color(p.border)
        .rounded(theme::RADIUS)
        .bg(p.surface)
        .when(!active, |d| d.opacity(0.55))
        .child(div().text_size(theme::FS_SMALL).font_weight(FontWeight::SEMIBOLD).child(title))
        .child(div().w_full().h(px(90.)).child(plot(ViewBox::new(0.0, 0.0, W, H), marks, None).size_full()))
        .child(div().mt_auto().text_size(theme::FS_SMALL).text_color(p.text_2).child(caption))
}

fn line_color(active: bool, p: &Palette) -> Hsla {
    if active { p.accent_fill } else { p.disabled_text }
}

fn frame(p: &Palette) -> Mark {
    Mark::Rect { x: 0.0, y: 0.0, w: W, h: H, fill: Hsla { a: 0.0, ..p.border }, stroke: Some((p.border, 1.0)) }
}

/// A gain curve of S (0..[`GAIN_MAX`]) over frequency, with the 100 % line
fn gain_marks(gain: impl Fn(f64) -> f64, active: bool, p: &Palette) -> Vec<Mark> {
    let y = |g: f64| H - (g / GAIN_MAX).clamp(0.0, 1.0) * H;
    let line: Vec<(f64, f64)> = freqs(80).into_iter().map(|f| (freq_pos(f) * W, y(gain(f)))).collect();
    vec![
        frame(p),
        Mark::Line { points: vec![(0.0, y(1.0)), (W, y(1.0))], color: p.border_strong, width: 1.0, dashed: true },
        Mark::Line { points: line, color: line_color(active, p), width: 2.0, dashed: false },
    ]
}

/// The matrix's `rows` outputs (named `outputs`) from the source's present
/// speakers, a cell each
fn matrix_block(st: Option<&AuracastMixState>, on: bool, rows: usize, outputs: &str, p: &Palette) -> Div {
    let mut marks = vec![frame(p)];
    let caption = match st {
        Some(s) if on => {
            let cols: Vec<usize> = (0..8).filter(|&c| s.present.get(c).copied().unwrap_or(false)).collect();
            let n = cols.len().max(1) as f64;
            let (cw, rh) = (W / n, H / rows as f64);
            for row in 0..rows {
                for (i, &c) in cols.iter().enumerate() {
                    let g = f64::from(s.effective.get(row).and_then(|r| r.get(c)).copied().unwrap_or(0.0));
                    let base = if g < 0.0 { p.bad } else { p.accent_fill };
                    marks.push(Mark::Rect {
                        x: i as f64 * cw + 1.0,
                        y: row as f64 * rh + 1.0,
                        w: cw - 2.0,
                        h: rh - 2.0,
                        fill: Hsla { a: (g.abs().min(1.0) as f32) * 0.9, ..base },
                        stroke: Some((p.border, 1.0)),
                    });
                }
            }
            format!("{} → {outputs}", s.channels)
        }
        _ => t("ui.dev.chain_downmix"),
    };
    block(t("ui.dev.chain_matrix"), marks, caption, on, p)
}

fn crossfeed_block(c: Crossfeed, p: &Palette) -> Div {
    let w = crossfeed_as_width(c);
    let marks = gain_marks(|f| w.map_or(1.0, |(low, cut)| side_gain(low, 1.0, cut, f)), w.is_some(), p);
    block(t("ui.dev.crossfeed"), marks, t(crossfeed_key(c)), w.is_some(), p)
}

fn eq_block(snap: Option<&Snapshot>, p: &Palette) -> Div {
    let streaming = snap.filter(|s| s.stream.state == StreamState::Streaming);
    let eq = streaming
        .and_then(|s| s.stream.profile.as_ref().and_then(|name| s.profiles.iter().find(|pr| &pr.name == name)))
        .map(|pr| &pr.media_eq)
        .filter(|e| e.enabled && !e.bands.is_empty());
    let y = |db: f64| H / 2.0 - (db / EQ_DB).clamp(-1.0, 1.0) * H / 2.0;
    let mut marks = vec![
        frame(p),
        Mark::Line { points: vec![(0.0, y(0.0)), (W, y(0.0))], color: p.border_strong, width: 1.0, dashed: true },
    ];
    let points: Vec<(f64, f64)> = match eq {
        Some(e) => response_curve(&e.bands, 80, GRAPH_RATE).iter().map(|c| (freq_pos(c.f) * W, y(c.db))).collect(),
        None => vec![(0.0, y(0.0)), (W, y(0.0))],
    };
    marks.push(Mark::Line { points, color: line_color(eq.is_some(), p), width: 2.0, dashed: false });
    let caption = match (streaming, eq) {
        (None, _) => t("ui.dev.chain_no_stream"),
        (Some(_), None) => t("ui.dev.crossfeed_off"),
        (Some(_), Some(e)) => format!("{} {}", e.bands.len(), t("ui.dev.chain_eq_points")),
    };
    block(t("ui.dev.chain_eq"), marks, caption, eq.is_some(), p)
}

fn width_block(st: Option<&AuracastMixState>, on: bool, p: &Palette) -> Div {
    let w = st.map_or([1.0; 2], |s| width_pair(&s.mix.width));
    let split = st.map_or(300, |s| width_split_choice(s.mix.width_split_hz));
    pair_width_block(w, split, on, p)
}

/// A pair's width (low, high) at the split
fn pair_width_block(w: [f32; 2], split: u32, on: bool, p: &Palette) -> Div {
    let (low, high) = (f64::from(w[0]), f64::from(w[1]));
    let active = on && w != [1.0; 2];
    let marks = gain_marks(|f| side_gain(low, high, f64::from(split), f), active, p);
    let caption =
        if w == [1.0; 2] { percent(1.0) } else { format!("{} · {} · {split} Hz", percent(low), percent(high)) };
    block(t("ui.dev.chain_width"), marks, caption, active, p)
}

/// The delays (bars) and polarity (red) of the outputs `lanes` (index, name)
fn output_block(st: Option<&AuracastMixState>, on: bool, lanes: &[(usize, &str)], p: &Palette) -> Div {
    let delay = |l: usize| st.and_then(|s| s.mix.delay_ms.get(l)).map_or(0.0, |d| f64::from(*d));
    let inverted = |l: usize| st.and_then(|s| s.mix.invert.get(l)).copied().unwrap_or(false);
    let mut marks = vec![frame(p)];
    for d in DELAY_MARKS_MS {
        let x = 4.0 + delay_pos(d) * (W - 8.0);
        marks.push(Mark::Line { points: vec![(x, 0.0), (x, H)], color: p.border, width: 1.0, dashed: true });
    }
    let slot = (H - 8.0) / lanes.len().max(1) as f64;
    for (i, &(l, _)) in lanes.iter().enumerate() {
        let y = 4.0 + i as f64 * slot + 2.0;
        let color = if inverted(l) { p.bad } else { line_color(on, p) };
        let len = (delay_pos(delay(l)) * (W - 8.0)).max(2.0);
        marks.push(Mark::Rect {
            x: 4.0,
            y,
            w: len,
            h: (slot - 4.0).min(16.0),
            fill: Hsla { a: 0.6, ..color },
            stroke: Some((color, 1.0)),
        });
    }
    let active = on && lanes.iter().any(|&(l, _)| delay(l) > 0.0 || inverted(l));
    let lane = |l: usize, name: &str| format!("{name} {}{}", ms(delay(l)), if inverted(l) { " (−)" } else { "" });
    let caption = lanes.iter().map(|&(l, name)| lane(l, name)).collect::<Vec<_>>().join(", ");
    block(t("ui.dev.chain_output"), marks, caption, active, p)
}

// ---- the broadcast's chain (Developer > Auracast) ---------------------------------

/// The result drawing: +12 dB at the top, -36 dB at the bottom
const RESULT_TOP_DB: f64 = 12.0;
const RESULT_BOTTOM_DB: f64 = -36.0;
/// Points of the curves
const CURVE_POINTS: usize = 80;

fn result_y(db: f64) -> f64 {
    ((RESULT_TOP_DB - db) / (RESULT_TOP_DB - RESULT_BOTTOM_DB)).clamp(0.0, 1.0) * H
}

/// What one group of a broadcast's outputs goes through after the matrix
struct Group {
    g: MixEq,
    /// Its outputs: index and name
    lanes: Vec<(usize, &'static str)>,
    /// Its EQ in force: its level over [`freqs`] (dB), lowered by its
    /// highest boost as the encode thread does
    eq: Option<MediaEq>,
    eq_db: Vec<f64>,
    /// Its crossover: (cut, high pass), None: the full range
    cut: Option<(f64, bool)>,
    /// A pair's width (front, rear) and its split (Hz)
    width: Option<([f32; 2], u32)>,
    color: Hsla,
}

impl Group {
    fn of(g: MixEq, st: &AuracastMixState, p: &Palette) -> Group {
        let mix = &st.mix;
        let names = output_names(st.sub);
        let lane = |l: usize| (l, names[l]);
        let lanes = match (g, st.sub) {
            (MixEq::Front, _) => vec![lane(0), lane(1)],
            (MixEq::Rear, _) => vec![lane(2), lane(3)],
            (MixEq::Center, _) => vec![lane(4)],
            (MixEq::Sub, AuracastSub::Stereo) => vec![lane(2), lane(3)],
            (MixEq::Sub, _) => vec![lane(5)],
        };
        let eq = Some(g.get(mix)).filter(|e| e.enabled && !e.bands.is_empty());
        let mut eq_db: Vec<f64> = match &eq {
            Some(e) => response_curve(&e.bands, CURVE_POINTS, GRAPH_RATE).iter().map(|c| c.db).collect(),
            None => vec![0.0; CURVE_POINTS + 1],
        };
        let top = eq_db.iter().copied().fold(0.0, f64::max);
        eq_db.iter_mut().for_each(|d| *d -= top);
        let has_sub = st.sub != AuracastSub::None;
        let cut = match g {
            MixEq::Sub => Some((f64::from(sub_cut_choice(mix)), false)),
            // 5.1's rear: its own, or the fronts'
            MixEq::Rear if st.sub == AuracastSub::Surround && mix.rear_crossover_hz != 0.0 => {
                (mix.rear_crossover_hz > 0.0).then(|| (f64::from(mix.rear_crossover_hz), true))
            }
            MixEq::Front | MixEq::Center | MixEq::Rear if has_sub && !mix.mains_full_range => (g != MixEq::Rear
                || st.sub == AuracastSub::Surround)
                .then(|| (f64::from(mix.crossover_hz.max(1.0)), true)),
            _ => None,
        };
        let width = match g {
            MixEq::Front => Some((width_pair(&mix.width), width_split_choice(mix.width_split_hz))),
            MixEq::Rear => Some((rear_width_pair(mix), rear_split_choice(mix))),
            _ => None,
        };
        let color = match g {
            MixEq::Front => p.accent_fill,
            MixEq::Rear => p.chart_1,
            MixEq::Center => p.chart_2,
            MixEq::Sub => p.warn,
        };
        Group { g, lanes, eq, eq_db, cut, width, color }
    }

    /// Its complex gain at the `i`th of [`freqs`] `f`: the EQ's level and
    /// the crossover
    fn gain(&self, i: usize, f: f64) -> (f64, f64) {
        let lin = 10f64.powf(self.eq_db.get(i).copied().unwrap_or(0.0) / 20.0);
        let (re, im) = self.cut.map_or((1.0, 0.0), |(cut, high)| lr4(cut, f, high));
        (re * lin, im * lin)
    }
}

/// The broadcast's chain: the matrix and the result, then a row per group
/// of outputs. `mixer`: its settings open from here. `plain`: a broadcast
/// without a matrix (Some(true): mono): one row of the fronts' EQ, (but
/// for mono) width and the result.
pub fn auracast_chain(st: &AuracastMixState, mixer: WeakEntity<AuracastMixer>, plain: Option<bool>, cx: &App) -> Div {
    let p = *cx.palette();
    let mut groups: Vec<Group> = match plain {
        Some(_) => vec![Group::of(MixEq::Front, st, &p)],
        None => MixEq::of_layout(st.rear, st.sub).into_iter().map(|g| Group::of(g, st, &p)).collect(),
    };
    if plain == Some(true) {
        groups[0].width = None;
    }
    let names = output_names(st.sub);
    let used: Vec<&str> = groups.iter().flat_map(|g| g.lanes.iter().map(|l| l.1)).collect();
    // Without a matrix: one row (EQ, width, result)
    if plain.is_some() {
        let gr = &groups[0];
        let arrow = || {
            div()
                .flex_none()
                .w(px(ARROW_PX))
                .self_center()
                .text_center()
                .text_color(p.text_2)
                .child("→")
                .into_any_element()
        };
        let m = mixer.clone();
        let mut blocks: Vec<AnyElement> =
            vec![clickable("chain-mix-eq", group_eq_block(gr, st, &p), &p, move |window, cx| {
                let _ = m.update(cx, |m, cx| m.open_eq(MixEq::Front, window, cx));
            })];
        if let Some((w, split)) = gr.width {
            blocks.push(arrow());
            blocks.push(clickable(
                "chain-mix-width",
                pair_width_block(w, split, true, &p),
                &p,
                opens(&mixer, MixPart::Width { rear: false }),
            ));
        }
        blocks.push(arrow());
        blocks.push(result_block(&groups, &p).flex_grow(2.).min_w(px(320.)).into_any_element());
        return div().flex().flex_wrap().gap(theme::S2).children(blocks);
    }
    // A grid of equal columns: EQ, the crossover (2.1, 3.1), the width (a
    // pass-through where a group has none) and the outputs; above them the
    // matrix in the first column and the result over the others. The
    // arrows sit in the gaps between the columns.
    let columns: u16 = if st.sub == AuracastSub::None { 3 } else { 4 };
    let gap = px(ARROW_PX + 8.0);
    let slot = |b: AnyElement, arrow: bool, span: u16| -> AnyElement {
        div()
            .relative()
            .flex()
            .min_w_0()
            .col_span(span)
            .child(b)
            .when(arrow, |d| {
                d.child(
                    div()
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left(-gap)
                        .w(gap)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(p.text_2)
                        .child("→"),
                )
            })
            .into_any_element()
    };
    let mut cells: Vec<AnyElement> = vec![
        slot(
            clickable(
                "chain-mix-matrix",
                matrix_block(Some(st), true, names.len(), &used.join(" "), &p),
                &p,
                opens(&mixer, MixPart::Matrix),
            ),
            false,
            1,
        ),
        slot(result_block(&groups, &p).into_any_element(), true, columns - 1),
    ];
    for gr in &groups {
        let g = gr.g;
        let id = g as usize;
        let m = mixer.clone();
        cells.push(slot(
            clickable(("chain-mix-eq", id), group_eq_block(gr, st, &p), &p, move |window, cx| {
                let _ = m.update(cx, |m, cx| m.open_eq(g, window, cx));
            }),
            false,
            1,
        ));
        if st.sub != AuracastSub::None {
            cells.push(slot(
                clickable(
                    ("chain-mix-crossover", id),
                    crossover_block(gr, &p),
                    &p,
                    opens(&mixer, MixPart::Crossover { rear: g == MixEq::Rear }),
                ),
                true,
                1,
            ));
        }
        cells.push(match gr.width {
            Some((w, split)) => slot(
                clickable(
                    ("chain-mix-width", id),
                    pair_width_block(w, split, true, &p),
                    &p,
                    opens(&mixer, MixPart::Width { rear: g == MixEq::Rear }),
                ),
                true,
                1,
            ),
            // The audio goes through as it is
            None => slot(passthrough(&p).into_any_element(), true, 1),
        });
        cells.push(slot(
            clickable(
                ("chain-mix-output", id),
                output_block(Some(st), true, &gr.lanes, &p),
                &p,
                opens(&mixer, MixPart::Outputs(gr.lanes.iter().map(|l| l.0).collect())),
            ),
            true,
            1,
        ));
    }
    div().grid().grid_cols(columns).gap_x(gap).gap_y(theme::S3).children(cells)
}

fn db_frame(p: &Palette) -> Vec<Mark> {
    let mut marks = vec![frame(p)];
    for db in [0.0, -12.0, -24.0] {
        let y = result_y(db);
        let color = if db == 0.0 { p.border_strong } else { p.border };
        marks.push(Mark::Line { points: vec![(0.0, y), (W, y)], color, width: 1.0, dashed: true });
    }
    marks
}

/// A group's EQ (its own scale: ±12 dB)
fn group_eq_block(gr: &Group, st: &AuracastMixState, p: &Palette) -> Div {
    let y = |db: f64| H / 2.0 - (db / EQ_DB).clamp(-1.0, 1.0) * H / 2.0;
    let mut marks = vec![
        frame(p),
        Mark::Line { points: vec![(0.0, y(0.0)), (W, y(0.0))], color: p.border_strong, width: 1.0, dashed: true },
    ];
    let points: Vec<(f64, f64)> = match &gr.eq {
        Some(e) => {
            response_curve(&e.bands, CURVE_POINTS, GRAPH_RATE).iter().map(|c| (freq_pos(c.f) * W, y(c.db))).collect()
        }
        None => vec![(0.0, y(0.0)), (W, y(0.0))],
    };
    let on = gr.eq.is_some();
    marks.push(Mark::Line { points, color: if on { gr.color } else { p.disabled_text }, width: 2.0, dashed: false });
    let caption = if gr.g.as_front(&st.mix) {
        t("ui.dev.mix_eq_as_front")
    } else {
        match &gr.eq {
            Some(e) => format!("{} {}", e.bands.len(), t("ui.dev.chain_eq_points")),
            None => t("ui.dev.crossfeed_off"),
        }
    };
    block(format!("{} · {}", t(gr.g.key()), t("ui.dev.chain_eq")), marks, caption, on, p)
}

/// A column a group has no block for: a line, the audio going through
fn passthrough(p: &Palette) -> Div {
    div().flex_1().min_w(px(160.)).self_center().h(px(1.)).bg(p.border_strong)
}

/// A group's crossover: its high or low pass (dB)
fn crossover_block(gr: &Group, p: &Palette) -> Div {
    let mut marks = db_frame(p);
    let points: Vec<(f64, f64)> = freqs(CURVE_POINTS)
        .into_iter()
        .map(|f| {
            let db = gr.cut.map_or(0.0, |(cut, high)| db_of(lr4(cut, f, high)));
            (freq_pos(f) * W, result_y(db))
        })
        .collect();
    let on = gr.cut.is_some();
    marks.push(Mark::Line { points, color: if on { gr.color } else { p.disabled_text }, width: 2.0, dashed: false });
    let caption = match gr.cut {
        Some((cut, true)) => format!("{} {cut:.0} Hz", t("ui.dev.chain_hp")),
        Some((cut, false)) => format!("{} {cut:.0} Hz", t("ui.dev.chain_lp")),
        None => t("ui.dev.chain_full"),
    };
    block(t("ui.dev.auracast_mix_crossover"), marks, caption, on, p)
}

/// Each group's level over frequency (EQ and crossover), and with a
/// subwoofer the front and the subwoofer added up (dashed)
fn result_block(groups: &[Group], p: &Palette) -> Div {
    let mut marks = db_frame(p);
    let fs = freqs(CURVE_POINTS);
    for gr in groups {
        let points = fs.iter().enumerate().map(|(i, &f)| (freq_pos(f) * W, result_y(db_of(gr.gain(i, f))))).collect();
        marks.push(Mark::Line { points, color: gr.color, width: 2.0, dashed: false });
    }
    let front = groups.iter().find(|g| g.g == MixEq::Front);
    let sub = groups.iter().find(|g| g.g == MixEq::Sub);
    if let (Some(front), Some(sub)) = (front, sub) {
        let points = fs
            .iter()
            .enumerate()
            .map(|(i, &f)| {
                let (a, b) = (front.gain(i, f), sub.gain(i, f));
                (freq_pos(f) * W, result_y(db_of((a.0 + b.0, a.1 + b.1))))
            })
            .collect();
        marks.push(Mark::Line { points, color: p.text_2, width: 1.5, dashed: true });
    }
    let legend = div()
        .flex()
        .flex_wrap()
        .gap(theme::S2)
        .children(groups.iter().map(|g| div().text_color(g.color).child(format!("■ {}", t(g.g.key())))))
        .when(front.is_some() && sub.is_some(), |d| d.child(format!("┅ {}", t("ui.dev.chain_sum"))));
    block(t("ui.dev.chain_result"), marks, legend, true, p)
}

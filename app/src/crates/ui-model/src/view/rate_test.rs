//! Developer > Tools > Bit rate test (issue #897): the steps field, the
//! choices of time and the results table. The test itself runs in the core
//! (bluecaster_core's rate_test).

use ipc::{RateDrops, RateTestPhase, RateTestPlan, RateTestRow, RateTestState, RateUnit};

use crate::i18n::t;
use crate::t;

/// The time per step offered (s)
pub const STEP_SECS: [u32; 4] = [10, 20, 30, 60];
/// The default time per step (s)
pub const STEP_SECS_DEFAULT: u32 = 20;
/// The long run of the best two offered (s; 0 = none)
pub const LONG_SECS: [u32; 5] = [0, 60, 180, 300, 600];
/// The default long run (s)
pub const LONG_SECS_DEFAULT: u32 = 180;

/// A time choice's label: "20 s", "3 min", Off
pub fn secs_label(secs: u32) -> String {
    match secs {
        0 => t("receiver.afh_off"),
        s if s % 60 == 0 => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

/// The steps field's text: "400, 500, 530"
pub fn steps_text(steps: &[u32]) -> String {
    steps.iter().map(u32::to_string).collect::<Vec<_>>().join(", ")
}

/// Steps typed that are not whole numbers separated by commas or spaces
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BadSteps;

/// The steps typed: None for an empty field (the plan's)
pub fn parse_steps(text: &str) -> Result<Option<Vec<u32>>, BadSteps> {
    let parts: Vec<&str> = text.split([',', ' ', ';']).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Ok(None);
    }
    parts.iter().map(|p| p.parse::<u32>().map_err(|_| BadSteps)).collect::<Result<Vec<_>, _>>().map(Some)
}

/// The steps typed are all in the plan's range (or among its fixed steps)
pub fn steps_fit(plan: &RateTestPlan, steps: &[u32]) -> bool {
    steps.iter().all(|v| if plan.fixed { plan.steps.contains(v) } else { (plan.min..=plan.max).contains(v) })
}

/// The hint under the steps field: the unit, what may be entered and the
/// steps an empty field takes
pub fn steps_hint(plan: &RateTestPlan) -> String {
    let steps = steps_text(&plan.steps);
    match (plan.unit, plan.fixed) {
        (_, true) => t!("rate_test.steps_fixed_hint", steps),
        (RateUnit::Kbps, false) => t!("rate_test.steps_kbps_hint", plan.min, plan.max, steps),
        (RateUnit::Bitpool, false) => t!("rate_test.steps_bitpool_hint", plan.min, plan.max, steps),
    }
}

/// A step's name: "530 kbps", "Bitpool 53"
pub fn step_name(unit: RateUnit, value: u32) -> String {
    match unit {
        RateUnit::Kbps => format!("{value} kbps"),
        RateUnit::Bitpool => t!("rate_test.bitpool", value),
    }
}

/// The table's column headings, in [`row_cells`]' order
pub const COLUMNS: [&str; 8] = [
    "rate_test.col_step",
    "rate_test.col_run",
    "rate_test.col_kbps",
    "rate_test.col_frames",
    "rate_test.col_packets",
    "rate_test.col_sent",
    "rate_test.col_startup",
    "rate_test.col_steady",
];

fn drops(d: &RateDrops) -> String {
    format!("{} / {} / {}", d.queue, d.controller, d.errors)
}

/// A row's cells, in [`COLUMNS`]' order; `running`: it is the step under
/// way
pub fn row_cells(unit: RateUnit, row: &RateTestRow, running: bool) -> [String; 8] {
    let mut run = format!("{} s", row.seconds);
    if row.long {
        run = t!("rate_test.long_tag", run);
    }
    if !row.complete && !running {
        run = t!("rate_test.cut_short", run);
    }
    let settled = row.seconds >= 5;
    let dash = || "\u{2013}".to_string();
    [
        step_name(unit, row.value),
        run,
        row.kbps.to_string(),
        row.frames_per_packet.map_or_else(dash, |n| n.to_string()),
        if settled { format!("{:.1}", row.packets_per_sec) } else { dash() },
        if settled { row.sent_kbps.to_string() } else { dash() },
        drops(&row.startup),
        if settled { drops(&row.steady) } else { dash() },
    ]
}

/// The line under the controls: what runs now, or how the test ended
pub fn status(s: &RateTestState) -> String {
    let current = s.rows.last().map(|r| step_name(s.unit, r.value)).unwrap_or_default();
    match s.phase {
        RateTestPhase::Sweep => t!("rate_test.running", current, s.step_left_secs),
        RateTestPhase::Long => t!("rate_test.running_long", current, s.step_left_secs),
        RateTestPhase::Done => t("rate_test.done"),
        RateTestPhase::Stopped => t(s.end.as_deref().unwrap_or("rate_test.end_stopped")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(fixed: bool) -> RateTestPlan {
        RateTestPlan {
            codec: "LHDC V5".into(),
            unit: RateUnit::Kbps,
            steps: vec![400, 530, 540],
            min: 64,
            max: 1000,
            fixed,
        }
    }

    #[test]
    fn steps_are_numbers_separated_by_commas_or_spaces() {
        assert_eq!(parse_steps(""), Ok(None));
        assert_eq!(parse_steps("  "), Ok(None));
        assert_eq!(parse_steps("400, 530,540"), Ok(Some(vec![400, 530, 540])));
        assert_eq!(parse_steps("400 530"), Ok(Some(vec![400, 530])));
        assert_eq!(parse_steps("400, x"), Err(BadSteps));
        assert_eq!(parse_steps("-5"), Err(BadSteps));
        assert_eq!(steps_text(&[400, 530]), "400, 530");
    }

    #[test]
    fn steps_fit_the_range_or_the_fixed_steps() {
        assert!(steps_fit(&plan(false), &[64, 777, 1000]));
        assert!(!steps_fit(&plan(false), &[1001]));
        assert!(steps_fit(&plan(true), &[530]));
        assert!(!steps_fit(&plan(true), &[531]));
    }

    #[test]
    fn a_row_shows_dashes_until_its_startup_is_over() {
        let mut row = RateTestRow {
            value: 530,
            kbps: 530,
            frames_per_packet: Some(2),
            seconds: 3,
            startup: RateDrops { queue: 4, controller: 1, errors: 0 },
            ..Default::default()
        };
        let cells = row_cells(RateUnit::Kbps, &row, true);
        assert_eq!(cells[0], "530 kbps");
        assert_eq!(cells[3], "2");
        assert_eq!(cells[4], "\u{2013}");
        assert_eq!(cells[6], "4 / 1 / 0");
        row.seconds = 20;
        row.packets_per_sec = 100.0;
        row.complete = true;
        let cells = row_cells(RateUnit::Kbps, &row, false);
        assert_eq!(cells[1], "20 s");
        assert_eq!(cells[4], "100.0");
        assert_eq!(cells[7], "0 / 0 / 0");
    }

    #[test]
    fn time_labels() {
        assert_eq!(secs_label(20), "20 s");
        assert_eq!(secs_label(180), "3 min");
        assert_eq!(secs_label(90), "90 s");
    }
}

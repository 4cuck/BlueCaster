//! buds.rs' tests: multipoint and the equalizer's row and dialog

use ipc::{BudsStatus, EqBand, EqStatus, StreamState, StreamStatus};

use super::*;

fn band(hz: u32) -> EqBand {
    EqBand { hz, min: -60, max: 60, step: 10 }
}

fn streaming(buds: BudsStatus) -> StreamStatus {
    StreamStatus { state: StreamState::Streaming, buds: Some(buds), ..StreamStatus::default() }
}

fn presets() -> Vec<String> {
    ["Standard", "Bass boost", "Vocal"].iter().map(|s| s.to_string()).collect()
}

#[test]
fn multipoint_shows_while_streaming_and_offered() {
    let mut s = streaming(BudsStatus { multipoint: Some(true), ..BudsStatus::default() });
    assert_eq!(multipoint(&s), Some(true));
    s.buds.as_mut().unwrap().multipoint = None;
    assert_eq!(multipoint(&s), None);
    s.buds.as_mut().unwrap().multipoint = Some(false);
    assert_eq!(multipoint(&s), Some(false));
    s.state = StreamState::Connecting;
    assert_eq!(multipoint(&s), None);
}

#[test]
fn eq_row_lists_presets_then_custom() {
    let eq = EqStatus { presets: presets(), preset: Some(1), bands: vec![band(62), band(1000)], gains: vec![0, 30] };
    let mut s = streaming(BudsStatus { eq: Some(eq), ..BudsStatus::default() });
    let row = eq_row(&s).unwrap();
    let labels: Vec<&str> = row.choices.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(labels, ["Standard", "Bass boost", "Vocal", "Custom"]);
    assert_eq!(row.choices[3].0, EqChoice::Custom);
    assert_eq!(row.current, Some(EqChoice::Preset(1)));
    assert!(row.edit && !row.disabled);
    // No preset in force, gains known: Custom
    s.buds.as_mut().unwrap().eq.as_mut().unwrap().preset = None;
    assert_eq!(eq_row(&s).unwrap().current, Some(EqChoice::Custom));
    // Gains not reported yet: unknown
    s.buds.as_mut().unwrap().eq.as_mut().unwrap().gains.clear();
    assert_eq!(eq_row(&s).unwrap().current, None);
    // A preset past the list: unknown
    s.buds.as_mut().unwrap().eq.as_mut().unwrap().preset = Some(7);
    assert_eq!(eq_row(&s).unwrap().current, None);
    // Another app controls them: shown, disabled
    s.buds.as_mut().unwrap().read_only = true;
    assert!(eq_row(&s).unwrap().disabled);
}

#[test]
fn eq_row_without_bands_or_presets() {
    // Presets only: the list, no Custom, no edit button
    let eq = EqStatus { presets: presets(), preset: None, ..EqStatus::default() };
    let mut s = streaming(BudsStatus { eq: Some(eq), ..BudsStatus::default() });
    let row = eq_row(&s).unwrap();
    assert_eq!(row.choices.len(), 3);
    assert!(!row.edit);
    assert_eq!(row.current, None);
    // Bands only: the edit button alone
    let eq = EqStatus { bands: vec![band(100)], gains: vec![10], ..EqStatus::default() };
    s.buds.as_mut().unwrap().eq = Some(eq);
    let row = eq_row(&s).unwrap();
    assert!(row.choices.is_empty() && row.edit);
    assert_eq!(row.current, Some(EqChoice::Custom));
    // Neither, or no equalizer: no row
    s.buds.as_mut().unwrap().eq = Some(EqStatus::default());
    assert_eq!(eq_row(&s), None);
    s.buds.as_mut().unwrap().eq = None;
    assert_eq!(eq_row(&s), None);
}

#[test]
fn eq_dialog_shows_reported_gains_and_keeps_the_last() {
    let eq = EqStatus { bands: vec![band(62), band(1000)], gains: vec![-20, 30], ..EqStatus::default() };
    let mut s = streaming(BudsStatus { eq: Some(eq), ..BudsStatus::default() });
    let d = eq_dialog(&s, None).unwrap();
    assert_eq!(d.gains, [-20, 30]);
    assert!(!d.disabled);
    // Gains unknown: 0 dB
    s.buds.as_mut().unwrap().eq.as_mut().unwrap().gains.clear();
    assert_eq!(eq_dialog(&s, Some(&d)).unwrap().gains, [0, 0]);
    s.buds.as_mut().unwrap().read_only = true;
    assert!(eq_dialog(&s, Some(&d)).unwrap().disabled);
    // The equalizer went away: the last one, disabled
    s.buds.as_mut().unwrap().eq = None;
    let gone = eq_dialog(&s, Some(&d)).unwrap();
    assert_eq!(gone.gains, [-20, 30]);
    assert!(gone.disabled);
    assert_eq!(eq_dialog(&s, None), None);
}

#[test]
fn gains_stay_in_range_and_on_step() {
    let b = EqBand { hz: 100, min: -60, max: 60, step: 10 };
    assert_eq!(clamp_gain(&b, 90), 60);
    assert_eq!(clamp_gain(&b, -100), -60);
    assert_eq!(clamp_gain(&b, 14), 10);
    assert_eq!(clamp_gain(&b, -16), -20);
    // 0 outside the range: Reset takes the nearest end
    let up = EqBand { hz: 100, min: 10, max: 60, step: 5 };
    assert_eq!(reset_gains(&[b, up]), [0, 10]);
    // One band moved, the others as shown
    assert_eq!(gains_with(&[20, 30], &[b, b], 1, -42), [20, -40]);
    assert_eq!(gains_with(&[], &[b, b], 0, 70), [60, 0]);
}

#[test]
fn eq_labels() {
    assert_eq!(eq_freq_label(62), "62 Hz");
    assert_eq!(eq_freq_label(1000), "1 kHz");
    assert_eq!(eq_freq_label(2500), "2.5 kHz");
    assert_eq!(eq_freq_label(16000), "16 kHz");
    assert_eq!(eq_gain_text(30, 10), "+3 dB");
    assert_eq!(eq_gain_text(0, 10), "0 dB");
    assert_eq!(eq_gain_text(-10, 10), "-1 dB");
    assert_eq!(eq_gain_text(-15, 5), "-1.5 dB");
    assert_eq!(eq_gain_text(10, 5), "+1.0 dB");
    assert_eq!(eq_gain_text(-5, 5), "-0.5 dB");
    // 0.1 dB steps (Pixel Buds)
    assert_eq!(eq_gain_text(15, 1), "+1.5 dB");
    assert_eq!(eq_gain_text(-3, 1), "-0.3 dB");
    // Bands without a frequency: by position
    let unnamed = EqBand { hz: 0, min: -60, max: 60, step: 1 };
    assert_eq!(eq_band_label(&unnamed, 0), "Band 1");
    assert_eq!(eq_band_label(&unnamed, 4), "Band 5");
    assert_eq!(eq_band_label(&band(62), 0), "62 Hz");
}

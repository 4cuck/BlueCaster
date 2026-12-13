//! The earbuds' own settings beyond noise control (that one is in
//! `view::stream`): connecting to two devices at once (multipoint) and the
//! equalizer, its presets and custom bands (the Equalizer dialog's
//! Headphone equalizer section). Every value shows as the earbuds
//! report it; while another app controls them (`read_only`) every control
//! shows, disabled.

use ipc::{EqBand, EqStatus, StreamState, StreamStatus};

use crate::i18n::t;

/// The earbuds' report, while they stream
fn buds(s: &StreamStatus) -> Option<&ipc::BudsStatus> {
    if s.state != StreamState::Streaming {
        return None;
    }
    s.buds.as_ref()
}

/// Connecting to two devices at once, on or off as the earbuds report it;
/// None while they do not offer it (or do not stream)
pub fn multipoint(s: &StreamStatus) -> Option<bool> {
    buds(s)?.multipoint
}

/// The earbuds' equalizer, while they stream and offer presets or bands
pub fn eq_status(s: &StreamStatus) -> Option<&EqStatus> {
    buds(s)?.eq.as_ref().filter(|e| !e.presets.is_empty() || !e.bands.is_empty())
}

/// One entry of the equalizer's list
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EqChoice {
    /// An index into `EqStatus.presets`
    Preset(u32),
    /// The custom bands (choosing it opens their dialog)
    Custom,
}

/// What the Headphone equalizer section shows
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqRow {
    /// The list's entries, the presets then Custom; empty: no list (custom
    /// bands only, the edit button alone)
    pub choices: Vec<(EqChoice, String)>,
    /// The entry in force; None: unknown (the list shows "—")
    pub current: Option<EqChoice>,
    /// The button that opens the custom bands' dialog (there are bands)
    pub edit: bool,
    /// Another app controls the earbuds: shown, not changed here
    pub disabled: bool,
}

/// The equalizer's row; None while the earbuds offer no equalizer
pub fn eq_row(s: &StreamStatus) -> Option<EqRow> {
    let eq = eq_status(s)?;
    let edit = !eq.bands.is_empty();
    let mut choices: Vec<(EqChoice, String)> = Vec::new();
    if !eq.presets.is_empty() {
        choices.extend(eq.presets.iter().enumerate().map(|(i, name)| (EqChoice::Preset(i as u32), name.clone())));
        if edit {
            choices.push((EqChoice::Custom, t("ui.home.eq_custom")));
        }
    }
    let current = match eq.preset {
        Some(i) if (i as usize) < eq.presets.len() => Some(EqChoice::Preset(i)),
        Some(_) => None,
        None => (edit && gains_known(eq)).then_some(EqChoice::Custom),
    };
    Some(EqRow { choices, current, edit, disabled: buds(s).is_some_and(|b| b.read_only) })
}

/// The earbuds reported a gain for every band
pub fn gains_known(eq: &EqStatus) -> bool {
    !eq.bands.is_empty() && eq.gains.len() == eq.bands.len()
}

/// What the custom equalizer's dialog shows: the bands and their gains
/// (as reported; 0 dB within each range while unknown), disabled while
/// another app controls the earbuds or the equalizer is gone
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqDialog {
    pub bands: Vec<EqBand>,
    pub gains: Vec<i16>,
    pub disabled: bool,
}

/// The dialog's state now; `last` is what it showed before, kept (disabled)
/// once the earbuds stop offering custom bands
pub fn eq_dialog(s: &StreamStatus, last: Option<&EqDialog>) -> Option<EqDialog> {
    match eq_status(s).filter(|e| !e.bands.is_empty()) {
        Some(eq) => Some(EqDialog {
            bands: eq.bands.clone(),
            gains: if gains_known(eq) { eq.gains.clone() } else { reset_gains(&eq.bands) },
            disabled: buds(s).is_some_and(|b| b.read_only),
        }),
        None => last.map(|d| EqDialog { disabled: true, ..d.clone() }),
    }
}

/// A gain kept within its band's range and on its step (counted from 0, or
/// from the bottom when 0 is outside the range)
pub fn clamp_gain(band: &EqBand, gain: i32) -> i16 {
    let (lo, hi) = (i32::from(band.min.min(band.max)), i32::from(band.max.max(band.min)));
    let g = gain.clamp(lo, hi);
    let step = i32::from(band.step.max(1));
    let base = if lo <= 0 && 0 <= hi { 0 } else { lo };
    let snapped = base + ((g - base) as f64 / step as f64).round() as i32 * step;
    // Rounding to the step may step past an end that is off the grid
    let snapped = if snapped > hi { snapped - step } else { snapped };
    let snapped = if snapped < lo { snapped + step } else { snapped };
    snapped.clamp(lo, hi) as i16
}

/// Every band at 0 dB (Reset), kept within each range
pub fn reset_gains(bands: &[EqBand]) -> Vec<i16> {
    bands.iter().map(|b| clamp_gain(b, 0)).collect()
}

/// The gains to send when band `i` moved to `gain`: the others as shown
pub fn gains_with(shown: &[i16], bands: &[EqBand], i: usize, gain: i32) -> Vec<i16> {
    bands
        .iter()
        .enumerate()
        .map(
            |(j, b)| {
                if j == i { clamp_gain(b, gain) } else { clamp_gain(b, i32::from(shown.get(j).copied().unwrap_or(0))) }
            },
        )
        .collect()
}

/// A band's frequency: "62 Hz", "1 kHz", "2.5 kHz", "16 kHz"
pub fn eq_freq_label(hz: u32) -> String {
    if hz < 1000 {
        return format!("{hz} Hz");
    }
    let k = f64::from(hz) / 1000.0;
    let k = (k * 10.0).round() / 10.0;
    if k.fract() == 0.0 { format!("{} kHz", k as u32) } else { format!("{k:.1} kHz") }
}

/// A band's name on its slider: its frequency, or "Band 1" (low to high)
/// when the earbuds give none
pub fn eq_band_label(band: &EqBand, i: usize) -> String {
    if band.hz == 0 { crate::t!("ui.home.eq_band", (i + 1) as u32) } else { eq_freq_label(band.hz) }
}

/// A gain in tenths of a dB: "+3 dB", "0 dB", "-2 dB"; with one decimal
/// when the band's step is not whole dB ("+1.5 dB", "-0.5 dB", "+1.0 dB")
pub fn eq_gain_text(tenths: i16, step: i16) -> String {
    let sign = if tenths > 0 {
        "+"
    } else if tenths < 0 {
        "-"
    } else {
        ""
    };
    let a = i32::from(tenths).abs();
    if step % 10 == 0 && tenths % 10 == 0 {
        format!("{sign}{} dB", a / 10)
    } else {
        format!("{sign}{}.{} dB", a / 10, a % 10)
    }
}

#[cfg(test)]
mod tests;

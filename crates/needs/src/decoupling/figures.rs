//! What a capacitor's own resistance and inductance are: from its fields, or else from its case.

use ecad_model::Footprint;
use ecad_text::Value;

/// Where a figure of a capacitor is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Given {
    /// A field of the part, ESR or ESL.
    Field,
    /// Measured for its case: J. Cain, "Parasitic inductance of multilayer ceramic capacitors", KYOCERA AVX technical
    /// paper, table 1, ±7.4 %.
    Measured,
    /// The same paper's fit over length and width, equation 6, for cases it didn't measure. Up to 12.4 % off its
    /// measurements.
    Fitted,
    /// Taken, as nothing better is known.
    Assumed,
}

/// Ohms taken for a ceramic capacitor without an ESR field: the 10 mΩ of the worked example in I. Novak, "Quiet
/// Power: how to read the ESR curve", PCB Design Magazine, November 2012. Small parts often have more, which makes the
/// dips here too deep and the peaks between capacitors too high.
pub const USUAL_ESR: f64 = 0.01;

/// Cases that Cain measured, for 0.1 µF, in henries.
const MEASURED: [(&str, f64); 6] = [
    ("0603", 0.87e-9),
    ("0805", 1.05e-9),
    ("1206", 1.20e-9),
    ("1210", 0.98e-9),
    ("0612", 0.61e-9),
    ("0508", 0.60e-9),
];

/// The largest that Cain measured, for a case that isn't known.
const LARGEST: f64 = 1.20e-9;

/// The resistance and where it is from.
pub(super) fn esr(part: &Footprint) -> (f64, Given) {
    match field(part, "ESR", "R", 1) {
        Some(ohms) => (ohms, Given::Field),
        None => (USUAL_ESR, Given::Assumed),
    }
}

/// The inductance and where it is from.
pub(super) fn esl(part: &Footprint) -> (f64, Given) {
    if let Some(henries) = field(part, "ESL", "L", 3) {
        return (henries, Given::Field);
    }
    let Some(case) = case(part) else {
        return (LARGEST, Given::Assumed);
    };
    match MEASURED.iter().find(|(name, _)| *name == case) {
        Some((_, henries)) => (*henries, Given::Measured),
        None => (fitted(case), Given::Fitted),
    }
}

/// An electrolytic or tantalum capacitor, whose resistance is far from that of a ceramic one.
pub(super) fn is_polarised(part: &Footprint) -> bool {
    let name = part.library.to_lowercase();
    ["cp_", "elec", "tantal", "polar"]
        .iter()
        .any(|word| name.contains(word))
}

/// Farads, from its value.
pub(super) fn farads(part: &Footprint) -> Option<f64> {
    let (unit, amount) = Value::read(part.value(), "C").size()?;
    (unit == 2 && amount > 0.0).then_some(amount)
}

/// The inch case of a ceramic part from KiCad's name for it, such as 0402 in `C_0402_1005Metric`.
pub(super) fn case(part: &Footprint) -> Option<&str> {
    let name = part.library.rsplit(':').next()?;
    let mut words = name.split('_');
    let is_chip = words.next()? == "C";
    let case = words.next()?;
    (is_chip && case.len() == 4 && case.bytes().all(|b| b.is_ascii_digit())).then_some(case)
}

/// Cain's equation 6: 394.727 × 1.052^L × 1.317^(L/W) picohenries, L and W in hundredths of an inch.
fn fitted(case: &str) -> f64 {
    let size = |at: usize| case.get(at..at + 2).and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
    let (long, wide) = (size(0), size(2).max(1.0));
    394.727 * 1.052f64.powf(long) * 1.317f64.powf(long / wide) * 1e-12
}

/// A figure from a field of the part, in the unit of `letters`.
fn field(part: &Footprint, name: &str, letters: &str, unit: usize) -> Option<f64> {
    let text = part.property(name)?;
    let (found, amount) = Value::read(text, letters).size()?;
    (found == unit && amount > 0.0).then_some(amount)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fit_gives_what_cain_lists_for_it() {
        // Table 3 of the paper: the fit for each case it measured.
        for (case, picohenries) in [("1210", 1010.0), ("1206", 1255.0), ("0805", 920.0), ("0603", 925.0)] {
            let found = fitted(case) * 1e12;
            assert!((found / picohenries - 1.0).abs() < 0.01, "{case}: {found}");
        }
        assert!((fitted("0402") * 1e12 - 838.6).abs() < 1.0);
    }
}

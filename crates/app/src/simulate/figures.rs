//! Figures with units, as people type them and as they are shown.

use ecad_sim::Demand;

use crate::simulate::ResultKind;

/// A number, with m or µ behind it if it is a small one.
pub(super) fn figure(text: &str) -> Option<f64> {
    let text = text.trim();
    let (rest, by) = match text.strip_suffix('m') {
        Some(r) => (r, 1e3),
        None => match text.strip_suffix(['u', 'µ']) {
            Some(r) => (r, 1e6),
            None => (text, 1.),
        },
    };
    let v: f64 = rest.trim().replace(',', ".").parse().ok()?;
    v.is_finite().then_some(v / by)
}

/// A current such as 0.5, 500m or 500 mA, or a power such as 2 W.
pub(super) fn demand(text: &str) -> Option<Demand> {
    let text = text.trim();
    let (rest, watts) = match text.strip_suffix(['W', 'w']) {
        Some(r) => (r, true),
        None => (text.strip_suffix(['A', 'a']).unwrap_or(text), false),
    };
    let v = figure(rest).filter(|v| (0. ..=10_000.).contains(v))?;
    Some(if watts { Demand::Watts(v) } else { Demand::Amps(v) })
}

/// A demand as it is typed.
pub(super) fn written(d: Demand) -> String {
    match d {
        Demand::Amps(v) => v.to_string(),
        Demand::Watts(v) => format!("{v} W"),
    }
}

pub(crate) fn show(what: ResultKind, v: f64) -> String {
    match what {
        ResultKind::Heat => format!("{v:.1} °C"),
        ResultKind::Current => format!("{v:.1} A/mm²"),
        _ => millivolts(v),
    }
}

pub(super) fn millivolts(v: f64) -> String {
    match v.abs() {
        a if a >= 1. => format!("{v:.2} V"),
        a if a < 0.01 => format!("{:.2} mV", v * 1e3),
        _ => format!("{:.1} mV", v * 1e3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn figures_are_read_as_engineers_type_them() {
        for (text, wanted) in [
            ("0.5", Some(Demand::Amps(0.5))),
            ("500m", Some(Demand::Amps(0.5))),
            (" 500 mA ", Some(Demand::Amps(0.5))),
            ("1,5", Some(Demand::Amps(1.5))),
            ("2 W", Some(Demand::Watts(2.))),
            ("20u", Some(Demand::Amps(2e-5))),
            ("-1", None),
            ("inf", None),
            ("x", None),
            ("", None),
        ] {
            assert_eq!(demand(text), wanted, "{text}");
        }
        assert_eq!(demand(&written(Demand::Watts(4.5))), Some(Demand::Watts(4.5)));
    }
}

//! Figures with units, as people type them and as they are shown.

use ecad_model::Nm;
use ecad_sim::{Demand, gauge_mm2, mm2_gauge};

use crate::{settings::Unit, simulate::ResultKind};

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

/// Hertz, typed in gigahertz unless it says otherwise.
pub(super) fn hertz(text: &str) -> Option<f64> {
    let text = text.trim();
    let bare = text
        .strip_suffix("Hz")
        .or(text.strip_suffix("hz"))
        .unwrap_or(text)
        .trim_end();
    let (rest, by) = match bare.strip_suffix(['M', 'm']) {
        Some(rest) => (rest, 1e6),
        None => (bare.strip_suffix(['G', 'g']).unwrap_or(bare), 1e9),
    };
    let v = figure(rest)? * by;
    (1e6..=1e11).contains(&v).then_some(v)
}

/// Nanometres, typed in the unit on show unless it says otherwise.
pub(super) fn length(text: &str, unit: Unit) -> Option<Nm> {
    let text = text.trim();
    let (rest, by) = match (text.strip_suffix("mm"), text.strip_suffix("mil")) {
        (Some(rest), _) => (rest, 1e6),
        (_, Some(rest)) => (rest, 25_400.),
        _ if unit == Unit::Mil => (text, 25_400.),
        _ => (text, 1e6),
    };
    Some((figure(rest)? * by).round() as Nm)
}

/// The copper of a wire in square millimetres, typed as that or as an American gauge, by the unit on show unless it says
/// otherwise.
pub(super) fn wire_size(text: &str, unit: Unit) -> Option<f64> {
    let text = text.trim().to_uppercase();
    let metric = ["MM²", "MM2"].iter().find_map(|end| text.strip_suffix(end));
    let gauge = text.strip_prefix("AWG").or(text.strip_suffix("AWG"));
    let mm2 = match (metric, gauge) {
        (Some(size), _) => figure(size)?,
        (_, Some(gauge)) => gauge_mm2(gauge_number(gauge)?),
        _ if unit == Unit::Mil => gauge_mm2(gauge_number(&text)?),
        _ => figure(&text)?,
    };
    // From 30 AWG to the largest that has a metric size of its own.
    (0.05..=1000.).contains(&mm2).then_some(mm2)
}

/// Gauges thicker than 0 are written 2/0 or 00, 3/0 or 000 and so on.
fn gauge_number(text: &str) -> Option<f64> {
    let text = text.trim();
    let noughts = match text.strip_suffix("/0") {
        Some(count) => count.trim().parse().ok().filter(|n| (1..=4).contains(n)),
        None => (text.len() > 1 && text.chars().all(|c| c == '0')).then_some(text.len() as i32),
    };
    match noughts {
        Some(count) => Some(f64::from(1 - count)),
        None => text.parse().ok().filter(|v: &f64| v.is_finite()),
    }
}

/// The size of a wire as it is typed. One that is no whole gauge says so by its unit.
pub(super) fn wire_text(mm2: f64, unit: Unit) -> String {
    let gauge = mm2_gauge(mm2);
    let metric = if mm2 < 1. {
        (mm2 * 1e3).round() / 1e3
    } else {
        (mm2 * 1e2).round() / 1e2
    };
    match unit {
        Unit::Mm => metric.to_string(),
        Unit::Mil if (gauge - gauge.round()).abs() > 0.01 => format!("{metric} mm²"),
        Unit::Mil if gauge < 0.5 => format!("{}/0", 1. - gauge.round()),
        Unit::Mil => gauge.round().to_string(),
    }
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
        ResultKind::Signals => format!("{v:.1} Ω"),
        ResultKind::Ground => format!("{v:.1} % longer"),
        ResultKind::Loops | ResultKind::Emissions => format!("{v:.2} A/mm"),
        ResultKind::Network => crate::simulate::network::ohms_text(v),
        ResultKind::Drop => millivolts(v),
    }
}

/// The range a temperature most likely lies in.
pub(super) fn likely(celsius: f64, within: f64) -> String {
    let (within, digits) = told(within);
    format!("{:.digits$} to {:.digits$}\u{a0}°C", celsius - within, celsius + within)
}

/// A temperature with how far it may be off.
pub(crate) fn give_or_take(celsius: f64, within: f64) -> String {
    let (within, digits) = told(within);
    format!("{celsius:.digits$} ± {within:.digits$}")
}

/// How far off as it is shown, and with how many digits after the point. It never comes out as nothing.
fn told(within: f64) -> (f64, usize) {
    if within < 1. { (within.max(0.1), 1) } else { (within, 0) }
}

/// Whether a temperature keeps to `limit`, or nothing when that lies inside its likely range.
pub(super) fn keeps_cool(celsius: f64, within: f64, limit: f64) -> Option<bool> {
    ((celsius - limit).abs() > within).then_some(celsius <= limit)
}

pub(super) fn millivolts(v: f64) -> String {
    match v.abs() {
        a if a >= 1. => format!("{v:.2} V"),
        a if a > 0. && a < 1e-4 => format!("{:.3} mV", v * 1e3),
        a if a < 0.01 => format!("{:.2} mV", v * 1e3),
        _ => format!("{:.1} mV", v * 1e3),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limit_inside_the_likely_range_is_neither_kept_nor_broken() {
        assert_eq!(keeps_cool(75., 9., 85.), Some(true));
        assert_eq!(keeps_cool(75., 10., 85.), None);
        assert_eq!(keeps_cool(95., 10., 85.), None);
        assert_eq!(keeps_cool(95., 9., 85.), Some(false));
        assert_eq!(likely(84., 25.), "59 to 109\u{a0}°C");
    }

    #[test]
    fn a_small_doubt_is_never_shown_as_none() {
        assert_eq!(likely(25.9, 0.3), "25.6 to 26.2\u{a0}°C");
        assert_eq!(give_or_take(25.9, 0.02), "25.9 ± 0.1");
        assert_eq!(give_or_take(84.2, 24.6), "84 ± 25");
    }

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

    #[test]
    fn wires_are_sized_in_square_millimetres_or_by_gauge() {
        for (text, unit, wanted) in [
            ("2.5", Unit::Mm, Some(2.5)),
            ("2,5 mm²", Unit::Mil, Some(2.5)),
            ("16mm2", Unit::Mil, Some(16.)),
            ("10", Unit::Mil, Some(5.261)),
            ("10 AWG", Unit::Mm, Some(5.261)),
            ("awg 10", Unit::Mm, Some(5.261)),
            ("0", Unit::Mil, Some(53.48)),
            ("1/0", Unit::Mil, Some(53.48)),
            ("2/0", Unit::Mil, Some(67.43)),
            ("0000", Unit::Mil, Some(107.2)),
            ("0", Unit::Mm, None),
            ("-1", Unit::Mm, None),
            ("60", Unit::Mil, None),
            ("5/0", Unit::Mil, None),
            ("thick", Unit::Mm, None),
            ("", Unit::Mil, None),
        ] {
            let found = wire_size(text, unit);
            let close = found.zip(wanted).is_some_and(|(a, b)| (a / b - 1.).abs() < 1e-3);
            assert!(close || found == wanted, "{text}: {found:?}");
        }
        for (typed, unit, shown) in [
            ("2.5", Unit::Mm, "2.5"),
            ("2.5 mm²", Unit::Mil, "2.5 mm²"),
            ("10", Unit::Mil, "10"),
            ("10 AWG", Unit::Mm, "5.26"),
            ("1/0", Unit::Mil, "1/0"),
            ("0000", Unit::Mil, "4/0"),
        ] {
            assert_eq!(wire_text(wire_size(typed, unit).unwrap(), unit), shown);
        }
    }

    #[test]
    fn frequencies_and_lengths_may_bring_their_unit() {
        for (text, wanted) in [
            ("2.5", Some(2.5e9)),
            ("480 MHz", Some(4.8e8)),
            ("500M", Some(5e8)),
            ("5 GHz", Some(5e9)),
            ("0", None),
            ("9999", None),
            ("fast", None),
        ] {
            assert_eq!(hertz(text), wanted, "{text}");
        }
        assert_eq!(length("0.2", Unit::Mm), Some(200_000));
        assert_eq!(length("5", Unit::Mil), Some(127_000));
        assert_eq!(length("5 mil", Unit::Mm), Some(127_000));
        assert_eq!(length("0.127mm", Unit::Mil), Some(127_000));
        assert_eq!(length("wide", Unit::Mm), None);
    }
}

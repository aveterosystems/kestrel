//! What a dimension measures, and what its text says.
//!
//! Ported from `GetValueText` and `updateText` in KiCad's `pcbnew/pcb_dimension.cpp`.
//! Copyright (C) 2011 Wayne Stambaugh. Copyright (C) 2020 CERN.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{Dimension, DimensionKind, DimensionUnit, Nm, UnitShown};

/// How far it is between the measured places.
pub fn measured(dimension: &Dimension) -> Nm {
    let across = dimension.end - dimension.start;
    match dimension.kind {
        DimensionKind::Orthogonal { is_upright: true } => across.y.abs(),
        DimensionKind::Orthogonal { is_upright: false } => across.x.abs(),
        _ => dimension.start.distance(dimension.end).round() as Nm,
    }
}

/// What is measured as a number alone. `own` is the unit for a dimension that has none.
pub fn number(dimension: &Dimension, own: DimensionUnit) -> String {
    let value = &dimension.value;
    let unit = value.unit.unwrap_or(own);
    number_of(measured(dimension), unit, value.precision, value.is_short)
}

/// What its text says. `own` is the unit for a dimension that has none.
pub(crate) fn words(dimension: &Dimension, own: DimensionUnit) -> String {
    let value = &dimension.value;
    let unit = value.unit.unwrap_or(own);
    let number = match &value.said {
        Some(said) => said.to_string(),
        None => number(dimension, own),
    };
    let name = match unit {
        DimensionUnit::Inches => "in",
        DimensionUnit::Mils => "mils",
        DimensionUnit::Millimetres => "mm",
    };
    let name = match value.unit_shown {
        UnitShown::No => String::new(),
        UnitShown::Plain => format!(" {name}"),
        UnitShown::InBrackets => format!(" ({name})"),
    };
    format!("{}{number}{name}{}", value.prefix, value.suffix)
}

fn number_of(length: Nm, unit: DimensionUnit, precision: u8, is_short: bool) -> String {
    let (size, less) = match unit {
        DimensionUnit::Inches => (25_400_000.0, 4),
        DimensionUnit::Mils => (25_400.0, 7),
        DimensionUnit::Millimetres => (1_000_000.0, 5),
    };
    let decimals = if precision >= 6 {
        precision.saturating_sub(less)
    } else {
        precision
    };
    let text = format!("{:.*}", usize::from(decimals), length as f64 / size);
    match is_short && text.contains('.') {
        true => text.trim_end_matches('0').trim_end_matches('.').to_owned(),
        false => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_length_is_said_in_its_unit() {
        let mm = |length, precision, is_short| number_of(length, DimensionUnit::Millimetres, precision, is_short);
        assert_eq!(mm(26_617_655, 4, false), "26.6177");
        assert_eq!(mm(10_000_000, 2, false), "10.00");
        assert_eq!(mm(10_000_000, 2, true), "10");
        assert_eq!(mm(10_500_000, 2, true), "10.5");
        // 100 has noughts that say something.
        assert_eq!(mm(100_000_000, 0, true), "100");
        // Precision by the unit: two decimals of a millimetre, none of a mil.
        assert_eq!(mm(1_234_567, 7, false), "1.23");
        assert_eq!(number_of(6_250_000, DimensionUnit::Mils, 7, false), "246");
        assert_eq!(number_of(6_250_000, DimensionUnit::Mils, 1, false), "246.1");
        assert_eq!(number_of(25_400_000, DimensionUnit::Inches, 6, false), "1.00");
    }
}

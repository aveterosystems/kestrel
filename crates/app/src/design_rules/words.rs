//! What a rule asks for, in words such as "Clearance 0.2 mm, track 0.25 mm".

use ecad_rules::{Asked, Constraint, Listed, RuleKind};

use crate::{checks::capital, settings::Unit};

/// What the numbers of a constraint are.
#[derive(Clone, Copy, PartialEq)]
enum Figure {
    /// The least between two things, so that "at least" goes without saying.
    Gap,
    Length,
    Degrees,
    Count,
    /// In thousandths.
    Share,
}

pub(super) fn kind_name(kind: RuleKind) -> &'static str {
    match kind {
        RuleKind::Area => "Rule area",
        RuleKind::Custom => "Custom rule",
        RuleKind::Net => "Net",
        RuleKind::Class => "Net class",
        RuleKind::Board => "Board limit",
    }
}

/// The first things a rule says, for a line beneath its name.
pub(super) fn in_short(rule: &Listed, unit: Unit) -> String {
    const MOST: usize = 2;
    let asks = rule.asks.iter().map(|asked| {
        let (name, _) = about(asked.constraint);
        format!("{name} {}", figures(asked, unit)).to_lowercase()
    });
    let says: Vec<String> = asks
        .chain(forbids(rule).map(|words| words.to_lowercase()))
        .take(MOST)
        .collect();
    match says.is_empty() {
        true => "See the rule file".to_owned(),
        false => capital(&says.join(", ")),
    }
}

/// Everything it says, each with its name.
pub(super) fn in_full(rule: &Listed, unit: Unit) -> Vec<(&'static str, String)> {
    let asks = rule
        .asks
        .iter()
        .map(|asked| (about(asked.constraint).0, figures(asked, unit)));
    asks.chain(forbids(rule).map(|words| ("Forbids", words.trim_start_matches("No ").to_owned())))
        .collect()
}

fn forbids(rule: &Listed) -> impl Iterator<Item = String> {
    let words = (!rule.forbids.is_empty()).then(|| format!("No {}", rule.forbids.join(", ")));
    words.into_iter()
}

/// The figures of one demand with their unit.
fn figures(asked: &Asked, unit: Unit) -> String {
    let (_, figure) = about(asked.constraint);
    let show = |value: i64| match figure {
        _ if asked.in_time => (format!("{:.1}", value as f64 / 1e6), " ps"),
        Figure::Gap | Figure::Length => (
            unit.show(value as f64, 3),
            if unit == Unit::Mm { " mm" } else { " mil" },
        ),
        Figure::Degrees => (value.to_string(), "°"),
        Figure::Count => (value.to_string(), ""),
        Figure::Share => (format!("{}", value as f64 / 10.), " %"),
    };
    let one = |value| {
        let (number, unit) = show(value);
        number + unit
    };
    let range = asked.range;
    let limits = match (range.min, range.max) {
        (Some(min), Some(max)) if min == max => Some(one(min)),
        (Some(min), Some(max)) => Some(format!("{} to {}", show(min).0, one(max))),
        (Some(min), None) if figure == Figure::Gap => Some(one(min)),
        (Some(min), None) => Some(format!("at least {}", one(min))),
        (None, Some(max)) => Some(format!("at most {}", one(max))),
        (None, None) => None,
    };
    match (range.usual.map(one), limits) {
        (Some(usual), Some(limits)) => format!("{usual} ({limits})"),
        (Some(only), None) | (None, Some(only)) => only,
        (None, None) => String::new(),
    }
}

/// What a constraint is called, and what its numbers are.
pub(super) fn name_of(constraint: Constraint) -> &'static str {
    about(constraint).0
}

fn about(constraint: Constraint) -> (&'static str, Figure) {
    use Constraint::*;
    match constraint {
        Clearance => ("Clearance", Figure::Gap),
        Creepage => ("Creepage", Figure::Gap),
        HoleClearance => ("Hole to copper", Figure::Gap),
        HoleToHole => ("Hole to hole", Figure::Gap),
        EdgeClearance => ("Copper to edge", Figure::Gap),
        CourtyardClearance => ("Courtyard gap", Figure::Gap),
        SilkClearance => ("Silkscreen gap", Figure::Gap),
        PhysicalClearance => ("Physical gap", Figure::Gap),
        PhysicalHoleClearance => ("Hole gap", Figure::Gap),
        HoleSize => ("Hole", Figure::Length),
        TextHeight => ("Text height", Figure::Length),
        TextThickness => ("Text stroke", Figure::Length),
        TrackWidth => ("Track", Figure::Length),
        TrackAngle => ("Track angle", Figure::Degrees),
        TrackSegmentLength => ("Segment", Figure::Length),
        AnnularWidth => ("Annular ring", Figure::Length),
        ConnectionWidth => ("Narrowest", Figure::Length),
        ViaDiameter => ("Via", Figure::Length),
        ViaDangling => ("Loose vias", Figure::Count),
        ZoneConnection => ("Pads in areas", Figure::Count),
        SpokeGap => ("Spoke gap", Figure::Gap),
        SpokeWidth => ("Spoke width", Figure::Length),
        MinimumSpokes => ("Spokes", Figure::Count),
        MaskExpansion => ("Mask margin", Figure::Length),
        MaskSliver => ("Mask sliver", Figure::Length),
        PasteMargin => ("Paste margin", Figure::Length),
        PasteRatio => ("Paste margin", Figure::Share),
        Disallow => ("Forbids", Figure::Count),
        Length => ("Length", Figure::Length),
        Skew => ("Skew", Figure::Length),
        PairGap => ("Pair gap", Figure::Length),
        PairUncoupled => ("Uncoupled", Figure::Length),
        ViaCount => ("Vias", Figure::Count),
        BridgedMask => ("Mask bridges", Figure::Count),
        Assertion => ("Condition", Figure::Count),
    }
}

#[cfg(test)]
mod tests {
    use ecad_rules::NetRange;

    use super::*;

    fn said(constraint: Constraint, [min, usual, max]: [Option<i64>; 3], in_time: bool) -> String {
        let range = NetRange { min, usual, max };
        let asked = Asked {
            constraint,
            range,
            in_time,
        };
        figures(&asked, Unit::Mm)
    }

    #[test]
    fn figures_read_as_a_designer_would_say_them() {
        let track = |range| said(Constraint::TrackWidth, range, false);
        assert_eq!(
            said(Constraint::Clearance, [Some(200_000), None, None], false),
            "0.200 mm"
        );
        assert_eq!(track([Some(200_000), None, None]), "at least 0.200 mm");
        assert_eq!(track([None, Some(250_000), None]), "0.250 mm");
        assert_eq!(track([Some(200_000), None, Some(500_000)]), "0.200 to 0.500 mm");
        assert_eq!(
            track([Some(200_000), Some(250_000), None]),
            "0.250 mm (at least 0.200 mm)"
        );
        assert_eq!(said(Constraint::ViaCount, [None, None, Some(2)], false), "at most 2");
        assert_eq!(
            said(Constraint::Skew, [None, None, Some(5_000_000)], true),
            "at most 5.0 ps"
        );
        assert_eq!(said(Constraint::PasteRatio, [None, Some(-50), None], false), "-5 %");
    }
}

//! What a project asks for and nothing here looks for yet, and what there is nothing to look at of.

use std::sync::Arc;

use ecad_model::{Board, Severity, Zone};
use ecad_rules::{Constraint, Rules};

use super::Kind;
use super::severities::Severities;

/// The kinds that the project asks for and that nobody looks for yet, so that nobody takes silence for an
/// answer. A kind that it ignores, or that nothing in it could break, is not among them.
pub fn left_out(rules: &Rules) -> Vec<Kind> {
    let severities = Severities::new(rules);
    let kinds = Kind::NOT_BUILT.iter().copied();
    kinds
        .filter(|kind| severities.of(*kind) != Severity::Ignore && is_asked_for(*kind, rules))
        .collect()
}

fn is_asked_for(kind: Kind, rules: &Rules) -> bool {
    match kind {
        Kind::TuningProfileTracks => rules
            .settings()
            .tuning_profiles
            .iter()
            .any(|profile| profile.has_widths),
        Kind::PostMachinedLayer => rules.settings().has_machined_holes,
        _ => true,
    }
}

/// The project's own rules with a limit in time, by name. Nobody looks at these yet.
pub fn rules_in_time(rules: &Rules) -> Vec<&str> {
    let severities = Severities::new(rules);
    let is_wanted = |constraint: &Constraint| match constraint {
        Constraint::Skew => severities.of(Kind::Skew) != Severity::Ignore,
        _ => severities.of(Kind::Length) != Severity::Ignore,
    };
    let mut names: Vec<&str> = rules
        .in_time()
        .filter(|(_, constraint)| is_wanted(constraint))
        .map(|(name, _)| name)
        .collect();
    names.dedup();
    names
}

/// How many copper areas have a copper layer with nothing filled on it, so that nothing could be checked against
/// them there.
pub fn empty_areas(board: &Board) -> usize {
    let areas = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    let is_empty = |zone: &&Arc<Zone>| {
        let is_filled = |layer| zone.fills.iter().any(|fill| fill.layer == layer);
        let mut layers = board.copper().filter(|&layer| zone.layers.contains(layer));
        zone.keepout.is_none() && !zone.teardrop && layers.any(|layer| !is_filled(layer))
    };
    areas.filter(is_empty).count()
}

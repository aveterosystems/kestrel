//! What a project asks for and nothing here looks for yet.

use ecad_model::Severity;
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
        Kind::Creepage => rules.has_custom(Constraint::Creepage),
        Kind::TuningProfileTracks => rules
            .settings()
            .tuning_profiles
            .iter()
            .any(|profile| profile.has_widths),
        Kind::PostMachinedLayer => rules.settings().has_machined_holes,
        _ => true,
    }
}

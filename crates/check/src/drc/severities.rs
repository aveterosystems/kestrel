//! How bad each kind of finding is in this project, and what it accepts.

use std::collections::HashMap;

use ecad_model::Severity;
use ecad_rules::Rules;

use super::{Finding, Kind, Scene};

pub(super) struct Severities {
    by_kind: HashMap<Kind, Severity>,
}

impl Severities {
    pub fn new(rules: &Rules) -> Self {
        let settings = rules.settings();
        let of = |kind: Kind| {
            settings
                .severities
                .get(kind.key())
                .copied()
                .unwrap_or(kind.usual_severity())
        };
        Self {
            by_kind: Kind::ALL.iter().map(|&k| (k, of(k))).collect(),
        }
    }

    pub fn of(&self, kind: Kind) -> Severity {
        self.by_kind.get(&kind).copied().unwrap_or(Severity::Error)
    }

    /// Settles how bad a finding is, and whether it counts at all.
    pub fn judge(&self, finding: &mut Finding, scene: &Scene) -> bool {
        // A kind that is switched off stays off whatever a rule says.
        if self.of(finding.kind) == Severity::Ignore {
            return false;
        }
        finding.severity = finding.from_rule.unwrap_or(self.of(finding.kind));
        if finding.severity != Severity::Ignore && is_accepted(finding, scene) {
            finding.severity = Severity::Excluded;
        }
        finding.severity != Severity::Ignore
    }
}

fn is_accepted(finding: &Finding, scene: &Scene) -> bool {
    let accepted = &scene.rules.settings().exclusions;
    if accepted.is_empty() {
        return false;
    }
    let mut items: Vec<_> = finding
        .items
        .iter()
        .filter_map(|&id| scene.item(id))
        .map(|i| i.source())
        .collect();
    items.sort();
    accepted.iter().any(|exclusion| {
        let mut wanted = exclusion.items.clone();
        wanted.sort();
        // An item the file does not have can be nothing that was found.
        *exclusion.kind == *finding.kind.key() && wanted == items && !wanted.contains(&None)
    })
}

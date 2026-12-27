//! How bad each kind of finding is in this project.

use std::collections::HashMap;

use ecad_model::Severity;
use ecad_rules::Rules;

use super::{Finding, Kind};

pub(super) struct Severities {
    by_kind: HashMap<Kind, Severity>,
}

impl Severities {
    pub fn new(rules: &Rules) -> Self {
        let settings = rules.check_settings();
        Self {
            by_kind: Kind::ALL.iter().map(|&k| (k, k.severity_in(settings))).collect(),
        }
    }

    pub fn of(&self, kind: Kind) -> Severity {
        self.by_kind.get(&kind).copied().unwrap_or(Severity::Error)
    }

    /// Settles how bad a finding is, and whether it counts at all.
    pub fn judge(&self, finding: &mut Finding) -> bool {
        // A kind that is switched off stays off whatever a rule says.
        if self.of(finding.kind) == Severity::Ignore {
            return false;
        }
        finding.severity = finding.from_rule.unwrap_or(self.of(finding.kind));
        finding.severity != Severity::Ignore
    }
}

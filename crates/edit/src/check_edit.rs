//! What the project makes of the findings on its board or its schematic: which it accepts, and how bad each kind is.

use std::sync::Arc;

use ecad_model::{CheckSettings, Exclusion, Severity};

/// A change to that.
#[derive(Clone, Debug, PartialEq)]
pub enum CheckEdit {
    Accept(Vec<Exclusion>),
    /// They count again.
    Reopen(Vec<Exclusion>),
    /// Why one is accepted.
    Explain(Exclusion, Arc<str>),
    /// By the kind of finding, in KiCad's words. `None` for the usual one.
    Severity(Arc<str>, Option<Severity>),
}

impl CheckEdit {
    pub(crate) fn name(&self) -> &'static str {
        match self {
            Self::Accept(list) => name_of_accepting(list.len()),
            Self::Reopen(list) if list.len() == 1 => "Reopen violation",
            Self::Reopen(_) => "Reopen violations",
            Self::Explain(..) => "Change reason",
            Self::Severity(..) => "Change check severity",
        }
    }

    pub(crate) fn change(&self, settings: &mut CheckSettings) {
        let all = &mut settings.exclusions;
        match self {
            Self::Accept(new) => {
                for exclusion in new {
                    if !all.iter().any(|e| e.accepts_same(exclusion)) {
                        all.push(exclusion.clone());
                    }
                }
            }
            Self::Reopen(gone) => all.retain(|exclusion| !gone.iter().any(|e| e.accepts_same(exclusion))),
            Self::Explain(of, why) => {
                if let Some(exclusion) = all.iter_mut().find(|exclusion| exclusion.accepts_same(of)) {
                    exclusion.comment = why.clone();
                }
            }
            Self::Severity(kind, Some(severity)) => {
                settings.severities.insert(kind.clone(), *severity);
            }
            Self::Severity(kind, None) => {
                settings.severities.remove(kind);
            }
        }
    }
}

pub(crate) fn name_of_accepting(count: usize) -> &'static str {
    match count {
        1 => "Accept violation",
        _ => "Accept violations",
    }
}

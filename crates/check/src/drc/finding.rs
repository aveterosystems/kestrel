//! One thing that is wrong.

use ecad_model::{LayerId, Nm, Point, Severity};
use ecad_rules::{Answer, Change, ItemId, Reason};

use super::Kind;

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub kind: Kind,
    pub severity: Severity,
    /// What it is about, the most important first. Empty for the board as a whole.
    pub items: Vec<ItemId>,
    pub at: Point,
    pub layer: Option<LayerId>,
    /// What is asked for and what there is: nanometres, or whatever the kind is measured in.
    pub wanted: Option<Limit>,
    pub found: Option<Nm>,
    /// The figures are attoseconds that a signal takes.
    pub in_time: bool,
    /// Who asks for it. [`Rules::explain`](ecad_rules::Rules::explain) puts it into words.
    pub reason: Reason,
    /// More in words, where numbers do not tell it.
    pub note: Option<Box<str>>,
    /// The exclusion that covers it, a place in [`CheckSettings::exclusions`](ecad_model::CheckSettings).
    pub accepted: Option<usize>,
    /// What a custom rule says about how bad it is, which goes before the project's own list.
    pub(super) from_rule: Option<Severity>,
}

/// The limit that is broken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Limit {
    AtLeast(Nm),
    AtMost(Nm),
}

impl Finding {
    pub(super) fn new(kind: Kind, items: impl Into<Vec<ItemId>>, at: Point) -> Self {
        Self {
            kind,
            severity: kind.usual_severity(),
            items: items.into(),
            at,
            layer: None,
            wanted: None,
            found: None,
            in_time: false,
            reason: Reason::Nothing,
            note: None,
            accepted: None,
            from_rule: None,
        }
    }

    /// The same after a change, if its items are still there.
    pub(super) fn now(mut self, change: &Change) -> Option<Self> {
        for id in &mut self.items {
            *id = change.now(*id)?;
        }
        if let Reason::Keepout(id) = &mut self.reason {
            *id = change.now(*id)?;
        }
        Some(self)
    }

    pub(super) fn on(mut self, layer: LayerId) -> Self {
        self.layer = Some(layer);
        self
    }

    pub(super) fn because(mut self, answer: &Answer) -> Self {
        self.reason = answer.reason;
        self.from_rule = answer.severity;
        self.in_time = answer.in_time;
        self
    }

    pub(super) fn measured(mut self, wanted: Limit, found: f64) -> Self {
        self.wanted = Some(wanted);
        self.found = Some(found.round() as Nm);
        self
    }

    pub(super) fn noting(mut self, note: impl Into<Box<str>>) -> Self {
        self.note = Some(note.into());
        self
    }
}

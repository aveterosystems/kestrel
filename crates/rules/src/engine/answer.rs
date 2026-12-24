//! What the rules ask for, and who says so.

use ecad_model::{Nm, Severity};

use super::Rules;

/// What is asked for. `None` means no limit. What the numbers are is said with each
/// [`Constraint`](crate::Constraint).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Answer {
    pub min: Option<Nm>,
    /// What to aim for.
    pub opt: Option<Nm>,
    pub max: Option<Nm>,
    pub reason: Reason,
    /// How bad it is to break it, when a custom rule says so.
    pub severity: Option<Severity>,
    /// For lengths and skews: the numbers are attoseconds.
    pub in_time: bool,
    /// For skews: only between the two halves of a pair.
    pub within_pairs: bool,
}

impl Answer {
    pub(super) fn at_least(min: Nm, reason: Reason) -> Self {
        Self {
            min: Some(min),
            reason,
            ..Self::default()
        }
    }

    /// The least that is asked for, or zero.
    pub fn least(&self) -> Nm {
        self.min.unwrap_or(0)
    }
}

/// Who decided. [`Rules::explain`] puts it into words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Reason {
    /// Nobody asks for anything.
    #[default]
    Nothing,
    /// The limits for the whole board.
    Board,
    /// A net class, as a place in the board's list.
    Class(u32, ClassPart),
    /// One of the project's own rules, counted from the first.
    Rule(u32),
    /// Settings of the thing itself.
    Pad,
    Footprint,
    Zone,
    /// The two are joined on purpose.
    NetTie,
    /// A rule area.
    Keepout(u32),
}

/// Which of the settings of a net class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClassPart {
    Usual,
    Pair,
    MicroVia,
}

impl Reason {
    pub(super) fn is_custom(self) -> bool {
        matches!(self, Self::Rule(_))
    }
}

impl Rules {
    /// The reason in a few words, such as `net class 'HV'`.
    pub fn explain(&self, reason: Reason) -> String {
        match reason {
            Reason::Nothing => "no rule".to_owned(),
            Reason::Board => "board setup".to_owned(),
            Reason::Class(class, part) => {
                let classes = &self.facts.board.classes;
                let name = classes.get(class as usize).map_or("Default", |c| &c.name);
                let part = match part {
                    ClassPart::Usual => "",
                    ClassPart::Pair => " (differential pair)",
                    ClassPart::MicroVia => " (microvia)",
                };
                format!("net class '{name}'{part}")
            }
            Reason::Rule(n) => {
                let name = self.custom.get(n as usize).map_or("", |rule| &rule.name);
                format!("rule '{name}'")
            }
            Reason::Pad => "pad".to_owned(),
            Reason::Footprint => "footprint".to_owned(),
            Reason::Zone => "zone".to_owned(),
            Reason::NetTie => "net tie".to_owned(),
            Reason::Keepout(n) => self.explain_keepout(n),
        }
    }

    fn explain_keepout(&self, n: u32) -> String {
        let Some(area) = self.facts.areas.get(n as usize) else {
            return "rule area".to_owned();
        };
        let name = area.zone.name.as_deref().filter(|n| !n.is_empty());
        let name = name.map(|n| format!(" '{n}'")).unwrap_or_default();
        let footprint = area.footprint.and_then(|f| self.facts.board.footprints.get(f));
        let footprint = footprint.map(|f| format!(" of {}", f.reference())).unwrap_or_default();
        format!("rule area{name}{footprint}")
    }
}

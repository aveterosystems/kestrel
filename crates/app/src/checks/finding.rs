//! One thing that is wrong, in the same shape whichever check found it, and lists of them.

use std::{
    cmp::Reverse,
    collections::{BTreeMap, HashMap},
};

use ecad_check::{
    drc::{self, Limit},
    erc,
};
use ecad_model::{CheckSettings, Exclusion, LayerId, NetId, Nm, Point, Severity};
use ecad_rules::ItemId;

use super::Set;
use crate::{board_setup::SetupPage, settings::Unit};

/// What kind of thing is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    Board(drc::Kind),
    Schematic(erc::Kind),
}

impl Kind {
    /// What is wrong with everything of this kind, in a few words.
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Board(kind) => kind.title(),
            Self::Schematic(kind) => kind.title(),
        }
    }

    /// Its name in KiCad's files.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Board(kind) => kind.key(),
            Self::Schematic(kind) => kind.key(),
        }
    }

    /// How bad it is when the project does not say.
    pub(crate) fn usual_severity(self) -> Severity {
        match self {
            Self::Board(kind) => kind.usual_severity(),
            Self::Schematic(kind) => kind.usual(),
        }
    }

    /// How bad it is in a project.
    pub(crate) fn severity_in(self, checks: &CheckSettings) -> Severity {
        match self {
            Self::Board(kind) => kind.severity_in(checks),
            Self::Schematic(kind) => kind.severity_in(checks),
        }
    }

    /// The checks that find it.
    pub(crate) fn set(self) -> Set {
        match self {
            Self::Board(_) => Set::Board,
            Self::Schematic(_) => Set::Schematic,
        }
    }

    /// It compares a part with its library, and says nothing about the place where the part is.
    pub(super) fn is_about_library(self) -> bool {
        use {drc::Kind as Board, erc::Kind as Sheet};
        matches!(
            self,
            Self::Board(Board::LibraryMissing | Board::LibraryMismatch)
                | Self::Schematic(Sheet::LibSymbolIssues | Sheet::LibSymbolMismatch | Sheet::FootprintLinkIssues)
        )
    }
}

/// Where to look at something that is wrong.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Place {
    Board {
        at: Point,
        layer: Option<LayerId>,
    },
    /// A use of a sheet, by its place in the schematic.
    Sheet {
        sheet: usize,
        at: Point,
    },
}

/// A figure that was measured or asked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Amount {
    Length(Nm),
    Count(i64),
    Degrees(i64),
    /// In millionths.
    Share(i64),
    /// Nothing of the kind asked for within this length, shown as more than it.
    NoneWithin(Nm),
    /// How many times deeper than wide, in hundredths.
    Ratio(i64),
    /// Attoseconds.
    Time(i64),
}

/// Something that is wrong. It holds all that is shown of it, so that it can be read after the design has changed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Finding {
    pub kind: Kind,
    pub severity: Severity,
    /// What the project has it as, if it is accepted.
    pub accepted: Option<Exclusion>,
    /// What it would have, for one of the schematic.
    pub on_sheet: Option<Exclusion>,
    /// What is wrong, in a sentence, with KiCad's marks in the names.
    pub text: String,
    /// The things it is about, in words, with KiCad's marks in their names.
    pub between: Vec<String>,
    /// The same things on the board and on the sheets.
    pub items: Vec<ItemId>,
    pub symbols: Vec<erc::Spot>,
    pub nets: Vec<NetId>,
    pub place: Place,
    pub found: Option<Amount>,
    pub wanted: Option<Wanted>,
    /// Who asks for it, and the page of the board setup that says so. The project's own rules stand in the list beside
    /// the board instead.
    pub rule: Option<(String, Option<SetupPage>)>,
}

/// What was asked for: at least or at most this much.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wanted {
    pub least: bool,
    pub amount: Amount,
}

impl Amount {
    pub(crate) fn number(self) -> f64 {
        let (Self::Length(n)
        | Self::Count(n)
        | Self::Degrees(n)
        | Self::Share(n)
        | Self::NoneWithin(n)
        | Self::Ratio(n)
        | Self::Time(n)) = self;
        n as f64
    }

    /// A length and its limit get as many digits as it takes to tell them apart.
    fn show(self, unit: Unit, digits: usize) -> String {
        match self {
            Self::Length(nm) if unit == Unit::Mil => format!("{:.*} mil", digits - 2, nm as f64 / 25_400.),
            Self::Length(nm) => unit.full(nm as f64, digits),
            Self::Count(n) => n.to_string(),
            Self::Degrees(n) => format!("{n}°"),
            Self::Share(n) => format!("{:.*} %", digits.saturating_sub(2), n as f64 / 1e4),
            // How far was looked needs no more than one decimal, so that it fits beside the figures.
            Self::NoneWithin(nm) => format!("> {}", unit.full(nm as f64, 1)),
            Self::Ratio(n) => crate::board_setup::ratio_in_words(n as f64 / 100.),
            Self::Time(attoseconds) => format!("{:.*} ps", digits, attoseconds as f64 / 1e6),
        }
    }
}

impl Wanted {
    pub(super) fn new(limit: Limit, amount: impl Fn(Nm) -> Amount) -> Self {
        let (least, value) = match limit {
            Limit::AtLeast(value) => (true, value),
            Limit::AtMost(value) => (false, value),
        };
        Self {
            least,
            amount: amount(value),
        }
    }
}

impl Finding {
    /// The value found and the value asked for.
    pub(crate) fn figures(&self, unit: Unit) -> [String; 2] {
        let show = |digits| {
            let found = self.found.map_or(String::new(), |found| found.show(unit, digits));
            (
                found,
                self.wanted.map_or(String::new(), |w| w.amount.show(unit, digits)),
            )
        };
        let differ = self.found != self.wanted.map(|w| w.amount);
        let (found, wanted) = (3..6)
            .map(show)
            .find(|(a, b)| a != b || !differ)
            .unwrap_or_else(|| show(6));
        let sign = self.wanted.map_or("", |w| if w.least { "≥ " } else { "≤ " });
        [found, format!("{sign}{wanted}")]
    }

    /// The same as they stand beside the gap. `None` when one of them is missing.
    pub(crate) fn figures_in_words(&self, unit: Unit) -> Option<[String; 2]> {
        let wanted = self.wanted.filter(|_| self.found.is_some())?;
        let [found, asked] = self.figures(unit);
        let asked = asked.trim_start_matches(['≥', '≤', ' ']);
        let what = if wanted.least { "required" } else { "allowed" };
        Some([format!("{found} now"), format!("{asked} {what}")])
    }

    /// The things it is about in one line. Long lists are cut short, as a net can have hundreds of pads.
    pub(crate) fn between_words(&self) -> String {
        const MOST: usize = 4;
        match self.between.len() {
            0..=MOST => self.between.join(" and "),
            n => format!("{} and {} more", self.between[..MOST].join(", "), n - MOST),
        }
    }

    /// What it says beyond the title of its kind, if anything.
    pub(crate) fn own_text(&self) -> Option<&str> {
        let own = self.text.strip_prefix(self.kind.title()).unwrap_or(&self.text);
        let own = own.trim_start_matches([':', ' ']);
        (!own.is_empty()).then_some(own)
    }

    pub(crate) fn is_accepted(&self) -> bool {
        self.severity == Severity::Excluded
    }
}

/// All findings of one kind.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct KindFound {
    pub kind: Kind,
    /// That of the worst.
    pub severity: Severity,
    pub open: usize,
}

/// What one set of checks found: the worst kinds first, and all of a kind together.
#[derive(Debug, Default)]
pub(crate) struct Findings {
    pub all: Vec<Finding>,
    pub errors: usize,
    pub warnings: usize,
    pub accepted: usize,
    /// The kinds with anything that is not accepted.
    pub kinds: Vec<KindFound>,
    by_net: HashMap<NetId, usize>,
}

impl Findings {
    pub(crate) fn new(mut all: Vec<Finding>) -> Self {
        let mut worst: BTreeMap<Kind, Severity> = BTreeMap::new();
        for finding in &all {
            let worst = worst.entry(finding.kind).or_insert(finding.severity);
            *worst = finding.severity.max(*worst);
        }
        let place = |f: &Finding| (Reverse(worst[&f.kind]), f.kind, Reverse(f.severity));
        all.sort_by_key(place);
        let mut out = Self::default();
        for finding in &all {
            match finding.severity {
                Severity::Error => out.errors += 1,
                Severity::Warning => out.warnings += 1,
                Severity::Excluded | Severity::Ignore => out.accepted += 1,
            }
            if finding.is_accepted() {
                continue;
            }
            match out.kinds.last_mut().filter(|last| last.kind == finding.kind) {
                Some(last) => last.open += 1,
                None => out.kinds.push(KindFound {
                    kind: finding.kind,
                    severity: worst[&finding.kind],
                    open: 1,
                }),
            }
            for &net in &finding.nets {
                *out.by_net.entry(net).or_default() += 1;
            }
        }
        out.all = all;
        out
    }

    /// How many that are not accepted are on a net.
    pub(crate) fn on_net(&self, net: NetId) -> usize {
        self.by_net.get(&net).copied().unwrap_or(0)
    }

    pub(crate) fn open(&self) -> usize {
        self.errors + self.warnings
    }
}

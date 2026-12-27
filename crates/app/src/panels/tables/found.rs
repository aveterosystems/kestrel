//! The two tables of what the checks found: which rows they have, and what each says.
//!
//! Findings of one kind stand under a heading of their own, which folds, so that thousands of one kind do not bury a
//! few of another.

use std::collections::{BTreeMap, BTreeSet};

use ecad_model::Severity;
use ecad_text::plain;

use crate::{
    checks::finding::{Finding, Findings, Kind, Place},
    layout::TableTab,
    panels::tables::{
        cells::{Cell, with_marks},
        columns::{Column, Table, col, num},
    },
};

/// Kinds with more findings than this start folded.
const MANY: usize = 12;

/// Which of the findings are listed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Show {
    /// All but those that are accepted.
    #[default]
    All,
    Errors,
    Warnings,
    Kind(Kind),
    Accepted,
}

impl Show {
    pub(crate) fn lets_through(self, finding: &Finding) -> bool {
        match self {
            Self::Accepted => finding.is_accepted(),
            Self::All => !finding.is_accepted(),
            Self::Errors => finding.severity == Severity::Error,
            Self::Warnings => finding.severity == Severity::Warning,
            Self::Kind(kind) => finding.kind == kind && !finding.is_accepted(),
        }
    }
}

/// The findings behind a table.
#[derive(Clone, Copy)]
pub(crate) struct Found<'a> {
    pub findings: &'a Findings,
    pub show: Show,
    /// With a heading over each kind.
    pub by_kind: bool,
}

/// Set in the row of a heading. What is left is the first finding under it.
const HEADING: u32 = 1 << 31;

pub(crate) fn is_heading(row: u32) -> bool {
    row & HEADING != 0
}

/// The finding a row is, or the first one under a heading.
pub(crate) fn finding_of(row: u32) -> usize {
    (row & !HEADING) as usize
}

pub(super) const OF_BOARD: &[Column] = &[
    col("Finding", 27.),
    col("Between", 0.),
    col("Where", 11.),
    num("Actual", 10.),
    num("Needs", 11.),
    col("Set by", 14.),
];

pub(super) const OF_SCHEMATIC: &[Column] = &[col("Finding", 0.), col("Between", 32.), col("Sheet", 16.)];

impl Table<'_> {
    pub(super) fn finding_cell(&self, row: usize, column: usize) -> Option<Cell> {
        let found = self.found?;
        let finding = found.findings.all.get(row)?;
        let words = |text: String| Cell {
            text,
            ..Default::default()
        };
        let [actual, needs] = finding.figures(self.unit);
        Some(match &*self.columns().get(column)?.title {
            "Finding" => Cell {
                number: Some(-f64::from(finding.severity as u8)),
                mark: Some(finding.severity),
                ..with_marks(finding.text.clone())
            },
            "Between" if self.leaves_out(0) => self.under_heading(finding),
            "Between" => with_marks(finding.between_words()),
            "Actual" => Cell {
                number: Some(finding.found.map_or(-1., |found| found.number())),
                ..words(actual)
            },
            "Needs" => Cell {
                number: Some(finding.wanted.map_or(-1., |wanted| wanted.amount.number())),
                ..words(needs)
            },
            "Set by" => words(finding.rule.as_ref().map_or(String::new(), |rule| rule.0.clone())),
            _ => match finding.place {
                Place::Sheet { sheet, .. } => words(self.design.sheet_name(sheet).to_owned()),
                Place::Board { layer: Some(layer), .. } => Cell {
                    text: self.design.layer_name(layer).to_owned(),
                    swatches: vec![layer],
                    ..Default::default()
                },
                Place::Board { layer: None, .. } => Cell::default(),
            },
        })
    }

    /// What a row says first when its kind is named above it: what it is about, and then only what is its own, or why
    /// it is accepted.
    fn under_heading(&self, finding: &Finding) -> Cell {
        let why = finding.accepted.as_ref().map_or("", |exclusion| &*exclusion.comment);
        let own = match why {
            "" => finding.own_text().unwrap_or_default(),
            why => why,
        };
        let (text, aside) = match finding.between.is_empty() {
            true if own.is_empty() => (finding.text.clone(), ""),
            true => (own.to_owned(), ""),
            false => (finding.between_words(), own),
        };
        Cell {
            mark: Some(finding.severity),
            aside: plain(aside),
            ..with_marks(text)
        }
    }

    /// Whether a column is not shown, as the heading over the rows says the same. It still counts for sorting,
    /// filtering and saving. What is wrong in a schematic is a sentence of its own in every row, so that stays.
    pub(super) fn leaves_out(&self, column: usize) -> bool {
        column == 0 && self.tab == TableTab::Drc && self.found.as_ref().is_some_and(Found::names_kind)
    }

    pub(super) fn lets_through(&self, row: u32) -> bool {
        let finding = |found: Found| Some(found.show.lets_through(found.findings.all.get(row as usize)?));
        self.found.and_then(finding).unwrap_or(true)
    }

    /// What a filter looks through besides the columns.
    pub(super) fn kind_title(&self, row: u32) -> &'static str {
        let finding = self.found.and_then(|found| found.findings.all.get(row as usize));
        finding.map_or("", |finding| finding.kind.title())
    }

    /// Whether its rows stand under headings. The table of nets knows the findings too, but does not list them.
    pub(super) fn is_grouped(&self) -> bool {
        matches!(self.tab, TableTab::Drc | TableTab::Erc) && self.found.as_ref().is_some_and(Found::is_grouped)
    }

    /// Puts the rows of each kind together under a heading. The worst kinds go first, and within one the rows keep
    /// their order.
    pub(super) fn with_headings(&self, mut rows: Vec<u32>) -> Vec<u32> {
        let Some(found) = self.found.filter(Found::is_grouped) else {
            return rows;
        };
        let kinds = found.findings.kinds.iter().enumerate();
        let place: BTreeMap<Kind, usize> = kinds.map(|(place, k)| (k.kind, place)).collect();
        let kind = |row: &u32| found.findings.all[*row as usize].kind;
        rows.sort_by_key(|row| (place.get(&kind(row)).copied().unwrap_or(usize::MAX), kind(row)));
        let mut out = Vec::with_capacity(rows.len() + place.len());
        let mut last = None;
        for row in rows {
            let kind = kind(&row);
            if last.replace(kind) != Some(kind) {
                out.push(row | HEADING);
            }
            out.push(row);
        }
        out
    }
}

impl Found<'_> {
    /// One kind alone needs no heading.
    fn is_grouped(&self) -> bool {
        self.by_kind && !matches!(self.show, Show::Kind(_))
    }

    /// The kind of each row stands over it: in a heading, or in the choice of what is listed.
    fn names_kind(&self) -> bool {
        self.by_kind || matches!(self.show, Show::Kind(_))
    }
}

/// The rows of a list that is not folded, without those under headings that are.
#[derive(Default)]
pub(crate) struct Folding {
    /// Kinds the user folded or opened, against how they start.
    turned: BTreeSet<Kind>,
    /// How many rows each kind has in the list as it is now.
    counts: BTreeMap<Kind, usize>,
}

impl Folding {
    pub(crate) fn turn(&mut self, kind: Kind) {
        if !self.turned.remove(&kind) {
            self.turned.insert(kind);
        }
    }

    pub(crate) fn count(&self, kind: Kind) -> usize {
        self.counts.get(&kind).copied().unwrap_or(0)
    }

    /// With a filter all are open, as what is looked for has to be seen.
    pub(crate) fn is_open(&self, kind: Kind, is_filtered: bool) -> bool {
        is_filtered || (self.count(kind) <= MANY) != self.turned.contains(&kind)
    }

    pub(crate) fn seen(&mut self, all: &[u32], findings: &Findings, is_filtered: bool) -> Vec<u32> {
        let kind = |row: u32| findings.all.get(finding_of(row)).map(|f| f.kind);
        self.counts.clear();
        for row in all.iter().filter(|row| !is_heading(**row)) {
            if let Some(kind) = kind(*row) {
                *self.counts.entry(kind).or_default() += 1;
            }
        }
        let has_headings = all.first().is_some_and(|row| is_heading(*row));
        let shows = |row: &u32| {
            !has_headings || is_heading(*row) || kind(*row).is_some_and(|kind| self.is_open(kind, is_filtered))
        };
        all.iter().copied().filter(shows).collect()
    }
}

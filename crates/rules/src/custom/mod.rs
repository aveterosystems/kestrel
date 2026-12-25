//! The project's own rules, from its `.kicad_dru` file.
//!
//! - `brackets`: from text to nested lists with line numbers
//! - `variables`: `${NAME}` in the text of the file
//! - `rule`: from a list to a [`CustomRule`]
//!
//! As in KiCad, one mistake in the file sets all of its rules aside, since a rule that is missing
//! can make another one count that was not meant to.
//!
//! Ported from KiCad's `pcbnew/drc/drc_rule_parser.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

mod brackets;
mod rule;
#[cfg(test)]
mod tests;
mod variables;

use std::sync::Arc;

use ecad_model::{LayerSet, Nm, PadJoin, Severity};

use crate::Constraint;
use crate::expression::Expression;
use crate::facts::Facts;

/// Something wrong in the project's rule file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    /// Counted from 1.
    pub line: usize,
    pub text: String,
}

impl Problem {
    fn new(line: usize, text: impl Into<String>) -> Self {
        let text = text.into();
        Self { line, text }
    }
}

#[derive(Debug)]
pub(crate) struct CustomRule {
    pub name: Arc<str>,
    pub condition: Option<Expression>,
    /// `None` is all of them.
    pub layers: Option<LayerSet>,
    pub severity: Option<Severity>,
    pub demands: Vec<Demand>,
}

/// One constraint of a rule.
#[derive(Debug)]
pub(crate) struct Demand {
    pub constraint: Constraint,
    pub min: Option<Nm>,
    pub opt: Option<Nm>,
    pub max: Option<Nm>,
    /// For lengths and skews: the numbers are attoseconds.
    pub in_time: bool,
    /// For skews: only between the two halves of a pair.
    pub within_pairs: bool,
    pub forbids: Kinds,
    pub join: PadJoin,
    /// What an assertion says must hold.
    pub test: Option<Expression>,
}

/// Kinds of items that a rule may forbid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Kinds(pub u16);

impl Kinds {
    pub const TRACKS: Self = Self(1);
    pub const THROUGH_VIAS: Self = Self(1 << 1);
    pub const BLIND_VIAS: Self = Self(1 << 2);
    pub const BURIED_VIAS: Self = Self(1 << 3);
    pub const MICRO_VIAS: Self = Self(1 << 4);
    pub const VIAS: Self = Self(0b11110);
    pub const PADS: Self = Self(1 << 5);
    pub const ZONES: Self = Self(1 << 6);
    pub const TEXTS: Self = Self(1 << 7);
    pub const GRAPHICS: Self = Self(1 << 8);
    pub const HOLES: Self = Self(1 << 9);
    pub const FOOTPRINTS: Self = Self(1 << 10);

    pub fn has(self, any_of: Self) -> bool {
        self.0 & any_of.0 != 0
    }

    pub fn and(self, others: Self) -> Self {
        Self(self.0 | others.0)
    }
}

/// The names of the project's own rules in file order, without working out what they ask for. Nothing
/// when the file cannot be read.
pub fn rule_names(source: &str) -> Vec<String> {
    let Ok(lists) = brackets::read(source) else {
        return vec![];
    };
    let name = |list: &brackets::Item| list.rest().first()?.word().map(str::to_owned);
    lists
        .iter()
        .filter(|l| l.head() == Some("rule"))
        .filter_map(name)
        .collect()
}

/// The rules in file order, or what is wrong with them.
pub(crate) fn read(source: &str, facts: &Facts) -> Result<Vec<CustomRule>, Vec<Problem>> {
    let source = variables::expand(source, &facts.board, &facts.settings);
    let lists = brackets::read(&source).map_err(|problem| vec![problem])?;
    let mut problems = Vec::new();
    let mut rules = Vec::new();
    let is_versioned = lists.first().is_some_and(|l| l.head() == Some("version"));
    if !is_versioned && let Some(first) = lists.first() {
        problems.push(Problem::new(first.line, "the file has to start with (version 1)"));
    }
    for list in &lists {
        match list.head() {
            Some("version") => {}
            Some("rule") => rules.push(rule::read(list, facts, &mut problems)),
            _ => problems.push(Problem::new(list.line, "only \"version\" and \"rule\" can be here")),
        }
    }
    if problems.is_empty() { Ok(rules) } else { Err(problems) }
}

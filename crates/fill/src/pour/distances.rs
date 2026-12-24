//! How far an area stays from what is beside it: the one place where the fill asks the design rules.
//!
//! Which rules count for what is ported from `evalRulesForItems` and its callers in KiCad's
//! `pcbnew/zone_filler.cpp`.
//! Copyright (C) 2014-2017 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::{Footprint, Nm, Pad};
use ecad_rules::{Constraint, Item, Rules};

use super::Site;

/// Everything that a gap of an area is asked from.
const GAPS: [Constraint; 5] = [
    Constraint::Clearance,
    Constraint::HoleClearance,
    Constraint::EdgeClearance,
    Constraint::PhysicalClearance,
    Constraint::PhysicalHoleClearance,
];

/// The most that any area of the board stays away from anything.
pub(crate) fn largest(rules: &Rules) -> Nm {
    GAPS.map(|gap| rules.largest(gap)).into_iter().max().unwrap_or(0)
}

/// Whether the project has rules of its own that can make a difference here.
pub(crate) fn go_by_place(rules: &Rules) -> bool {
    let spokes = [Constraint::SpokeGap, Constraint::SpokeWidth];
    GAPS.iter().chain(&spokes).any(|asked| rules.has_custom(*asked))
}

/// `None` is no demand at all, so that the two may even overlap.
impl Site<'_> {
    /// A rule can hold for whatever reaches into a named area. KiCad asks while an area is unfilled and reaches
    /// nowhere, but its checks ask with the copper there. So the greater of both is right for either.
    fn gap(&self, constraint: Constraint, item: Item) -> Option<Nm> {
        let rules = self.scene.rules;
        let ask = |area| rules.ask(constraint, area, Some(item), Some(self.layer)).min;
        let when_full = self.area.item_when_full().filter(|_| rules.has_custom(constraint));
        ask(self.area.item()).max(when_full.and_then(ask))
    }

    /// Whatever the nets are.
    pub(super) fn gap_to_any(&self, item: Item) -> Option<Nm> {
        self.gap(Constraint::PhysicalClearance, item)
    }

    pub(super) fn gap_to_other_net(&self, item: Item) -> Option<Nm> {
        self.gap_to_any(item).max(self.gap(Constraint::Clearance, item))
    }

    pub(super) fn gap_to_edge(&self, item: Item) -> Option<Nm> {
        self.gap_to_any(item).max(self.gap(Constraint::EdgeClearance, item))
    }

    /// From a hole, whatever net it is on.
    pub(super) fn gap_to_any_hole(&self, item: Item) -> Option<Nm> {
        self.gap(Constraint::PhysicalHoleClearance, item)
    }

    pub(super) fn gap_to_hole_of_other_net(&self, item: Item) -> Option<Nm> {
        self.gap_to_any_hole(item)
            .max(self.gap(Constraint::HoleClearance, item))
    }

    /// From a pad of the area's own net to the copper round it, where only spokes join them.
    pub(super) fn spoke_gap(&self, pad: Item) -> Nm {
        self.gap(Constraint::SpokeGap, pad).unwrap_or(0)
    }

    /// Never more than the pad is wide.
    pub(super) fn spoke_width(&self, footprint: &Footprint, pad: &Pad) -> Nm {
        let (rules, item) = (self.scene.rules, Item::Pad(footprint, pad));
        let answer = rules.ask(Constraint::SpokeWidth, item, Some(self.area.item()), Some(self.layer));
        let width = answer.opt.or(answer.min).unwrap_or(0).max(answer.least());
        width.min(answer.max.unwrap_or(Nm::MAX)).min(pad.size.0).min(pad.size.1)
    }
}

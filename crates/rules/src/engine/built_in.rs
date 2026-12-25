//! What the board setup and the net classes ask for, where no custom rule does.
//!
//! Ported from `DRC_ENGINE::loadImplicitRules` in KiCad's `pcbnew/drc/drc_engine.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{LayerKind, Nm, ViaKind, Zone};

use super::{Answer, ClassPart, Reason};
use crate::expression::Question;
use crate::facts::{BoardLimits, ClassFacts, Facts, Given};
use crate::{Constraint, Item};

/// Whether rules of this kind can say anything about the two items.
pub(super) fn is_about(question: &Question) -> bool {
    let has_copper = |item: Item| item.has_copper(&question.facts.board);
    match question.constraint {
        Constraint::Clearance => has_copper(question.a) && question.b.is_none_or(has_copper),
        Constraint::HoleToHole => has_drilled_hole(question.a) || question.b.is_some_and(has_drilled_hole),
        _ => true,
    }
}

/// Lasers make the holes of microvias, and slots are milled.
fn has_drilled_hole(item: Item) -> bool {
    match item.whole() {
        Item::Via(v) => v.kind != ViaKind::Micro,
        Item::Pad(_, p) => p.drill.is_some_and(|(w, h)| w == h),
        _ => false,
    }
}

/// Fills in what no custom rule has said.
pub(super) fn fill(question: &Question, answer: &mut Answer) {
    let own = ask(question);
    answer.min = answer.min.or(own.min);
    answer.opt = answer.opt.or(own.opt);
    if answer.reason == Reason::Nothing {
        answer.reason = own.reason;
    }
}

fn ask(question: &Question) -> Answer {
    let limits = &question.facts.limits;
    let board = |min: Nm| Answer::at_least(min, Reason::Board);
    let silk = |min: Nm| match is_silk(question) {
        true => board(min),
        false => Answer::default(),
    };
    match question.constraint {
        Constraint::Clearance => clearance(question),
        Constraint::HoleClearance => board(limits.hole_clearance),
        Constraint::EdgeClearance => board(limits.edge_clearance),
        Constraint::HoleToHole => board(limits.hole_to_hole),
        Constraint::AnnularWidth => board(limits.annular_ring),
        Constraint::ConnectionWidth => board(limits.connection_width),
        Constraint::MinimumSpokes => board(limits.spokes),
        Constraint::CourtyardClearance => board(0),
        Constraint::SilkClearance => silk(limits.silk_clearance),
        Constraint::TextHeight => silk(limits.text_height),
        Constraint::TextThickness => silk(limits.text_thickness),
        Constraint::MaskExpansion => aim(question.facts.board.limits.mask_margin),
        Constraint::PasteMargin => aim(question.facts.board.limits.paste_margin),
        Constraint::PasteRatio => aim(thousandths(question.facts.board.limits.paste_ratio)),
        Constraint::TrackWidth | Constraint::PairGap => of_route(question, limits),
        Constraint::ViaDiameter | Constraint::HoleSize => of_via(question, limits),
        _ => Answer::default(),
    }
}

pub(super) fn thousandths(ratio: f64) -> Nm {
    (ratio * 1000.0).round() as Nm
}

fn aim(opt: Nm) -> Answer {
    Answer {
        opt: Some(opt),
        reason: Reason::Board,
        ..Answer::default()
    }
}

fn is_silk(question: &Question) -> bool {
    let layers = &question.facts.board.layers;
    let is_silk = |l: ecad_model::LayerId| layers.get(l.0 as usize).is_some_and(|l| l.kind == LayerKind::Silk);
    question.layer.is_none_or(is_silk)
}

fn class<'a>(question: &Question<'a>, item: Item) -> Option<&'a ClassFacts> {
    let facts = question.facts;
    Some(facts.class(facts.class_of(item.net(&facts.board)?)))
}

/// The larger of what the classes of the two nets ask for, or the gap of a pair between its halves.
fn clearance(question: &Question) -> Answer {
    let facts = question.facts;
    let (a, b) = (class(question, question.a), question.b.and_then(|b| class(question, b)));
    let larger = [a, b]
        .into_iter()
        .flatten()
        .map(|c| c.clearance)
        .max_by_key(|given| given.value);
    let Some(given) = larger else {
        return Answer::default();
    };
    if let (Some(a), Some(b)) = (a, question.b)
        && a.pair_gap.value < a.clearance.value
        && let Some(pair) = question.a.net(&facts.board).and_then(|net| facts.pair(net))
        && b.net(&facts.board) == Some(pair.other)
    {
        return Answer::at_least(a.pair_gap.value, Reason::Class(a.pair_gap.by, ClassPart::Pair));
    }
    Answer::at_least(given.value, Reason::Class(given.by, ClassPart::Usual))
}

fn with_class(min: Nm, given: Given, part: ClassPart) -> Answer {
    Answer {
        min: Some(min),
        opt: Some(given.value),
        reason: Reason::Class(given.by, part),
        ..Answer::default()
    }
}

fn of_route(question: &Question, limits: &BoardLimits) -> Answer {
    let facts = question.facts;
    let class = class(question, question.a);
    let is_pair = || {
        question
            .a
            .net(&facts.board)
            .is_some_and(|net| facts.pair(net).is_some())
    };
    match (question.constraint, class) {
        (Constraint::PairGap, Some(class)) => with_class(limits.clearance, class.pair_gap, ClassPart::Pair),
        (Constraint::PairGap, None) => Answer::at_least(limits.clearance, Reason::Board),
        (_, None) => Answer::at_least(limits.track_width, Reason::Board),
        (_, Some(class)) if is_pair() => with_class(limits.track_width, class.pair_width, ClassPart::Pair),
        (_, Some(class)) => with_class(limits.track_width, class.track_width, ClassPart::Usual),
    }
}

/// Of the ring or the hole of a via, and of holes in pads.
fn of_via(question: &Question, limits: &BoardLimits) -> Answer {
    let is_ring = question.constraint == Constraint::ViaDiameter;
    let min = if is_ring { limits.via_size } else { limits.hole };
    let (Item::Via(via), Some(class)) = (question.a.whole(), class(question, question.a)) else {
        return Answer::at_least(min, Reason::Board);
    };
    match (is_ring, via.kind == ViaKind::Micro) {
        (true, false) => with_class(min, class.via_size, ClassPart::Usual),
        (false, false) => with_class(min, class.via_drill, ClassPart::Usual),
        // KiCad asks for no less than what the class has.
        (true, true) => with_class(class.micro_via_size.value, class.micro_via_size, ClassPart::MicroVia),
        (false, true) => with_class(limits.micro_via_drill, class.micro_via_drill, ClassPart::MicroVia),
    }
}

/// The most that is asked for anywhere on the board.
pub(super) fn largest(facts: &Facts, constraint: Constraint) -> Nm {
    let limits = &facts.limits;
    let own = |f: &ecad_model::Footprint| f.pads.iter().filter_map(|p| p.clearance).chain(f.clearance).max();
    let of_footprints = || facts.board.footprints.iter().filter_map(|f| own(f)).max().unwrap_or(0);
    let of_zones = |size: fn(&Zone) -> Nm| {
        let in_footprints = facts.board.footprints.iter().flat_map(|f| &f.zones);
        let zones = facts.board.zones.iter().chain(in_footprints);
        zones.map(|z| size(z)).max().unwrap_or(0)
    };
    match constraint {
        Constraint::Clearance => {
            let classes = facts.classes().iter().map(|c| c.clearance.value).max().unwrap_or(0);
            classes
                .max(of_zones(|z| z.clearance))
                .max(of_footprints())
                .max(limits.clearance)
        }
        Constraint::HoleClearance => limits.hole_clearance.max(of_footprints()),
        Constraint::EdgeClearance => limits.edge_clearance,
        Constraint::HoleToHole => limits.hole_to_hole,
        Constraint::SilkClearance => limits.silk_clearance,
        Constraint::ConnectionWidth => limits.connection_width,
        Constraint::SpokeGap => {
            let pads = facts.board.footprints.iter().flat_map(|f| &f.pads);
            let of_pads = pads.filter_map(|p| p.joining.gap).max().unwrap_or(0);
            of_pads.max(of_zones(|z| z.spoke_gap))
        }
        _ => 0,
    }
}

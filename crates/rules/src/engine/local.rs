//! What single pads, footprints and zones ask for themselves.

use ecad_model::Nm;

use super::built_in::thousandths;
use super::{Answer, Reason};
use crate::expression::Question;
use crate::{Constraint, Item};

/// What goes before every rule: net ties, and the settings of a pad or its footprint.
pub(super) fn override_for(question: &Question) -> Option<Answer> {
    let facts = question.facts;
    let limits = &facts.limits;
    match question.constraint {
        Constraint::Clearance if is_net_tie(question) => Some(Answer::at_least(0, Reason::NetTie)),
        Constraint::Clearance => own_clearance(question, limits.clearance),
        Constraint::HoleClearance => own_clearance(question, limits.hole_clearance),
        Constraint::SpokeGap => {
            let gap = pad_of(question)?.joining.gap?;
            Some(Answer::at_least(gap, Reason::Pad))
        }
        Constraint::SpokeWidth => {
            let width = pad_of(question)?.joining.spoke_width?;
            let thinnest = zone_of(question).map_or(0, |z| z.min_width);
            Some(Answer::at_least(width.max(thinnest), Reason::Pad))
        }
        Constraint::MaskExpansion => aim(pad_of(question)?.mask_margin?),
        Constraint::PasteMargin => aim(pad_of(question)?.paste_margin?),
        Constraint::PasteRatio => aim(thousandths(pad_of(question)?.paste_ratio?)),
        _ => None,
    }
}

fn aim(opt: Nm) -> Option<Answer> {
    Some(Answer {
        opt: Some(opt),
        reason: Reason::Pad,
        ..Answer::default()
    })
}

fn items<'a>(question: &Question<'a>) -> impl Iterator<Item = Item<'a>> {
    [Some(question.a), question.b].into_iter().flatten()
}

fn pad_of<'a>(question: &Question<'a>) -> Option<&'a ecad_model::Pad> {
    items(question).find_map(|item| match item {
        Item::Pad(_, p) => Some(p),
        _ => None,
    })
}

fn zone_of<'a>(question: &Question<'a>) -> Option<&'a ecad_model::Zone> {
    items(question).find_map(|item| match item {
        Item::Zone(z, _) => Some(z),
        _ => None,
    })
}

/// Whether one of the two is copper of a net tie that is there to join the net of the other.
fn is_net_tie(question: &Question) -> bool {
    let Some(b) = question.b else { return false };
    let (a, board) = (question.a, &question.facts.board);
    let (net_a, net_b) = (a.net(board), b.net(board));
    let same_footprint = match (a.footprint(), b.footprint()) {
        (Some(f), Some(g)) => std::ptr::eq(f, g),
        _ => false,
    };
    let ties = |f: Option<&ecad_model::Footprint>| f.is_some_and(|f| !f.net_ties.is_empty());
    if !(ties(a.footprint()) || ties(b.footprint())) || (net_a.is_some() == net_b.is_some() && !same_footprint) {
        return false;
    }
    let tied = |item: Item, net: Option<_>| net.is_some_and(|net| question.facts.is_tied(item, net));
    a.has_copper(board) && b.has_copper(board) && (tied(a, net_b) || tied(b, net_a))
}

/// The larger of what the two pads ask for, but no less than the board does. Less than nothing, as old boards have it,
/// counts for KiCad only when the pad is the first of the two. Then the board's least does, and otherwise the class.
fn own_clearance(question: &Question, least: Nm) -> Option<Answer> {
    let own = |item: Item| match item.whole() {
        Item::Pad(f, p) => match (p.clearance, f.clearance) {
            (Some(own), _) => Some((own, Reason::Pad)),
            (None, own) => Some((own?, Reason::Footprint)),
        },
        _ => None,
    };
    let has_copper = |item: Option<Item>| item.is_none_or(|item| item.has_copper(&question.facts.board));
    let a = own(question.a).filter(|_| has_copper(question.b));
    let b = question.b.and_then(own).filter(|_| has_copper(Some(question.a)));
    let (own, reason) = match (a, b) {
        (Some(a), Some(b)) if b.0 > a.0 => b,
        (a, b) => a.or(b)?,
    };
    match own {
        ..=0 => None,
        own if own < least => Some(Answer::at_least(least, Reason::Board)),
        own => Some(Answer::at_least(own, reason)),
    }
}

/// What is asked of a pad may be asked of its whole footprint instead.
pub(super) fn of_footprint<'a>(question: &Question<'a>) -> Option<Question<'a>> {
    use Constraint::*;
    let is_inherited = matches!(
        question.constraint,
        ZoneConnection | SpokeGap | SpokeWidth | MaskExpansion | PasteMargin | PasteRatio
    );
    if !is_inherited {
        return None;
    }
    let footprint = |item: Item<'a>| match item {
        Item::Pad(f, _) => Some(Item::Footprint(f)),
        _ => None,
    };
    if let Some(a) = footprint(question.a) {
        return Some(Question { a, ..*question });
    }
    let b = Some(footprint(question.b?)?);
    Some(Question { b, ..*question })
}

/// What zones and pads ask for on top of their net class, and the least the board allows.
pub(super) fn raise(mut answer: Answer, question: &Question) -> Answer {
    let limits = &question.facts.limits;
    match question.constraint {
        Constraint::Clearance => {
            let has_copper = items(question).all(|i| i.has_copper(&question.facts.board));
            for item in items(question) {
                let (own, reason) = match item.whole() {
                    Item::Zone(z, _) if z.keepout.is_none() => (z.clearance, Reason::Zone),
                    Item::Pad(_, p) => (p.clearance.unwrap_or(0), Reason::Pad),
                    _ => continue,
                };
                if own > answer.least() {
                    (answer.min, answer.reason) = (Some(own), reason);
                }
            }
            if has_copper && answer.least() < limits.clearance {
                (answer.min, answer.reason) = (Some(limits.clearance), Reason::Board);
            }
            answer
        }
        Constraint::SpokeGap => zone_of(question).map_or(answer, |z| Answer::at_least(z.spoke_gap, Reason::Zone)),
        Constraint::SpokeWidth => zone_of(question).map_or(answer, |z| Answer::at_least(z.spoke_width, Reason::Zone)),
        _ => answer,
    }
}

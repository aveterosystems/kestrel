//! What the project's rules say of where parts are, asked as the design rule check does.

use ecad_model::*;
use ecad_rules::shape::{Outline, Part};
use ecad_rules::{BoardEdge, Constraint, Item, Rules};

use crate::scene::{SIDES, without_courtyard};

/// Boxes that only touch don't overlap.
const TOUCHING: Nm = 1_000;

/// How many of the parts that `is_asked` overlap another, are where the rules forbid them, or are off the board whole.
pub(crate) fn overlaps(rules: &Rules, is_asked: impl Fn(u32) -> bool) -> usize {
    clashes(rules, is_asked).len()
}

/// Those parts one by one, each with the part it overlaps. Without one it is off the board or where the rules forbid it.
pub fn clashes(rules: &Rules, is_asked: impl Fn(u32) -> bool) -> Vec<(u32, Option<u32>)> {
    let board = rules.board();
    let copper = [board.copper().next(), board.copper().last()];
    let edge = BoardEdge::new(board);
    let parts = || (0..).zip(board.footprints.iter().map(|f| &**f));
    let mut found = Vec::new();
    for (n, f) in parts().filter(|(n, _)| is_asked(*n)) {
        let whole = whole(rules, f);
        let is_beside = !whole.is_empty() && !edge.has(&whole);
        if is_beside || rules.forbidden(Item::Footprint(f)).is_some() {
            found.push((n, None));
        }
    }
    for (side, layer) in SIDES.into_iter().zip(copper) {
        let own: Vec<(u32, &Footprint, Outline)> = parts()
            .filter_map(|(n, f)| Some((n, f, taken(rules, n, side)?)))
            .collect();
        for (at, (a, one, outline)) in own.iter().enumerate() {
            for (b, other, near) in &own[at + 1..] {
                if !(is_asked(*a) || is_asked(*b)) {
                    continue;
                }
                let asked = rules.ask(
                    Constraint::CourtyardClearance,
                    Item::Footprint(one),
                    Some(Item::Footprint(other)),
                    layer,
                );
                let least = asked.least();
                if least >= 0 && outline.nearest(near, least.max(1) as f64).is_some() {
                    found.push((*a, Some(*b)));
                }
            }
        }
    }
    found
}

/// The courtyard of a part on a side. One that is mounted there without any takes the box round it, as in the search.
fn taken(rules: &Rules, part: u32, side: Side) -> Option<Outline> {
    let f = &rules.board().footprints[part as usize];
    let courtyards = rules.courtyards(f);
    if let Some(drawn) = courtyards.on(side) {
        return Some(drawn.clone());
    }
    let around = (f.side == side && courtyards.is_empty()).then(|| without_courtyard(rules, part))?;
    let Rect { min, max } = around.grown(-TOUCHING);
    let corners = vec![min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)];
    (!around.is_empty()).then(|| Outline::new(vec![Part::area(vec![corners], 0.0)]))
}

/// Everything a part has a courtyard or pads for.
fn whole(rules: &Rules, f: &Footprint) -> Outline {
    let courtyards = rules.courtyards(f);
    let drawn = SIDES.iter().filter_map(|&side| courtyards.on(side));
    let mut parts: Vec<_> = drawn.flat_map(|outline| outline.parts.clone()).collect();
    parts.extend(f.pads.iter().flat_map(|pad| ecad_rules::shape::pad(pad, &f.place, 0)));
    Outline::new(parts)
}

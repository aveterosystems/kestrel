//! The two spots between which something is too close, or not close enough.

use ecad_check::drc;
use ecad_model::{LayerId, Point};
use ecad_rules::{
    Item, Rules,
    shape::{Core, Outline, Part},
};

use super::finding::{Amount, Finding, Kind};

/// The shortest way between two things, from edge to edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Gap {
    pub from: Point,
    pub to: Point,
}

/// How far a distance may be from the one that was found, in nanometres, as both are worked out in fractions.
const SLACK: f64 = 2_000.;

/// The gap a finding is about. `None` when it is about something else, or when things touch.
pub(super) fn between(finding: &Finding, layer: Option<LayerId>, rules: &Rules) -> Option<Gap> {
    let Some(Amount::Length(found)) = finding.found else {
        return None;
    };
    // The way along the surface is no straight line.
    if found <= 0 || finding.kind == Kind::Board(drc::Kind::Creepage) {
        return None;
    }
    let [a, b] = finding.items[..] else { return None };
    let [a, b] = [a.find(rules.board())?, b.find(rules.board())?];
    // It may be about the hole of either of them.
    let ways = outlines(a, layer, rules)
        .into_iter()
        .flat_map(|a| outlines(b, layer, rules).map(|b| shortest(&a, &b, found as f64 + SLACK)));
    let fits = |(distance, _): &(f64, Gap)| (distance - found as f64).abs() < SLACK;
    ways.flatten().find(fits).map(|(_, gap)| gap)
}

/// How far two things are from each other, and between which spots unless they touch. `None` when one of them is nothing on
/// the layer.
pub(crate) fn gap_of_two(items: [Item; 2], layer: Option<LayerId>, rules: &Rules) -> Option<(f64, Option<Gap>)> {
    /// Further than any board is wide.
    const FAR: f64 = 1e12;
    let [[a, _], [b, _]] = items.map(|item| outlines(item, layer, rules));
    let is_there = !a.is_empty() && !b.is_empty();
    let apart = shortest(&a, &b, FAR).map(|(distance, gap)| (distance, Some(gap)));
    is_there.then(|| apart.unwrap_or((0., None)))
}

/// What an item looks like whole, and its hole.
fn outlines(item: Item, layer: Option<LayerId>, rules: &Rules) -> [Outline; 2] {
    let on = |layer| rules.outline(item, layer);
    let there = layer.map(on).filter(|outline| !outline.is_empty());
    // The edge of the board, for one, is on a layer of its own.
    let own = || item.layers(rules.board()).iter().next().map(on);
    let hole = match item {
        Item::Via(via) => Some(Item::ViaHole(via)),
        Item::Pad(footprint, pad) => Some(Item::PadHole(footprint, pad)),
        _ => None,
    };
    [
        there.or_else(own).unwrap_or_default(),
        hole.map_or(Outline::default(), |hole| {
            rules.outline(hole, layer.unwrap_or(LayerId(0)))
        }),
    ]
}

/// How far apart two outlines are, and between which spots on their edges. `None` from `limit` on.
fn shortest(a: &Outline, b: &Outline, limit: f64) -> Option<(f64, Gap)> {
    let near = a.nearest(b, limit).filter(|near| near.distance > 0.)?;
    // The engine measures between the middle lines, so half the width of each has to come off its own end.
    let way = near.to - near.from;
    let long = (way.x as f64).hypot(way.y as f64);
    let from_edge = |outline: &Outline, middle: Point, other: Point| {
        let spot = Outline::new(vec![Part::new(Core::Point(other), 0.)]);
        let rest = spot.nearest(outline, long + 1.).map_or(long, |n| n.distance);
        let along = (long - rest) / long.max(1.);
        let to = other - middle;
        middle + Point::new((to.x as f64 * along) as i64, (to.y as f64 * along) as i64)
    };
    let gap = Gap {
        from: from_edge(a, near.from, near.to),
        to: from_edge(b, near.to, near.from),
    };
    Some((near.distance, gap))
}

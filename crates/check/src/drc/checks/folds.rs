//! Zones and drawings that come too close to themselves, where a rule asks for a distance between
//! any two things.
//!
//! Ported from KiCad's `pcbnew/drc/drc_test_provider_physical_clearance.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::{LayerId, Placement, Point, Shape, ShapeKind};
use ecad_rules::shape::{self, Core, Outline, Part, Side, twice_area};
use ecad_rules::{Answer, Constraint, Item, ItemId};

use super::super::polygon;
use super::{Check, Finding, Kind, Limit, Scene, TOLERANCE, item_of, items, never_near};

pub(super) const WITHIN: Check = Check {
    kinds: &[Kind::Clearance],
    subjects: |scene| match scene.rules.has_custom(Constraint::PhysicalClearance) {
        true => items(scene, is_foldable),
        false => Vec::new(),
    },
    reach: never_near,
    run: |scene, subject, out| {
        let Some((id, item)) = item_of(scene, subject) else {
            return;
        };
        for layer in item.layers(scene.board).iter().filter(|&l| scene.copper().contains(l)) {
            let asked = scene.rules.ask(Constraint::PhysicalClearance, item, None, Some(layer));
            if asked.least() <= TOLERANCE {
                continue;
            }
            let own = Own { id, layer, asked };
            match item {
                Item::Zone(..) => own.check_zone(scene, out),
                Item::Shape(shape, _) => {
                    let line = line_of(shape, &item.placement());
                    let is_closed = matches!(shape.kind, ShapeKind::Polygon(_));
                    own.check_line(&line, is_closed, shape.width as f64 / 2.0, out);
                }
                _ => {}
            }
        }
    },
};

/// Boxes, circles and straight lines cannot come near themselves by mistake.
fn is_foldable(scene: &Scene, item: Item) -> bool {
    let is_fold = match item {
        Item::Zone(zone, _) => zone.keepout.is_none(),
        Item::Shape(shape, _) => matches!(
            shape.kind,
            ShapeKind::Polygon(_) | ShapeKind::Bezier(_) | ShapeKind::Arc(_)
        ),
        _ => false,
    };
    is_fold && item.has_copper(scene.board)
}

/// The middle line of a drawing.
fn line_of(shape: &Shape, place: &Placement) -> Vec<Point> {
    let mut line = Vec::new();
    for part in shape::drawing(shape, place) {
        match &part.core {
            Core::Area(area) => line.extend(area.rings().iter().take(1).flatten()),
            Core::Arc(arc, _) => line.extend(arc.flatten(polygon::CURVE_ERROR)),
            Core::Line(a, b) => line.extend([*a, *b]),
            Core::Point(_) => {}
        }
    }
    line
}

/// What is asked of an item on one layer.
struct Own {
    id: ItemId,
    layer: LayerId,
    asked: Answer,
}

impl Own {
    fn finding(&self, at: Point, distance: f64) -> Finding {
        let finding = Finding::new(Kind::Clearance, [self.id], at)
            .on(self.layer)
            .because(&self.asked);
        finding.measured(Limit::AtLeast(self.asked.least()), distance)
    }

    /// The pieces of a zone with each other, and its holes, which may leave slots too narrow.
    fn check_zone(&self, scene: &Scene, out: &mut Vec<Finding>) {
        let Some(filled) = scene.fills(self.layer).of(self.id) else {
            return;
        };
        let (pieces, holes): (Vec<_>, Vec<_>) = polygon::union([filled]).into_iter().partition(|r| twice_area(r) > 0.0);
        let limit = (self.asked.least() - TOLERANCE) as f64;
        let pieces = pieces
            .into_iter()
            .map(|ring| Outline::new(vec![Part::area(vec![ring], 0.0)]));
        let pieces: Vec<Outline> = pieces.collect();
        for (n, piece) in pieces.iter().enumerate() {
            let near = pieces[n + 1..].iter().filter_map(|other| piece.nearest(other, limit));
            out.extend(near.map(|near| self.finding(near.from, near.distance)));
        }
        holes.iter().for_each(|hole| self.check_line(hole, true, 0.0, out));
    }

    /// Finds parts of a line that run back beside each other.
    fn check_line(&self, points: &[Point], is_closed: bool, radius: f64, out: &mut Vec<Finding>) {
        let mut sides: Vec<Side> = points.windows(2).map(|w| (w[0], w[1])).collect();
        if let (true, Some(&first), Some(&last)) = (is_closed, points.first(), points.last()) {
            sides.push((last, first));
        }
        sides.retain(|(a, b)| a != b);
        let limit = (self.asked.least() - TOLERANCE) as f64;
        let mut found: Vec<(Point, f64)> = Vec::new();
        for (n, &side) in sides.iter().enumerate() {
            for &other in opposite(&sides, n, is_closed) {
                let [a, b] = [side, other].map(|(a, b)| Outline::new(vec![Part::new(Core::Line(a, b), radius)]));
                let Some(near) = a.nearest(&b, limit) else { continue };
                let at = Point::new((near.from.x + near.to.x) / 2, (near.from.y + near.to.y) / 2);
                match found
                    .last_mut()
                    .filter(|last| last.0.distance(at) < 2.0 * self.asked.least() as f64)
                {
                    Some(last) if near.distance < last.1 => *last = (at, near.distance),
                    Some(_) => {}
                    None => found.push((at, near.distance)),
                }
            }
        }
        out.extend(found.into_iter().map(|(at, distance)| self.finding(at, distance)));
    }
}

/// How far a line has to turn before what comes after it can be beside it.
const TURNED: f64 = 160.0;

/// The sides after `n` that may face it: from the first that has turned back to the last.
fn opposite(sides: &[Side], n: usize, is_closed: bool) -> &[Side] {
    let has_turned = |other: &Side| angle_between(sides[n], *other) >= TURNED;
    let after = &sides[n + 1..];
    let Some(first) = after.iter().position(has_turned) else {
        return &[];
    };
    let last = match is_closed {
        true => after.iter().rposition(has_turned).unwrap_or(first),
        false => after.len() - 1,
    };
    &after[first..=last]
}

fn angle_between(a: Side, b: Side) -> f64 {
    let angle = |s: Side| ((s.1.y - s.0.y) as f64).atan2((s.1.x - s.0.x) as f64);
    let apart = (angle(a) - angle(b)).to_degrees().rem_euclid(360.0);
    apart.min(360.0 - apart)
}

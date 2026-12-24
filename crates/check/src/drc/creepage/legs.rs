//! The straight ways that a way along the surface is made of, from copper to copper and from copper to the edge.

use ecad_model::{Nm, Point, Rect};
use ecad_rules::shape::{Area, Core, Outline, Part};

use super::round::Round;

/// A straight way that starts at the edge of some copper.
#[derive(Clone, Copy)]
pub(super) struct Leg {
    pub from: Point,
    pub to: Point,
    pub length: f64,
}

impl Leg {
    /// Between two places on the middle lines of parts, less the copper round those. `None` when that is all.
    fn between(from: Point, to: Point, radii: [f64; 2]) -> Option<Self> {
        let whole = from.distance(to);
        let length = whole - radii[0] - radii[1];
        let step = |p: Point, towards: Point, by: f64| {
            let part = |v: Nm| (v as f64 * by / whole).round() as Nm;
            Point::new(p.x + part(towards.x - p.x), p.y + part(towards.y - p.y))
        };
        (length > 0.0).then(|| Self {
            from: step(from, to, radii[0]),
            to: step(to, from, radii[1]),
            length,
        })
    }
}

/// The shortest leg between two outlines that is shorter than `limit` and that `is_free`.
pub(super) fn shortest(a: &Outline, b: &Outline, limit: f64, is_free: impl Fn(&Leg) -> bool) -> Option<Leg> {
    let between = |a: &Part, b: &Part, limit: f64| {
        let near = a.nearest(b, limit)?;
        Leg::between(near.from, near.to, [a.radius, b.radius])
    };
    let mut best: Option<Leg> = None;
    for (a, b) in a.parts.iter().flat_map(|a| b.parts.iter().map(move |b| (a, b))) {
        let limit = best.map_or(limit, |leg| leg.length);
        let Some(leg) = between(a, b, limit) else { continue };
        if is_free(&leg) {
            best = Some(leg);
        } else if matches!(a.core, Core::Area(_)) || matches!(b.core, Core::Area(_)) {
            // Something is in the way of the nearest place of an area, but not of all its sides.
            let own = sides(a, &b.bounds(), limit);
            let others = sides(b, &a.bounds(), limit);
            let pairs = own.iter().flat_map(|a| others.iter().map(move |b| (a, b)));
            let mut legs: Vec<Leg> = pairs.filter_map(|(a, b)| between(a, b, limit)).collect();
            legs.sort_by(|a, b| a.length.total_cmp(&b.length));
            best = legs.into_iter().find(&is_free).or(best);
        }
    }
    best
}

/// The legs from an outline that touch a round piece of the edge, shorter than `limit`.
pub(super) fn touching(outline: &Outline, round: &Round, limit: f64) -> Vec<Leg> {
    let (middle, reach) = (Point::new(round.0.cx as Nm, round.0.cy as Nm), round.0.radius + 1.0);
    let around = Rect::around([middle]).grown(reach as Nm);
    let parts = outline.parts.iter().flat_map(|part| sides(part, &around, limit));
    let legs = parts.flat_map(|part| touching_one(&part, round));
    legs.filter(|leg| leg.length < limit).collect()
}

/// A leg leaves copper at a right angle to its edge: from the ends of a part round them, and from the rest where the
/// line that touches the round is at a right angle.
fn touching_one(part: &Part, round: &Round) -> Vec<Leg> {
    let from_place = |p: Point| round.touched_from(p).map(move |touched| (p, touched));
    let mut legs: Vec<(Point, Point)> = Vec::new();
    match &part.core {
        Core::Point(p) => legs.extend(from_place(*p)),
        Core::Line(a, b) => {
            legs.extend(from_place(*a).chain(from_place(*b)));
            let (d, length) = (*b - *a, a.distance(*b));
            let towards = (d.y as f64).atan2(d.x as f64);
            for touched in [towards, towards + std::f64::consts::PI]
                .into_iter()
                .filter_map(|angle| round.at(angle))
            {
                let v = touched - *a;
                let along = (v.x as f64 * d.x as f64 + v.y as f64 * d.y as f64) / length;
                if (0.0..=length).contains(&along) {
                    let part = |v: Nm| (v as f64 * along / length).round() as Nm;
                    legs.push((*a + Point::new(part(d.x), part(d.y)), touched));
                }
            }
        }
        Core::Arc(arc, sweep) => {
            legs.extend(from_place(arc.start).chain(from_place(arc.end)));
            let middle = Point::new(sweep.cx.round() as Nm, sweep.cy.round() as Nm);
            let own = Round(*sweep);
            legs.extend(from_place(middle).filter_map(|(_, touched)| Some((own.at(own.seen(touched).1)?, touched))));
        }
        // Only its sides come here.
        Core::Area(_) => {}
    }
    let legs = legs.into_iter();
    legs.filter_map(|(from, to)| Leg::between(from, to, [part.radius, 0.0]))
        .collect()
}

/// The sides of an area within `limit` of a box, or the part itself when it is not an area.
fn sides(part: &Part, place: &Rect, limit: f64) -> Vec<Part> {
    let Core::Area(area) = &part.core else {
        return vec![part.clone()];
    };
    let near = place.grown((limit + part.radius).ceil() as Nm);
    let mut sides = Vec::new();
    Area::visit(
        area,
        |bounds| bounds.intersects(&near),
        |_, &(a, b)| sides.push(Part::new(Core::Line(a, b), part.radius)),
    );
    sides
}

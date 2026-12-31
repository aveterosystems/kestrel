//! Wishes about the bodies of a scene, and how far off each is.

use std::collections::HashMap;

use ecad_model::{Nm, Point, Rect, to_mm};

use super::body::moved;
use super::lanes::Lane;
use super::one_area::OneArea;
use super::ranks::Ranks;
use super::spare::FILLED;
use super::wires::{PinAt, half_round};
use super::{Body, Scene, Spot};
use crate::wish::{AT_EDGE, Need, PadRef, Run, Thing, Wish};

pub(crate) struct Want {
    /// Its place in the list of wishes.
    pub wish: usize,
    pub kind: Kind,
    pub weight: f64,
}

pub(crate) enum Kind {
    /// Two pins, or the closest edge of a body where the first is `None`.
    Near {
        from: (u32, Option<u32>),
        to: PinAt,
        distance: Nm,
    },
    Loop(Vec<PinAt>),
    Line {
        bodies: Vec<u32>,
        run: Run,
    },
    Together(Vec<u32>),
    Block(Vec<u32>),
    /// The direction out of the board before any turn.
    Edge {
        body: u32,
        faces: f64,
        overhang: Nm,
    },
    Apart {
        a: u32,
        b: u32,
        distance: Nm,
    },
    Within {
        bodies: Vec<u32>,
        area: Rect,
        firm: bool,
    },
    Lane(Lane),
    Middle(u32),
    AtOneEdge(Vec<u32>),
    Ranks(Ranks),
    OneArea(OneArea),
    /// The shape of a body that is the least wide and tall together, and how much that is.
    Compact {
        body: u32,
        least: f64,
    },
}

/// Where parts and pads are among the bodies.
pub(super) struct Places {
    parts: HashMap<u32, u32>,
    pads: HashMap<PadRef, PinAt>,
}

impl Places {
    pub fn of(bodies: &[Body]) -> Self {
        let bodies = || (0..).zip(bodies);
        let pins = |(b, body): (u32, &Body)| {
            (0..)
                .zip(&body.pins)
                .map(|(p, pin)| (pin.pad, (b, p)))
                .collect::<Vec<_>>()
        };
        Self {
            parts: bodies()
                .flat_map(|(b, body)| body.parts.iter().map(move |part| (part.0, b)))
                .collect(),
            pads: bodies().flat_map(pins).collect(),
        }
    }

    /// The wish about these bodies. `None` for one that decides nothing here, or is about a part beside the board.
    pub fn want(&self, wish: usize, Wish { need, weight }: &Wish, bodies: &[Body]) -> Option<Want> {
        let body = |part: &u32| self.parts.get(part).copied();
        let pin = |pad: &PadRef| self.pads.get(pad).copied();
        let some = |parts: &[u32]| {
            let mut found: Vec<u32> = parts.iter().filter_map(body).collect();
            found.dedup();
            found
        };
        let all = |parts: &[u32]| Some(some(parts)).filter(|found| found.len() > 1);
        let kind = match need {
            Need::Near { thing, to, distance } => Kind::Near {
                from: match thing {
                    Thing::Pad(pad) => pin(pad).map(|(b, p)| (b, Some(p)))?,
                    Thing::Part(part) => (body(part)?, None),
                },
                to: pin(to)?,
                distance: *distance,
            },
            Need::Loop(pads) => Kind::Loop(pads.iter().map(pin).collect::<Option<Vec<PinAt>>>()?),
            Need::Line { parts, run } => Kind::Line {
                bodies: all(parts)?,
                run: *run,
            },
            Need::Together(parts) => Kind::Together(all(parts)?),
            Need::Block(parts) => Kind::Block(some(parts)),
            Need::Edge { part, faces, overhang } => {
                let b = body(part)?;
                let own = bodies[b as usize].parts.iter().find(|(n, _)| n == part)?;
                Kind::Edge {
                    body: b,
                    faces: faces + own.1.angle,
                    overhang: *overhang,
                }
            }
            Need::Apart { a, b, distance } => Kind::Apart {
                a: body(a)?,
                b: body(b)?,
                distance: *distance,
            },
            Need::Within { parts, area, firm } => Kind::Within {
                bodies: some(parts),
                area: *area,
                firm: *firm,
            },
            Need::Lane { from, to, through } => {
                let both = |pads: &[PadRef; 2]| Some([pin(&pads[0])?, pin(&pads[1])?]);
                // Laid out by itself, a circuit has one end of it.
                let (from, to) = match (both(from), both(to)) {
                    (Some(from), to) => (from, to),
                    (None, to) => (to?, None),
                };
                Kind::Lane(Lane {
                    from,
                    to,
                    through: some(through),
                })
            }
            Need::Middle { part } => Kind::Middle(body(part)?),
            Need::AtOneEdge(parts) => Kind::AtOneEdge(some(parts)),
            Need::OneArea(pads) => Kind::OneArea(OneArea::of(pads.iter().filter_map(pin).collect(), bodies)?),
            Need::Ranks(parts) => Kind::Ranks(Ranks::of(parts, bodies)?),
            Need::Free { .. }
            | Need::InFront { .. }
            | Need::Module(_)
            | Need::SameSide(_)
            | Need::OnSide { .. }
            | Need::Turned { .. }
            | Need::Alike(_) => {
                return None;
            }
        };
        Some(Want {
            wish,
            kind,
            weight: weight.max(0.0),
        })
    }
}

/// The way an angle points, with y pointing down.
pub(crate) fn way(degrees: f64) -> (f64, f64) {
    let far = Point::new(1_000_000_000, 0).rotated(degrees);
    (far.x as f64 / 1e9, far.y as f64 / 1e9)
}

/// How far a box reaches from its middle along a way.
pub(crate) fn reach(r: &Rect, way: (f64, f64)) -> f64 {
    let size = r.max - r.min;
    (size.x as f64 * way.0.abs() + size.y as f64 * way.1.abs()) / 2.0
}

pub(crate) fn middle(r: &Rect) -> Point {
    Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2)
}

impl Want {
    /// For a body with several shapes, to have the one that takes the least room. `None` for others.
    pub fn compact(n: u32, body: &Body, weight: f64) -> Option<Self> {
        let sizes = body.poses.iter().map(|pose| size(&pose.yard));
        body.has_shapes().then(|| Self {
            wish: usize::MAX,
            kind: Kind::Compact {
                body: n,
                least: sizes.fold(f64::INFINITY, f64::min),
            },
            weight,
        })
    }

    /// The bodies it is about. A lane is also about whatever stands in its room.
    pub fn bodies(&self) -> Vec<u32> {
        let mut bodies = match &self.kind {
            Kind::Near { from, to, .. } => vec![from.0, to.0],
            Kind::Loop(pins) => pins.iter().map(|pin| pin.0).collect(),
            Kind::Line { bodies, .. }
            | Kind::Together(bodies)
            | Kind::Block(bodies)
            | Kind::AtOneEdge(bodies)
            | Kind::Within { bodies, .. } => bodies.clone(),
            Kind::Lane(lane) => lane.ends().collect(),
            Kind::Ranks(ranks) => ranks.bodies().collect(),
            Kind::OneArea(area) => area.bodies().collect(),
            Kind::Edge { body, .. } | Kind::Compact { body, .. } | Kind::Middle(body) => vec![*body],
            Kind::Apart { a, b, .. } => vec![*a, *b],
        };
        bodies.sort_unstable();
        bodies.dedup();
        bodies
    }

    /// How far it is from what was asked, in millimetres. 0 is as asked.
    pub fn off(&self, scene: &Scene, spots: &[Spot]) -> f64 {
        let body = |b: u32| scene.around(b as usize, spots[b as usize]);
        let nm = 1e-6;
        match &self.kind {
            Kind::Near { from, to, distance } => {
                let to = scene.pin(*to, spots);
                let gap = match from.1 {
                    Some(pin) => scene.pin((from.0, pin), spots).distance(to),
                    None => apart(&body(from.0), &Rect::around([to])),
                };
                (gap - *distance as f64).max(0.0) * nm
            }
            Kind::Loop(pins) => {
                let places: Vec<Point> = pins.iter().map(|&pin| scene.pin(pin, spots)).collect();
                loop_size(&places)
            }
            Kind::Line { bodies, run } => {
                let places: Vec<Point> = bodies.iter().map(|&b| middle(&body(b))).collect();
                let across = || out_of_line(&places, |p| (p.x, p.y));
                let down = || out_of_line(&places, |p| (p.y, p.x));
                nm * match run {
                    Run::Across => across(),
                    Run::Down => down(),
                    Run::Any => across().min(down()),
                }
            }
            Kind::Together(bodies) | Kind::Block(bodies) => {
                // A block may take the room round its parts that there is for each.
                let (room, spread) = match &self.kind {
                    Kind::Block(_) => (scene.spare.inside() / 2, 1.0 / FILLED),
                    // A square with a third of its area left for tracks.
                    _ => (0, 1.5),
                };
                let boxes = || bodies.iter().map(|&b| body(b).grown(room));
                let area: f64 = boxes().map(|r| super::body::area(&r)).sum();
                let round = half_round(boxes().flat_map(|r| [r.min, r.max]));
                (round - 2.0 * (area * spread).sqrt()).max(0.0) * nm
            }
            Kind::Edge {
                body: b,
                faces,
                overhang,
            } => {
                let way = way(faces + 90.0 * f64::from(spots[*b as usize].turn));
                let body = body(*b);
                let front = reach(&body, way) - *overhang as f64;
                let edge = scene.ground.edge_along(middle(&body), way);
                edge.map_or(1000.0, |edge| (edge - front).abs() * nm)
            }
            Kind::Apart { a, b, distance } => (*distance as f64 - apart(&body(*a), &body(*b))).max(0.0) * nm,
            Kind::Lane(lane) => lane.blocked(scene, spots) * nm,
            Kind::Ranks(ranks) => ranks.off(spots) * nm,
            Kind::OneArea(area) => area.off(scene, spots),
            Kind::Compact { body: b, least } => (size(&body(*b)) - least) * nm,
            Kind::Middle(b) => middle(&body(*b)).distance(middle(&scene.ground.bounds)) * nm,
            Kind::AtOneEdge(bodies) => {
                let gap = |b: &u32, way: (f64, f64)| {
                    let body = body(*b);
                    let edge = scene.ground.edge_along(middle(&body), way);
                    edge.map_or(1e9, |edge| (edge - reach(&body, way)).max(0.0))
                };
                let ways = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)];
                let from = ways.map(|way| bodies.iter().map(|b| gap(b, way)).sum::<f64>());
                from.into_iter().fold(f64::INFINITY, f64::min) * nm
            }
            Kind::Within { bodies, area, .. } => bodies.iter().map(|&b| outside(&body(b), area)).sum::<f64>() * nm,
        }
    }

    /// Whether it has a limit that is not kept. A plug does not reach a connector that is not at the edge, and a part
    /// that guards another does not when a pulse gets to it last.
    pub fn is_missed(&self, scene: &Scene, spots: &[Spot]) -> bool {
        let is_off = |most: f64| self.off(scene, spots) > most;
        let middle = |&b: &u32| middle(&scene.around(b as usize, spots[b as usize]));
        match &self.kind {
            Kind::Near { distance, .. } | Kind::Apart { distance, .. } => *distance > 0 && is_off(0.0),
            Kind::Edge { .. } => is_off(to_mm(AT_EDGE)),
            Kind::Within { firm, .. } => *firm && is_off(0.0),
            Kind::Line { bodies, .. } => {
                let from_first: Vec<f64> = bodies.iter().map(|b| middle(b).distance(middle(&bodies[0]))).collect();
                !from_first.is_sorted()
            }
            _ => false,
        }
    }
}

/// How wide and tall a box is together, in nanometres.
fn size(r: &Rect) -> f64 {
    half_round([r.min, r.max].into_iter())
}

/// From one box to another, or 0 when they touch.
pub(crate) fn apart(a: &Rect, b: &Rect) -> f64 {
    let x = (b.min.x - a.max.x).max(a.min.x - b.max.x).max(0) as f64;
    let y = (b.min.y - a.max.y).max(a.min.y - b.max.y).max(0) as f64;
    x.hypot(y)
}

/// How far a box sticks out of an area, across and down together, so that each step towards it counts.
fn outside(own: &Rect, area: &Rect) -> f64 {
    let out = |low: Nm, high: Nm| (low.max(0) + high.max(0)) as f64;
    out(area.min.x - own.min.x, own.max.x - area.max.x) + out(area.min.y - own.min.y, own.max.y - area.max.y)
}

/// The side of a square as large as a loop, in millimetres. The inductance of a loop grows with its area (Maxwell),
/// and the mean with a quarter of the way round keeps a loop that crosses itself from looking small.
fn loop_size(places: &[Point]) -> f64 {
    let Some(&first) = places.first() else { return 0.0 };
    let sides = || places.iter().zip(places.iter().cycle().skip(1));
    let round: f64 = sides().map(|(a, b)| a.distance(*b)).sum::<f64>() * 1e-6;
    let twice: f64 = sides()
        .map(|(&a, &b)| (a - first, b - first))
        .map(|(a, b)| to_mm(a.x) * to_mm(b.y) - to_mm(a.y) * to_mm(b.x))
        .sum();
    ((twice.abs() / 2.0).sqrt() + round / 4.0) / 2.0
}

/// How far places are from a line in their order, whichever end it starts from. `along` gives how far one is along the
/// line and beside it.
fn out_of_line(places: &[Point], along: impl Fn(&Point) -> (Nm, Nm)) -> f64 {
    let steps = || places.windows(2).map(|two| (along(&two[0]), along(&two[1])));
    let beside: f64 = steps().map(|(a, b)| (a.1 - b.1).abs() as f64).sum();
    let forwards: f64 = steps().map(|(a, b)| (a.0 - b.0).max(0) as f64).sum();
    let backwards: f64 = steps().map(|(a, b)| (b.0 - a.0).max(0) as f64).sum();
    beside + forwards.min(backwards)
}

/// A box without what is further along a way than `front` from the middle of `whole`.
pub(super) fn cut_front(r: &Rect, whole: &Rect, way: (f64, f64), overhang: Nm) -> Rect {
    let by = Point::new(
        (way.0 * overhang as f64).round() as Nm,
        (way.1 * overhang as f64).round() as Nm,
    );
    let limit = moved(whole, -by);
    let cut = Rect {
        min: Point::new(
            r.min.x.max(limit.min.x.min(whole.max.x)),
            r.min.y.max(limit.min.y.min(whole.max.y)),
        ),
        max: Point::new(
            r.max.x.min(limit.max.x.max(whole.min.x)),
            r.max.y.min(limit.max.y.max(whole.min.y)),
        ),
    };
    let kept = |cut: Nm, own: Nm, away: bool| if away { cut } else { own };
    Rect {
        min: Point::new(kept(cut.min.x, r.min.x, by.x < 0), kept(cut.min.y, r.min.y, by.y < 0)),
        max: Point::new(kept(cut.max.x, r.max.x, by.x > 0), kept(cut.max.y, r.max.y, by.y > 0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loops_and_lines_measure_what_they_say() {
        let square = [(0.0, 0.0), (2.0, 0.0), (2.0, 2.0), (0.0, 2.0)].map(|(x, y)| Point::mm(x, y));
        assert!((loop_size(&square) - 2.0).abs() < 1e-9);
        // Crossing itself it has no area, but is as long.
        let crossed = [square[0], square[2], square[1], square[3]];
        assert!(loop_size(&crossed) > 1.0);
        let row = [(0, 0), (5, 1), (3, 0)].map(|(x, y)| Point::new(x, y));
        assert_eq!(out_of_line(&row, |p| (p.x, p.y)), 2.0 + 2.0);
        assert_eq!(out_of_line(&row[..1], |p| (p.x, p.y)), 0.0);
    }

    #[test]
    fn a_box_is_outside_by_what_sticks_out_on_any_side() {
        let area = Rect::around([Point::ZERO, Point::new(100, 50)]);
        let at = |x: Nm, y: Nm| Rect::around([Point::new(x, y), Point::new(x + 20, y + 10)]);
        assert_eq!(outside(&at(0, 40), &area), 0.0);
        assert_eq!(outside(&at(90, 45), &area), 10.0 + 5.0);
        assert_eq!(outside(&at(-30, 0), &area), 30.0);
    }

    #[test]
    fn only_the_front_of_a_connector_may_stick_out() {
        let whole = Rect::around([Point::ZERO, Point::new(10, 6)]);
        let cut = |degrees| cut_front(&whole, &whole, way(degrees), 2);
        assert_eq!((cut(0.0).min, cut(0.0).max), (whole.min, Point::new(8, 6)));
        // Up is where y is less.
        assert_eq!((cut(90.0).min, cut(90.0).max), (Point::new(0, 2), whole.max));
    }
}

//! How close copper really is to everything it must keep away from.
//!
//! Nothing here uses the outlines that the filling itself cut out. A track, via, pad or line is a
//! point, line or box with the same radius all round, and its distance to a side of the copper is
//! worked out exactly. Chamfered, trapezoid and custom pads and texts are left to KiCad's checks.

use std::collections::HashMap;

use clipper2_rust::Paths64;
use ecad_model::{Footprint, LayerId, LayerKind, NetId, Nm, Pad, PadKind, PadShape, Point, Shape, ShapeKind, Zone};
use ecad_model::{Track, TrackShape, Via, ZoneFill};
use ecad_rules::{Constraint, Item};

use super::Case;
use super::compare::{Side, paths, to_side};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Copper,
    Hole,
    Edge,
}

impl Part {
    fn gap(self) -> Constraint {
        match self {
            Self::Copper => Constraint::Clearance,
            Self::Hole => Constraint::HoleClearance,
            Self::Edge => Constraint::EdgeClearance,
        }
    }
}

/// All points up to `radius` from a line through some points.
struct Solid<'a> {
    item: Item<'a>,
    part: Part,
    line: Vec<Point>,
    closed: bool,
    radius: f64,
}

/// Copper that is too close to something.
#[derive(Debug)]
pub struct Close {
    pub short_by: f64,
    pub wanted: Nm,
    pub at: Point,
    pub what: String,
    pub layer: LayerId,
}

/// An area on a layer with its copper.
pub type Filled<'a> = (&'a Zone, LayerId, &'a [ZoneFill]);

/// Every place where copper is more than `tolerance` too close, and how many distances were looked at.
pub fn too_close(case: &Case, filled: &[Filled], tolerance: f64) -> (Vec<Close>, usize) {
    let mut found = Vec::new();
    let mut looked = 0;
    let rules = case.rules();
    let coppers: Vec<Copper> = filled.iter().map(|(.., fills)| Copper::new(&paths(*fills))).collect();
    for (n, &(area, layer, _)) in filled.iter().enumerate() {
        let mut solids = solids_on(case, layer);
        let others = filled.iter().filter(|o| !std::ptr::eq(o.0, area) && o.1 == layer);
        solids.extend(others.flat_map(|(other, _, fills)| fills.iter().map(|f| of_fill(other, f))));
        for solid in &solids {
            // Areas without a net run into each other, and teardrops into the tracks they are for.
            let joins = area.net != NetId::NONE || area.teardrop || matches!(solid.item, Item::Zone(..));
            if solid.part != Part::Edge && solid.item.net(&case.board).unwrap_or(NetId::NONE) == area.net && joins {
                continue;
            }
            // The copper of a net tie is there to touch the areas of the nets it joins.
            if solid.part == Part::Copper && area.net != NetId::NONE && rules.is_tied(solid.item, area.net) {
                continue;
            }
            let answer = rules.ask(solid.part.gap(), Item::Zone(area, None), Some(solid.item), Some(layer));
            let Some(wanted) = answer.min.filter(|&gap| gap > 0) else {
                continue;
            };
            looked += 1;
            let (distance, at) = coppers[n].nearest(solid, wanted);
            let short_by = wanted as f64 - distance;
            if short_by > tolerance {
                let what = format!("{:?} {}", solid.part, name(&solid.item));
                found.push(Close {
                    short_by,
                    wanted,
                    at,
                    what,
                    layer,
                });
            }
        }
    }
    (found, looked)
}

fn name(item: &Item) -> String {
    match item {
        Item::Track(t) => format!("track {:?}", t.shape),
        Item::Via(v) => format!("via {:?}", v.at),
        Item::Pad(f, p) => format!("pad {} {:?} at {:?}", p.number, p.shape, f.place.apply(p.at)),
        Item::Shape(s, _) => format!("shape {:?}", s.kind),
        Item::Zone(z, _) => format!("area with priority {} of net {}", z.priority, z.net.0),
        _ => "something else".into(),
    }
}

fn of_fill<'a>(other: &'a Zone, fill: &ZoneFill) -> Solid<'a> {
    Solid {
        item: Item::Zone(other, None),
        part: Part::Copper,
        line: fill.outline.clone(),
        closed: true,
        radius: 0.0,
    }
}

fn solids_on(case: &Case, layer: LayerId) -> Vec<Solid<'_>> {
    let board = &case.board;
    let mut solids: Vec<Solid> = Vec::new();
    solids.extend(board.tracks.iter().filter(|t| t.layer == layer).map(of_track));
    for via in board.vias.iter() {
        solids.extend(of_via(via, layer));
    }
    let edge = |l: LayerId| board.layers[l.0 as usize].kind == LayerKind::Edge;
    let mut add = |shape, footprint| {
        let shape: &Shape = shape;
        if shape.layer == layer || edge(shape.layer) {
            solids.extend(of_shape(shape, footprint, edge(shape.layer)));
        }
    };
    board.shapes.iter().for_each(|s| add(s, None));
    for footprint in board.footprints.iter() {
        footprint.shapes.iter().for_each(|s| add(s, Some(&**footprint)));
    }
    for footprint in board.footprints.iter() {
        solids.extend(footprint.pads.iter().flat_map(|pad| of_pad(footprint, pad, layer)));
    }
    solids
}

fn of_track(track: &Track) -> Solid<'_> {
    let line = match &track.shape {
        TrackShape::Line { start, end } => vec![*start, *end],
        // The chords stay within 50 nm of the arc.
        TrackShape::Arc(arc) => arc.flatten(50),
    };
    Solid {
        item: Item::Track(track),
        part: Part::Copper,
        line,
        closed: false,
        radius: track.width as f64 / 2.0,
    }
}

fn of_via(via: &Via, layer: LayerId) -> Vec<Solid<'_>> {
    let disc = |part, across: Nm| Solid {
        item: Item::Via(via),
        part,
        line: vec![via.at],
        closed: false,
        radius: across as f64 / 2.0,
    };
    let (top, bottom) = via.span;
    let mut solids = Vec::new();
    if via.pads.contains(layer) {
        solids.push(disc(Part::Copper, via.size_on(layer)));
    }
    if (top.min(bottom)..=top.max(bottom)).contains(&layer) {
        solids.push(disc(Part::Hole, via.drill));
    }
    solids
}

fn of_shape<'a>(shape: &'a Shape, footprint: Option<&'a Footprint>, edge: bool) -> Option<Solid<'a>> {
    let place = footprint.map(|f| f.place).unwrap_or_default();
    let (line, closed) = match &shape.kind {
        ShapeKind::Line { start, end } => (vec![*start, *end], false),
        ShapeKind::Arc(arc) => (arc.flatten(50), false),
        ShapeKind::Polygon(rings) => (rings.first()?.clone(), true),
        _ => return None,
    };
    Some(Solid {
        item: Item::Shape(shape, footprint),
        part: if edge { Part::Edge } else { Part::Copper },
        line: line.into_iter().map(|p| place.apply(p)).collect(),
        closed,
        radius: if edge { 0.0 } else { shape.width.max(0) as f64 / 2.0 },
    })
}

fn of_pad<'a>(footprint: &'a Footprint, pad: &'a Pad, layer: LayerId) -> Vec<Solid<'a>> {
    let solid = |part, middle: Point, (w, h): (Nm, Nm), round: f64| {
        let (x, y) = (w as f64 / 2.0 - round, h as f64 / 2.0 - round);
        let corners = [(-x, -y), (x, -y), (x, y), (-x, y)];
        let place = |(x, y): (f64, f64)| Point::new(x.round() as Nm, y.round() as Nm).rotated(pad.angle) + middle;
        Solid {
            item: Item::Pad(footprint, pad),
            part,
            line: corners.map(place).to_vec(),
            closed: true,
            radius: round,
        }
    };
    let hole = footprint.place.apply(pad.at);
    let look = pad.on(layer);
    let short = look.size.0.min(look.size.1) as f64;
    let round = match look.shape {
        PadShape::Circle | PadShape::Oval => Some(short / 2.0),
        PadShape::Rect => Some(0.0),
        PadShape::RoundRect { ratio } => Some(short * ratio),
        _ => None,
    };
    let mut solids = Vec::new();
    if let Some(round) = round.filter(|_| pad.layers.contains(layer) && pad.kind != PadKind::Unplated) {
        solids.push(solid(
            Part::Copper,
            hole + look.offset.rotated(pad.angle),
            look.size,
            round,
        ));
    }
    if let Some((w, h)) = pad.drill {
        solids.push(solid(Part::Hole, hole, (w, h), w.min(h) as f64 / 2.0));
    }
    solids
}

const CELL: Nm = 500_000;

/// The sides of some copper by the squares of a grid, and by its rows.
struct Copper {
    cells: HashMap<(Nm, Nm), Vec<Side>>,
    rows: HashMap<Nm, Vec<Side>>,
}

impl Copper {
    fn new(outlines: &Paths64) -> Self {
        let mut cells: HashMap<_, Vec<Side>> = HashMap::new();
        let mut rows: HashMap<_, Vec<Side>> = HashMap::new();
        for outline in outlines {
            let points: Vec<Point> = outline.iter().map(|p| Point::new(p.x, p.y)).collect();
            for (n, &a) in points.iter().enumerate() {
                let b = points[(n + 1) % points.len()];
                let range = |p: Nm, q: Nm| p.min(q).div_euclid(CELL)..=p.max(q).div_euclid(CELL);
                for y in range(a.y, b.y) {
                    rows.entry(y).or_default().push((a, b));
                    for x in range(a.x, b.x) {
                        cells.entry((x, y)).or_default().push((a, b));
                    }
                }
            }
        }
        Self { cells, rows }
    }

    /// Counts how often the copper goes round a point, so that the cuts to its holes do not matter.
    fn contains(&self, p: Point) -> bool {
        let sides = self.rows.get(&p.y.div_euclid(CELL)).into_iter().flatten();
        let turns = sides.map(|&(a, b)| {
            if (a.y > p.y) == (b.y > p.y) {
                return 0;
            }
            let x = a.x as f64 + (b.x - a.x) as f64 * (p.y - a.y) as f64 / (b.y - a.y) as f64;
            if x <= p.x as f64 {
                0
            } else if b.y > a.y {
                1
            } else {
                -1
            }
        });
        turns.sum::<i32>() != 0
    }

    /// The distance to a solid, if it is less than `reach`, and where on the solid that is.
    fn nearest(&self, solid: &Solid, reach: Nm) -> (f64, Point) {
        let count = solid.line.len();
        let mut best = (f64::MAX, Point::ZERO);
        let Some(&start) = solid.line.first() else { return best };
        if self.contains(start) {
            return (0.0, start);
        }
        let ends = if solid.closed || count == 1 { count } else { count - 1 };
        for n in 0..ends {
            let (a, b) = (solid.line[n], solid.line[(n + 1) % count]);
            let more = reach + solid.radius.ceil() as Nm;
            let range = |p: Nm, q: Nm| (p.min(q) - more).div_euclid(CELL)..=(p.max(q) + more).div_euclid(CELL);
            for cell in range(a.x, b.x).flat_map(|x| range(a.y, b.y).map(move |y| (x, y))) {
                for &(c, d) in self.cells.get(&cell).into_iter().flatten() {
                    let distance = between((a, b), (c, d)) - solid.radius;
                    if distance < best.0 {
                        best = (distance, a);
                    }
                }
            }
        }
        best
    }
}

/// The distance between two lines.
fn between((a, b): Side, (c, d): Side) -> f64 {
    let turn = |o: Point, p: Point, q: Point| {
        let (u, v) = (p - o, q - o);
        (u.x as i128 * v.y as i128 - u.y as i128 * v.x as i128).signum()
    };
    if turn(a, b, c) * turn(a, b, d) < 0 && turn(c, d, a) * turn(c, d, b) < 0 {
        return 0.0;
    }
    let ends = [to_side(a, c, d), to_side(b, c, d), to_side(c, a, b), to_side(d, a, b)];
    ends.into_iter().fold(f64::MAX, f64::min)
}

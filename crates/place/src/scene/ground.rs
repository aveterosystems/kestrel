//! Where parts may be: on the board, off the areas that forbid them, and with their pads off the copper that stays.

use std::collections::{HashMap, HashSet};

use ecad_connect::{Connectivity, ItemId as Copper};
use ecad_model::*;
use ecad_rules::{BoardEdge, Constraint, Item, Rules, shape::Core};

use super::cover::cover;

/// The two sides of a board, as places in lists of two.
pub(crate) const SIDES: [Side; 2] = [Side::Top, Side::Bottom];
/// Tracks are looked at in pieces of this length, and found by squares of this size.
const PIECE: Nm = 1_000_000;
/// Round corners are looked for this many pieces in from the bounds of the board.
const CORNERS: Nm = 10;

/// Pieces of copper with their nets, by the square they are in.
type Pieces = HashMap<(Nm, Nm), Vec<(Rect, NetId)>>;

pub(crate) struct Ground {
    /// `None` when there is no end to it.
    edge: Option<BoardEdge>,
    sides: Vec<(Point, Point)>,
    pub bounds: Rect,
    /// A box that is all on the board, or an empty one.
    inner: Rect,
    /// On the top and the bottom.
    pub walls: [Vec<Rect>; 2],
    /// Printed texts, which a part should not hide.
    pub texts: [Vec<Rect>; 2],
    copper: [Pieces; 2],
}

impl Ground {
    /// `moving` are the parts that will not be where they are now.
    pub fn new(rules: &Rules, edge: BoardEdge, moving: &HashSet<u32>) -> Self {
        let board = rules.board();
        let bounds = edge.bounds();
        let is_there = |side: &&(Point, Point)| Rect::around([side.0, side.1]).intersects(&bounds);
        let sides: Vec<(Point, Point)> = edge.sides().filter(is_there).copied().collect();
        let mut ground = Self {
            inner: inner(&edge, &sides),
            sides,
            edge: Some(edge),
            texts: super::printed::texts(rules),
            ..Self::open(bounds)
        };
        for zone in board.zones.iter() {
            if zone.keepout.is_some_and(|k| k.footprints || k.pads) {
                let boxes = cover(&zone.outline);
                for side in on_sides(board, zone.layers) {
                    ground.walls[side].extend(&boxes);
                }
            }
        }
        ground.keep_copper(rules, moving);
        ground.keep_drawings(rules);
        ground
    }

    /// Without an edge, for laying out something by itself.
    pub fn open(bounds: Rect) -> Self {
        Self {
            edge: None,
            sides: Vec::new(),
            inner: Rect::EMPTY,
            bounds,
            walls: Default::default(),
            texts: Default::default(),
            copper: Default::default(),
        }
    }

    /// What leads to a moving part goes with it or is laid again, so only the rest is in the way.
    fn keep_copper(&mut self, rules: &Rules, moving: &HashSet<u32>) {
        let board = rules.board();
        if board.tracks.is_empty() && board.vias.is_empty() {
            return;
        }
        let gap = rules.largest(Constraint::Clearance).min(PIECE / 2);
        let joined = Connectivity::new(board);
        for net in (0..board.nets.len() as u32).map(NetId) {
            for cluster in joined.clusters(net) {
                if cluster
                    .iter()
                    .any(|c| matches!(c, Copper::Pad { footprint, .. } if moving.contains(&(*footprint as u32))))
                {
                    continue;
                }
                for item in cluster {
                    match item {
                        Copper::Track(n) => {
                            let Some(track) = board.tracks.get(n) else {
                                continue;
                            };
                            for side in on_sides(board, std::iter::once(track.layer).collect()) {
                                self.add_pieces(side, &points(track), track.width / 2 + gap, net);
                            }
                        }
                        Copper::Via(n) => {
                            let Some(via) = board.vias.get(n) else {
                                continue;
                            };
                            let disc = Rect::around([via.at]).grown(via.size / 2 + gap);
                            for side in on_sides(board, (via.span.0.0..=via.span.1.0).map(LayerId).collect()) {
                                self.add_copper(side, disc, net);
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Texts and lines drawn in copper are in the way too.
    fn keep_drawings(&mut self, rules: &Rules) {
        let board = rules.board();
        let gap = rules.largest(Constraint::Clearance).min(PIECE / 2);
        let shapes = board.shapes.iter().map(|shape| (shape.layer, Item::Shape(shape, None)));
        let texts = board.texts.iter().map(|text| (text.layer, Item::Text(text, None)));
        for (layer, item) in shapes.chain(texts) {
            for side in on_sides(board, std::iter::once(layer).collect()) {
                for part in rules.outline(item, layer).parts {
                    let grown = part.radius as Nm + gap;
                    match &part.core {
                        Core::Line(start, end) => self.add_pieces(side, &[*start, *end], grown, NetId::NONE),
                        Core::Area(area) => {
                            cover(area.rings())
                                .iter()
                                .for_each(|r| self.add_copper(side, r.grown(grown), NetId::NONE));
                        }
                        Core::Arc(arc, _) => self.add_pieces(side, &arc.flatten(PIECE / 20), grown, NetId::NONE),
                        Core::Point(_) => self.add_copper(side, part.bounds().grown(gap), NetId::NONE),
                    }
                }
            }
        }
    }

    /// Adds boxes round short pieces of a line with `grown` on both sides.
    fn add_pieces(&mut self, side: usize, line: &[Point], grown: Nm, net: NetId) {
        for (start, end) in line.windows(2).map(|two| (two[0], two[1])) {
            let count = (start.distance(end) / PIECE as f64).ceil().max(1.0) as Nm;
            let at = |n: Nm| start + Point::new((end - start).x * n / count, (end - start).y * n / count);
            (0..count).for_each(|n| self.add_copper(side, Rect::around([at(n), at(n + 1)]).grown(grown), net));
        }
    }

    fn add_copper(&mut self, side: usize, piece: Rect, net: NetId) {
        for square in squares(piece) {
            self.copper[side].entry(square).or_default().push((piece, net));
        }
    }

    /// Whether a box is on the board whole. It may touch the edge.
    pub fn holds(&self, r: &Rect) -> bool {
        let Some(edge) = &self.edge else { return true };
        // Most are, and this is asked for each box of each move.
        if self.inner.contains(r.min) && self.inner.contains(r.max) {
            return true;
        }
        let middle = Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
        self.bounds.contains(r.min)
            && self.bounds.contains(r.max)
            && !self.sides.iter().any(|side| passes_through(side, r))
            && edge.contains(middle) != Some(false)
    }

    /// Whether a pad is on copper that stays. Its own net does not count: where the tracks of a part that was taken off
    /// the board end, is just where it fits again.
    pub fn has_copper_under(&self, side: usize, pad: &Rect, net: NetId) -> bool {
        let is_other = |of: NetId| of != net || of == NetId::NONE;
        let copper = &self.copper[side];
        !copper.is_empty()
            && squares(*pad).any(|square| {
                copper
                    .get(&square)
                    .is_some_and(|all| all.iter().any(|(c, of)| is_other(*of) && overlap(c, pad)))
            })
    }

    /// The closest place on the edge from `from` along `way`, and how far that is.
    pub fn edge_along(&self, from: Point, way: (f64, f64)) -> Option<f64> {
        let hits = self.sides.iter().filter_map(|&(a, b)| {
            let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
            let (fx, fy) = ((a.x - from.x) as f64, (a.y - from.y) as f64);
            let across = way.0 * dy - way.1 * dx;
            if across.abs() < 1e-9 {
                return None;
            }
            let (along, at) = ((fx * dy - fy * dx) / across, (fx * way.1 - fy * way.0) / across);
            (along >= 0.0 && (0.0..=1.0).contains(&at)).then_some(along)
        });
        hits.min_by(f64::total_cmp)
    }

    /// How much board there is on a side without `taken`, in square nanometres.
    pub fn free_area(&self, side: usize, taken: &[Rect]) -> f64 {
        const STEPS: Nm = 200;
        let size = self.bounds.max - self.bounds.min;
        let is_free = |p: Point| {
            self.edge.as_ref().is_none_or(|edge| edge.contains(p) != Some(false))
                && !self.walls[side].iter().chain(taken).any(|r| r.contains(p))
        };
        let at = |n: Nm, size: Nm| (2 * n + 1) * size / (2 * STEPS);
        let places = (0..STEPS).flat_map(|x| (0..STEPS).map(move |y| Point::new(at(x, size.x), at(y, size.y))));
        let free = places.filter(|&p| is_free(self.bounds.min + p)).count();
        free as f64 / (STEPS * STEPS) as f64 * size.x as f64 * size.y as f64
    }
}

/// The bounds of a board as far in as its round corners take. Empty when more than those is in the way.
fn inner(edge: &BoardEdge, sides: &[(Point, Point)]) -> Rect {
    let boxes = (0..=CORNERS).map(|n| edge.bounds().grown(-n * PIECE));
    let mut boxes = boxes.take_while(|r| r.min.x < r.max.x && r.min.y < r.max.y);
    let is_free = |r: &Rect| {
        let middle = Point::new((r.min.x + r.max.x) / 2, (r.min.y + r.max.y) / 2);
        !sides.iter().any(|side| passes_through(side, r)) && edge.contains(middle) != Some(false)
    };
    boxes.find(is_free).unwrap_or(Rect::EMPTY)
}

/// Which sides some layers are on, as copper or as anything else.
pub(crate) fn on_sides(board: &Board, layers: LayerSet) -> impl Iterator<Item = usize> + use<> {
    let outer = [board.copper().next(), board.copper().last()];
    (0..2).filter(move |&side| outer[side].is_some_and(|layer| layers.contains(layer)))
}

/// Whether the two share more than an edge.
pub(crate) fn overlap(a: &Rect, b: &Rect) -> bool {
    a.min.x < b.max.x && b.min.x < a.max.x && a.min.y < b.max.y && b.min.y < a.max.y
}

fn squares(r: Rect) -> impl Iterator<Item = (Nm, Nm)> {
    let square = |v: Nm| v.div_euclid(PIECE);
    (square(r.min.x)..=square(r.max.x)).flat_map(move |x| (square(r.min.y)..=square(r.max.y)).map(move |y| (x, y)))
}

fn points(track: &Track) -> Vec<Point> {
    match track.shape {
        TrackShape::Line { start, end } => vec![start, end],
        TrackShape::Arc(arc) => arc.flatten(PIECE / 20),
    }
}

/// Whether a line goes through the inside of a box, by the clipping of Y.-D. Liang and B. A. Barsky, "A new concept
/// and method for line clipping", ACM Transactions on Graphics 3(1), 1984.
fn passes_through(&(a, b): &(Point, Point), r: &Rect) -> bool {
    if a.x.max(b.x) <= r.min.x || a.x.min(b.x) >= r.max.x || a.y.max(b.y) <= r.min.y || a.y.min(b.y) >= r.max.y {
        return false;
    }
    let (mut from, mut to) = (0.0f64, 1.0f64);
    for (start, way, low, high) in [(a.x, b.x - a.x, r.min.x, r.max.x), (a.y, b.y - a.y, r.min.y, r.max.y)] {
        if way == 0 {
            if start <= low || start >= high {
                return false;
            }
            continue;
        }
        let at = |v: Nm| (v - start) as f64 / way as f64;
        let (one, other) = (at(low), at(high));
        (from, to) = (from.max(one.min(other)), to.min(one.max(other)));
    }
    from < to
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cut_out_in_a_part_beside_the_board_is_not_board() {
        let layer = |kind| Layer {
            name: "".into(),
            title: None,
            kind,
            side: Side::Top,
        };
        let shape = |kind| Shape {
            kind,
            width: 0,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let slotted = Footprint {
            place: Placement {
                at: Point::mm(-900.0, 0.0),
                angle: 0.0,
            },
            shapes: vec![shape(ShapeKind::Circle {
                centre: Point::ZERO,
                radius: MM,
            })],
            pads: vec![Pad {
                at: Point::mm(5.0, 0.0),
                size: (MM, MM),
                ..Pad::default()
            }],
            ..Footprint::default()
        };
        let size = Rect::around([Point::ZERO, Point::mm(50.0, 30.0)]);
        let board = Board {
            layers: std::sync::Arc::new(vec![layer(LayerKind::Edge)]),
            shapes: std::sync::Arc::new(vec![shape(ShapeKind::Rect {
                a: size.min,
                b: size.max,
                radius: 0,
            })]),
            footprints: std::sync::Arc::new(vec![std::sync::Arc::new(slotted)]),
            ..Board::default()
        };
        let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Default::default());
        let ground = Ground::new(&rules, BoardEdge::new(&board), &HashSet::from([0]));
        assert_eq!((ground.bounds, ground.sides.len()), (size, 4));
    }

    #[test]
    fn a_line_along_a_box_does_not_go_through_it() {
        let r = Rect::around([Point::ZERO, Point::new(10, 10)]);
        let through = |a: (Nm, Nm), b: (Nm, Nm)| passes_through(&(Point::new(a.0, a.1), Point::new(b.0, b.1)), &r);
        assert!(through((-5, 5), (15, 5)) && through((5, 5), (6, 6)) && through((-1, 5), (5, 11)));
        assert!(!through((0, -5), (0, 15)) && !through((10, 0), (10, 10)) && !through((-5, 10), (20, 10)));
        assert!(!through((-6, 5), (5, 16)) && !through((11, 0), (11, 10)));
    }
}

//! A slow and simple judge of a board: what copper it has, how far any two pieces are apart, and what is joined.
//!
//! - `shape`: lines with a width and areas, and the distance between them
//! - `gaps`: whether the checks tell of all that is too near, and of nothing else
//! - `opens`: whether the same things count as joined
//!
//! It shares no code for shapes and no index with the crates that it judges. The limits are those that
//! `ecad-rules` answers with, as KiCad's results guard these.

// Each test has its own need of this.
#![allow(dead_code)]

pub mod gaps;
pub mod opens;
pub mod shape;

use ecad_model::*;
use ecad_rules::ItemId;
use shape::{Blob, Spot, arc, curve};

use crate::dice::Dice;

/// One piece of copper, or of the wall of a hole.
pub struct Piece {
    pub id: ItemId,
    /// Which filled piece of a zone it is.
    pub part: usize,
    pub net: NetId,
    pub layers: LayerSet,
    /// On which of its layers there is no more than the wall of its hole.
    pub walls: LayerSet,
    /// Through which layers its hole goes.
    pub drilled: LayerSet,
    /// Where machining left only a wider hole of it.
    pub cut: LayerSet,
    is_plated: bool,
    /// Layers where it looks the same, with what it is there.
    copper: Vec<(LayerSet, Vec<Blob>)>,
    hole: Option<Blob>,
    bounds: [f64; 4],
}

impl Piece {
    fn new(id: ItemId, net: NetId, layers: LayerSet, copper: Vec<Blob>) -> Self {
        Self::with_looks(id, net, vec![(layers, copper)])
    }

    fn with_looks(id: ItemId, net: NetId, copper: Vec<(LayerSet, Vec<Blob>)>) -> Self {
        let mut piece = Self {
            id,
            part: 0,
            net,
            layers: LayerSet(copper.iter().fold(0, |all, (on, _)| all | on.0)),
            walls: LayerSet::default(),
            drilled: LayerSet::default(),
            cut: LayerSet::default(),
            is_plated: false,
            copper: Vec::new(),
            hole: None,
            bounds: [f64::MAX, f64::MAX, f64::MIN, f64::MIN],
        };
        let blobs = copper.iter().flat_map(|(_, blobs)| blobs);
        blobs.for_each(|blob| piece.reach(blob.bounds()));
        Self { copper, ..piece }
    }

    fn reach(&mut self, [a, b, c, d]: [f64; 4]) {
        let [e, f, g, h] = self.bounds;
        self.bounds = [e.min(a), f.min(b), g.max(c), h.max(d)];
    }

    pub fn all_layers(&self) -> LayerSet {
        LayerSet(self.layers.0 | self.walls.0)
    }

    fn on(&self, layer: LayerId) -> &[Blob] {
        match self.copper.iter().find(|(on, _)| on.contains(layer)) {
            Some((_, copper)) => copper,
            None => self.hole.as_slice(),
        }
    }

    fn blobs(&self) -> impl Iterator<Item = &Blob> {
        self.copper.iter().flat_map(|(_, blobs)| blobs)
    }

    /// Puts what machining leaves in place of what was there.
    fn cut(&mut self, board: &Board, machining: &Option<Box<Machining>>, at: Spot) {
        for layer in self.all_layers().iter() {
            let Some(width) = board.milled(machining.as_deref(), layer) else {
                continue;
            };
            let hole = Blob::disc(at, width as f64 / 2.0);
            self.reach(hole.bounds());
            self.copper.iter_mut().for_each(|(on, _)| on.0 &= !(1 << layer.0));
            self.copper.push((one(layer), vec![hole]));
            self.walls.0 &= !(1 << layer.0);
            self.layers.insert(layer);
            self.cut.insert(layer);
        }
    }

    /// How far apart the two are on a layer that both are on, if that is less than `limit`.
    pub fn gap(&self, other: &Self, layer: LayerId, limit: f64) -> Option<f64> {
        let ([a, b, c, d], [e, f, g, h]) = (self.bounds, other.bounds);
        if (e - c).max(a - g).max(f - d).max(b - h) >= limit {
            return None;
        }
        let pairs = self
            .on(layer)
            .iter()
            .flat_map(|a| other.on(layer).iter().map(move |b| a.gap(b, limit)));
        pairs.min_by(f64::total_cmp).filter(|&gap| gap < limit)
    }

    /// The same whatever the layers.
    pub fn gap_anywhere(&self, other: &Self, limit: f64) -> Option<f64> {
        let pairs = self.blobs().flat_map(|a| other.blobs().map(move |b| a.gap(b, limit)));
        pairs.min_by(f64::total_cmp).filter(|&gap| gap < limit)
    }

    /// Some place on its rim, or in the middle of a line.
    pub fn middle(&self, dice: &mut Dice) -> Point {
        let paths: Vec<&Spot> = self.blobs().flat_map(|blob| &blob.path).collect();
        let [a, b] = [0, 1].map(|_| paths[dice.below(paths.len())]);
        Point::new(((a.0 + b.0) / 2.0) as Nm, ((a.1 + b.1) / 2.0) as Nm)
    }

    /// How far the copper of `other` is from the hole of this one, if that is less than `limit`.
    pub fn hole_gap(&self, other: &Self, layer: LayerId, limit: f64) -> Option<f64> {
        let hole = self
            .hole
            .as_ref()
            .filter(|_| self.drilled.contains(layer) && other.layers.contains(layer))?;
        let gaps = other.on(layer).iter().map(|copper| hole.gap(copper, limit));
        gaps.min_by(f64::total_cmp).filter(|&gap| gap < limit)
    }

    /// The least gap where touching would join the two. A pad without a plated hole counts on its first layer
    /// alone, and no area joins what is cut away.
    pub fn joint(&self, other: &Self) -> Option<f64> {
        let layers = |piece: &Self| match piece.id {
            ItemId::Pad(..) if !piece.is_plated => piece.layers.iter().take(1).collect(),
            _ => piece.all_layers(),
        };
        let cut = |piece: &Self, by: &Self| match by.id {
            ItemId::Zone(_) => piece.cut.0,
            _ => 0,
        };
        let on = layers(self).0 & layers(other).0 & !cut(self, other) & !cut(other, self);
        let gaps = LayerSet(on).iter();
        gaps.filter_map(|layer| self.gap(other, layer, 1000.0))
            .min_by(f64::total_cmp)
    }
}

/// Every two pieces that are less than `reach` apart from left to right, as places in the list.
pub fn pairs_within(pieces: &[&Piece], reach: f64) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..pieces.len()).collect();
    order.sort_by(|&a, &b| pieces[a].bounds[0].total_cmp(&pieces[b].bounds[0]));
    let mut pairs = Vec::new();
    for (n, &a) in order.iter().enumerate() {
        let is_near = |b: &&usize| pieces[**b].bounds[0] - pieces[a].bounds[2] < reach;
        let near = order[n + 1..].iter().take_while(is_near);
        let is_apart = |b: usize| {
            let ([_, b, _, d], [_, f, _, h]) = (pieces[a].bounds, pieces[b].bounds);
            (f - d).max(b - h) >= reach
        };
        pairs.extend(near.filter(|&&b| !is_apart(b)).map(|&b| (a.min(b), a.max(b))));
    }
    pairs
}

fn spot(p: Point) -> Spot {
    (p.x as f64, p.y as f64)
}

/// All copper of a board but its texts.
pub fn pieces(board: &Board) -> Vec<Piece> {
    let copper: LayerSet = board.copper().collect();
    let mut all = Vec::new();
    for (n, track) in board.tracks.iter().enumerate() {
        all.push(self::track(ItemId::Track(n as u32), track));
    }
    for (n, via) in board.vias.iter().enumerate() {
        all.push(self::via(ItemId::Via(n as u32), board, via));
    }
    let shapes = board.shapes.iter().enumerate();
    let shapes = shapes.filter(|(_, shape)| copper.contains(shape.layer));
    all.extend(shapes.map(|(n, shape)| self::shape(ItemId::Shape(n as u32), shape)));
    all.extend((0..board.zones.len()).flat_map(|n| fills(board, n)));
    for (f, footprint) in board.footprints.iter().enumerate() {
        let pads = footprint.pads.iter().enumerate();
        all.extend(pads.filter_map(|(n, pad)| self::pad(ItemId::Pad(f as u32, n as u32), board, footprint, pad)));
    }
    all
}

/// A drawing on the board itself.
pub fn shape(id: ItemId, shape: &Shape) -> Piece {
    Piece::new(id, shape.net, one(shape.layer), drawn(shape, &|p| p))
}

/// The filled pieces of a zone.
pub fn fills(board: &Board, n: usize) -> Vec<Piece> {
    let zone = &board.zones[n];
    let fills = zone.fills.iter().enumerate().filter(|(_, fill)| fill.outline.len() > 2);
    let piece = |(part, fill): (usize, &ZoneFill)| {
        let area = Blob::area(fill.outline.iter().map(|&p| spot(p)).collect(), 0.0);
        let piece = Piece::new(ItemId::Zone(n as u32), zone.net, one(fill.layer), vec![area]);
        Piece { part, ..piece }
    };
    fills.map(piece).collect()
}

fn one(layer: LayerId) -> LayerSet {
    std::iter::once(layer).collect()
}

pub fn track(id: ItemId, track: &Track) -> Piece {
    let path = match track.shape {
        TrackShape::Line { start, end } => vec![spot(start), spot(end)],
        TrackShape::Arc(a) => arc(spot(a.start), spot(a.mid), spot(a.end)),
    };
    let copper = Blob::stroke(path, track.width as f64 / 2.0);
    Piece::new(id, track.net, one(track.layer), vec![copper])
}

pub fn via(id: ItemId, board: &Board, via: &Via) -> Piece {
    let ring = |size: Nm| vec![Blob::disc(spot(via.at), size as f64 / 2.0)];
    let special = via.others.iter().fold(0, |all, (layers, _)| all | layers.0);
    let others = via.others.iter();
    let others = others.map(|&(layers, size)| (LayerSet(layers.0 & via.pads.0), ring(size)));
    let usual = (LayerSet(via.pads.0 & !special), ring(via.size));
    let mut piece = Piece::with_looks(id, via.net, std::iter::once(usual).chain(others).collect());
    let span: LayerSet = (via.span.0.0..=via.span.1.0).map(LayerId).collect();
    piece.walls = LayerSet(span.0 & !via.pads.0);
    piece.drilled = span;
    piece.hole = Some(Blob::disc(spot(via.at), via.drill as f64 / 2.0));
    piece.cut(board, &via.machining, spot(via.at));
    piece
}

/// `None` without copper.
pub fn pad(id: ItemId, board: &Board, footprint: &Footprint, pad: &Pad) -> Option<Piece> {
    let copper: LayerSet = board.copper().collect();
    let turned = |degrees: f64, (x, y): Spot| {
        // Anticlockwise on a screen where y points down.
        let (sin, cos) = degrees.to_radians().sin_cos();
        (x * cos + y * sin, y * cos - x * sin)
    };
    let (x, y) = turned(footprint.place.angle, spot(pad.at));
    let hole = (x + footprint.place.at.x as f64, y + footprint.place.at.y as f64);
    let put = |at: Spot, p: Spot| {
        let (x, y) = turned(pad.angle, p);
        (at.0 + x, at.1 + y)
    };
    let look = |shape: &PadShape, size: (Nm, Nm), offset: Point| {
        let middle = put(hole, spot(offset));
        shape_of(shape, (size.0 as f64, size.1 as f64), &|p| put(middle, p))
    };
    let on = pad.layers.0 & copper.0;
    let special = pad.others.iter().fold(0, |all, other| all | other.layers.0);
    let others = pad.others.iter();
    let others = others.map(|o| (LayerSet(o.layers.0 & on), look(&o.shape, o.size, o.offset)));
    let usual = (LayerSet(on & !special), look(&pad.shape, pad.size, pad.offset));
    let mut piece = Piece::with_looks(id, pad.net, std::iter::once(usual).chain(others).collect());
    let middle_of_hole = hole;
    if let Some((w, h)) = pad.drill {
        piece.drilled = copper;
        let hole = oval((w as f64, h as f64), &|p| put(hole, p));
        piece.reach(hole.bounds());
        piece.hole = Some(hole);
    }
    // One without its hole is told as such, and else it is as good as joined through all layers.
    piece.is_plated = pad.kind == PadKind::Through;
    if piece.is_plated && pad.drill.is_some() {
        piece.walls = LayerSet(copper.0 & !pad.layers.0);
    }
    piece.cut(board, &pad.machining, middle_of_hole);
    (piece.layers.0 | piece.drilled.0 != 0).then_some(piece)
}

/// From a pad's own coordinates to the board's.
type Put<'a> = &'a dyn Fn(Spot) -> Spot;

fn oval((w, h): Spot, put: Put) -> Blob {
    let (x, y) = ((w - h).max(0.0) / 2.0, (h - w).max(0.0) / 2.0);
    Blob::stroke(vec![put((-x, -y)), put((x, y))], w.min(h) / 2.0)
}

fn shape_of(shape: &PadShape, (w, h): Spot, put: Put) -> Vec<Blob> {
    let short = w.min(h);
    let area = |corners: Vec<Spot>, radius: f64| vec![Blob::area(corners.into_iter().map(put).collect(), radius)];
    let square = |w: f64, h: f64| vec![(-w, -h), (w, -h), (w, h), (-w, h)];
    match shape {
        PadShape::Circle => vec![Blob::disc(put((0.0, 0.0)), w / 2.0)],
        PadShape::Oval => vec![oval((w, h), put)],
        PadShape::Rect => area(square(w / 2.0, h / 2.0), 0.0),
        PadShape::RoundRect { ratio } => {
            let round = ratio.clamp(0.0, 0.5) * short;
            area(square(w / 2.0 - round, h / 2.0 - round), round)
        }
        PadShape::Trapezoid { delta } => {
            let (dx, dy) = (delta.x as f64 / 2.0, delta.y as f64 / 2.0);
            let (w, h) = (w / 2.0, h / 2.0);
            area(
                vec![(-w - dy, h + dx), (w + dy, h - dx), (w - dy, dx - h), (dy - w, -h - dx)],
                0.0,
            )
        }
        PadShape::Chamfered { ratio, round, corners } => area(
            chamfered((w / 2.0, h / 2.0), ratio * short, round * short, corners),
            0.0,
        ),
        PadShape::Custom { rect, parts } => {
            let anchor = match rect {
                true => area(square(w / 2.0, h / 2.0), 0.0),
                false => vec![Blob::disc(put((0.0, 0.0)), w / 2.0)],
            };
            let parts = parts.iter().flat_map(|part| drawn(part, put));
            anchor.into_iter().chain(parts).collect()
        }
    }
}

/// Corners from the top left on, clockwise as seen on the screen.
fn chamfered((w, h): Spot, cut: f64, round: f64, is_cut: &[bool; 4]) -> Vec<Spot> {
    let quarter = std::f64::consts::FRAC_PI_2;
    let corner = |n: usize| {
        let (x, y) = [(-w, -h), (w, -h), (w, h), (-w, h)][n];
        let by = if is_cut[n] { cut } else { round };
        let middle = (x - by * x.signum(), y - by * y.signum());
        let whole = curve(middle, by, (n as f64 + 2.0) * quarter, quarter);
        match is_cut[n] {
            true => vec![whole[0], whole[whole.len() - 1]],
            false => whole,
        }
    };
    (0..4).flat_map(corner).collect()
}

fn drawn(shape: &Shape, place: Put) -> Vec<Blob> {
    let put = |p: Point| place(spot(p));
    let radius = shape.width as f64 / 2.0;
    let is_filled = shape.fill != Fill::None;
    let closed = |path: Vec<Spot>| {
        let mut rim = path.clone();
        rim.push(path[0]);
        match is_filled {
            true => vec![Blob::area(path, radius)],
            false => vec![Blob::stroke(rim, radius)],
        }
    };
    match &shape.kind {
        ShapeKind::Line { start, end } => vec![Blob::stroke(vec![put(*start), put(*end)], radius)],
        ShapeKind::Arc(a) => vec![Blob::stroke(arc(put(a.start), put(a.mid), put(a.end)), radius)],
        ShapeKind::Circle { centre, radius } => closed(curve(put(*centre), *radius as f64, 0.0, std::f64::consts::TAU)),
        ShapeKind::Rect { a, b, radius } => {
            let (a, b) = (spot(*a), spot(*b));
            let middle = ((a.0 + b.0) / 2.0, (a.1 + b.1) / 2.0);
            let half = ((a.0 - b.0).abs() / 2.0, (a.1 - b.1).abs() / 2.0);
            let round = (*radius as f64).min(half.0).min(half.1);
            let rim = chamfered(half, 0.0, round, &[false; 4]).into_iter();
            closed(rim.map(|(x, y)| place((x + middle.0, y + middle.1))).collect())
        }
        ShapeKind::Polygon(rings) => rings
            .iter()
            .flat_map(|ring| closed(ring.iter().map(|&p| put(p)).collect()))
            .collect(),
        ShapeKind::Bezier([a, b, c, d]) => {
            let at = |t: f64| {
                let (u, [a, b, c, d]) = (1.0 - t, [*a, *b, *c, *d].map(put));
                let mix = |a: f64, b: f64, c: f64, d: f64| {
                    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                };
                (mix(a.0, b.0, c.0, d.0), mix(a.1, b.1, c.1, d.1))
            };
            vec![Blob::stroke(
                (0..=500).map(|n| at(f64::from(n) / 500.0)).collect(),
                radius,
            )]
        }
    }
}

//! The tracks of a net as lines that one can go along.

use ecad_model::{LayerId, Point};

use crate::impedance::{AlongNet, Piece};

/// One track, cut where its impedance changes. Lengths are in nanometres.
pub(super) struct Strand {
    pub layer: LayerId,
    /// Half of its width.
    pub half: f64,
    pub pieces: Vec<Piece>,
    /// How far down the track each piece ends.
    ends: Vec<f64>,
}

impl Strand {
    pub fn all(along: &AlongNet) -> Vec<Self> {
        let tracks = along.pieces.chunk_by(|a, b| a.track == b.track);
        tracks.map(Self::new).collect()
    }

    fn new(pieces: &[Piece]) -> Self {
        let mut length = 0.0;
        let end = |piece: &Piece| {
            length += piece.from.distance(piece.to);
            length
        };
        Self {
            layer: pieces[0].layer,
            half: pieces[0].width as f64 / 2.0,
            ends: pieces.iter().map(end).collect(),
            pieces: pieces.to_vec(),
        }
    }

    pub fn length(&self) -> f64 {
        self.ends.last().copied().unwrap_or(0.0)
    }

    /// Each piece with where it begins and ends.
    fn placed(&self) -> impl Iterator<Item = (&Piece, f64, f64)> {
        let begins = [0.0].into_iter().chain(self.ends.iter().copied());
        self.pieces
            .iter()
            .zip(begins.zip(&self.ends))
            .map(|(p, (from, &to))| (p, from, to))
    }

    /// The place on its middle line that is nearest to a point, and how far off that is.
    pub fn nearest(&self, point: Point) -> (f64, f64) {
        let one = |(piece, from, to): (&Piece, f64, f64)| {
            let (share, off) = from_line(point, piece.from, piece.to);
            (from + (to - from) * share, off)
        };
        let nearest = self.placed().map(one).min_by(|a, b| a.1.total_cmp(&b.1));
        nearest.unwrap_or((0.0, f64::INFINITY))
    }

    /// The point so far down it.
    pub fn at(&self, along: f64) -> Point {
        let piece = self.placed().find(|(_, _, to)| along <= *to);
        match piece {
            Some((piece, from, to)) => between(piece.from, piece.to, (along - from) / (to - from).max(1.0)),
            None => self.pieces[self.pieces.len() - 1].to,
        }
    }

    /// Where its middle line crosses that of another, on both.
    pub fn crossings(&self, other: &Self) -> Vec<[f64; 2]> {
        let mut out = vec![];
        for (a, from, to) in self.placed() {
            for (b, start, end) in other.placed() {
                if let Some([on_a, on_b]) = crossing([a.from, a.to], [b.from, b.to]) {
                    out.push([from + (to - from) * on_a, start + (end - start) * on_b]);
                }
            }
        }
        out
    }

    /// The pieces between two places on it, cut to fit.
    pub fn part(&self, from: f64, to: f64) -> impl Iterator<Item = Piece> {
        let cut = move |(piece, begin, end): (&Piece, f64, f64)| {
            let (a, b) = (from.max(begin), to.min(end));
            let at = |along: f64| between(piece.from, piece.to, (along - begin) / (end - begin));
            (b > a).then(|| Piece {
                from: at(a),
                to: at(b),
                ..*piece
            })
        };
        self.placed().filter_map(cut)
    }
}

fn between(from: Point, to: Point, share: f64) -> Point {
    let part = |a: i64, b: i64| a + ((b - a) as f64 * share).round() as i64;
    Point::new(part(from.x, to.x), part(from.y, to.y))
}

/// How far along a straight line its nearest place to a point is, from 0 to 1, and how far off the point is.
pub(super) fn from_line(point: Point, from: Point, to: Point) -> (f64, f64) {
    let (x, y) = ((to.x - from.x) as f64, (to.y - from.y) as f64);
    let (u, v) = ((point.x - from.x) as f64, (point.y - from.y) as f64);
    let long = x * x + y * y;
    let share = if long > 0.0 {
        ((x * u + y * v) / long).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (share, (u - x * share).hypot(v - y * share))
}

/// Where two straight lines cross, as shares of both.
fn crossing(a: [Point; 2], b: [Point; 2]) -> Option<[f64; 2]> {
    let way = |line: [Point; 2]| [(line[1].x - line[0].x) as f64, (line[1].y - line[0].y) as f64];
    let (one, two) = (way(a), way(b));
    let apart = way([a[0], b[0]]);
    let turn = |p: [f64; 2], q: [f64; 2]| p[0] * q[1] - p[1] * q[0];
    let whole = turn(one, two);
    let shares = [turn(apart, two) / whole, turn(apart, one) / whole];
    (whole != 0.0 && shares.iter().all(|share| (0.0..=1.0).contains(share))).then_some(shares)
}

//! The way of a supply through the board, as a person draws it: one run to what is furthest first, and short branches
//! off it to all the rest. Joined the nearest first, it would creep from part to part through the middle.

use ecad_model::{Nm, Point};

use crate::many::bargain::rounds::Net;
use crate::many::nets::task::Piece;
use crate::many::search::join::{Limits, Search};
use crate::many::widths::chain::Necks;

/// What is nearer to the run than this hangs on a branch.
const BRANCH: Nm = 8_000_000;

impl Search<'_> {
    /// Joins the pieces of a net, each that is far from the run by the cheapest way on the whole board.
    pub fn run(&mut self, n: usize, limits: Limits) -> Net {
        let line = &self.ground.lines[n];
        // The ways of a net that passes a part hang on each other's order.
        let Some(first) = outermost(&line.pieces).filter(|_| line.passed.is_none()) else {
            return self.whole(n, limits);
        };
        let grid = self.ground.grid.clone();
        let mut left: Vec<usize> = (0..line.pieces.len()).filter(|&piece| piece != first).collect();
        let (mut net, mut tree) = (Net::default(), line.pieces[first].spots());
        let (mut at, mut without) = (line.pieces[first].at.clone(), Vec::new());
        loop {
            let far = |&piece: &usize| distance(&line.pieces[piece].at, &at);
            let furthest = (0..left.len()).max_by(|&a, &b| far(&left[a]).total_cmp(&far(&left[b])));
            let Some(next) = furthest.filter(|&next| far(&left[next]) > BRANCH as f64) else {
                break;
            };
            let piece = left.remove(next);
            let to = &line.pieces[piece];
            let necks = Necks::new(line, &grid, &net.ways);
            // Looked for near the two ends first, it would never get out to the edge.
            let has = (&net.ways[..], &necks, &[][..]);
            // The branches and all other nets go by the run.
            let limits = Limits {
                is_careful: true,
                ..limits
            };
            let way = self.within(n, &tree.places, &to.spots(), grid.all(), limits, has);
            let Some(way) = way else {
                without.push(piece);
                continue;
            };
            at.extend(
                way.places()
                    .step_by(way.0.len() / 40 + 1)
                    .map(|place| grid.point_of(place)),
            );
            at.extend(&to.at);
            tree.places.extend(way.places());
            tree.add(to);
            net.ways.push(way);
        }
        left.append(&mut without);
        self.grow(n, net, (tree, at), left, limits, &[])
    }
}

/// The piece that is furthest from any other.
fn outermost(pieces: &[Piece]) -> Option<usize> {
    let pairs = (0..pieces.len()).flat_map(|a| (0..a).map(move |b| (a, b)));
    let far = |&(a, b): &(usize, usize)| distance(&pieces[a].at, &pieces[b].at);
    pairs.max_by(|a, b| far(a).total_cmp(&far(b))).map(|(a, _)| a)
}

fn distance(some: &[Point], others: &[Point]) -> f64 {
    let pairs = some.iter().flat_map(|a| others.iter().map(|b| a.distance(*b)));
    pairs.fold(f64::MAX, f64::min)
}

//! The supplies first, as a person lays them out: broad and straight, where the fewest others want to go. Then they stay,
//! and the others go round them.
//!
//! The first round has every net on its shortest way, which nobody could lay, but tells how full each part of the board
//! gets. Chips are planned in that order too: how much wants to go through each square, then the way of each net
//! through the squares, then its track.

use crate::many::bargain::rounds::{Net, Try};
use crate::many::bargain::tries::TURN;
use crate::many::board::grid::Grid;
use crate::many::search::join::Limits;
use crate::many::search::way::Way;

/// The side of the squares that ways are counted in.
const SQUARE: f64 = 1.0e6;
/// How many times more a step costs for each track that wants through its square on the same layer.
const CROWD: f32 = 1.0;
/// How many times more a step costs well inside the board than along its edge, where nobody else wants to go.
const INLAND: f32 = 5.0;
/// How far from the edge a supply may run and still be along it, and how much further in it costs the whole of that.
const LANE: f32 = 2.0e6;
const DEEP: f32 = 5.0e6;
/// How many times more a step costs round a large chip, where its signals go down. So a supply goes straight in to each
/// pad and not round the chip along its pins.
const ROUND_CHIP: f32 = 10.0;
/// What being where another supply is costs.
const PRESSURE: f32 = 50.0;

/// How many tracks want through each square of each layer.
struct Demand {
    side: i32,
    width: i32,
    height: i32,
    tracks: Vec<f32>,
}

impl Demand {
    fn new(grid: &Grid) -> Self {
        let side = ((SQUARE / grid.step as f64) as i32).max(1);
        let (width, height) = (grid.width / side + 1, grid.height / side + 1);
        Self {
            side,
            width,
            height,
            tracks: vec![0.0; (width * height) as usize * grid.layers.len()],
        }
    }

    fn at(&self, layer: usize, x: i32, y: i32) -> usize {
        layer * (self.width * self.height) as usize + (y * self.width + x) as usize
    }

    fn add(&mut self, grid: &Grid, way: &Way) {
        for place in way.places() {
            let (layer, x, y) = grid.split(place);
            let at = self.at(layer, x / self.side, y / self.side);
            // One that goes straight through counts as one.
            self.tracks[at] += 1.0 / self.side as f32;
        }
    }

    /// The same with each square and those round it as one, as a track beside a crowd is in its way too.
    fn spread(&self, layers: usize) -> Vec<f32> {
        let mut out = vec![0.0; self.tracks.len()];
        for layer in 0..layers {
            for y in 0..self.height {
                for x in 0..self.width {
                    let near = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (x + dx, y + dy)));
                    let near = near.filter(|&(x, y)| (0..self.width).contains(&x) && (0..self.height).contains(&y));
                    let (sum, count) = near.fold((0.0, 0), |(sum, count), (x, y)| {
                        (sum + self.tracks[self.at(layer, x, y)], count + 1)
                    });
                    out[self.at(layer, x, y)] = sum / count as f32;
                }
            }
        }
        out
    }
}

impl Try<'_> {
    /// Lays the supplies of the board where the fewest others want to go, and has them stay there.
    pub fn settle_supplies(&mut self) {
        let supplies: Vec<usize> = (0..self.nets.len())
            .filter(|&n| self.ground.trunks.has(self.ground.lines[n].own.net))
            .collect();
        if supplies.is_empty() {
            return;
        }
        let grid = self.ground.grid.clone();
        let mut demand = Demand::new(&grid);
        let others = (0..self.nets.len()).filter(|n| !supplies.contains(n));
        let others: Vec<(usize, Net)> = others.map(|n| (n, self.nets[n].clone())).collect();
        for (_, net) in &others {
            net.ways.iter().for_each(|way| demand.add(&grid, way));
        }
        for &(n, _) in &others {
            self.set(n, Net::default());
        }
        let crowd = demand.spread(grid.layers.len());
        let turn = std::mem::replace(&mut self.prices.turn, TURN.1);
        for &n in &supplies {
            self.make_dear(n, &demand, &crowd);
            let own = &self.ground.lines[n].own;
            self.traffic.remove(own, &self.nets[n].ways);
            let limits = Limits {
                pressure: Some(PRESSURE),
                ..Limits::default()
            };
            // A run that somebody drew already is joined the shortest way.
            self.nets[n] = match self.ground.lines[n].has_tracks() {
                true => self.search().whole(n, limits),
                false => self.search().run(n, limits),
            };
            self.traffic.add(own, &self.nets[n].ways);
        }
        self.traffic.history.fill(0.0);
        self.prices.turn = turn;
        for (n, net) in others {
            self.set(n, net);
        }
        self.stays = supplies.into_iter().collect();
    }

    /// Makes the places dear that a supply ought to leave to others: where many want through, and well inside the board.
    fn make_dear(&mut self, n: usize, demand: &Demand, crowd: &[f32]) {
        let grid = &self.ground.grid;
        let (line, trunks) = (&self.ground.lines[n], &self.ground.trunks);
        // The run of one that has tracks already is there, and the rest goes to it the shortest way.
        let inland = if line.has_tracks() { 0.0 } else { INLAND };
        for (at, history) in self.traffic.history.iter_mut().enumerate() {
            let (layer, x, y) = grid.split(at as u32);
            let to_edge = x.min(y).min(grid.width - 1 - x).min(grid.height - 1 - y) as f32 * grid.step as f32;
            let deep = ((to_edge - LANE) / DEEP).clamp(0.0, 1.0);
            let crowd = crowd[demand.at(layer, x / demand.side, y / demand.side)];
            let is_round_chip = trunks.is_round_chip(grid.layers[layer], grid.point_of(at as u32));
            let round_chip = if is_round_chip { ROUND_CHIP } else { 0.0 };
            *history = line.own.weight * (CROWD * crowd + inland * deep + round_chip);
        }
    }
}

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
        if supplies.is_empty() || crate::zz("ahead", 1.0) == 0.0 {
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
        let mut crowd = demand.spread(grid.layers.len());
        // zz: what wants through on other layers counts too
        let squares = (demand.width * demand.height) as usize;
        let cross = crate::zz("cross", 0.0) as f32;
        for square in 0..squares {
            let all: f32 = (0..grid.layers.len()).map(|l| crowd[l * squares + square]).sum();
            for l in 0..grid.layers.len() {
                let own = crowd[l * squares + square];
                crowd[l * squares + square] = own + cross * (all - own);
            }
        }
        let price = CROWD * crate::zz("crowd", 1.0) as f32;
        let (edge, lane) = (crate::zz("edge", 0.0) as f32, crate::zz("lane", 2.0) as f32 * 1.0e6);
        let turn = std::mem::replace(&mut self.prices.turn, TURN.1 * crate::zz("turn", 1.0) as f32);
        for &n in &supplies {
            let weight = self.ground.lines[n].own.weight;
            // The run of one that has tracks already is there, and the rest goes to it the shortest way.
            let edge = if self.ground.lines[n].has_tracks() { 0.0 } else { edge };
            for (at, history) in self.traffic.history.iter_mut().enumerate() {
                let (layer, x, y) = grid.split(at as u32);
                let to_edge = x.min(y).min(grid.width - 1 - x).min(grid.height - 1 - y) as f32 * grid.step as f32;
                let inland = ((to_edge - lane) / 5.0e6).clamp(0.0, 1.0);
                *history = weight * (price * crowd[demand.at(layer, x / demand.side, y / demand.side)] + edge * inland);
            }
            let own = &self.ground.lines[n].own;
            self.traffic.remove(own, &self.nets[n].ways);
            let limits = Limits {
                pressure: Some(PRESSURE),
                ..Limits::default()
            };
            self.nets[n] = self.search().whole(n, limits);
            self.traffic.add(own, &self.nets[n].ways);
        }
        self.traffic.history.fill(0.0);
        self.prices.turn = turn;
        if let Ok(path) = std::env::var("ZZ_PLAN") {
            use std::fmt::Write;
            let mut out = String::new();
            for (kind, n, net) in supplies
                .iter()
                .map(|&n| ("S", n, &self.nets[n]))
                .chain(others.iter().map(|(n, net)| ("O", *n, net)))
            {
                for way in &net.ways {
                    let _ = write!(out, "{kind} {}", self.ground.lines[n].own.net.0);
                    for step in &way.0 {
                        let (l, x, y) = grid.split(step.place());
                        let p = grid.point_of(step.place());
                        let _ = (x, y);
                        let _ = write!(out, " {l},{},{},{}", p.x, p.y, u8::from(step.is_narrow()));
                    }
                    out.push('\n');
                }
            }
            let _ = std::fs::write(path, out);
            std::process::exit(0);
        }
        for (n, net) in others {
            self.set(n, net);
        }
        self.stays = supplies.into_iter().collect();
    }
}

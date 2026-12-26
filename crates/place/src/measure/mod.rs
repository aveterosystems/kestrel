//! How good a layout is.
//!
//! - `crowding`: whether there is room for the tracks
//! - `overlaps`: what the project's rules say of where parts are

mod crowding;
mod overlaps;

use ecad_model::{Nm, mm};
use ecad_rules::{BoardEdge, Rules};

use crate::anneal::{Anneal, Line, Weights, crossings};
use crate::dice::Dice;
use crate::request::{Error, Request};
use crate::scene::{Scene, Spot, half_round, units};
use crate::wish::Wish;
pub(crate) use overlaps::overlaps;

/// How good a layout is. Nets with a copper area count in none of these, as that joins them wherever they are.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Measures {
    /// Half the way round the pins of each net, all added up: the usual estimate of the length of the tracks.
    pub wire_length: Nm,
    /// How many pairs of the straight lines that join the pins cross, where both could be on one layer.
    pub crossings: usize,
    /// Parts that overlap, are off the board, or are where the rules forbid them.
    pub overlaps: usize,
    pub wishes: Vec<Met>,
    /// The share of the room for tracks that the busiest twentieth of the board needs. Above 1 it cannot be routed as
    /// it is, and from about 0.5 it is hard.
    pub crowding: f64,
    /// All of it in one figure, in millimetres of wire. Less is better.
    pub score: f64,
}

/// How well a wish is met.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Met {
    /// Its place in the list of wishes. Wishes about sides and turns are always met and not in here.
    pub wish: usize,
    /// How far off it is. For a loop, the side of a square as large as the loop.
    pub off: Nm,
}

/// What layouts are compared by. A crossing costs about the way to a via and back.
pub(crate) const USUAL: Weights = Weights {
    over: 20.0,
    crossing: 1.5,
    halo: 0.5,
    tidy: 0.5,
    wish: 1.0,
};

/// Measures the board as it is, with all its parts, to compare a layout with it.
pub fn measure(rules: &Rules, wishes: &[Wish]) -> Result<Measures, Error> {
    let request = Request {
        wishes: wishes.to_vec(),
        ..Request::new(rules)
    };
    let edge = BoardEdge::new(rules.board());
    let mut units = units(&request, &edge);
    units.iter_mut().for_each(|unit| unit.moves = true);
    let scene = Scene::new(&request, rules, &units, Some(edge));
    let mut measures = measured(&scene, &scene.starts(), rules);
    measures.overlaps = overlaps(rules, |_| true);
    Ok(measures)
}

/// All but the overlaps.
pub(crate) fn measured(scene: &Scene, spots: &[Spot], rules: &Rules) -> Measures {
    let lines: Vec<Line> = scene
        .links(spots)
        .iter()
        .map(|link| Line::of(scene, link, spots))
        .collect();
    let wires = scene.wires.iter().filter(|wire| !wire.is_poured);
    let length: f64 = wires
        .map(|wire| half_round(wire.pins.iter().map(|&pin| scene.pin(pin, spots))))
        .sum();
    let wishes = scene.wants.iter().map(|want| Met {
        wish: want.wish,
        off: mm(want.off(scene, spots)),
    });
    let crowding = crowding::crowding(scene, spots, &lines, rules);
    let cost = Anneal::new(scene, spots.to_vec(), USUAL, 1.0, Dice::new(0, 0)).cost();
    Measures {
        wire_length: length as Nm,
        crossings: crossings(&lines),
        overlaps: 0,
        wishes: wishes.collect(),
        crowding,
        score: cost + (crowding - 0.4).max(0.0) * length * 1e-6,
    }
}

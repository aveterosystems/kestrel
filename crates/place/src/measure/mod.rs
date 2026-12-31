//! How good a layout is.
//!
//! - `crowding`: whether there is room for the tracks
//! - `overlaps`: what the project's rules say of where parts are

mod crowding;
mod overlaps;

use ecad_model::{Nm, mm};
use ecad_rules::{BoardEdge, Rules};

use crate::request::{Error, Request, Which};
use crate::scene::{Scene, Spot, Unit, Wire, half_round, units};
use crate::search::anneal::{Anneal, Line, MISSED, Weights, crossings, price_of_missing};
use crate::search::dice::Dice;
use crate::wish::Wish;
pub(crate) use crowding::Tracks;
pub use overlaps::clashes;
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

/// What layouts are compared by. The prices are those with which five crowded boards routed best; see
/// `docs/PLACEMENT.md`.
pub(crate) const USUAL: Weights = Weights {
    over: 20.0,
    crossing: 3.75,
    channel: 1.0,
    pins: 10.0,
    // Their room right at the pins sees to it.
    shut_in: 0.0,
    room: 4.0,
    apart: 60.0,
    drawn: 20.0,
    text: 10.0,
    tidy: 2.0,
    row: 1.0,
    wish: 2.5,
};

/// The same for the parts of a module by themselves, which are to look like one.
pub(crate) const MODULE: Weights = Weights {
    pins: 0.0,
    channel: 0.0,
    shut_in: 3.0,
    tidy: 8.0,
    row: 5.0,
    ..USUAL
};

/// Boards that need less of their room than this are routed without trouble.
const ROOMY: f64 = 0.4;

/// Measures the board as it is, with all its parts, to compare a layout with it.
pub fn measure(rules: &Rules, wishes: &[Wish]) -> Result<Measures, Error> {
    crate::steps::sides::check(rules.board(), wishes)?;
    Ok(Measures {
        overlaps: overlaps(rules, |_| true),
        ..measured(rules, wishes)
    })
}

/// All but the overlaps, for wishes that fit the board.
pub(crate) fn measured(rules: &Rules, wishes: &[Wish]) -> Measures {
    let request = Request {
        wishes: wishes.to_vec(),
        // What lies beside the board does not count.
        which: Which::Parts(Vec::new()),
        ..Request::new(rules)
    };
    let edge = BoardEdge::new(rules.board());
    let parts = units(&request, &edge).into_iter().flat_map(|unit| unit.parts);
    // The parts of a group count as any others.
    let units: Vec<Unit> = parts.map(Unit::of).collect();
    let scene = Scene::new(&request, rules, &units, Some(edge));
    let spots = &scene.starts()[..];
    let scene = &scene;
    let lines = lines(scene, spots);
    let wishes = scene.wants.iter().map(|want| Met {
        wish: want.wish,
        off: mm(want.off(scene, spots)),
    });
    Measures {
        wire_length: length(scene, spots) as Nm,
        crossings: crossings(&lines),
        overlaps: 0,
        wishes: wishes.collect(),
        crowding: crowding::crowding(scene, spots, &lines),
        score: score(scene, spots),
    }
}

/// All in one figure. Overlaps are not in it, as the rules themselves count those, and a scene only guesses at them.
pub(crate) fn score(scene: &Scene, spots: &[Spot]) -> f64 {
    let lines = lines(scene, spots);
    let weights = Weights {
        over: 0.0,
        ..scene.weights
    };
    let cost = Anneal::new(scene, spots.to_vec(), weights, 1.0, Dice::new(0, 0)).cost();
    let missed = scene.wants.iter().filter(|want| want.is_missed(scene, spots));
    let missed: f64 = missed.map(|want| (MISSED - price_of_missing(want)) * want.weight).sum();
    cost + missed + (crowding::crowding(scene, spots, &lines) - ROOMY).max(0.0) * length(scene, spots) * 1e-6
}

fn lines(scene: &Scene, spots: &[Spot]) -> Vec<Line> {
    let links = scene.links(spots);
    links.iter().map(|link| Line::of(scene, link, spots)).collect()
}

/// In nanometres, without the wires that are poured.
fn length(scene: &Scene, spots: &[Spot]) -> f64 {
    let wires = scene.wires.iter().filter(|wire| !wire.is_poured);
    let half = |wire: &Wire| half_round(wire.pins.iter().map(|&pin| scene.pin(pin, spots)));
    wires.map(half).sum()
}

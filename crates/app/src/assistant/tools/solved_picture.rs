//! What `simulate` found as pictures: where the current is densest, how warm the board gets, or where
//! the current of a switching loop runs, on each layer.

use std::collections::{BTreeMap, HashMap};

use ecad_fab::Options;
use ecad_model::{LayerId, Nm, Point, Rect};
use ecad_pdf::CopperLook;
use ecad_render::{Colour, RAMP};
use ecad_sim::{
    Map, Results,
    loops::{Loop, LoopResult},
};

use super::{
    Answer, Known,
    copper_picture::{GROUND, drawn, shown},
    picture::{ROOM, piece, program},
    writing::trimmed,
};
use crate::simulate::{FAINT, densest, densest_of, loop_name, part_name};

/// Steps of colour, which nobody can tell from a smooth run.
const STEPS: usize = 32;
/// Dots along the longer side. Colours can be told at half the size that names need, for a quarter of the cost.
const COARSE: u16 = 1000;
/// A layer whose densest place has less than this share of the densest of all has no picture.
const WORTH_SHOWING: f64 = 0.25;
/// What people call the colours of [`RAMP`].
const NAMES: [&str; 5] = ["dark blue", "violet", "pink", "orange", "yellow"];
/// Squares with less copper than this hang over the edge of it.
// shortcut: squares aren't cut along the copper, so slanting tracks get steps where the mesh is coarse; cut them if the
// assistant takes one net for another there
const COVERED: f64 = 0.3;

/// A picture for each layer that carries current, or of the warmest layer alone, as all layers of a board are about
/// as warm in one place. And what the colours mean.
pub(super) fn add(known: &Known, found: &Results, is_heat: bool, answer: &mut Answer) -> Result<(), String> {
    let maps: &[Map] = match (is_heat, &found.heat, &found.power) {
        (true, Some(heat), _) => &heat.maps,
        (false, _, Some(power)) => &power.maps,
        _ => return Ok(()),
    };
    let Some((low, top)) = range(maps, is_heat) else {
        return Ok(());
    };
    let piece = piece(known, &[])?.grown(ROOM);
    let warmest = maps.iter().max_by(|a, b| highest(a).total_cmp(&highest(b)));
    let painted = |layer| match warmest {
        Some(warmest) if is_heat && warmest.layer != layer => Vec::new(),
        _ => painted(maps, layer, is_heat, (low, top)),
    };
    let names = add_layers(known, piece, painted, answer)?;
    answer.text += &format!(
        "\nThe pictures show {} on {names}, seen from above, with x and y in mm: {}{}.",
        if is_heat {
            "the temperature in °C"
        } else {
            "the current density in A/mm²"
        },
        key(low, top, 1),
        if is_heat { "" } else { STOP }
    );
    Ok(())
}

/// The same for the current in a switching loop, close up.
pub(super) fn add_loop(known: &Known, asked: &Loop, found: &LoopResult, answer: &mut Answer) -> Result<(), String> {
    let Some((top, _)) = densest_of(found) else {
        return Ok(());
    };
    let board = &known.design.board;
    let parts = asked.switches.iter().chain(&asked.capacitors);
    let parts: Vec<String> = parts.map(|p| part_name(board, p).to_owned()).collect();
    let piece = piece(known, &parts)?.grown(ROOM);
    let painted = |layer| {
        let maps = found.maps.iter().filter(|map| map.layer == layer);
        let squares = maps.flat_map(|map| map.squares.iter().map(|s| (s.min, map.side, s.density / top)));
        by_colour(worth_showing(squares).into_iter())
    };
    let names = add_layers(known, piece, painted, answer)?;
    answer.text += &format!(
        "\nThe pictures show where the current of the loop at {} runs on {names}, in A per mm of width for 1 A, seen from \
         above, with x and y in mm: {}{STOP}.",
        loop_name(board, asked),
        key(0.0, top, 2)
    );
    Ok(())
}

/// What stands after the key when the colours stop below the highest figure and begin above the lowest.
const STOP: &str = " and more. Next to none is grey";

/// Draws a piece of each layer that has anything painted. Gives the names of those layers.
fn add_layers(
    known: &Known,
    piece: Rect,
    painted: impl Fn(LayerId) -> Vec<(Colour, Vec<Rect>)>,
    answer: &mut Answer,
) -> Result<String, String> {
    let board = &known.design.board;
    let mut names = vec![];
    for layer in shown(board) {
        let painted = painted(layer);
        if painted.is_empty() {
            continue;
        }
        let look = CopperLook {
            layer,
            piece,
            colours: &HashMap::new(),
            others: GROUND,
            open: &[],
            painted: &painted,
            options: Options::new("", program()),
        };
        answer.pictures.push(drawn(known, &look, COARSE)?);
        names.push(board.layers[layer.0 as usize].name.to_string());
    }
    Ok(names.join(", then "))
}

/// Which colour stands for which figure.
fn key(low: f64, top: f64, digits: usize) -> String {
    let figure = |step: usize| trimmed(low + (top - low) * step as f64 / (NAMES.len() - 1) as f64, digits);
    let all = (0..).zip(NAMES).map(|(step, name)| format!("{name} {}", figure(step)));
    all.collect::<Vec<_>>().join(", ")
}

/// The highest temperature on a map.
fn highest(map: &Map) -> f64 {
    map.squares().flat_map(|square| square.values).fold(f64::MIN, f64::max)
}

/// The figures where the colours begin and end.
fn range(maps: &[Map], is_heat: bool) -> Option<(f64, f64)> {
    if !is_heat {
        return densest(maps.iter()).map(|(top, _)| (0.0, top.max(1e-9)));
    }
    let all = maps.iter().flat_map(Map::squares).flat_map(|square| square.values);
    let (low, high) = all.fold((f64::MAX, f64::MIN), |(low, high), at| (low.min(at), high.max(at)));
    (low <= high).then_some((low, high.max(low + 1.0)))
}

/// The squares of a layer by their colour. Those of the copper come last, as they are drawn over the board's.
fn painted(maps: &[Map], layer: LayerId, is_heat: bool, (low, top): (f64, f64)) -> Vec<(Colour, Vec<Rect>)> {
    let mut all = vec![];
    for map in maps.iter().filter(|map| map.layer == layer) {
        let squares = map.squares().filter(|square| square.covered > COVERED);
        let shares = squares.map(|square| {
            let figure = if is_heat {
                square.values.iter().sum::<f64>() / 4.0
            } else {
                square.density
            };
            (square.min, square.side, (figure - low) / (top - low))
        });
        match is_heat {
            true => all.extend(by_colour(shares)),
            false => all.extend(by_colour(worth_showing(shares).into_iter())),
        }
    }
    all
}

/// The squares of a layer that aren't faint. None when all of them carry little.
fn worth_showing(squares: impl Iterator<Item = ([f64; 2], f64, f64)>) -> Vec<([f64; 2], f64, f64)> {
    let seen: Vec<_> = squares.filter(|square| square.2 >= FAINT).collect();
    match seen.iter().any(|square| square.2 >= WORTH_SHOWING) {
        true => seen,
        false => Vec::new(),
    }
}

/// Squares by their colour: where each begins, how long its side is, and how far up the colours it is.
fn by_colour(squares: impl Iterator<Item = ([f64; 2], f64, f64)>) -> Vec<(Colour, Vec<Rect>)> {
    let mut by_step: BTreeMap<usize, Vec<Rect>> = BTreeMap::new();
    for (min, side, share) in squares {
        let [x, y] = min.map(|at| at as Nm);
        // A little over the next one, so that no gaps show between them.
        let side = (side * 1.02) as Nm;
        let step = (share.clamp(0.0, 1.0) * STEPS as f64) as usize;
        by_step.entry(step).or_default().push(Rect {
            min: Point::new(x, y),
            max: Point::new(x + side, y + side),
        });
    }
    let coloured = by_step.into_iter();
    coloured
        .map(|(step, squares)| (colour(step as f32 / STEPS as f32), squares))
        .collect()
}

/// The colour at a share of [`RAMP`].
fn colour(share: f32) -> Colour {
    let at = share.clamp(0.0, 1.0) * (RAMP.len() - 1) as f32;
    let first = (at as usize).min(RAMP.len() - 2);
    let past = at - first as f32;
    let mix = |n: usize| RAMP[first][n] * (1.0 - past) + RAMP[first + 1][n] * past;
    [mix(0), mix(1), mix(2), 1.0]
}

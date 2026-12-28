//! What `simulate` found as pictures: where the current is densest, or how warm the board gets, on each layer.

use std::collections::{BTreeMap, HashMap};

use ecad_fab::Options;
use ecad_model::{LayerId, Nm, Point, Rect};
use ecad_pdf::CopperLook;
use ecad_render::{Colour, RAMP};
use ecad_sim::{Map, Results};

use super::{
    Answer, Known,
    copper_picture::{GROUND, drawn, shown},
    picture::{ROOM, piece, program},
    writing::trimmed,
};
use crate::simulate::densest;

/// Steps of colour, which nobody can tell from a smooth run.
const STEPS: usize = 32;
/// What people call the colours of [`RAMP`].
const NAMES: [&str; 5] = ["dark blue", "violet", "pink", "orange", "yellow"];
/// Squares with less copper than this hang over the edge of it.
// shortcut: squares aren't cut along the copper, so slanting tracks get steps where the mesh is coarse; cut them if the
// assistant takes one net for another there
const COVERED: f64 = 0.3;
/// Copper with less of the highest current density than this stays grey, so that the way of the current stands out.
const FAINT: f64 = 0.04;

/// A picture for each layer that has something to show, and what its colours mean.
pub(super) fn add(known: &Known, found: &Results, is_heat: bool, answer: &mut Answer) -> Result<(), String> {
    let maps: &[Map] = match (is_heat, &found.heat, &found.power) {
        (true, Some(heat), _) => &heat.maps,
        (false, _, Some(power)) => &power.maps,
        _ => return Ok(()),
    };
    let Some((low, top)) = range(maps, is_heat) else {
        return Ok(());
    };
    let board = &known.design.board;
    let piece = piece(known, &[])?.grown(ROOM);
    let mut names = vec![];
    for layer in shown(board) {
        let painted = painted(maps, layer, is_heat, (low, top));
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
        answer.pictures.push(drawn(known, &look)?);
        names.push(board.layers[layer.0 as usize].name.to_string());
    }
    let figure = |step: usize| trimmed(low + (top - low) * step as f64 / (NAMES.len() - 1) as f64, 1);
    let key: Vec<String> = (0..)
        .zip(NAMES)
        .map(|(step, name)| format!("{name} {}", figure(step)))
        .collect();
    answer.text += &format!(
        "\nThe pictures show {} on {}, seen from above, with x and y in mm: {}{}.",
        if is_heat {
            "the temperature in °C"
        } else {
            "the current density in A/mm²"
        },
        names.join(", then "),
        key.join(", "),
        if is_heat { "" } else { " and more. Next to none is grey" }
    );
    Ok(())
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
        let mut by_step: BTreeMap<usize, Vec<Rect>> = BTreeMap::new();
        for square in map.squares().filter(|square| square.covered > COVERED) {
            let figure = if is_heat {
                square.values.iter().sum::<f64>() / 4.0
            } else {
                square.density
            };
            let share = ((figure - low) / (top - low)).clamp(0.0, 1.0);
            if !is_heat && share < FAINT {
                continue;
            }
            let [x, y] = square.min.map(|at| at as Nm);
            // A little over the next one, so that no gaps show between them.
            let side = (square.side * 1.02) as Nm;
            by_step.entry((share * STEPS as f64) as usize).or_default().push(Rect {
                min: Point::new(x, y),
                max: Point::new(x + side, y + side),
            });
        }
        all.extend(
            by_step
                .into_iter()
                .map(|(step, squares)| (colour(step as f32 / STEPS as f32), squares)),
        );
    }
    all
}

/// The colour at a share of [`RAMP`].
fn colour(share: f32) -> Colour {
    let at = share.clamp(0.0, 1.0) * (RAMP.len() - 1) as f32;
    let first = (at as usize).min(RAMP.len() - 2);
    let past = at - first as f32;
    let mix = |n: usize| RAMP[first][n] * (1.0 - past) + RAMP[first + 1][n] * past;
    [mix(0), mix(1), mix(2), 1.0]
}

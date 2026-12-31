//! The pictures of a field over the board, flat and in 3D, and of the doughnut a source radiates in.

use std::time::Instant;

use ecad_model::LayerId;
use ecad_render::{
    Painting, RAMP, Scene, Square, Through,
    three::{Doughnut, FieldSheet, Veils},
};
use ecad_sim::{
    emissions::{FieldMap, Pattern, decibels, field_at, field_map, static_within},
    loops::LoopResult,
};

use super::air::{Air, NearField, Wanted, around};
use crate::simulate::picture::Scale;

/// How far down from the strongest place the colours go, and from one line to the next, in dB.
const RANGE: f64 = 20.;
const LINE: f64 = 5.;
/// Half as wide as the longer side of the board, so that the doughnut goes round most of it.
const DOUGHNUT: f64 = 0.5;

/// A field and its pictures.
pub(super) struct Made {
    pub field: NearField,
    pub flat: Painting,
    pub veils: Veils,
    pub scale: Scale,
}

/// The doughnut a source radiates in, round its loop.
pub(super) fn doughnut(result: &LoopResult, scene: &Scene) -> Option<Doughnut> {
    let currents = &result.currents[0];
    let [x, y, depth] = Pattern::of(currents.moment())?.axis;
    let middle = currents.centre();
    let outline = scene.outline;
    let long = (outline.max.x - outline.min.x).max(outline.max.y - outline.min.y);
    Some(Doughnut {
        middle: [0, 1].map(|k| currents.corner[k] + middle[k] * 1e9),
        axis: [x, y, -depth],
        radius: long as f64 * DOUGHNUT,
    })
}

/// Works a field out and draws it. `None` if there is none over the board that can be told.
pub(super) fn make(of: Wanted) -> Option<Made> {
    let start = Instant::now();
    let Air { below, height, .. } = of.air;
    let depth = if below { of.result.thickness + height } else { -height };
    let [fine, rough] = &of.result.currents;
    let map = field_map(fine, depth, around(&of.scene, height), static_within(of.hertz))?;
    let (at, most) = map.strongest;
    let error = decibels(field_at(rough, depth, at)) - decibels(most);
    let highest = decibels(most * of.amps);
    let top = (highest / LINE).ceil() * LINE;
    let scale = Scale {
        lo: top - RANGE,
        top,
        lowest: f64::NEG_INFINITY,
        highest,
        step: LINE,
        colours: RAMP,
    };
    let shares: Vec<f32> = map
        .field
        .iter()
        .map(|v| ((decibels(f64::from(*v) * of.amps) - scale.lo) / RANGE) as f32)
        // Nothing at all is far below the scale. What is not a number stays so.
        .map(|share| share.clamp(-1., 2.))
        .collect();
    let squares = squares(&map, &shares);
    let layers = of.scene.board.copper().map(|l| (l, Through::Board, squares.clone()));
    let layers: Vec<(LayerId, Through, Vec<Square>)> = layers.collect();
    let contour = (LINE / RANGE) as f32;
    let sheet = FieldSheet {
        corner: map.corner,
        step: map.step,
        columns: map.columns,
        values: &shares,
        height: height * 1e9,
        below,
        contour,
    };
    let round = of.air.pattern.then(|| doughnut(&of.result, &of.scene)).flatten();
    Some(Made {
        flat: of.scene.paint(&[], layers, contour).fading(),
        veils: Veils::new(&of.scene, Some(sheet), round),
        scale,
        field: NearField {
            map,
            error,
            seconds: start.elapsed().as_secs_f64(),
            of,
        },
    })
}

/// One between each four samples, where any of them is on the scale.
fn squares(map: &FieldMap, shares: &[f32]) -> Vec<Square> {
    let rows = shares.len() / map.columns;
    let places = (1..rows).flat_map(|row| (1..map.columns).map(move |column| [column - 1, row - 1]));
    let square = |[column, row]: [usize; 2]| {
        let first = row * map.columns + column;
        let values = [0, 1, map.columns, map.columns + 1].map(|i| shares[first + i]);
        let is_seen = values.iter().all(|v| !v.is_nan()) && values.iter().any(|v| *v > 0.);
        is_seen.then(|| Square {
            min: [
                map.corner[0] + column as f64 * map.step,
                map.corner[1] + row as f64 * map.step,
            ],
            side: map.step,
            values,
        })
    };
    places.filter_map(square).collect()
}

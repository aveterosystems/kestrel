//! The colours over the tracks of a line.

use std::{collections::HashMap, sync::Arc};

use ecad_model::{LayerId, NetId, Nm, Point};
use ecad_render::{Colour, Square, Through, rgb};
use ecad_sim::Target;
use gpui::{AppContext, Context};

use crate::{
    drawings::board::Of,
    simulate::{
        ResultKind,
        picture::{Scale, ShownResult},
        signals::{Followed, Judged, Scope, asking::from_line, judge::length, ohms},
    },
    workspace::{View, Workspace},
};

/// From too low, over what was asked for, to too high. The middle has no colour, so that what is right stays quiet.
const AROUND_TARGET: [Colour; 5] = [
    rgb(0x2f6fde),
    rgb(0x7fa6da),
    rgb(0xa3a9a6),
    rgb(0xe39a62),
    rgb(0xd9432b),
];

/// From the lowest to the highest where nothing was asked for. A track is thin, so both ends have to stand out from a
/// dark board and from a light one.
const PLAIN: [Colour; 5] = [
    rgb(0x3f86e0),
    rgb(0x8577e0),
    rgb(0xc862b2),
    rgb(0xea7250),
    rgb(0xe9ad35),
];

/// Squares across a track, enough for its edge to look smooth over a pad, and the most there may be on the whole line.
const ACROSS: f64 = 16.;
const MOST: f64 = 200_000.;

impl Workspace {
    /// Paints the one line that is looked at by its impedance, away from the interface thread.
    pub(in crate::simulate) fn paint_signal(&mut self, cx: &mut Context<Self>) {
        if self.paint_edge(cx) {
            return;
        }
        let lines = &self.simulation.lines;
        let found = lines.found.clone().filter(|_| lines.scope == Scope::Line);
        let (Some(found), View::Simulate) = (found, self.view) else {
            self.leave_results(cx);
            return;
        };
        let scene = self.design.scene.clone();
        let nets: Vec<NetId> = found.signal.nets().collect();
        let scale = scale(&lines.judged, self.target_of(found.signal));
        let busiest = busiest(&found);
        let made = cx.background_spawn(async move {
            let layers = scale.map_or(vec![], |scale| squares(&found, scale));
            let painting = scene.paint(&nets, layers, 0.);
            let what = Arc::new(match scale {
                Some(s) => painting.in_colours(s.colours).on_every_layer(),
                None => painting,
            });
            Of { scene, what }
        });
        self.simulation.painting = Some(cx.spawn(async move |this, cx| {
            let painting = made.await;
            let _ = this.update(cx, |this, cx| {
                let what = ResultKind::Signals;
                this.show_painting(painting, scale.map(|scale| ShownResult { scale, what }), busiest, cx);
            });
        }));
    }
}

/// Twice the tolerance each way with a target, and otherwise all there is.
pub(super) fn scale(judged: &Judged, target: Option<&Target>) -> Option<Scale> {
    let [lowest, highest] = judged.range?;
    let (lo, top, colours) = match target {
        Some(t) => {
            let far = t.ohms * t.tolerance * 2.;
            (t.ohms - far, t.ohms + far, AROUND_TARGET)
        }
        None => {
            // A line that is the same all along is not to look as if it were not.
            let room = ((lowest + highest) * 0.01 - (highest - lowest) / 2.).max(0.);
            (lowest - room, highest + room, PLAIN)
        }
    };
    Some(Scale {
        lo,
        top,
        lowest,
        highest,
        step: 0.,
        colours,
    })
}

/// The layer with most of the line on it.
fn busiest(found: &Followed) -> Option<LayerId> {
    let mut lengths: HashMap<LayerId, f64> = HashMap::new();
    for p in found.along.iter().flat_map(|a| &a.1.pieces) {
        *lengths.entry(p.layer).or_default() += length(p);
    }
    let most = lengths
        .into_iter()
        .max_by(|a, b| a.1.total_cmp(&b.1).then(b.0.cmp(&a.0)));
    most.map(|l| l.0)
}

/// The impedance of the line in squares.
pub(super) fn squares(found: &Followed, scale: Scale) -> Vec<(LayerId, Through, Vec<Square>)> {
    let pair = found.signal.partner.is_some();
    let all = found.along.iter().flat_map(|a| &a.1.pieces);
    let known = all.filter_map(|p| {
        let length = Length {
            layer: p.layer,
            from: p.from,
            to: p.to,
            width: p.width,
        };
        Some((length, ((ohms(p, pair)? - scale.lo) / (scale.top - scale.lo)) as f32))
    });
    let (lengths, values): (Vec<Length>, Vec<f32>) = known.unzip();
    let (side, grids) = grid(&lengths, MOST);
    let square = |([x, y], number): ([i64; 2], usize)| Square {
        min: [x as f64 * side, y as f64 * side],
        side,
        values: [values[number]; 4],
    };
    let layer = |(layer, grid): (LayerId, Vec<_>)| (layer, Through::Nets, grid.into_iter().map(square).collect());
    grids.into_iter().map(layer).collect()
}

/// A straight length of track, or a via, which begins where it ends.
#[derive(Clone, Copy)]
pub(super) struct Length {
    pub layer: LayerId,
    pub from: Point,
    pub to: Point,
    pub width: Nm,
}

/// The squares of one layer by column and row, each with a number that goes with it.
type Grid = Vec<([i64; 2], usize)>;

/// A grid over each layer, in which every square has the number of the length nearest to it. With how long the side of a
/// square is, of which there are about as many as `most` at most.
pub(super) fn grid(lengths: &[Length], most: f64) -> (f64, Vec<(LayerId, Grid)>) {
    let thinnest = lengths.iter().map(|l| l.width).min().unwrap_or(0) as f64;
    let area = |l: &Length| (l.from.distance(l.to) + l.width as f64) * l.width as f64 * 2.;
    let area: f64 = lengths.iter().map(area).sum();
    let side = (thinnest / ACROSS).max((area / most).sqrt()).max(1.);
    let mut grids: HashMap<LayerId, HashMap<[i64; 2], (f64, usize)>> = HashMap::new();
    for (number, l) in lengths.iter().enumerate() {
        let grid = grids.entry(l.layer).or_default();
        let reach = l.width as f64 / 2. + side;
        let cells = |a: i64, b: i64| {
            let cell = |v: f64| (v / side).floor() as i64;
            cell(a.min(b) as f64 - reach)..=cell(a.max(b) as f64 + reach)
        };
        for x in cells(l.from.x, l.to.x) {
            for y in cells(l.from.y, l.to.y) {
                let middle = [x, y].map(|v| ((v as f64 + 0.5) * side) as i64);
                let off = from_line(Point::new(middle[0], middle[1]), l.from, l.to);
                if off > reach {
                    continue;
                }
                let best = grid.entry([x, y]).or_insert((off, number));
                if off < best.0 {
                    *best = (off, number);
                }
            }
        }
    }
    let layer = |(layer, grid): (LayerId, HashMap<_, (f64, usize)>)| {
        (
            layer,
            grid.into_iter().map(|(cell, (_, number))| (cell, number)).collect(),
        )
    };
    (side, grids.into_iter().map(layer).collect())
}

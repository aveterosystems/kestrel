//! The voltage of an edge as colours on the copper it runs along: the tracks and the vias of its net, and nothing else.

use std::sync::Arc;

use ecad_model::{Board, LayerId, NetId};
use ecad_render::{Colour, Square, Through, rgb};
use ecad_sim::signals::route::{Played, Route};
use gpui::{AppContext, Context};

use crate::{
    drawings::board::Of,
    simulate::{
        ResultKind,
        picture::{Scale, ShownResult},
        signals::{
            asking::share_along,
            squares::{Length, grid},
        },
    },
    workspace::Workspace,
};

/// At nothing, half way up, at the settled level, and a quarter and a half above it. Green is what the signal comes to.
const VOLTS: [Colour; 5] = [
    rgb(0x33405e),
    rgb(0x3f79d8),
    rgb(0x58c878),
    rgb(0xffa032),
    rgb(0xff3c4a),
];

/// The voltage at each of those colours, as a share of the settled level.
const STOPS: [f64; 5] = [0., 0.5, 1., 1.25, 1.5];

/// The most squares on a line, as all of them are coloured again for every picture.
const MOST: f64 = 60_000.;

/// Which of the colours a voltage has, from 0 to 4 with all that is between them.
fn colour_of(volts: f64) -> f64 {
    let above = STOPS.iter().rposition(|stop| volts >= *stop).unwrap_or(0).min(3);
    let [from, to] = [STOPS[above], STOPS[above + 1]];
    above as f64 + ((volts - from) / (to - from)).clamp(0., 1.)
}

/// The voltage beside one of the colours on the scale.
pub(in crate::simulate) fn volts_of(colour: f64) -> String {
    format!("{:.0} %", STOPS[(colour.round() as usize).min(4)] * 100.)
}

/// A square of copper, and between which two spots of a picture it is.
struct Bit {
    min: [f64; 2],
    spot: u32,
    share: f32,
}

/// The tracks and vias of a line in squares, ready to be coloured at any moment.
pub(in crate::simulate) struct Copper {
    side: f64,
    layers: Vec<(LayerId, Vec<Bit>)>,
}

/// A length of copper with its place down a line of the route, at both of its ends.
struct Placed {
    length: Length,
    line: usize,
    shares: [f64; 2],
}

impl Copper {
    pub(super) fn new(board: &Board, net: NetId, route: &Route, played: &Played) -> Self {
        let mut placed = tracks(route);
        placed.extend(vias(board, net, &placed));
        let lengths: Vec<Length> = placed.iter().map(|p| p.length).collect();
        let (side, grids) = grid(&lengths, MOST);
        let bit = |([x, y], number): ([i64; 2], usize)| {
            let Placed { length, line, shares } = &placed[number];
            let min = [x as f64 * side, y as f64 * side];
            let middle = ecad_model::Point::new((min[0] + side / 2.) as i64, (min[1] + side / 2.) as i64);
            let share = share_along(middle, length.from, length.to);
            let (spot, share) = played.spot(*line, shares[0] + (shares[1] - shares[0]) * share)?;
            Some(Bit { min, spot, share })
        };
        let layer = |(layer, grid): (LayerId, Vec<_>)| (layer, grid.into_iter().filter_map(bit).collect());
        Self {
            side,
            layers: grids.into_iter().map(layer).collect(),
        }
    }

    /// The colours at a moment between one picture and the next.
    fn squares(&self, played: &Played, (picture, part): (usize, f32)) -> Vec<(LayerId, Through, Vec<Square>)> {
        let now = played.picture(picture);
        let next = if picture + 1 < played.moments() {
            played.picture(picture + 1)
        } else {
            now
        };
        let volts = |spot: usize| now[spot] + (next[spot] - now[spot]) * part;
        let square = |bit: &Bit| {
            let [from, to] = [bit.spot as usize, bit.spot as usize + 1].map(volts);
            let volts = f64::from(from + (to - from) * bit.share);
            Square {
                min: bit.min,
                side: self.side,
                values: [(colour_of(volts) / 4.) as f32; 4],
            }
        };
        let layer = |(layer, bits): &(LayerId, Vec<Bit>)| (*layer, Through::Nets, bits.iter().map(square).collect());
        self.layers.iter().map(layer).collect()
    }
}

fn tracks(route: &Route) -> Vec<Placed> {
    let mut out = vec![];
    for (number, line) in route.lines.iter().enumerate() {
        let whole: f64 = line.stretches.iter().map(|s| s.delay).sum();
        let mut before = 0.;
        for stretch in &line.stretches {
            let from = before;
            before += stretch.delay;
            if stretch.width == 0 {
                continue;
            }
            out.push(Placed {
                length: Length {
                    layer: stretch.layers[0],
                    from: stretch.from,
                    to: stretch.to,
                    width: stretch.width,
                },
                line: number,
                shares: [from, before].map(|seconds| seconds / whole.max(f64::MIN_POSITIVE)),
            });
        }
    }
    out
}

/// Each via on all of its layers, with the voltage of the end of a track in it. A wave is through it in a few
/// picoseconds.
fn vias(board: &Board, net: NetId, tracks: &[Placed]) -> Vec<Placed> {
    let mut out = vec![];
    for via in board.vias.iter().filter(|via| via.net == net) {
        let ends = tracks.iter().flat_map(|track| {
            let Length { from, to, .. } = track.length;
            [(from, track.shares[0]), (to, track.shares[1])].map(|(at, share)| (at.distance(via.at), track.line, share))
        });
        let nearest = ends.min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, line, share)) = nearest.filter(|(off, ..)| *off <= via.size as f64 / 2.) else {
            continue;
        };
        let layers = board.copper().filter(|l| (via.span.0.0..=via.span.1.0).contains(&l.0));
        out.extend(layers.map(|layer| Placed {
            length: Length {
                layer,
                from: via.at,
                to: via.at,
                width: via.size,
            },
            line,
            shares: [share; 2],
        }));
    }
    out
}

impl Workspace {
    /// Paints the voltage at the moment on show, away from the interface thread. False if the board shows no edge.
    pub(super) fn paint_edge(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(course) = self.edge_on_board().cloned() else {
            return false;
        };
        let lines = &self.simulation.lines;
        let moment = course.picture_at(lines.running.seconds);
        let (net, scene) = (lines.chosen.map(|s| s.net), self.design.scene.clone());
        let made = cx.background_spawn(async move {
            let layers = course.copper.squares(&course.played, moment);
            let nets: Vec<NetId> = net.into_iter().collect();
            let what = Arc::new(scene.paint(&nets, layers, 0.).in_colours(VOLTS).on_every_layer());
            Of { scene, what }
        });
        self.simulation.painting = Some(cx.spawn(async move |this, cx| {
            let painting = made.await;
            let _ = this.update(cx, |this, cx| {
                // The scale counts the colours, as they do not stand for even steps.
                let scale = Scale {
                    lo: 0.,
                    top: 4.,
                    lowest: 0.,
                    highest: 4.,
                    step: 0.,
                    colours: VOLTS,
                };
                let what = ResultKind::Signals;
                this.show_painting(painting, Some(ShownResult { scale, what }), None, cx);
                // Letting go of the task that runs this is safe, as it ends right after.
                this.simulation.painting = None;
            });
        }));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_colours_tell_nothing_the_settled_level_and_overshoot_apart() {
        for (volts, colour) in [
            (-0.2, 0.),
            (0., 0.),
            (0.25, 0.5),
            (1., 2.),
            (1.125, 2.5),
            (1.5, 4.),
            (1.9, 4.),
        ] {
            assert!(
                (colour_of(volts) - colour).abs() < 1e-9,
                "{volts}: {}",
                colour_of(volts)
            );
        }
        let shown: Vec<String> = (0..5).map(|colour| volts_of(f64::from(colour))).collect();
        assert_eq!(shown, ["0 %", "50 %", "100 %", "125 %", "150 %"]);
    }
}

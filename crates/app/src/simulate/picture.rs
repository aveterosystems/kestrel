//! Turning an answer into colours over the board.

use std::sync::Arc;

use ecad_model::{LayerId, NetId};
use ecad_nets::is_ground;
use ecad_render::{Colour, Painting, RAMP, Square, Through};
use ecad_sim::{Heat, Map, Power};
use gpui::{Context, prelude::*};

use crate::{
    drawings::board::Of,
    simulate::ResultKind,
    workspace::{View, Workspace},
};

/// What the colours mean.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Scale {
    pub(super) lo: f64,
    /// Where the colours stop.
    pub(super) top: f64,
    /// The lowest and the highest there are.
    pub(super) lowest: f64,
    pub(super) highest: f64,
    /// From one contour line to the next, or zero.
    pub(super) step: f64,
    pub(super) colours: [Colour; 5],
}

type Layers = Vec<(LayerId, Through, Vec<Square>)>;

/// A painting on its way to the board, with what it shows.
struct Picture {
    layers: Layers,
    scale: Scale,
    /// The layer that says the most.
    busiest: Option<LayerId>,
}

/// The result on the board now, and the colours it is drawn in.
pub(super) struct ShownResult {
    pub(super) scale: Scale,
    pub(super) what: ResultKind,
}

impl Workspace {
    /// Paints what is on show, away from the interface thread.
    pub(crate) fn paint_results(&mut self, cx: &mut Context<Self>) {
        if self.result_kind == ResultKind::Signals {
            return self.paint_signal(cx);
        }
        if matches!(self.result_kind, ResultKind::Loops | ResultKind::Emissions) {
            return self.paint_loop(cx);
        }
        // Its marks are rings round the parts, drawn over the plain board.
        if self.result_kind == ResultKind::Network {
            return self.leave_results(cx);
        }
        let (what, s) = (self.result_kind, &self.simulation);
        let results = s.answer(what).map(|a| a.results.clone());
        let net = s.net.unwrap_or_default();
        let (Some(results), View::Simulate) = (results, self.view) else {
            self.leave_results(cx);
            return;
        };
        let ground = is_ground(&self.full_net_name(net));
        let scene = self.design.scene.clone();
        let made = cx.background_spawn(async move {
            let picture = if what == ResultKind::Heat {
                picture_of_heat(results.heat.as_ref()?)
            } else {
                picture_of_power(results.power.as_ref()?, net, ground, what == ResultKind::Current)
            }?;
            let Scale { lo, top, step, .. } = picture.scale;
            let nets: &[NetId] = if what == ResultKind::Heat { &[] } else { &[net] };
            let painting = scene.paint(nets, picture.layers, (step / (top - lo)) as f32);
            let what = Arc::new(painting);
            Some((Of { scene, what }, picture.scale, picture.busiest))
        });
        self.simulation.painting = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                Some((painting, scale, busiest)) => {
                    this.show_painting(painting, Some(ShownResult { scale, what }), busiest, cx)
                }
                None => this.leave_results(cx),
            });
        }));
    }

    pub(super) fn show_painting(
        &mut self,
        painting: Of<Painting>,
        shown: Option<ShownResult>,
        busiest: Option<LayerId>,
        cx: &mut Context<Self>,
    ) {
        self.simulation.shown = shown;
        self.paint_board(Some(painting), cx);
        if std::mem::take(&mut self.simulation.choose)
            && let Some(l) = busiest.and_then(|l| self.design.copper_at(l))
        {
            self.set_layer(l, cx);
        }
        cx.notify();
    }
}

fn picture_of_power(power: &Power, net: NetId, ground: bool, current: bool) -> Option<Picture> {
    let maps: Vec<&Map> = power.maps.iter().filter(|m| m.net == Some(net)).collect();
    // Ground rises towards the parts, and every other net falls.
    let far = |v: f64| if ground { v } else { -v.abs() };
    let lo = maps.iter().flat_map(|m| values(m)).map(far).fold(f64::MAX, f64::min);
    let of = |v: f64| far(v) - lo;
    let busiest = maps
        .iter()
        .max_by(|a, b| telling(a).total_cmp(&telling(b)))
        .map(|m| m.layer);
    let (top, highest) = if current {
        densest(maps.iter().copied())?
    } else {
        let hi = maps.iter().flat_map(|m| values(m)).map(of).fold(0., f64::max);
        (hi, hi)
    };
    let top = top.max(1e-12);
    let layer = |m: &&Map| {
        let of = |v: f64| (of(v) / top) as f32;
        let squares = if current {
            let all = m.squares().zip(m.densities());
            all.map(|(s, d)| square(&s, d.map(|d| d / top as f32))).collect()
        } else {
            m.squares().map(|s| square(&s, s.values.map(of))).collect()
        };
        (m.layer, Through::Nets, squares)
    };
    (!maps.is_empty()).then(|| Picture {
        layers: maps.iter().map(layer).collect(),
        scale: Scale {
            lo: 0.,
            top,
            lowest: 0.,
            highest,
            step: 0.,
            colours: RAMP,
        },
        busiest,
    })
}

/// The current density where the colours stop, and the highest there is.
pub(crate) fn densest<'a>(maps: impl Iterator<Item = &'a Map>) -> Option<(f64, f64)> {
    let all = maps.flat_map(|m| m.squares().map(|s| (s.density, s.covered * s.side * s.side)));
    // A few tiny squares beside pads are very dense, and would leave no colour for the rest.
    most_and_stop(all.collect(), 0.995)
}

/// The same from the density of each square and its weight, with this part of the weight below the stop.
pub(super) fn most_and_stop(mut all: Vec<(f64, f64)>, below: f64) -> Option<(f64, f64)> {
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let whole: f64 = all.iter().map(|a| a.1).sum();
    let mut sum = 0.;
    let stop = all.iter().find(|a| {
        sum += a.1;
        sum >= whole * below
    });
    Some((stop?.0, all.last()?.0))
}

fn picture_of_heat(heat: &Heat) -> Option<Picture> {
    let all = || heat.maps.iter().flat_map(values);
    let (lo, hi) = all().fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)));
    if heat.maps.is_empty() || !(hi - lo).is_finite() {
        return None;
    }
    let steps = [0.1, 0.2, 0.5, 1., 2., 5., 10., 20.];
    let step = steps.into_iter().find(|s| (hi - lo) / s <= 12.).unwrap_or(50.);
    // The scale starts on a line, so that every line is a round number.
    let lo = (lo / step).floor() * step;
    let top = hi.max(lo + step);
    let of = |v: f64| ((v - lo) / (top - lo)) as f32;
    let layer = |(i, m): (usize, &Map)| {
        // The board comes before the copper on it.
        let board = heat.maps[i + 1..].iter().any(|n| n.layer == m.layer);
        let through = if board { Through::Board } else { Through::Copper };
        (
            m.layer,
            through,
            m.squares().map(|s| square(&s, s.values.map(of))).collect(),
        )
    };
    Some(Picture {
        layers: heat.maps.iter().enumerate().map(layer).collect(),
        scale: Scale {
            lo,
            top,
            lowest: lo,
            highest: hi,
            step,
            colours: RAMP,
        },
        busiest: None,
    })
}

fn square(s: &ecad_sim::MapSquare, values: [f32; 4]) -> Square {
    Square {
        min: s.min,
        side: s.side,
        values,
    }
}

fn values(map: &Map) -> impl Iterator<Item = f64> + '_ {
    map.squares().flat_map(|s| s.values)
}

/// How much there is to see on a layer: how far its voltage spreads, and over how much copper.
fn telling(map: &Map) -> f64 {
    let (mut area, mut sum, mut squares) = (0., 0., 0.);
    for s in map.squares() {
        let (a, v) = (s.covered * s.side * s.side, s.values.iter().sum::<f64>() / 4.);
        area += a;
        sum += a * v;
        squares += a * v * v;
    }
    let spread = (squares / area - (sum / area).powi(2)).max(0.).sqrt();
    if area > 0. { spread * area.sqrt() } else { 0. }
}

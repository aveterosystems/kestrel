//! The current of a loop as colours over the copper, and what belongs to them.

use std::{collections::BTreeSet, sync::Arc};

use ecad_model::{LayerId, NetId, Point, Rect, Side};
use ecad_render::{Item as Drawn, RAMP, Square, Through};
use ecad_sim::loops::{LoopMap, LoopResult, Passed};
use gpui::{AppContext, Context};

use super::{nanohenries, part_name};
use crate::{
    drawings::{board::Of, pointer::UnderPointer},
    simulate::{
        ResultKind,
        figures::show,
        picture::{Scale, ShownResult, most_and_stop},
        signals::Ring,
    },
    workspace::{View, Workspace},
};

/// Copper with less of the highest current density than this has no colour.
pub(crate) const FAINT: f64 = 0.04;

impl Workspace {
    /// The loop on show, of switching loops or of emissions, with the part it starts at.
    fn shown_loop(&self) -> Option<(&Arc<LoopResult>, usize)> {
        if self.result_kind == ResultKind::Emissions {
            let emitter = self.simulation.emitters.chosen()?;
            return Some((emitter.result()?, *emitter.parts.first()?));
        }
        let found = self.simulation.loops.chosen()?;
        Some((found.result()?, found.asked.switches.first()?.part))
    }

    /// Paints the loop on show by its current density, away from the interface thread, or by its field over the board if
    /// emissions show that.
    pub(in crate::simulate) fn paint_loop(&mut self, cx: &mut Context<Self>) {
        if self.paint_field(cx) {
            return;
        }
        let shown = self.shown_loop().map(|(result, part)| (result.clone(), part));
        let (Some((result, part)), View::Simulate) = (shown, self.view) else {
            self.leave_results(cx);
            return;
        };
        let scene = self.design.scene.clone();
        let layer = self.outer_layer_of(part);
        let made = cx.background_spawn(async move {
            let (top, highest) = densest_of(&result)?;
            let nets: BTreeSet<NetId> = result.maps.iter().flat_map(|m| &m.squares).map(|s| s.net).collect();
            let nets: Vec<NetId> = nets.into_iter().collect();
            let layers = result.maps.iter().map(|map| squares(map, top)).collect();
            let what = Arc::new(scene.paint(&nets, layers, 0.));
            let scale = Scale {
                lo: 0.,
                top,
                lowest: 0.,
                highest,
                step: 0.,
                colours: RAMP,
            };
            Some((Of { scene, what }, scale))
        });
        self.simulation.painting = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                Some((painting, scale)) => {
                    let what = this.result_kind;
                    this.show_painting(painting, Some(ShownResult { scale, what }), layer, cx);
                    if what == ResultKind::Emissions {
                        this.show_pattern(cx);
                    }
                }
                None => this.leave_results(cx),
            });
        }));
    }

    /// The outer layer that a part is on.
    fn outer_layer_of(&self, part: usize) -> Option<LayerId> {
        let mut copper = self.design.facts.copper.iter().copied();
        match self.design.board.footprints.get(part)?.side {
            Side::Bottom => copper.next_back(),
            _ => copper.next(),
        }
    }

    /// The current density under the pointer.
    pub(in crate::simulate) fn loop_note(&self, at: Point) -> Option<UnderPointer> {
        let (result, _) = self.shown_loop()?;
        let active = self.design.facts.copper.get(self.board_shows.layer)?;
        let map = result.maps.iter().find(|m| m.layer == *active)?;
        let is_in = |min: f64, v: i64| (min..min + map.side).contains(&(v as f64));
        let square = map
            .squares
            .iter()
            .find(|s| is_in(s.min[0], at.x) && is_in(s.min[1], at.y))?;
        Some(UnderPointer {
            name: show(ResultKind::Loops, square.density),
            about: format!("On {}, for 1 A in the loop", self.design.layer_name(*active)),
        })
    }

    /// One round the switches with the inductance, and one round each capacitor with its share.
    pub(in crate::simulate) fn loop_rings(&self, seen: &[LayerId]) -> Vec<Ring> {
        let Some(found) = self.simulation.loops.chosen() else {
            return vec![];
        };
        let board = &self.design.board;
        let ink = self.theme.act;
        let ring = |passed: &Passed, figure: String| {
            let layer = self.outer_layer_of(passed.part).filter(|l| seen.contains(l))?;
            let part = Drawn::Footprint(passed.part as u32).bounds(board);
            let name = part_name(board, passed);
            Some(Ring {
                layer,
                at: middle(part),
                over: 0.,
                label: format!("{name} {figure}").trim_end().to_owned(),
                ink,
            })
        };
        let result = found.result();
        let whole = result.map_or(String::new(), |r| nanohenries(r.henries));
        let switches = found.asked.switches.iter().enumerate();
        let switches = switches.filter_map(|(i, s)| ring(s, if i == 0 { whole.clone() } else { String::new() }));
        let capacitors = found.asked.capacitors.iter().enumerate().filter_map(|(i, c)| {
            let share = result.and_then(|r| r.capacitors.get(i)).map(|c| c.share);
            ring(c, share.map_or(String::new(), |s| format!("{:.0} %", s * 100.)))
        });
        switches.chain(capacitors).collect()
    }
}

fn middle(area: Rect) -> Point {
    Point::new(area.min.x.midpoint(area.max.x), area.min.y.midpoint(area.max.y))
}

/// The current density where the colours stop, and the highest there is. Denser copper carries 30 % of the current. Its
/// share of the copper would say more about how much of the board was looked at.
pub(crate) fn densest_of(result: &LoopResult) -> Option<(f64, f64)> {
    let maps = result.maps.iter();
    let all = maps.flat_map(|m| m.squares.iter().map(|s| (s.density, s.density * m.side * m.side)));
    most_and_stop(all.collect(), 0.7)
}

fn squares(map: &LoopMap, top: f64) -> (LayerId, Through, Vec<Square>) {
    let one = |s: &ecad_sim::loops::LoopSquare| Square {
        min: s.min,
        side: map.side,
        values: [(s.density / top) as f32; 4],
    };
    // What hardly takes part would show no more than how much of the board was looked at.
    let telling = map.squares.iter().filter(|s| s.density >= FAINT * top);
    (map.layer, Through::Nets, telling.map(one).collect())
}

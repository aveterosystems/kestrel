//! What the pointer finds on the painted board, and what a click there does.

use ecad_model::{LayerId, NetId, Point, Rect as Area, mm};
use ecad_nets::is_ground;
use ecad_render::Item as Drawn;
use gpui::{App, Context};

use crate::{
    drawings::{DrawingId, pointer::UnderPointer},
    simulate::{
        ResultKind,
        figures::{millivolts, show},
        rail, volts_of,
    },
    workspace::Workspace,
};

impl Workspace {
    /// The value under the pointer.
    pub(crate) fn results_note(&self, cx: &App) -> Option<UnderPointer> {
        let (drawing, at) = self.pointer.spot.filter(|p| p.0 != DrawingId::Sheet)?;
        if self.result_kind == ResultKind::Signals {
            return self.signal_note(at);
        }
        if self.shows_field() {
            return self.field_note(drawing, at, cx);
        }
        if matches!(self.result_kind, ResultKind::Loops | ResultKind::Emissions) {
            return self.loop_note(at);
        }
        let shown = self.simulation.shown.as_ref()?;
        let answer = self.simulation.answer(shown.what)?;
        let results = &answer.results;
        let design = &self.design;
        let active = design.facts.copper.get(self.board_shows.layer).copied()?;
        if shown.what == ResultKind::Heat {
            let v = results.heat.as_ref()?.at(active, at)?;
            return Some(UnderPointer {
                name: show(shown.what, v),
                about: format!("On {}", design.layer_name(active)),
            });
        }
        let power = results.power.as_ref()?;
        let net = self.simulation.net?;
        let on = |l: LayerId| {
            let seen = design.copper_at(l).and_then(|i| self.board_shows.seen.get(i)).copied();
            let map = power.maps.iter().find(|m| m.net == Some(net) && m.layer == l)?;
            map.at(at).filter(|_| seen == Some(true)).map(|v| (l, v))
        };
        let all = design.facts.copper.iter().copied();
        let (layer, (volts, density)) = on(active).or_else(|| all.filter(|l| *l != active).find_map(on))?;
        let name = design.layer_name(layer);
        Some(if shown.what == ResultKind::Current {
            UnderPointer {
                name: show(shown.what, density),
                about: format!("On {name}"),
            }
        } else if answer.is_trial {
            // The volts at the source are made up there, and what is lost on the way is not.
            let fed = volts_of(answer, power, &self.full_net_name(net)).unwrap_or_default();
            UnderPointer {
                name: format!("{} lost", millivolts((fed.abs() - volts.abs()).abs())),
                about: format!("On {name}"),
            }
        } else {
            UnderPointer {
                name: format!("{volts:.4} V"),
                about: format!("On {name}"),
            }
        })
    }

    /// A click on the board adds a part to the list that is on show, or goes to another power net.
    pub(crate) fn results_click(&mut self, thing: Option<Drawn>, cx: &mut Context<Self>) {
        let part = match thing {
            Some(Drawn::Footprint(p) | Drawn::Pad(p, _) | Drawn::Property(p, _) | Drawn::PartText(p, _)) => {
                Some(p as usize)
            }
            _ => None,
        };
        if self.result_kind == ResultKind::Heat && self.picks_measured(cx) {
            return;
        }
        match (self.result_kind, part) {
            (ResultKind::Signals, _) => self.signals_click(thing, cx),
            (ResultKind::Loops, part) => self.loops_click(part, cx),
            (ResultKind::Network, part) => self.network_click(part, cx),
            (ResultKind::Emissions, part) => self.emissions_click(part, cx),
            (ResultKind::Heat, Some(p)) => {
                if !self.warm_parts().contains(&p) {
                    self.simulation.warm.insert(0, p);
                }
                let name = self.part_reference(p);
                self.flash(format!("Enter a power for {name} in the list."), cx);
            }
            (ResultKind::Drop | ResultKind::Current, Some(p)) => {
                let Some(net) = self.simulation.net else { return };
                let on = self.design.board.footprints[p].pads.iter().any(|d| d.net == net);
                let (name, about) = (self.part_reference(p), self.design.net_name(net));
                let rail = rail(&mut self.simulation.rails, net);
                if !on {
                    self.flash(format!("{name} has no pin on {about}."), cx);
                } else if rail.source != Some(p) && !rail.loads.contains(&p) {
                    rail.loads.insert(0, p);
                    self.ask_solver(cx);
                    self.flash(format!("Enter a current for {name} in the list."), cx);
                }
            }
            (ResultKind::Drop | ResultKind::Current, None) => {
                let net = thing.map(|t| t.net(&self.design.board)).filter(|n| *n != NetId::NONE);
                if let Some(net) = net.filter(|n| Some(*n) != self.simulation.net) {
                    if !is_ground(&self.full_net_name(net)) {
                        rail(&mut self.simulation.rails, net);
                    }
                    self.show_net_results(net, cx);
                }
            }
            (ResultKind::Heat, None) | (ResultKind::Ground, _) => {}
        }
        cx.notify();
    }

    /// Goes to a place on the board.
    pub(crate) fn go_to_place(&mut self, at: Point, layer: Option<LayerId>, cx: &mut Context<Self>) {
        if let Some(l) = layer.and_then(|l| self.design.copper_at(l)) {
            self.set_layer(l, cx);
        }
        self.reveal_on_board(Area::around([at]).grown(mm(4.)), cx);
        cx.notify();
    }

    pub(super) fn show_part(&mut self, part: usize, cx: &mut Context<Self>) {
        let area = Drawn::Footprint(part as u32).bounds(&self.design.board);
        self.reveal_on_board(area, cx);
        cx.notify();
    }
}

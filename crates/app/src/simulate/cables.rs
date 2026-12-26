//! The cables of connectors: which parts can have one, and what the user says about them.

use ecad_model::PadKind;
use ecad_needs::is_connector;
use ecad_sim::{Cable, Study};
use gpui::Context;

use crate::{
    simulate::{
        Figure, ResultKind,
        figures::{demand, wire_size},
    },
    workspace::Workspace,
};

impl Workspace {
    /// What the setup says of the cable at a part.
    pub(super) fn cable_at(&self, part: usize) -> Option<&Cable> {
        let name = self.part_reference(part);
        self.simulation.setup.cables.iter().find(|c| c.part == name)
    }

    /// Parts that can be given a cable: the connectors, and then what is in the list of heat sources because it has a
    /// power or was clicked on the board.
    pub(super) fn can_have_cable(&self) -> [Vec<usize>; 2] {
        let simulation = &self.simulation;
        let parts = self.design.facts.part_list.iter().copied();
        let parts = parts.filter(|p| !simulation.cabled.contains(p));
        let (connectors, others): (Vec<_>, Vec<_>) = parts.partition(|p| is_connector(&self.part_reference(*p)));
        let picked = others.into_iter().filter(|p| simulation.warm.contains(p));
        [connectors, picked.collect()]
    }

    /// Whether the voltage drop tells what flows through a part's pins.
    pub(super) fn knows_current_at(&self, part: usize) -> bool {
        let name = self.part_reference(part);
        let setup = &self.simulation.setup;
        let sources = setup.sources.iter().flat_map(|s| [Some(&s.from), s.to.as_ref()]);
        let loads = setup.loads.iter().flat_map(|l| [Some(&l.from), l.to.as_ref()]);
        let mut pins = sources.chain(loads).flatten();
        self.simulation.study(ResultKind::Heat) == Some(Study::Both) && pins.any(|p| p.part == name)
    }

    /// Changes what is said of the cable at a part, once it has a size.
    pub(super) fn change_cable(&mut self, part: usize, cx: &mut Context<Self>, change: impl FnOnce(&mut Cable)) {
        let name = self.part_reference(part);
        self.change_setup(cx, |s| {
            if let Some(cable) = s.setup.cables.iter_mut().find(|c| c.part == name) {
                change(cable);
            }
        });
    }

    /// Takes the cable at a part off again. Its row goes as well, unless it is to be given another size.
    pub(super) fn remove_cable(&mut self, part: usize, keep_row: bool, cx: &mut Context<Self>) {
        let name = self.part_reference(part);
        if !keep_row {
            self.simulation.cabled.retain(|p| *p != part);
        }
        self.simulation.fields.retain(|f, _| match f {
            Figure::CableSize(p, _) => *p != part || keep_row,
            Figure::CablePins(p) | Figure::CableAmps(p) => *p != part,
            _ => true,
        });
        self.change_setup(cx, |s| s.setup.cables.retain(|c| c.part != name));
    }

    /// Takes in a figure of a cable. False when it cannot be used.
    pub(super) fn cable_figure_typed(&mut self, what: Figure, typed: &str, cx: &mut Context<Self>) -> bool {
        match what {
            Figure::CableSize(part, _) if typed.is_empty() => self.remove_cable(part, true, cx),
            Figure::CableSize(part, unit) => {
                let Some(mm2) = wire_size(typed, unit) else {
                    return false;
                };
                if self.cable_at(part).is_some() {
                    self.change_cable(part, cx, |c| c.mm2 = mm2);
                } else {
                    let part = self.part_reference(part);
                    let made = Cable {
                        part,
                        mm2,
                        ..Default::default()
                    };
                    self.change_setup(cx, |s| s.setup.cables.push(made));
                }
            }
            Figure::CablePins(part) => {
                let Some(pads) = self.pads_named(part, typed) else {
                    return false;
                };
                self.change_cable(part, cx, |c| c.pads = pads);
            }
            Figure::CableAmps(part) => {
                let amps = match demand(typed) {
                    Some(ecad_sim::Demand::Amps(v)) => Some(v),
                    None if typed.is_empty() => None,
                    _ => return false,
                };
                self.change_cable(part, cx, |c| c.amps = amps);
            }
            _ => return false,
        }
        true
    }

    /// The pads in a list such as "1, 2", if the part has them all. Nothing stands for every one.
    fn pads_named(&self, part: usize, typed: &str) -> Option<Vec<String>> {
        let pads = &self.design.board.footprints.get(part)?.pads;
        let there = |name: &str| pads.iter().any(|p| &*p.number == name && p.kind != PadKind::Unplated);
        let mut found: Vec<String> = Vec::new();
        for name in typed.split([',', ' ']).filter(|n| !n.is_empty()) {
            if !there(name) {
                return None;
            }
            if !found.iter().any(|f| f == name) {
                found.push(name.to_owned());
            }
        }
        Some(found)
    }
}

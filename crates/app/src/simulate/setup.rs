//! What the user says about supplies, loads and warm parts, written into the solver's setup and saved with the project.

use std::{collections::HashSet, fs, io, path::Path};

use ecad_model::{NetId, PadKind};
use ecad_sim::{Demand, Load, PartHeat, Pins, Setup, Supply};
use gpui::Context;

use crate::{
    design::{Design, names::net_short},
    simulate::{
        is_ground, rail,
        rails::{Rail, regulator},
    },
    widgets::ms,
    workspace::Workspace,
};

/// The setup with what the design suggests filled in where the user has said nothing.
pub(crate) struct Supplies<'a> {
    pub design: &'a Design,
    pub setup: &'a mut Setup,
}

impl Supplies<'_> {
    fn name(&self, net: NetId) -> String {
        let n = self.design.board.nets.get(net.0 as usize);
        n.map_or(String::new(), |n| n.name.to_string())
    }

    fn reference(&self, part: usize) -> String {
        let footprint = self.design.board.footprints.get(part);
        footprint.map_or(String::new(), |f| f.reference().to_owned())
    }

    fn pins(&self, part: usize, net: NetId) -> Pins {
        Pins {
            part: self.reference(part),
            net: self.name(net),
            pads: vec![],
        }
    }

    /// Says what feeds a net, and at what voltage.
    pub(crate) fn feed(&mut self, net: NetId, part: usize, volts: f64) {
        let pins = self.pins(part, net);
        match self.setup.sources.iter_mut().find(|s| s.from.net == pins.net) {
            Some(s) => {
                s.volts = volts;
                if s.from.part != pins.part {
                    (s.from, s.to) = (pins, None);
                }
            }
            None => self.setup.sources.push(Supply {
                name: net_short(&pins.net),
                volts,
                from: pins,
                ..Default::default()
            }),
        }
        // A part cannot take back what it gives through the same pins.
        let s = self.pins(part, net);
        self.setup.loads.retain(|l| l.from != s);
        self.join(net);
    }

    /// Says what a part takes from a net. Without a figure it is left out.
    pub(crate) fn draw(&mut self, rail: &Rail, part: usize, draws: Option<Demand>) {
        let pins = self.pins(part, rail.net);
        let at = |l: &Load| l.from.net == pins.net && l.from.part == pins.part;
        let Some(draws) = draws else {
            self.setup.loads.retain(|l| !at(l));
            self.join(rail.net);
            return;
        };
        match self.setup.loads.iter_mut().find(|l| at(l)) {
            Some(l) => l.draws = draws,
            None => self.setup.loads.push(Load {
                name: pins.part.clone(),
                draws,
                from: pins.clone(),
                ..Default::default()
            }),
        }
        let fed = self.setup.sources.iter().any(|s| s.from.net == pins.net);
        if let (false, Some(source), Some(volts)) = (fed, rail.source, rail.volts) {
            self.feed(rail.net, source, volts);
        }
        self.join(rail.net);
    }

    pub(crate) fn warm(&mut self, part: usize, watts: Option<f64>) {
        let name = self.reference(part);
        let Some(watts) = watts else {
            self.setup.parts.retain(|p| p.part != name);
            return;
        };
        match self.setup.parts.iter_mut().find(|p| p.part == name) {
            Some(p) => p.watts = watts,
            None => self.setup.parts.push(PartHeat {
                part: name,
                watts,
                ..Default::default()
            }),
        }
    }

    /// The solver follows the current back only if every part on the net says where it leaves, so either all of them
    /// use one ground they share, or none does.
    fn join(&mut self, net: NetId) {
        let design = self.design;
        let name = self.name(net);
        let grounds = |part: &str| -> Vec<&str> {
            let part = design
                .facts
                .part_of
                .get(part)
                .and_then(|&i| design.board.footprints.get(i));
            let pads = part.into_iter().flat_map(|f| &f.pads);
            let nets = pads.filter(|p| p.kind != PadKind::Unplated).filter_map(|p| {
                let n = design.board.nets.get(p.net.0 as usize)?;
                is_ground(&n.name).then_some(&*n.name)
            });
            nets.collect()
        };
        let s = &mut *self.setup;
        let mut ends: Vec<(String, &mut Option<Pins>)> = vec![];
        let sources = s.sources.iter_mut().filter(|s| s.from.net == name);
        ends.extend(sources.map(|s| {
            let part = design.facts.part_of.get(&*s.from.part);
            let part = part
                .and_then(|&p| regulator(design, p, net))
                .and_then(|p| design.board.footprints.get(p));
            let part = part.map_or(s.from.part.clone(), |f| f.reference().to_owned());
            (part, &mut s.to)
        }));
        let loads = s.loads.iter_mut().filter(|l| l.from.net == name);
        ends.extend(loads.map(|l| (l.from.part.clone(), &mut l.to)));
        let every: Vec<HashSet<&str>> = ends.iter().map(|e| grounds(&e.0).into_iter().collect()).collect();
        let mut shared: Vec<&str> = ends.first().map_or(vec![], |e| grounds(&e.0));
        shared.retain(|g| every.iter().all(|e| e.contains(g)));
        // The one the source has the most pins on.
        let count = |g: &str| shared.iter().filter(|s| **s == g).count();
        let ground = shared.iter().copied().max_by_key(|g| count(g));
        for (part, to) in ends {
            match ground {
                None => *to = None,
                Some(g) if to.as_ref().is_some_and(|t| t.net == g && t.part == part) => {}
                Some(g) => {
                    *to = Some(Pins {
                        part,
                        net: g.to_owned(),
                        pads: vec![],
                    });
                }
            }
        }
    }
}

impl Workspace {
    /// Changes the setup, keeps it, and asks again.
    pub(super) fn change_setup(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Supplies)) {
        let design = self.design.clone();
        let before = self.simulation.setup.clone();
        change(&mut Supplies {
            design: &design,
            setup: &mut self.simulation.setup,
        });
        if self.simulation.setup != before {
            self.simulation.unsaved = true;
            self.simulation.saving = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ms(500)).await;
                let _ = this.update(cx, |this, cx| {
                    if let Err(e) = this.save_setup() {
                        this.flash(format!("The simulation setup could not be saved: {e}"), cx);
                    }
                });
            }));
        }
        self.ask_solver(cx);
        cx.notify();
    }

    /// Saves the simulation setup beside the project, if it changed.
    pub(crate) fn save_setup(&mut self) -> io::Result<()> {
        if let (true, Some(path)) = (self.simulation.unsaved, &self.design.setup_file) {
            write(&self.simulation.setup, path)?;
        }
        self.simulation.unsaved = false;
        Ok(())
    }

    /// What the setup says feeds a net.
    pub(super) fn supply_of(&self, net: NetId) -> Option<&ecad_sim::Supply> {
        let name = self.full_net_name(net);
        self.simulation.setup.sources.iter().find(|s| s.from.net == name)
    }

    /// Something already takes current from a net.
    pub(super) fn has_load(&self, r: &Rail) -> bool {
        let name = self.full_net_name(r.net);
        self.simulation.setup.loads.iter().any(|l| l.from.net == name)
    }

    pub(super) fn set_source(&mut self, net: NetId, part: usize, cx: &mut Context<Self>) {
        let rail = rail(&mut self.simulation.rails, net);
        rail.source = Some(part);
        rail.loads.retain(|l| *l != part);
        let volts = rail.volts;
        let volts = self.supply_of(net).map(|s| s.volts).or(volts);
        match volts {
            Some(v) => self.change_setup(cx, |s| s.feed(net, part, v)),
            None => cx.notify(),
        }
    }
}

/// Writes beside the old file first, so a crash cannot leave half a file.
fn write(setup: &Setup, path: &Path) -> io::Result<()> {
    let part = path.with_extension("part");
    fs::write(&part, setup.to_json())?;
    fs::rename(part, path)
}

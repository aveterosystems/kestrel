//! What the user says about supplies, loads and warm parts, written into the solver's setup and saved with the project.

use std::io;

use ecad_actions::loads::{Supplies, loads_of};
use ecad_edit::Command;
use ecad_model::NetId;
use ecad_needs::Rail;
use gpui::Context;

use crate::{
    design::setup_file,
    simulate::rail,
    widgets::ms,
    workspace::{View, Workspace},
};

impl Workspace {
    /// Changes the setup, keeps it, and asks again. The loads belong to the board, so changing those is a step that can
    /// be undone. The rest is saved by itself.
    pub(crate) fn change_setup(&mut self, cx: &mut Context<Self>, change: impl FnOnce(&mut Supplies)) {
        let design = self.design.clone();
        let mut setup = self.simulation.setup.clone();
        change(&mut Supplies {
            board: &design.board,
            schematic: &design.schematic,
            setup: &mut setup,
        });
        let (loads, before) = (setup.loads(), self.simulation.setup.loads());
        let is_step = loads != before && !self.refuses_to_edit(cx);
        if loads != before && !is_step {
            // The boxes are made again with the figures that still count.
            self.simulation.fields.clear();
        }
        setup.set_loads(before);
        let is_other = setup != self.simulation.setup;
        self.simulation.setup = setup;
        if is_step {
            self.simulation.setup.set_loads(loads.clone());
            self.edit(&Command::Loads(loads.text().map(Into::into)), cx);
        }
        if is_other {
            self.simulation.unsaved = true;
            self.simulation.saving = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(ms(500)).await;
                let _ = this.update(cx, |this, cx| {
                    if let Err(e) = this.save_setup() {
                        this.flash(format!("Couldn't save the simulation setup: {e}"), cx);
                    }
                });
            }));
        }
        self.ask_solver(cx);
        cx.notify();
    }

    /// Goes over to the loads that the board has now, after a step back or one of somebody else.
    pub(crate) fn loads_follow(&mut self, cx: &mut Context<Self>) {
        if loads_of(&self.design.board) == self.simulation.setup.loads() {
            return;
        }
        // The parts and nets are the same, so the boxes can stay, and with them the keyboard.
        let mut fields = std::mem::take(&mut self.simulation.fields);
        fields.values_mut().for_each(|field| field.is_old = true);
        self.supplies_follow();
        self.simulation.fields = fields;
        if self.view == View::Simulate {
            self.ask_solver(cx);
            self.paint_results(cx);
        }
    }

    /// Saves the simulation setup beside the project, if it changed. The loads are saved with the board.
    pub(crate) fn save_setup(&mut self) -> io::Result<()> {
        if let (true, Some(path)) = (self.simulation.unsaved, &self.design.setup_file) {
            setup_file::save_rest(&self.simulation.setup, path)?;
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
            None => {
                self.ask_solver(cx);
                cx.notify();
            }
        }
    }
}

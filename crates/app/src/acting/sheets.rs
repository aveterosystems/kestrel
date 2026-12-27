//! Arranging the sheet on show, or the symbols selected on it.

use std::sync::Arc;

use ecad_actions::{Action, Arranging, Run, Watch, world_of};
use ecad_edit::schematic::{Command, Outcome};
use ecad_model::{Board, DesignSettings, Schematic};
use ecad_nets::Item;
use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    /// Puts what is on the sheet in better places, or only the selected symbols if there are some.
    pub(crate) fn arrange_sheet(&mut self, cx: &mut Context<Self>) {
        if self.refuses_to_edit(cx) {
            return;
        }
        if let Some(why) = self.why_not_act() {
            return self.flash(why, cx);
        }
        let schematic = self.drafting.history().schematic().clone();
        let Some(instance) = schematic.instances.get(self.sheet) else {
            return;
        };
        let only = self.symbols_to_arrange();
        let name = arranging_name(&only);
        let action = Action::ArrangeSheet(Arranging {
            sheet: instance.sheet as u32,
            only,
        });
        let doing = action.doing(&Board::default());
        let revision = self.drafting.revision;
        let work = move |watch: Watch| {
            // Sheets are arranged without a look at the board, which may not be there.
            let world = world_of(&Board::default(), &DesignSettings::default());
            let done = action.run(&Run {
                world: &world,
                schematic: &schematic,
                watch,
                length: &|_| String::new(),
            })?;
            Ok((steps(&schematic, &done.on_sheets)?, done.said))
        };
        let land = move |this: &mut Self, (steps, said): (Vec<Outcome>, String), cx: &mut Context<Self>| {
            if this.drafting.revision != revision {
                return this.flash("The schematic changed in the meantime. Try again.", cx);
            }
            let before = this.snapshot();
            this.draft_as_one(&steps, name, cx);
            this.film_from(&before, cx);
            if !this.is_trying() {
                this.flash(said, cx);
            }
        };
        self.carry_out(doing, work, land, cx);
    }

    /// What the command for it is called now.
    pub(crate) fn arranging_title(&self) -> &'static str {
        arranging_name(&self.symbols_to_arrange())
    }

    pub(crate) fn has_symbols_to_arrange(&self) -> bool {
        !self.symbols_to_arrange().is_empty()
    }

    /// The uuids of the symbols that are selected on the sheet on show.
    fn symbols_to_arrange(&self) -> Vec<Arc<str>> {
        let schematic = self.drafting.history().schematic();
        let Some(here) = schematic.instances.get(self.sheet).map(|instance| instance.sheet) else {
            return vec![];
        };
        let symbols = self
            .chosen_on_sheets()
            .into_iter()
            .filter_map(|chosen| match chosen.item {
                Item::Symbol(n) if chosen.sheet as usize == here => schematic.sheets[here].symbols.get(n as usize),
                _ => None,
            });
        symbols.map(|symbol| symbol.uuid.clone()).collect()
    }
}

fn arranging_name(only: &[Arc<str>]) -> &'static str {
    match only.is_empty() {
        true => "Arrange sheet",
        false => "Arrange the selected parts",
    }
}

/// What each command leads to, each from the schematic of the one before.
fn steps(schematic: &Schematic, commands: &[Command]) -> Result<Vec<Outcome>, String> {
    let mut steps: Vec<Outcome> = Vec::new();
    for command in commands {
        let last = steps.last().map_or(schematic, |last| &last.schematic);
        let step = command.on(last).map_err(|why| why.to_string())?;
        steps.push(step);
    }
    Ok(steps)
}

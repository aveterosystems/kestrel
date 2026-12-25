//! Numbering the parts: which of them, in which order, and from which number on.

use std::sync::Arc;

use ecad_edit::schematic::{Command, Count, Numbering, Order, Parts};
use ecad_model::Schematic;
use gpui::Context;

use crate::workspace::Workspace;

/// Which parts to number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Reach {
    #[default]
    All,
    Sheet,
    Selection,
}

/// What is chosen in the small window that numbers the parts.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NumberingChoices {
    pub reach: Reach,
    pub order: Order,
    pub count: Count,
    /// Whether those that have a number get a new one too.
    pub again: bool,
}

impl Workspace {
    /// How many of the parts it is about have no number, and how many they are.
    pub(crate) fn count_unnumbered(&self) -> (usize, usize) {
        let all = references(&self.design.schematic);
        (all.iter().filter(|one| !is_numbered(one)).count(), all.len())
    }

    pub(crate) fn number_parts(&mut self, cx: &mut Context<Self>) {
        let choices = self.drafting.numbering;
        let numbering = Numbering {
            parts: self.parts_to_number(),
            order: choices.order,
            count: choices.count,
            again: choices.again,
            // Two parts with one number are never meant.
            split_repeated: true,
            regroup_units: false,
        };
        self.renumber(&Command::Number(numbering), "Every part has its number already.", cx);
    }

    /// Takes the numbers away, so that R1 is R? again.
    pub(crate) fn clear_numbers(&mut self, cx: &mut Context<Self>) {
        let command = Command::ClearNumbers(self.parts_to_number());
        self.renumber(&command, "No part has a number.", cx);
    }

    fn renumber(&mut self, command: &Command, nothing: &str, cx: &mut Context<Self>) {
        let before = references(&self.design.schematic);
        self.draft(command, cx);
        let after = references(&self.design.schematic);
        // Numbering never changes how many parts there are, or their order.
        let changed = before.iter().zip(&after).filter(|(a, b)| a != b).count();
        self.flash(
            match changed {
                0 => nothing.to_owned(),
                1 => "1 part has another reference.".into(),
                many => format!("{many} parts have another reference."),
            },
            cx,
        );
    }

    fn parts_to_number(&self) -> Parts {
        match self.drafting.numbering.reach {
            Reach::All => Parts::All,
            Reach::Sheet => Parts::On(vec![self.sheet]),
            Reach::Selection => Parts::Chosen {
                items: self.chosen_on_sheets(),
                on: Some(self.sheet),
            },
        }
    }
}

/// The references of all parts, sheet by sheet. Power symbols have some too, which nobody sees.
fn references(schematic: &Schematic) -> Vec<Arc<str>> {
    let on = |instance: &ecad_model::SheetInstance| {
        let sheet = schematic.sheets.get(instance.sheet);
        let symbols = sheet.map_or(&[][..], |sheet| &sheet.symbols);
        let path = instance.path.clone();
        symbols.iter().filter_map(move |symbol| {
            let here = symbol.instances.iter().find(|i| i.path == path)?;
            (!here.reference.starts_with('#')).then(|| here.reference.clone())
        })
    };
    schematic.instances.iter().flat_map(on).collect()
}

fn is_numbered(reference: &str) -> bool {
    reference.ends_with(|last: char| last.is_ascii_digit())
}

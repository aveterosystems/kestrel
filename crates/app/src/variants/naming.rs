//! Making, naming and taking away variants. The list belongs to the board, which keeps it in its own file and in the
//! project file, so this needs a board.

use std::sync::Arc;

use ecad_edit::{
    Command as BoardCommand,
    schematic::{Command, Setting, SheetItem},
};
use ecad_model::{Variant, Variants, rename_variant};
use ecad_nets::Item;
use gpui::Context;

use crate::workspace::Workspace;

/// Why the list cannot change, if it cannot.
pub(crate) const NEEDS_BOARD: &str = "Variants are made with the board of the project open.";

impl Workspace {
    /// Adds a variant with the next free name, and chooses it.
    pub(crate) fn new_variant(&mut self, cx: &mut Context<Self>) {
        if !self.design.has_board {
            return self.flash(NEEDS_BOARD, cx);
        }
        let mut variants = self.design.board.variants.clone();
        let taken = |name: &str| variants.list.iter().any(|v| *v.name == *name);
        let Some(name) = (1..).map(|n| format!("Variant {n}")).find(|name| !taken(name)) else {
            return;
        };
        let name: Arc<str> = name.into();
        Arc::make_mut(&mut variants.list).push(Variant {
            name: name.clone(),
            description: "".into(),
        });
        self.edit(&BoardCommand::Variants(variants), cx);
        self.choose_variant(Some(name), cx);
    }

    /// Why a variant cannot be called `to`, if it cannot.
    pub(crate) fn why_not_named(&self, from: &str, to: &str) -> Option<&'static str> {
        let taken = self
            .design
            .board
            .variants
            .list
            .iter()
            .any(|v| *v.name == *to && *v.name != *from);
        match () {
            _ if to.is_empty() => Some("A variant needs a name."),
            _ if taken => Some("Another variant has that name."),
            _ => None,
        }
    }

    /// Renames a variant, or takes it away when `to` is `None`, on the board and on the symbols.
    pub(crate) fn rename_variant(&mut self, from: Arc<str>, to: Option<Arc<str>>, cx: &mut Context<Self>) {
        let step = if to.is_some() {
            super::undo::RENAME
        } else {
            super::undo::DELETE
        };
        let design = self.design.clone();
        let mut variants = design.board.variants.clone();
        let list = Arc::make_mut(&mut variants.list);
        match &to {
            Some(to) => list
                .iter_mut()
                .filter(|v| v.name == from)
                .for_each(|v| v.name = to.clone()),
            None => list.retain(|v| v.name != from),
        }
        for settings in Arc::make_mut(&mut variants.parts).values_mut() {
            rename_variant(settings, &from, to.as_ref());
        }
        Arc::make_mut(&mut variants.parts).retain(|_, settings| !settings.is_empty());
        if design.has_board {
            self.edit_named(&BoardCommand::Variants(variants), step, cx);
        }
        let items = symbols_with(&design.schematic, &from);
        if !items.is_empty() {
            let rename = Command::Set {
                items,
                to: Setting::RenameVariant {
                    from: from.clone(),
                    to: to.clone(),
                },
            };
            match rename.on(&self.design.schematic) {
                Ok(outcome) => self.draft_as_one(&[outcome], step, cx),
                Err(why) => self.flash(format!("Nothing was changed: {why}"), cx),
            }
        }
        if self.design.variant() == Some(&*from) {
            self.choose_variant(to, cx);
        }
    }

    /// Says what a variant is for.
    pub(crate) fn describe_variant(&mut self, name: &str, description: &str, cx: &mut Context<Self>) {
        let mut variants: Variants = self.design.board.variants.clone();
        let list = Arc::make_mut(&mut variants.list);
        list.iter_mut()
            .filter(|v| *v.name == *name)
            .for_each(|v| v.description = description.into());
        self.edit(&BoardCommand::Variants(variants), cx);
    }
}

/// The symbols of a schematic that differ in a variant, on any use of their sheet.
fn symbols_with(schematic: &ecad_model::Schematic, variant: &str) -> Vec<SheetItem> {
    let mut items = vec![];
    for (sheet, own) in (0..).zip(schematic.sheets.iter()) {
        for (n, symbol) in (0..).zip(own.symbols.iter()) {
            let differs = symbol
                .instances
                .iter()
                .flat_map(|i| &i.variants)
                .any(|v| *v.name == *variant);
            if differs {
                items.push(SheetItem {
                    sheet,
                    item: Item::Symbol(n),
                });
            }
        }
    }
    items
}

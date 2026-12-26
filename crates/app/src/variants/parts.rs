//! How one part differs in the variant chosen. A change goes to its symbols and its footprint together, so the two
//! halves of the design never disagree about it.

use ecad_edit::{
    Command as BoardCommand,
    schematic::{Command, Outcome, Setting, SheetItem},
};
use ecad_model::{PartVariant, put_variant, variant_of};
use ecad_nets::Item;
use gpui::Context;
use std::sync::Arc;

use crate::workspace::Workspace;

/// What a part is in the variant chosen.
pub(crate) struct InVariant {
    pub fitted: bool,
    pub value: Arc<str>,
}

impl Workspace {
    /// What the board part `part` is in the variant chosen. `None` when none is chosen.
    pub(crate) fn in_variant(&self, part: usize) -> Option<InVariant> {
        let variant = self.design.variant()?;
        let footprint = self.design.board.footprints.get(part)?;
        let all = self.design.board.variants.parts.get(&footprint.uuid);
        let settings = all.and_then(|all| variant_of(all, variant));
        Some(InVariant {
            fitted: settings
                .and_then(|s| s.do_not_fit)
                .map_or(!footprint.flags.do_not_fit, |not| !not),
            value: settings
                .and_then(|s| s.field("Value"))
                .unwrap_or(footprint.value())
                .into(),
        })
    }

    /// Fits the part in the variant chosen, or leaves it out.
    pub(crate) fn fit_in_variant(&mut self, part: usize, fitted: bool, cx: &mut Context<Self>) {
        self.change_part_variant(part, Change::Fitted(fitted), cx);
    }

    /// Gives the part another value in the variant chosen. The value as drawn takes the other one away.
    pub(crate) fn value_in_variant(&mut self, part: usize, value: &str, cx: &mut Context<Self>) {
        self.change_part_variant(part, Change::Value(value.into()), cx);
    }

    /// Makes one change on the footprint and on every symbol of its reference, each to its own settings, so that what
    /// else a symbol or footprint says about the variant stays.
    fn change_part_variant(&mut self, part: usize, change: Change, cx: &mut Context<Self>) {
        let design = self.design.clone();
        let Some(variant) = design.variant().map(Arc::<str>::from) else {
            return;
        };
        let Some(reference) = design.board.footprints.get(part).map(|f| f.reference()) else {
            return;
        };
        let uses = design.facts.symbols.get(reference).cloned().unwrap_or_default();
        let mut outcomes: Vec<Outcome> = vec![];
        for (at, n) in uses {
            let Some(path) = design.schematic.instances.get(at).map(|i| i.path.clone()) else {
                continue;
            };
            let sheet = design.schematic.instances[at].sheet;
            let Some(symbol) = design
                .schematic
                .sheets
                .get(sheet)
                .and_then(|s| s.symbols.get(n as usize))
            else {
                continue;
            };
            let own = symbol
                .instances
                .iter()
                .find(|i| i.path == path)
                .map_or(&[][..], |i| &i.variants[..]);
            let value = symbol
                .properties
                .iter()
                .find(|p| &*p.name == "Value")
                .map_or("", |p| &p.text.text);
            let to = change.on(own, &variant, !symbol.do_not_fit, value);
            let command = Command::Set {
                items: vec![SheetItem {
                    sheet: sheet as u32,
                    item: Item::Symbol(n),
                }],
                to: Setting::Variant { to, on: Some(at) },
            };
            match command.on(outcomes.last().map_or(&*design.schematic, |o| &o.schematic)) {
                Ok(outcome) => outcomes.push(outcome),
                Err(why) => return self.flash(format!("Nothing was changed: {why}"), cx),
            }
        }
        if !outcomes.is_empty() {
            self.draft_as_one(&outcomes, super::undo::CHANGE, cx);
        }
        if design.has_board {
            let mut variants = design.board.variants.clone();
            let parts = Arc::make_mut(&mut variants.parts);
            // Only the footprint chosen, as a board may have two with one reference before they are numbered anew.
            if let Some(footprint) = design.board.footprints.get(part) {
                let own = parts.entry(footprint.uuid.clone()).or_default();
                let to = change.on(own, &variant, !footprint.flags.do_not_fit, footprint.value());
                put_variant(own, to);
                if own.is_empty() {
                    parts.remove(&footprint.uuid);
                }
            }
            self.edit_named(&BoardCommand::Variants(variants), super::undo::CHANGE, cx);
        }
        cx.notify();
    }
}

/// One change to how a part differs in a variant.
enum Change {
    Fitted(bool),
    Value(Arc<str>),
}

impl Change {
    /// The settings of a symbol or footprint for `variant` after the change. What it is as drawn is what it goes back
    /// to without settings, so a setting that says the same is taken away.
    fn on(&self, own: &[PartVariant], variant: &Arc<str>, fitted: bool, value: &str) -> PartVariant {
        let mut settings = variant_of(own, variant).cloned().unwrap_or_else(|| PartVariant {
            name: variant.clone(),
            ..Default::default()
        });
        match self {
            Self::Fitted(to) => settings.do_not_fit = (*to != fitted).then_some(!to),
            Self::Value(to) => {
                settings.fields.retain(|(name, _)| &**name != "Value");
                if **to != *value {
                    settings.fields.push(("Value".into(), to.clone()));
                }
            }
        }
        settings
    }
}

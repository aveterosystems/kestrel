//! Where the user sees things. With symbols in another style a text can be drawn beside its place, so whatever moves
//! it by itself begins from there.

use std::collections::HashSet;

use ecad_edit::schematic::{Command, SheetItem};
use ecad_model::Point;
use ecad_nets::Item;

use crate::workspace::Workspace;

impl Workspace {
    /// The texts among these things that are drawn beside their places, and how far. One that goes along with its
    /// symbol is not among them, as it stays as far from its place.
    pub(super) fn displaced(&self, items: &[SheetItem]) -> Vec<(SheetItem, Point)> {
        let whole: HashSet<&SheetItem> = items.iter().filter(|i| matches!(i.item, Item::Symbol(_))).collect();
        let instances = &self.design.schematic.instances;
        let shift = |&thing: &SheetItem| {
            let Item::Field(symbol, _) = thing.item else {
                return None;
            };
            let item = Item::Symbol(symbol);
            if whole.contains(&SheetItem { item, ..thing }) {
                return None;
            }
            let is_its = |at: &usize| instances.get(*at).is_some_and(|i| i.sheet as u32 == thing.sheet);
            let at = std::iter::once(self.sheet).chain(0..instances.len()).find(is_its)?;
            let by = self.design.sheets.get(at)?.as_ref()?.text_shift(thing.item);
            (by != Point::ZERO).then_some((thing, by))
        };
        items.iter().filter_map(shift).collect()
    }

    /// The same command, for things that begin where they are seen.
    pub(super) fn as_seen(&self, command: &Command) -> Command {
        let fields = match command {
            Command::Move { items, .. }
            | Command::Turn { items, .. }
            | Command::Mirror { items, .. }
            | Command::Align { items, .. } => self.displaced(items),
            _ => vec![],
        };
        from_places(fields, command.clone())
    }
}

/// A command for texts that begin so far from their places.
pub(super) fn from_places(fields: Vec<(SheetItem, Point)>, command: Command) -> Command {
    if fields.is_empty() {
        return command;
    }
    Command::Displaced {
        fields,
        command: Box::new(command),
    }
}

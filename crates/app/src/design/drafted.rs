//! The design with its schematic after an edit. Its sheets show the edit at once. The nets, and all that goes by them,
//! are worked out in the background, see `sheet_files`.

use std::{collections::HashSet, sync::Arc};

use ecad_edit::schematic::{Change, SheetItem};
use ecad_model::Schematic;
use ecad_nets::Item;
use ecad_render::SheetScene;

use crate::design::Design;

impl Design {
    /// What else is known of the schematic still has to catch up.
    pub(crate) fn drafted(&self, schematic: &Schematic) -> Self {
        let uses = schematic.instances.iter().enumerate();
        let sheets = uses.map(|(at, now)| {
            let was = self.schematic.instances.iter().position(|i| i.path == now.path)?;
            let scene = self.sheets.get(was)?.as_ref()?;
            let is_same = Arc::ptr_eq(
                self.schematic.sheets.get(self.schematic.instances[was].sheet)?,
                schematic.sheets.get(now.sheet)?,
            );
            if is_same && was == at && self.schematic.wire_hops == schematic.wire_hops {
                Some(scene.clone())
            } else {
                patched(scene, schematic, at)
            }
        });
        Self {
            sheets: sheets.collect(),
            schematic: Arc::new(schematic.clone()),
            ..self.clone()
        }
    }
}

/// A sheet as it is after some edits, with only what they changed drawn anew. `at` is the use of it.
pub(crate) fn patched(scene: &Arc<SheetScene>, schematic: &Schematic, at: usize) -> Option<Arc<SheetScene>> {
    let whole = scene.whole();
    let was = whole.schematic.instances.get(whole.instance)?.sheet as u32;
    let change = Change::between(&whole.schematic, schematic);
    let fresh: HashSet<Item> = change
        .changed
        .iter()
        .chain(&change.added)
        .filter(|item| item.sheet == was)
        .map(|item| item.item)
        .collect();
    let now = |item| Some(change.follow(SheetItem { sheet: was, item })?.item);
    whole.patched(schematic, at, &fresh, now).map(Arc::new)
}

//! Placing the names of parts on the silkscreen. What that means is up to `ecad_actions`.

use std::collections::BTreeSet;

use ecad_actions::Action;
use ecad_edit::Item;
use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    /// Places the names of the selected parts, or of all when no part is selected.
    pub(super) fn place_names(&mut self, cx: &mut Context<Self>) {
        let part = |item: &Item| match item {
            Item::Footprint(part) | Item::Property(part, _) => Some(*part),
            _ => None,
        };
        let parts: BTreeSet<u32> = self.selection.things().iter().filter_map(part).collect();
        let chosen = (!parts.is_empty()).then(|| parts.into_iter().collect());
        self.act(Action::PlaceNames(chosen), cx);
    }
}

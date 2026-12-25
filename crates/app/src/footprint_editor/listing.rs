//! What the footprint holds, as rows of the browser on the left: its fields, pads, drawings and texts.

use ecad_edit::footprint::Item;
use ecad_model::Board;
use gpui::Context;

use crate::{
    footprint_editor::{commands::every_item, pads::kind_name, properties::shape_kind_name},
    workspace::Workspace,
};

impl Workspace {
    /// Every thing of the open footprint in the order the browser lists them.
    pub(crate) fn footprint_rows(&self) -> Vec<Item> {
        let editor = self.footprint.open.as_deref().filter(|_| self.in_footprint());
        editor.map_or_else(Vec::new, |e| every_item(e.history.footprint()))
    }

    /// The name of a thing of the footprint and what the second column says of it.
    pub(crate) fn footprint_row_text(&self, item: Item) -> Option<(String, String)> {
        let f = self.footprint.open.as_deref()?.history.footprint();
        let layer = |layer| self.footprint_layer_name(layer);
        Some(match item {
            Item::Pad(k) => {
                let pad = f.pads.get(k as usize)?;
                let name = if pad.number.is_empty() {
                    "Pad".to_owned()
                } else {
                    format!("Pad {}", pad.number)
                };
                (name, kind_name(pad.kind).to_owned())
            }
            Item::Shape(k) => {
                let shape = f.shapes.get(k as usize)?;
                (shape_kind_name(&shape.kind).to_owned(), layer(shape.layer))
            }
            Item::Text(k) => {
                let text = f.texts.get(k as usize)?;
                let words = ecad_text::fill_in(&text.text, text.layer, Some(f), &Board::default()).text;
                (words, layer(text.layer))
            }
            Item::Property(k) => {
                let property = f.properties.get(k as usize)?;
                (property.name.to_string(), property.value.to_string())
            }
        })
    }

    /// Selects a thing from its row, or with `add` puts it in or takes it out of the selection.
    pub(crate) fn choose_footprint_row(&mut self, item: Item, add: bool, cx: &mut Context<Self>) {
        let Some(editor) = self.footprint.open.as_deref_mut() else {
            return;
        };
        match editor.selection.iter().position(|i| *i == item) {
            Some(at) if add => drop(editor.selection.remove(at)),
            None if add => editor.selection.push(item),
            _ => editor.selection = vec![item],
        }
        cx.notify();
    }

    /// Whether a thing of the footprint is selected, and whether it is the first of those.
    pub(crate) fn footprint_row_on(&self, item: Item) -> (bool, bool) {
        let selection = self.footprint.open.as_deref().map_or(&[][..], |e| &e.selection[..]);
        (selection.contains(&item), selection.first() == Some(&item))
    }
}

//! What the unit on show holds, as rows of the browser on the left: its pins, drawings, texts and fields.

use ecad_edit::symbol::Item;

use crate::{library_editor::shape_kind_name, symbol_editor::choices::kind_name, workspace::Workspace};

impl Workspace {
    /// Every thing of the unit on show in the order the browser lists them.
    pub(crate) fn symbol_rows(&self) -> Vec<Item> {
        let editor = self.symbol.open.as_deref().filter(|_| self.in_symbol());
        editor.map_or_else(Vec::new, |e| e.shown().every_item(e.history.symbol()))
    }

    /// The name of a thing of the symbol and what the second column says of it.
    pub(crate) fn symbol_row_text(&self, item: Item) -> Option<(String, String)> {
        let s = self.symbol.open.as_deref()?.history.symbol();
        let unit = |u: u32| s.units.get(u as usize);
        Some(match item {
            Item::Pin(u, k) => {
                let pin = unit(u)?.pins.get(k as usize)?;
                let name = if pin.name.is_empty() {
                    kind_name(pin.kind).to_owned()
                } else {
                    pin.name.to_string()
                };
                (format!("Pin {}", pin.number), name)
            }
            Item::Shape(u, k) => (
                shape_kind_name(&unit(u)?.shapes.get(k as usize)?.kind).to_owned(),
                "Body".to_owned(),
            ),
            Item::Text(u, k) => (unit(u)?.texts.get(k as usize)?.text.to_string(), "Text".to_owned()),
            Item::Field(k) => {
                let field = s.properties.get(k as usize)?;
                (field.name.to_string(), field.text.text.to_string())
            }
        })
    }
}

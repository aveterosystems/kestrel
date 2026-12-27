//! A symbol on a sheet: its heading, and the panel of one that the board does not have yet.

use ecad_model::Symbol;
use ecad_nets::{Page, property};
use ecad_parts::what_it_is;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div};

use super::heading::Named;
use crate::{widgets::marked, workspace::Workspace};

impl Workspace {
    /// The panel of a symbol that is no part of the board, by its place on a use of a sheet. `None` of a power symbol,
    /// which is no part at all.
    pub(super) fn new_part_properties(
        &mut self,
        (at, n): (usize, u32),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Vec<AnyElement>> {
        let page = Page::new(&self.design.schematic, at)?;
        let reference = page.reference(self.symbol_at(at, n)?).to_owned();
        if reference.starts_with('#') {
            return None;
        }
        let commands = [("rotate", "Rotate"), ("mirror", "Mirror"), ("delete", "Delete")];
        let mut out = vec![self.symbol_heading((at, n), &commands, cx)?];
        out.extend(self.fields_section(window, cx));
        out.extend(self.datasheet_section(&reference, window, cx));
        out.extend(self.include_section(window, cx));
        out.extend(self.part_pins(&reference, &[], window, cx));
        out.extend(self.part_fabrication(None, window, cx));
        Some(out)
    }

    /// Its picture, its reference, what it is and the sheet it is on.
    pub(super) fn symbol_heading(
        &self,
        (at, n): (usize, u32),
        commands: &[Named],
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let symbol = self.symbol_at(at, n)?;
        let page = Page::new(&self.design.schematic, at)?;
        let picture = self.symbol_picture(page.sheet(), symbol, page.unit(symbol));
        let value = property(&symbol.properties, "Value").unwrap_or_default();
        // A part that only its value tells of, as most chips, has no room left for the sheet.
        let said = property(&symbol.properties, "Description").unwrap_or_default();
        let about = match what_it_is(&symbol.id, page.reference(symbol), said) {
            Some(what) => format!("{what}, {}", self.design.sheet_name(at)),
            None => value.to_owned(),
        };
        let about = div().truncate().child(marked(about)).into_any_element();
        let buttons = self.head_commands(commands, cx);
        Some(self.heading_of(picture, page.full_reference(symbol), Some(about), buttons))
    }

    /// The first symbol of a part: the use of its sheet, and its place there.
    pub(super) fn symbol_of(&self, reference: &str) -> Option<(usize, u32)> {
        self.design.facts.symbols.get(reference)?.first().copied()
    }

    pub(super) fn symbol_at(&self, at: usize, n: u32) -> Option<&Symbol> {
        let sheet = self.design.schematic.instances.get(at)?.sheet;
        self.design.schematic.sheets.get(sheet)?.symbols.get(n as usize)
    }
}

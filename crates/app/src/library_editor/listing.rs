//! What the editor in front holds, as rows of the browser on the left: each row picks its thing, and Shift adds it.

use gpui::Context;

use crate::workspace::Workspace;

impl Workspace {
    /// How many rows the editor in front lists.
    pub(crate) fn library_row_count(&self) -> usize {
        match () {
            _ if self.in_footprint() => self.footprint_rows().len(),
            _ if self.in_symbol() => self.symbol_rows().len(),
            _ => 0,
        }
    }

    /// The name of the thing in row `i` and what the second column says of it.
    pub(crate) fn library_row_text(&self, i: usize) -> Option<(String, String)> {
        match () {
            _ if self.in_footprint() => self.footprint_row_text(*self.footprint_rows().get(i)?),
            _ if self.in_symbol() => self.symbol_row_text(*self.symbol_rows().get(i)?),
            _ => None,
        }
    }

    /// Selects the thing in row `i`, or with `add` puts it in or takes it out of the selection.
    pub(crate) fn choose_library_row(&mut self, i: usize, add: bool, cx: &mut Context<Self>) {
        if self.in_footprint() {
            let item = self.footprint_rows().get(i).copied();
            if let Some((item, editor)) = item.zip(self.footprint.open.as_deref_mut()) {
                super::choose_row(&mut editor.selection, item, add);
            }
        } else if self.in_symbol() {
            let item = self.symbol_rows().get(i).copied();
            if let Some((item, editor)) = item.zip(self.symbol.open.as_deref_mut()) {
                super::choose_row(&mut editor.selection, item, add);
            }
        }
        cx.notify();
    }

    /// Whether the thing in row `i` is selected, and whether it is the first of those.
    pub(crate) fn library_row_on(&self, i: usize) -> (bool, bool) {
        let footprint = self.footprint.open.as_deref().filter(|_| self.in_footprint());
        let symbol = self.symbol.open.as_deref().filter(|_| self.in_symbol());
        let footprint = footprint.zip(self.footprint_rows().get(i).copied());
        let symbol = symbol.zip(self.symbol_rows().get(i).copied());
        match (footprint, symbol) {
            (Some((editor, item)), _) => super::row_state(&editor.selection, &item),
            (_, Some((editor, item))) => super::row_state(&editor.selection, &item),
            _ => (false, false),
        }
    }
}

/// What a drawing is called.
pub(crate) fn shape_kind_name(kind: &ecad_model::ShapeKind) -> &'static str {
    use ecad_model::ShapeKind;
    match kind {
        ShapeKind::Line { .. } => "Line",
        ShapeKind::Arc(_) => "Arc",
        ShapeKind::Circle { .. } => "Circle",
        ShapeKind::Rect { .. } => "Rectangle",
        ShapeKind::Polygon(_) => "Polygon",
        ShapeKind::Bezier(_) => "Curve",
    }
}

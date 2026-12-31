//! The roughness of the copper layer that is picked in the table of layers, under the table, as in Altium's
//! properties of a layer. The table has no room for two more columns.

use ecad_model::StackKind;
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{figures::Figure, name_of};
use crate::workspace::Workspace;

impl Workspace {
    /// Rz of both faces of the picked copper, or how to pick some.
    pub(super) fn roughness_line(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let chosen = self.stack_page.chosen;
        let sheet = self.design.board.stackup.get(chosen).cloned();
        let line = div().flex().items_center().gap(px(12.)).px(px(9.)).pt(px(12.));
        let Some(sheet) = sheet.filter(|s| matches!(s.kind, StackKind::Copper(_))) else {
            let words = "Pick a copper layer to set the roughness of its foil.";
            return line.text_color(self.theme.ink3).child(words).into_any_element();
        };
        let mut face = |upper: bool, name: &'static str| {
            let field = self.stack_box(Figure::Roughness(chosen, upper), window, cx).w(px(64.));
            div().flex().items_center().gap(px(8.)).child(name).child(field)
        };
        let (upper, lower) = (face(true, "Upper face"), face(false, "Lower face"));
        line.child(format!("Rz of {}, µm", name_of(&sheet)))
            .child(upper)
            .child(lower)
            .child(div().text_color(self.theme.ink3).child("Empty is taken as smooth."))
            .into_any_element()
    }
}

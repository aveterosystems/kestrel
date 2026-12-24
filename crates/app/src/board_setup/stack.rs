//! The layers of the board, from top to bottom.

use ecad_model::{LayerId, StackKind, StackLayer};
use gpui::{AnyElement, Hsla, IntoElement, ParentElement, Styled, div, px};

use super::grid::Page;
use crate::{design::Design, widgets::swatch};

impl Page<'_> {
    pub(super) fn stack(&self, design: &Design, colour: impl Fn(LayerId) -> Hsla) -> Vec<AnyElement> {
        let stack = &design.board.stackup;
        if stack.is_empty() {
            return vec![self.note("This design has no layer stack.")];
        }
        // Silkscreen and paste are listed in the file without a thickness of their own.
        let rows = stack.iter().filter(|ply| ply.thickness > 0).map(|ply| {
            let layer = copper_of(ply);
            let name = div()
                .flex()
                .items_center()
                .gap(px(7.))
                .children(layer.map(|layer| swatch(colour(layer))))
                .child(div().min_w_0().truncate().child(name(ply).to_owned()));
            let mut row = vec![name.into_any_element()];
            row.extend(self.figures(design, ply).map(IntoElement::into_any_element));
            row
        });
        let titles = ["Layer", "Material", "µm", "εr", "50 Ω", "45 Ω"];
        let thickness: i64 = stack.iter().map(|ply| ply.thickness).sum();
        let about = format!(
            "{} thick in all. 50 Ω and 45 Ω give the width a single track on an outer layer needs.",
            self.unit.full(thickness as f64, 2)
        );
        vec![
            self.grid(&titles, 2, rows.collect()),
            self.note(about),
            self.note("These come from the design. Changing them here is not built yet."),
        ]
    }

    /// All but the name: material, thickness, permittivity, and the widths for 50 and 45 Ω.
    fn figures(&self, design: &Design, ply: &StackLayer) -> [String; 5] {
        let material = ply.material.as_deref().unwrap_or(match ply.kind {
            StackKind::Copper(_) => "Copper",
            StackKind::Finish => "Mask",
            _ => "",
        });
        let outer = copper_of(ply).filter(|layer| design.outer(*layer));
        let width = |ohms| outer.map_or(String::new(), |layer| self.show(design.width_for(ohms, layer)));
        [
            material.to_owned(),
            format!("{:.0}", ply.thickness as f64 / 1e3),
            ply.permittivity.map_or(String::new(), |e| e.to_string()),
            width(50.),
            width(45.),
        ]
    }
}

fn copper_of(ply: &StackLayer) -> Option<LayerId> {
    match ply.kind {
        StackKind::Copper(layer) => Some(layer),
        _ => None,
    }
}

fn name(ply: &StackLayer) -> &str {
    match ply.kind {
        StackKind::Core => "Core",
        StackKind::Prepreg => "Prepreg",
        _ => &ply.name,
    }
}

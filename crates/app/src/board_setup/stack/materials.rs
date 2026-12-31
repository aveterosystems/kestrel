//! What insulation can be made of, with figures that somebody has published.

use std::sync::Arc;

use ecad_edit::SheetSetting;
use ecad_model::{StackKind, StackLayer};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, div, px};

use super::{
    layers::{BESIDE, chosen_in},
    name_of,
};
use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::{chooser, opens},
    workspace::Workspace,
};

#[derive(Clone, Debug, PartialEq)]
struct Material {
    name: Arc<str>,
    permittivity: f64,
    loss_tangent: f64,
}

/// FR4 to PTFE are KiCad's, from `dielectric_material.cpp`. The others are the makers' own typical figures: Isola's
/// 370HR sheet at 2 GHz, Panasonic's for Megtron 6 R-5775(K) at 13 GHz, and Rogers' for the RO4000 series with the
/// dielectric constant for design and the loss at 10 GHz.
const KNOWN: [(&str, f64, f64); 8] = [
    ("FR4", 4.5, 0.02),
    ("FR408-HR", 3.69, 0.0091),
    ("Isola 370HR", 4.04, 0.021),
    ("Megtron 6", 3.62, 0.0046),
    ("RO4350B", 3.66, 0.0037),
    ("RO4003C", 3.55, 0.0027),
    ("Polyimide", 3.2, 0.004),
    ("PTFE", 2.1, 0.0002),
];

/// The known materials, and those of this board that are not among them.
fn on_offer(stack: &[StackLayer]) -> Vec<Material> {
    let known = KNOWN.map(|(name, permittivity, loss_tangent)| Material {
        name: name.into(),
        permittivity,
        loss_tangent,
    });
    let mut all: Vec<Material> = known.into();
    for sheet in stack {
        if let (StackKind::Core | StackKind::Prepreg, Some(name), Some(permittivity), Some(loss_tangent)) =
            (sheet.kind, &sheet.material, sheet.permittivity, sheet.loss_tangent)
            && !all.iter().any(|m| m.name == *name)
        {
            all.push(Material {
                name: name.clone(),
                permittivity,
                loss_tangent,
            });
        }
    }
    all
}

impl Workspace {
    /// What a sheet is made of, to be chosen for insulation.
    pub(super) fn material_of_sheet(&self, i: usize, sheet: &StackLayer, cx: &mut Context<Self>) -> AnyElement {
        let now = sheet.material.clone();
        if !matches!(sheet.kind, StackKind::Core | StackKind::Prepreg) {
            let usual = if sheet.kind == StackKind::Finish { "" } else { "Copper" };
            let name = now.as_deref().unwrap_or(usual).to_owned();
            return div()
                .pl(px(BESIDE))
                .truncate()
                .text_color(self.theme.ink3)
                .child(name)
                .into_any_element();
        }
        let shown = now.as_deref().unwrap_or("Not given").to_owned();
        let button = chooser(
            ("material", i),
            format!("Material of {}", name_of(sheet)),
            shown,
            &self.theme,
        );
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |material: Material| {
                let Material {
                    name,
                    permittivity,
                    loss_tangent,
                } = material;
                let on = now.as_ref() == Some(&name);
                let to = SheetSetting::Material {
                    name: name.clone(),
                    permittivity,
                    loss_tangent,
                };
                let line = MenuLine::new(name.to_string(), move |this, _, cx| {
                    this.set_sheet_to(i, to.clone(), cx)
                });
                Some(line.on(on).keys(format!("εr {permittivity}, tan δ {loss_tangent}")))
            };
            let list = on_offer(&this.design.board.stackup).into_iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        chosen_in(button)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_material_of_the_board_is_offered_once() {
        let sheet = |name: &str| StackLayer {
            name: "dielectric 1".into(),
            kind: StackKind::Core,
            thickness: 100_000,
            material: Some(name.into()),
            colour: None,
            permittivity: Some(5.),
            loss_tangent: Some(0.03),
            roughness: Default::default(),
            spec_frequency: None,
            dielectric_model: Default::default(),
        };
        let all = on_offer(&[sheet("Our own"), sheet("FR4"), sheet("Our own")]);
        assert_eq!(all.len(), KNOWN.len() + 1);
        assert_eq!(all.last().map(|m| &*m.name), Some("Our own"));
        // What the file calls FR4 keeps its own figures, but whoever picks it gets the usual ones.
        assert_eq!(all[0].permittivity, 4.5);
    }
}

//! The table of sheets: what each is, and its figures.

use ecad_edit::{SheetSetting, StackEdit};
use ecad_model::{CopperUse, DielectricModel, LayerKind, StackKind, StackLayer};
use gpui::{
    AnyElement, Context, Div, IntoElement, MouseButton, MouseDownEvent, ParentElement, Role, Stateful, Styled, Window,
    div, prelude::*, px,
};

use super::{figures::Figure, name_of, section::ROW, sheets};
use crate::{
    overlays::{MenuLine, OverlayContent},
    widgets::rows::cells,
    widgets::{chooser, opens, swatch},
    workspace::Workspace,
};

/// The columns and how wide they are. Figures stand to the right. Names and materials share what is left.
const COLUMNS: [(&str, f32); 9] = [
    ("Layer", 0.),
    ("Type", 96.),
    ("Material", 0.),
    ("µm", -70.),
    ("Weight", -62.),
    ("εr", -60.),
    ("tan δ", -64.),
    ("GHz", -52.),
    ("Model", 94.),
];

/// How high the row of titles is.
pub(super) const TITLES: f32 = 28.;

/// The room beside the words of a chooser, which the other words of its column keep as well.
pub(super) const BESIDE: f32 = 6.;

/// Copper as it is ordered: an ounce spread over a square foot.
const OUNCE: f64 = 34_800.;

/// How the models are called on the row, and in the menu, where there is room for whose the wideband one is.
const MODELS: [(&str, &str, DielectricModel); 2] = [
    ("Constant", "Constant", DielectricModel::Constant),
    (
        "Wideband",
        "Wideband, Djordjevic-Sarkar",
        DielectricModel::DjordjevicSarkar,
    ),
];

const USES: [(&str, CopperUse); 3] = [
    ("Signal", CopperUse::Signal),
    ("Plane", CopperUse::Power),
    ("Mixed", CopperUse::Mixed),
];

impl Workspace {
    pub(super) fn layers_table(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let design = self.design.clone();
        let rows: Vec<AnyElement> = sheets(&design.board.stackup)
            .map(|(i, sheet)| self.sheet_row(i, sheet, window, cx))
            .collect();
        let roughness = self.roughness_line(window, cx);
        let theme = &self.theme;
        let mil = self.unit() == crate::settings::Unit::Mil;
        let titles = COLUMNS.map(|(name, wide)| {
            let name = if name == "µm" && mil { "mil" } else { name };
            let beside = if matches!(name, "Type" | "Material" | "Model") {
                BESIDE
            } else {
                0.
            };
            (wide, div().pl(px(beside)).child(name).into_any_element())
        });
        div()
            .id("layers")
            .role(Role::Grid)
            .aria_label("Layers")
            .flex_1()
            .min_w_0()
            .child(cells(titles.into()).h(px(TITLES)).px(px(9.)).text_color(theme.ink3))
            .children(rows)
            .child(roughness)
    }

    fn sheet_row(&mut self, i: usize, sheet: &StackLayer, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let copper = match sheet.kind {
            StackKind::Copper(layer) => Some(layer),
            _ => None,
        };
        let weight = copper.map_or(String::new(), |_| weight(sheet.thickness));
        let mut figure = |figure| self.stack_box(figure, window, cx).into_any_element();
        let thickness = figure(Figure::Thickness(i));
        let nothing = || div().into_any_element();
        let (permittivity, loss) = match copper {
            Some(_) => (nothing(), nothing()),
            None => (figure(Figure::Permittivity(i)), figure(Figure::LossTangent(i))),
        };
        let insulation = matches!(sheet.kind, StackKind::Core | StackKind::Prepreg);
        let frequency = if insulation {
            figure(Figure::SpecFrequency(i))
        } else {
            nothing()
        };
        let model = if insulation {
            self.model_of_sheet(i, sheet, cx)
        } else {
            nothing()
        };
        let theme = &self.theme;
        let row = [
            self.sheet_name(sheet),
            self.kind_of_sheet(i, sheet, cx),
            self.material_of_sheet(i, sheet, cx),
            thickness,
            div().text_color(theme.ink3).child(weight).into_any_element(),
            permittivity,
            loss,
            frequency,
            model,
        ];
        let row = COLUMNS.iter().map(|c| c.1).zip(row).collect();
        self.row_of_sheet(i, row, cx).into_any_element()
    }

    /// The name of a sheet, with the colour of its copper.
    pub(super) fn sheet_name(&self, sheet: &StackLayer) -> AnyElement {
        let copper = match sheet.kind {
            StackKind::Copper(layer) => Some(layer),
            _ => None,
        };
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .children(copper.map(|layer| swatch(self.colour_of(layer))))
            .child(div().min_w_0().truncate().child(name_of(sheet)))
            .into_any_element()
    }

    /// A row of either table. To press anywhere in it picks its sheet.
    pub(super) fn row_of_sheet(&self, i: usize, row: Vec<(f32, AnyElement)>, cx: &mut Context<Self>) -> Stateful<Div> {
        let chosen = self.stack_page.chosen == i;
        let pick = self.theme.pick;
        cells(row)
            .id(("sheet", i))
            .debug_selector(|| format!("sheet {i}"))
            .role(Role::Row)
            .h(px(ROW))
            .px(px(9.))
            .rounded(px(8.))
            .when(chosen, |s| s.bg(pick))
            .capture_any_mouse_down(cx.listener(move |this, _, _, cx| {
                this.stack_page.chosen = i;
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let (x, y) = (f32::from(event.position.x), f32::from(event.position.y));
                    this.open_menu_at(this.lines_of_pairs(), x, y, window, cx);
                }),
            )
    }

    /// What a copper layer is for, or whether insulation is prepreg or core.
    fn kind_of_sheet(&self, i: usize, sheet: &StackLayer, cx: &mut Context<Self>) -> AnyElement {
        let choices: Vec<(&str, SheetSetting, bool)> = match sheet.kind {
            StackKind::Copper(layer) => {
                let now = self.design.board.layers.get(layer.0 as usize).map(|l| l.kind);
                let choice = |(name, to)| (name, SheetSetting::Use(to), now == Some(LayerKind::Copper(to)));
                USES.map(choice).into()
            }
            StackKind::Core | StackKind::Prepreg => [("Prepreg", true), ("Core", false)]
                .map(|(name, to)| {
                    let now = (sheet.kind == StackKind::Prepreg) == to;
                    (name, SheetSetting::Prepreg(to), now)
                })
                .into(),
            StackKind::Finish => {
                return div()
                    .pl(px(BESIDE))
                    .text_color(self.theme.ink3)
                    .child("Solder mask")
                    .into_any_element();
            }
        };
        // The one kind that KiCad has beside these.
        let now = choices.iter().find(|c| c.2).map_or("Jumper", |c| c.0);
        let button = chooser(("kind", i), format!("Type of {}", name_of(sheet)), now, &self.theme);
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |(name, to, on): &(&'static str, SheetSetting, bool)| {
                let to = to.clone();
                Some(MenuLine::new(*name, move |this, _, cx| this.set_sheet_to(i, to.clone(), cx)).on(*on))
            };
            let list = choices.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        chosen_in(button)
    }

    /// How the dielectric constant and loss tangent of insulation change with frequency.
    fn model_of_sheet(&self, i: usize, sheet: &StackLayer, cx: &mut Context<Self>) -> AnyElement {
        let name_of_model = |model| MODELS.iter().find(|m| m.2 == model).map_or("", |m| m.0);
        let now = sheet.dielectric_model;
        let label = format!("Dielectric model of {}", name_of(sheet));
        let button = chooser(("model", i), label, name_of_model(now), &self.theme);
        let button = opens(button, cx, move |this, at, window, cx| {
            let line = |&(_, name, to): &(&str, &'static str, DielectricModel)| {
                let set = move |this: &mut Self, _: &mut Window, cx: &mut Context<Self>| {
                    this.set_sheet_to(i, SheetSetting::DielectricModel(to), cx)
                };
                Some(MenuLine::new(name, set).on(to == now))
            };
            let list = MODELS.iter().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        chosen_in(button)
    }

    /// Changes one sheet, and the one opposite if the halves are kept alike.
    pub(super) fn set_sheet_to(&mut self, sheet: usize, to: SheetSetting, cx: &mut Context<Self>) {
        let mirrored = self.stack_page.keep_symmetric;
        self.change_stack(StackEdit::Sheet { sheet, to, mirrored }, cx);
    }
}

/// A chooser as it stands in a cell, with room for the ring that shows where the keyboard is.
pub(super) fn chosen_in(button: Stateful<Div>) -> AnyElement {
    let button = button.h(px(22.)).px(px(BESIDE)).max_w_full();
    div().flex().child(button).into_any_element()
}

/// How much copper that is, as it is ordered.
fn weight(thickness: i64) -> String {
    let ounces = thickness as f64 / OUNCE;
    let round = (ounces * 10.).round() / 10.;
    if round < 0.1 {
        String::new()
    } else {
        format!("{round} oz")
    }
}

#[cfg(test)]
mod tests {
    use super::weight;

    #[test]
    fn copper_is_named_by_its_weight() {
        assert_eq!(weight(35_000), "1 oz");
        assert_eq!(weight(17_500), "0.5 oz");
        assert_eq!(weight(70_000), "2 oz");
        assert_eq!(weight(1_000), "");
    }
}

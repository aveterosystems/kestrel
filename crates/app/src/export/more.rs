//! What some board makers and assemblers ask for: layers, origin, vias, silkscreen and the parts list.

use ecad_kicad::Plotting;
use ecad_model::{LayerId, to_mm};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Toggled, div, prelude::*, px};

use super::{
    choices::{Origin, Vias, columns_of, is_needed, plotting},
    view::heading,
};
use crate::{
    widgets::{Seg, choice, quiet, seg},
    workspace::Workspace,
};

const ORIGINS: [(Origin, &str); 2] = [(Origin::OfBoard, "Drill and place origin"), (Origin::Zero, "0, 0")];
const VIAS: [(Vias, &str); 3] = [
    (Vias::AsOnBoard, "As on the board"),
    (Vias::Covered, "Covered"),
    (Vias::Open, "Open"),
];

impl Workspace {
    /// All of it has a good answer already, so it is folded away at first.
    pub(super) fn more_choices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let choices = &self.settings.export;
        let asked = plotting(&self.design);
        let origin = seg(
            "exportOrigin",
            Seg::Wide,
            ORIGINS.map(|(_, name)| choice(name)).into(),
            ORIGINS.iter().position(|(origin, _)| *origin == choices.origin),
            &self.theme,
            cx,
            |this, i, _, cx| this.choose(cx, |choices| choices.origin = ORIGINS[i].0),
        );
        let vias = seg(
            "exportVias",
            Seg::Wide,
            VIAS.map(|(_, name)| choice(name)).into(),
            VIAS.iter().position(|(vias, _)| *vias == choices.vias),
            &self.theme,
            cx,
            |this, i, _, cx| this.choose(cx, |choices| choices.vias = VIAS[i].0),
        );
        let silk = self.export_tick(
            "Keep silkscreen off mask openings",
            "",
            choices.cut_silk,
            true,
            cx,
            |choices, on| choices.cut_silk = on,
        );
        let not_fitted = self.export_tick(
            "List parts that are not fitted",
            "",
            choices.list_not_fitted,
            true,
            cx,
            |choices, on| choices.list_not_fitted = on,
        );
        vec![
            heading("Layers").mt(px(0.)).into_any_element(),
            self.export_layers(cx).into_any_element(),
            heading("Measured from").into_any_element(),
            origin.into_any_element(),
            self.small_print(origin_words(asked, choices.origin)),
            heading("Mask over vias").into_any_element(),
            vias.into_any_element(),
            self.small_print(vias_words(asked, choices.vias)),
            silk.mt(px(8.)).into_any_element(),
            heading("Columns of the bill of materials").into_any_element(),
            self.export_columns(cx).into_any_element(),
            not_fitted.mt(px(4.)).into_any_element(),
            self.small_print("Pick and place never has them.".to_owned()),
        ]
    }

    fn small_print(&self, words: String) -> AnyElement {
        div()
            .mt(px(3.))
            .text_size(px(12.))
            .text_color(self.theme.ink3)
            .child(words)
            .into_any_element()
    }

    /// A button for each layer. Those a maker needs are on for every board that is opened.
    fn export_layers(&self, cx: &mut Context<Self>) -> Div {
        let choices = &self.settings.export;
        let without = self.export.without;
        let layers = self.design.board.layers.iter().take(128).enumerate();
        chips().children(layers.map(|(i, layer)| {
            let id = LayerId(i as u8);
            let on = choices.has_layer(id, layer, without);
            let title = layer.title.as_deref().unwrap_or(&layer.name).to_owned();
            let (name, needed) = (layer.name.to_string(), is_needed(layer));
            self.chip(("layer", i), title, on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if needed {
                        // There is no taking one out of a set of layers.
                        let others = this.export.without.iter().filter(|other| *other != id);
                        this.export.without = others.chain(on.then_some(id)).collect();
                        this.export.note = None;
                        cx.notify();
                    } else {
                        let name = name.clone();
                        this.choose(cx, |choices| _ = switch(&mut choices.drawings, name, !on));
                    }
                }))
        }))
    }

    /// A button for each column that this board can fill.
    fn export_columns(&self, cx: &mut Context<Self>) -> Div {
        let chosen = &self.settings.export.columns;
        let columns = columns_of(&self.design.board).into_iter().enumerate();
        chips().children(columns.map(|(i, name)| {
            let on = chosen.contains(&name);
            self.chip(("column", i), name.clone(), on)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let name = name.clone();
                    this.choose(cx, |choices| _ = switch(&mut choices.columns, name, !on));
                }))
        }))
    }

    fn chip(&self, id: (&'static str, usize), name: impl Into<SharedString>, on: bool) -> gpui::Stateful<Div> {
        let name = name.into();
        let selector = name.to_string();
        quiet(id, name, on, &self.theme)
            .debug_selector(|| selector)
            .aria_toggled(if on { Toggled::True } else { Toggled::False })
    }
}

fn chips() -> Div {
    // Their names stand under the headings.
    div().flex().flex_wrap().gap(px(3.)).mx(px(-2.))
}

/// Puts a name in a set or takes it out. Whether that changed the set.
fn switch(set: &mut std::collections::BTreeSet<String>, name: String, on: bool) -> bool {
    if on { set.insert(name) } else { set.remove(&name) }
}

fn origin_words(asked: Plotting, chosen: Origin) -> String {
    match (asked.origin, chosen) {
        (Some(at), Origin::OfBoard) => format!("At {:.2}, {:.2} mm on this board.", to_mm(at.x), to_mm(at.y)),
        (None, Origin::OfBoard) => "This board has none, so it is 0, 0.".to_owned(),
        (_, Origin::Zero) => "The top left corner of the sheet the board is drawn on.".to_owned(),
    }
}

fn vias_words(asked: Plotting, chosen: Vias) -> String {
    let covers = match chosen {
        Vias::AsOnBoard => asked.covers_vias,
        Vias::Covered => [true; 2],
        Vias::Open => [false; 2],
    };
    match covers {
        [true, true] => "The mask covers vias on both sides.",
        [true, false] => "The mask covers vias on the top alone.",
        [false, true] => "The mask covers vias on the bottom alone.",
        [false, false] => "Vias are bare on both sides.",
    }
    .to_owned()
}

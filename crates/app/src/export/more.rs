//! What some board makers and assemblers ask for: layers, origin, vias, silkscreen, the parts list and how PDFs look.

use ecad_model::{Board, LayerId, to_mm};
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Toggled, div, prelude::*, px};

use super::choices::{Choices, Origin, Vias, is_needed};
use crate::{
    widgets::{Seg, choice, heading, quiet, seg},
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
        let board = &self.design.board;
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
        let mut out = vec![
            heading("Layers").pt(px(0.)).into_any_element(),
            self.export_layers(cx).into_any_element(),
            heading("Measured from").into_any_element(),
            origin.into_any_element(),
            self.small_print(origin_words(board, choices.origin)),
            heading("Mask over vias").into_any_element(),
            vias.into_any_element(),
            self.small_print(vias_words(board, choices.vias)),
            silk.mt(px(8.)).into_any_element(),
            heading("Bill of materials columns").into_any_element(),
            self.built_in_presets(cx),
        ];
        out.extend(self.own_presets_chips(cx).map(IntoElement::into_any_element));
        out.push(self.export_columns(cx).into_any_element());
        out.push(
            div()
                .mt(px(4.))
                .flex()
                .child(self.not_fitted_tick(cx))
                .into_any_element(),
        );
        out.push(self.small_print(
            "Uses the same columns as the table. Pick and place never includes parts that aren't fitted.".to_owned(),
        ));
        out.extend(self.pdf_choices(cx));
        out.extend(self.step_choices(cx));
        out.extend(self.panel_choices(cx));
        out
    }

    /// How the schematic and the board look in their PDFs, which are printed the same way.
    fn pdf_choices(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let choices = &self.settings.export;
        let colours = ["Black and white", "Theme colours"];
        let pages = ["One page per layer", "All on one page"];
        let scale = ["Actual size", "Fit to page"];
        let frame = self.export_tick("Frame and title block", "", choices.pdf_frame, true, cx, |c, on| {
            c.pdf_frame = on;
        });
        vec![
            heading("PDF and printing").into_any_element(),
            self.two_ways(
                "pdfColours",
                colours,
                choices.pdf_in_colour,
                |c, on| c.pdf_in_colour = on,
                cx,
            ),
            heading("Board drawing").into_any_element(),
            self.two_ways("pdfPages", pages, choices.pdf_together, |c, on| c.pdf_together = on, cx),
            div()
                .mt(px(6.))
                .child(self.two_ways("pdfScale", scale, choices.pdf_fit, |c, on| c.pdf_fit = on, cx))
                .into_any_element(),
            frame.mt(px(8.)).into_any_element(),
            self.small_print(
                "Uses the layers chosen above, with the board outline on every page. The bottom is mirrored."
                    .to_owned(),
            ),
        ]
    }

    /// A choice of two, of which the second is on.
    fn two_ways(
        &self,
        id: &'static str,
        names: [&'static str; 2],
        on: bool,
        set: fn(&mut Choices, bool),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let names = names.map(choice).into();
        let chosen = Some(usize::from(on));
        seg(id, Seg::Wide, names, chosen, &self.theme, cx, move |this, i, _, cx| {
            this.choose(cx, |choices| set(choices, i == 1));
        })
        .into_any_element()
    }

    pub(super) fn small_print(&self, words: String) -> AnyElement {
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

    /// A button for each preset that the user saved.
    fn own_presets_chips(&self, cx: &mut Context<Self>) -> Option<Div> {
        let bom = &self.settings.bom;
        let chip = |(i, name): (usize, &String)| {
            let (chosen, on) = (name.clone(), bom.name() == Some(name));
            self.chip(("preset", i), name.clone(), on)
                .on_click(cx.listener(move |this, _, _, cx| this.use_preset(&chosen, cx)))
        };
        let row = chips().mt(px(4.)).children(bom.own.keys().enumerate().map(chip));
        (!bom.own.is_empty()).then_some(row)
    }

    /// A button for each column that this board can fill.
    fn export_columns(&self, cx: &mut Context<Self>) -> Div {
        let list = &self.bom.list;
        chips()
            .mt(px(6.))
            .children(self.bom.offered.iter().enumerate().map(|(i, column)| {
                let on = list.columns.iter().any(|c| c.is(column));
                let turned = column.clone();
                self.chip(("column", i), column.title().to_owned(), on)
                    .on_click(cx.listener(move |this, _, _, cx| this.turn_column(&turned, cx)))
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

fn origin_words(board: &Board, chosen: Origin) -> String {
    match (board.drill_origin, chosen) {
        (Some(at), Origin::OfBoard) => format!("At {:.2}, {:.2} mm on this board.", to_mm(at.x), to_mm(at.y)),
        (None, Origin::OfBoard) => "Not set on this board, using 0, 0.".to_owned(),
        (_, Origin::Zero) => "Top left corner of the drawing sheet.".to_owned(),
    }
}

fn vias_words(board: &Board, chosen: Vias) -> String {
    let covers = match chosen {
        Vias::AsOnBoard => board.cover.tented.map(|side| side.unwrap_or(true)),
        Vias::Covered => [true; 2],
        Vias::Open => [false; 2],
    };
    match covers {
        [true, true] => "Vias tented on both sides.",
        [true, false] => "Vias tented on the top only.",
        [false, true] => "Vias tented on the bottom only.",
        [false, false] => "Vias not tented.",
    }
    .to_owned()
}

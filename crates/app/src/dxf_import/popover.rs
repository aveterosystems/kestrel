//! How to place the drawing, and the import itself as one step.

use ecad_dxf::{Placing, units};
use ecad_edit::{Command, Item, New, around, body};
use ecad_model::{LayerId, LayerKind};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use crate::{
    drawings::board::CLOSE,
    editing::boxes::Figure,
    overlays::{MenuLine, OverlayContent},
    theme::Theme,
    widgets::{boxed_chooser, heading, main_button, opens},
    workspace::{Selection, Workspace},
};

/// What the step is called in the history.
const STEP: &str = "Import DXF";

impl Workspace {
    pub(crate) fn dxf_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = self.theme.clone();
        let muted = |words: String| div().text_size(px(12.)).text_color(theme.ink3).child(words);
        let import = main_button("importdxf", "Import", &theme)
            .w_full()
            .mt(px(12.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.import_dxf(cx);
            }));
        vec![
            heading("Import a DXF drawing").into_any_element(),
            muted(self.dxf.name.clone()).truncate().into_any_element(),
            div().mt(px(8.)).child(self.dxf_layer_chooser(cx)).into_any_element(),
            div().mt(px(8.)).child(self.dxf_unit_chooser(cx)).into_any_element(),
            div()
                .mt(px(8.))
                .child(self.figure_boxes(&[Figure::DxfScale, Figure::DxfWidth], window, cx))
                .into_any_element(),
            muted("Where the drawing’s origin goes".into())
                .mt(px(8.))
                .into_any_element(),
            self.figure_boxes(&[Figure::DxfX, Figure::DxfY], window, cx)
                .into_any_element(),
            import.into_any_element(),
        ]
    }

    /// The layer the drawing goes on: the board's outline unless another is chosen.
    pub(crate) fn dxf_layer(&self) -> Option<LayerId> {
        let edge = || self.design.board.layers.iter().position(|l| l.kind == LayerKind::Edge);
        self.dxf.layer.or_else(|| edge().map(|i| LayerId(i as u8)))
    }

    fn dxf_layer_chooser(&self, cx: &mut Context<Self>) -> gpui::Div {
        let now = self.dxf_layer();
        let shown = now.map_or("", |l| self.design.layer_name(l)).to_owned();
        let button = boxed_chooser("dxflayer", "Layer", shown, &self.theme);
        let names: Vec<String> = self.design.board.layers.iter().map(|l| l.name.to_string()).collect();
        let opened = opens(button, cx, move |this, at, window, cx| {
            let line = |(i, name): (usize, &String)| {
                let layer = LayerId(i as u8);
                let line = MenuLine::new(name.clone(), move |this, _, cx| {
                    this.dxf.layer = Some(layer);
                    cx.notify();
                });
                Some(line.on(now == Some(layer)))
            };
            let list = names.iter().enumerate().map(line).collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        titled("Layer", opened, &self.theme)
    }

    fn dxf_unit_chooser(&self, cx: &mut Context<Self>) -> gpui::Div {
        let found = self.dxf.drawing.as_ref().and_then(|d| d.unit());
        let from_file = match found {
            Some(unit) => format!("From the file: {}", unit.name.to_lowercase()),
            None => "From the file: none, so millimetres".to_owned(),
        };
        let chosen = self.dxf.unit;
        let shown = chosen.map_or(from_file.clone(), |u| u.name.to_owned());
        let button = boxed_chooser("dxfunit", "Units", shown, &self.theme);
        let opened = opens(button, cx, move |this, at, window, cx| {
            let choices = std::iter::once((from_file.clone(), None))
                .chain(units::CHOICES.iter().map(|u| (u.name.to_owned(), Some(*u))));
            let list = choices
                .map(|(name, unit)| {
                    let line = MenuLine::new(name, move |this, _, cx| {
                        this.dxf.unit = unit;
                        cx.notify();
                    });
                    Some(line.on(chosen == unit))
                })
                .collect();
            this.open_overlay(OverlayContent::Menu(list, None), at, window, cx);
        });
        titled("Units", opened, &self.theme)
    }

    /// Puts the drawing on the board as one step, selects it and brings it into view.
    fn import_dxf(&mut self, cx: &mut Context<Self>) {
        let (Some(drawing), Some(layer)) = (self.dxf.drawing.clone(), self.dxf_layer()) else {
            return;
        };
        let placing = Placing {
            unit: self.dxf.unit,
            scale: self.dxf.scale,
            offset: self.dxf.offset,
            width: self.dxf.width,
            layer,
        };
        let placed = cx.background_spawn(async move { drawing.place(&placing) });
        cx.spawn(async move |this, cx| {
            let placed = placed.await;
            let _ = this.update(cx, |this, cx| match placed {
                Ok(imported) => this.land_dxf(imported, layer, cx),
                Err(why) => this.flash(why.to_string(), cx),
            });
        })
        .detach();
    }

    fn land_dxf(&mut self, imported: ecad_dxf::Imported, layer: LayerId, cx: &mut Context<Self>) {
        if imported.shapes.is_empty() {
            return self.flash("The drawing has nothing a board can take.", cx);
        }
        let first = self.design.board.shapes.len();
        let count = imported.shapes.len();
        let command = Command::Add(imported.shapes.into_iter().map(New::Shape).collect());
        self.edit_named(&command, STEP, cx);
        let board = self.design.board.clone();
        if board.shapes.len() != first + count {
            return;
        }
        let items: Vec<Item> = (first..first + count).map(|i| Item::Shape(i as u32)).collect();
        let area = around(items.iter().map(|&item| body(&board, item)));
        self.select(Selection::of(items), false, cx);
        self.update_board(cx, |board| board.eye.look_into(area, CLOSE));
        let mut words = format!("Imported {count} shapes onto {}.", self.design.layer_name(layer));
        if let Some(moved) = imported.moved {
            let unit = self.unit();
            let (x, y) = (unit.show(moved.x as f64, 3), unit.show(moved.y as f64, 3));
            words += &format!(" Moved by {x}, {y} {} to fit on a board.", unit.name());
        }
        if let Some(left) = imported.left_out.words() {
            words += &format!(" Left out: {left}.");
        }
        self.flash(words, cx);
    }
}

/// A small name above what it names.
fn titled(name: &'static str, body: impl IntoElement, theme: &Theme) -> gpui::Div {
    let title = div().text_size(px(12.)).text_color(theme.ink3).mb(px(1.)).child(name);
    div().child(title).child(body)
}

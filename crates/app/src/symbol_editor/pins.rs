//! The sections of the properties panel for the selected pins: what each pin is, and making a row of pins from one.

use ecad_edit::symbol::{Command, Setting};
use gpui::{AnyElement, Context, Styled, Window, prelude::*, px};

use crate::{
    symbol_editor::{
        Field,
        choices::{kind_name, same, shape_name, way_name},
    },
    widgets::{button, mixed_tick},
    workspace::Workspace,
};

impl Workspace {
    /// The number, name, electrical type, shape, way, length and visibility of the selected pins.
    pub(super) fn pin_section(&mut self, count: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let pins: Vec<_> = self
            .symbol
            .open
            .as_deref()
            .map(|e| e.selected_pins().into_iter().cloned().collect())
            .unwrap_or_default();
        let kind = same(&pins, |p| kind_name(p.kind));
        let shape = same(&pins, |p| shape_name(p.shape));
        let way = same(&pins, |p| way_name(p.angle));
        let mut body = vec![];
        if count == 1 {
            body.push(
                self.symbol_boxes(&[Field::Number, Field::PinName], window, cx)
                    .into_any_element(),
            );
        } else {
            body.push(self.symbol_boxes(&[Field::PinName], window, cx).into_any_element());
        }
        // A row each, as "Open collector" and "Falling edge clock" do not fit in half the panel.
        let kind = self.choice_box("pin-kind-of", "Electrical type", kind, cx, |this| {
            this.pin_kind_lines(false)
        });
        let shape = self.choice_box("pin-shape-of", "Shape", shape, cx, |this| this.pin_shape_lines());
        let way = self.choice_box("pin-way-of", "Way", way, cx, |this| this.pin_way_lines(false));
        body.extend([kind, shape, way].map(|c| c.mb(px(6.)).into_any_element()));
        body.push(
            self.symbol_boxes(&[Field::Length, Field::TextSize], window, cx)
                .into_any_element(),
        );
        let shown: Vec<bool> = pins.iter().map(|p| p.visible).collect();
        let on = shown
            .iter()
            .all(|v| *v)
            .then_some(true)
            .or(shown.iter().all(|v| !*v).then_some(false));
        let hide = mixed_tick("pin-visible", "Shown", on, &self.theme).on_click(
            cx.listener(move |this, _, _, cx| this.set_on_symbol_selection(Setting::Visible(on != Some(true)), cx)),
        );
        body.push(hide.into_any_element());
        self.section("Pin", "", body, window, cx)
    }

    /// Makes a row of pins from the selected one, each numbered on from the one before.
    pub(super) fn pin_row_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let mut body = vec![
            self.symbol_boxes(&[Field::RowCount, Field::RowNumbers], window, cx)
                .into_any_element(),
            self.symbol_boxes(&[Field::RowStepX, Field::RowStepY], window, cx)
                .into_any_element(),
        ];
        let make = button("sym-pin-row", "Make the row", &self.theme).on_click(cx.listener(|this, _, _, cx| {
            let Some(editor) = this.symbol.open.as_deref() else {
                return;
            };
            let [pin] = editor.selection[..] else { return };
            let rows = editor.rows;
            let command = Command::PinRow {
                pin,
                count: rows.count,
                step: rows.step,
                numbers: rows.numbers,
            };
            this.edit_symbol_with(&command, cx);
        }));
        body.push(make.into_any_element());
        self.section("Row of pins", "", body, window, cx)
    }
}

//! Pasting what was copied as an array: a grid of rows and columns, or copies round a circle. How is chosen in a
//! popover, and the array then follows the pointer until a click puts it down, as a paste does.

use ecad_edit::{Array, Command};
use ecad_model::{MM, Point};
use gpui::{AnyElement, Context, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::{boxes::Figure, commands::middle};
use crate::{
    overlays::Popover,
    widgets::{Seg, choice, heading, main_button, seg, tick},
    workspace::Workspace,
};

/// How the next array is laid out. It stays for the next time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ArrayChoices {
    pub round: bool,
    pub rows: u32,
    pub columns: u32,
    pub pitch: Point,
    pub count: u32,
    /// Degrees from one copy to the next.
    pub step: f64,
    /// Of the circle, from the middle of what was copied.
    pub centre: Point,
    /// Gives every part the next free reference.
    pub renumber: bool,
}

impl Default for ArrayChoices {
    fn default() -> Self {
        Self {
            round: false,
            rows: 2,
            columns: 2,
            pitch: Point::new(5 * MM, 5 * MM),
            count: 4,
            step: 90.,
            centre: Point::new(10 * MM, 0),
            renumber: true,
        }
    }
}

impl Workspace {
    /// Opens the popover that asks how to lay the copies out, once something has been copied.
    pub(crate) fn ask_for_array(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editing.clipboard.is_none() {
            return self.flash("Copy something first, then paste it as an array.", cx);
        }
        self.open_popover(Popover::Array, None, window, cx);
    }

    pub(crate) fn array_popover(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let chosen = self.editing.array;
        let theme = self.theme.clone();
        let kinds = seg(
            "arraykind",
            Seg::Wide,
            vec![choice("Grid"), choice("Circle")],
            Some(usize::from(chosen.round)),
            &theme,
            cx,
            |this, n, _, cx| {
                this.editing.array.round = n == 1;
                cx.notify();
            },
        );
        let (first, second, about) = if chosen.round {
            (
                [Figure::Count, Figure::Step],
                [Figure::CentreX, Figure::CentreY],
                "Centre from the middle of what was copied",
            )
        } else {
            (
                [Figure::Rows, Figure::Columns],
                [Figure::PitchX, Figure::PitchY],
                "Pitch",
            )
        };
        let renumber = tick("renumber", "Number the parts anew", chosen.renumber, &theme).on_click(cx.listener(
            |this, _, _, cx| {
                this.editing.array.renumber = !this.editing.array.renumber;
                cx.notify();
            },
        ));
        let paste = main_button("pastearray", "Paste", &theme)
            .debug_selector(|| "pastearray".into())
            .w_full()
            .mt(px(10.))
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_overlay(window, cx);
                this.paste_array(cx);
            }));
        vec![
            heading("Paste as an array").into_any_element(),
            kinds.into_any_element(),
            div()
                .mt(px(8.))
                .child(self.figure_boxes(&first, window, cx))
                .into_any_element(),
            div()
                .mt(px(8.))
                .text_size(px(12.))
                .text_color(theme.ink3)
                .child(about)
                .into_any_element(),
            self.figure_boxes(&second, window, cx).into_any_element(),
            div().mt(px(8.)).child(renumber).into_any_element(),
            paste.into_any_element(),
        ]
    }

    /// Takes up the array, to follow the pointer until a click puts it down.
    pub(super) fn paste_array(&mut self, cx: &mut Context<Self>) {
        let Some(clipboard) = self.editing.clipboard.clone() else {
            return;
        };
        let chosen = self.editing.array;
        let from = middle(clipboard.area());
        let array = if chosen.round {
            Array::Circle {
                count: chosen.count,
                angle: chosen.step,
                centre: from + chosen.centre,
            }
        } else {
            Array::Grid {
                rows: chosen.rows,
                columns: chosen.columns,
                pitch: chosen.pitch,
            }
        };
        let command = Command::PasteArray {
            clipboard,
            by: Point::ZERO,
            array,
            renumber: chosen.renumber,
        };
        self.carry_new(&command, command.name(), Some(from), cx);
        let at = self
            .pointer_on_board()
            .unwrap_or_else(|| self.board_canvas.read(cx).drawer().eye.middle());
        self.carry_to(at, gpui::Modifiers::default(), cx);
    }
}

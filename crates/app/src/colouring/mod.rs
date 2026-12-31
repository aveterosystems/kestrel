//! Choosing a colour, for whatever has one: a button that shows it, and the picker that opens under it.
//!
//! - `changing`: the colour each thing has now, and giving it another
//! - `covers`: solder mask and printing, whose colours are in the board's file

mod changing;
mod covers;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ecad_model::{LayerKind, Side};
use gpui::{AnyElement, Context, ElementId, IntoElement, SharedString, Stateful, Window, prelude::*, px};

use crate::{
    layout::Rect,
    overlays::Popover,
    sheet_shapes::TableLineKind,
    theme::BoardColour,
    widgets::{colour_button, colour_picker, heading, opens, palette, quiet},
    workspace::Workspace,
};

/// What a colour is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Coloured {
    /// The accent of the window.
    Accent,
    /// A copper layer, by its place in the stack.
    Layer(usize),
    /// Something else on the board.
    Board(BoardColour),
    /// The solder mask or the printing of the board that gets made, on one side or on both.
    Cover(LayerKind, Option<Side>),
    /// Nets, by their names in the project.
    Nets(Vec<Arc<str>>),
    /// A class by its number, for its copper or for its wires.
    ClassOnBoard(u32),
    ClassOnSheets(u32),
    /// The lines of the shapes on a sheet that are selected, or of the next one.
    SheetLine,
    /// The inside of those.
    SheetFill,
    /// The lines of a table that is selected, or of the new one.
    TableLines(TableLineKind),
}

impl Coloured {
    /// Whether it is saved with the board's file, so that there has to be one.
    fn needs_board(&self) -> bool {
        matches!(
            self,
            Self::Cover(..) | Self::Nets(_) | Self::ClassOnBoard(_) | Self::ClassOnSheets(_)
        )
    }

    /// What the button is called that takes its own colour away.
    fn clearing(&self) -> Option<&'static str> {
        match self {
            Self::Accent => None,
            Self::Layer(_) | Self::Board(_) | Self::Cover(..) | Self::SheetLine | Self::TableLines(_) => Some("Reset"),
            Self::SheetFill => Some("No fill"),
            _ => Some("No colour"),
        }
    }
}

impl Workspace {
    /// The button that shows a colour and opens the picker. `shown` may come from elsewhere.
    pub(crate) fn colour_opener(
        &self,
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        what: Coloured,
        shown: Option<u32>,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        let button = colour_button(id, name, shown, self.is_colouring(&what), &self.theme);
        self.opens_picker(button, what, cx)
    }

    /// Has a button open the picker for a colour under it.
    pub(crate) fn opens_picker(
        &self,
        button: Stateful<gpui::Div>,
        what: Coloured,
        cx: &mut Context<Self>,
    ) -> Stateful<gpui::Div> {
        opens(button, cx, move |this, at: Rect, window, cx| {
            if what.needs_board() && !this.design.has_board && this.design.file.is_none() {
                return this.flash(crate::net_classes::NEEDS_BOARD, cx);
            }
            this.open_picker(what.clone(), at, window, cx);
        })
    }

    /// Opens the picker for a colour, under what stands at a place.
    pub(crate) fn open_picker(&mut self, what: Coloured, at: Rect, window: &mut Window, cx: &mut Context<Self>) {
        self.end_nudging();
        self.colouring = Some(what);
        self.open_popover(Popover::Colour, Some(at), window, cx);
    }

    /// Whether the picker is open for this.
    pub(crate) fn is_colouring(&self, what: &Coloured) -> bool {
        self.overlay.is_some() && self.colouring.as_ref() == Some(what)
    }

    pub(crate) fn colour_popover(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(what) = self.colouring.clone() else {
            return vec![];
        };
        let theme = &self.theme;
        let clear = what.clearing().filter(|_| self.has_own_colour(&what)).map(|word| {
            let what = what.clone();
            // No taller than the name beside it, so that nothing moves under the pointer when it comes.
            quiet("nocolour", word, false, theme)
                .my(px(-4.))
                .debug_selector(|| "nocolour".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.end_nudging();
                    this.give_colour(&what, None, cx);
                }))
        });
        let colour = self.colour_now(&what);
        let title = heading(self.coloured_name(&what)).children(clear);
        let (mixed, ready) = (what.clone(), what);
        let picker = colour_picker("mix", colour, theme, cx, move |this: &mut Self, colour, cx| {
            this.give_colour(&mixed, Some(colour), cx);
        });
        let palette = palette(colour, theme, cx, move |this: &mut Self, colour, cx| {
            this.end_nudging();
            this.give_colour(&ready, Some(colour), cx);
        });
        vec![
            title.into_any_element(),
            picker.into_any_element(),
            palette.into_any_element(),
        ]
    }
}

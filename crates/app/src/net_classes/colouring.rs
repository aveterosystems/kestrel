//! Choosing a colour for nets or for a class: a button that shows it, and what opens beneath it.

use std::sync::Arc;

use ecad_edit::{Command, NetEdit};
use ecad_model::SchFill;
use gpui::{Context, Div, ElementId, ParentElement, SharedString, Stateful, Styled, div, prelude::*, px};

use super::NEEDS_BOARD;
use crate::{
    sheet_shapes::{Look, opaque},
    widgets::{colour_button, colour_sliders, small_button},
    workspace::Workspace,
};

/// What a colour is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Coloured {
    /// Nets, by their names in the project.
    Nets(Vec<Arc<str>>),
    /// A class by its number, for its copper or for its wires.
    ClassOnBoard(u32),
    ClassOnSheets(u32),
    /// The lines of the shapes on a sheet that are selected, or of the next one.
    SheetLine,
    /// The inside of those.
    SheetFill,
}

/// Colours to begin with. They stand out from each other on a dark ground and on a light one.
const COLOURS: [(u32, &str); 9] = [
    (0xe5484d, "Red"),
    (0xf07a26, "Orange"),
    (0xd9a514, "Yellow"),
    (0x4aa84e, "Green"),
    (0x17a398, "Teal"),
    (0x2b9fe0, "Light blue"),
    (0x4a6cf0, "Blue"),
    (0x9a5be0, "Violet"),
    (0xdb4f9f, "Pink"),
];

impl Workspace {
    /// The colour something was given itself. `None` as well for nets that differ.
    pub(super) fn own_colour(&self, what: &Coloured) -> Option<u32> {
        let settings = &self.design.board.net_settings;
        let class = |id: u32| settings.classes.iter().find(|class| class.id == id);
        match what {
            Coloured::Nets(nets) => {
                let mut colours = nets.iter().map(|net| settings.colours.get(net).copied());
                let first = colours.next().flatten();
                first.filter(|_| colours.all(|colour| colour == first))
            }
            Coloured::ClassOnBoard(id) => class(*id)?.board_colour,
            Coloured::ClassOnSheets(id) => class(*id)?.sheet_colour,
            Coloured::SheetLine | Coloured::SheetFill => self.look_colour(*what == Coloured::SheetFill),
        }
    }

    /// The button that shows a colour, and opens and shuts the choice of another. `shown` may come from elsewhere.
    pub(crate) fn colour_opener(
        &self,
        id: impl Into<ElementId>,
        name: impl Into<SharedString>,
        what: Coloured,
        shown: Option<u32>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let open = self.colouring.as_ref() == Some(&what);
        colour_button(id, name, shown, open, &self.theme).on_click(cx.listener(move |this, _, _, cx| {
            let is_on_sheet = matches!(what, Coloured::SheetLine | Coloured::SheetFill);
            if !this.design.has_board && !is_on_sheet {
                return this.flash(NEEDS_BOARD, cx);
            }
            this.end_nudging();
            this.colouring = (!open).then(|| what.clone());
            cx.notify();
        }))
    }

    /// The colours to choose from, while that is open.
    pub(crate) fn colour_choices(&self, what: &Coloured, cx: &mut Context<Self>) -> Option<Div> {
        if self.colouring.as_ref() != Some(what) {
            return None;
        }
        let theme = &self.theme;
        let own = self.own_colour(what);
        let ready = COLOURS.map(|(colour, name)| {
            let what = what.clone();
            colour_button(name, name, Some(colour), own == Some(colour), theme)
                .debug_selector(|| name.into())
                // All of them on one line, however narrow the panel is.
                .flex_1()
                .max_w(px(26.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.end_nudging();
                    this.give_colour(&what, Some(colour), cx);
                }))
        });
        let has_one = match what {
            Coloured::Nets(nets) => {
                let colours = &self.design.board.net_settings.colours;
                nets.iter().any(|net| colours.contains_key(net))
            }
            _ => own.is_some(),
        };
        let clear = has_one.then(|| {
            let what = what.clone();
            small_button("nocolour", "No colour", theme)
                .debug_selector(|| "nocolour".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.end_nudging();
                    this.give_colour(&what, None, cx);
                }))
        });
        let sliders = own.map(|colour| {
            let what = what.clone();
            colour_sliders("mixcolour", colour, theme, cx, move |this: &mut Self, colour, cx| {
                this.give_colour(&what, Some(colour), cx);
            })
        });
        let row = div().flex().gap(px(5.)).py(px(4.)).children(ready);
        let ground = div().px(px(10.)).py(px(5.)).rounded(px(8.)).bg(theme.field);
        let clear = clear.map(|clear| div().flex().py(px(2.)).ml(px(-7.)).child(clear));
        Some(ground.child(row).children(sliders).children(clear))
    }

    /// Gives a colour, or takes it away. A slider on its way gives many, which are one step.
    pub(super) fn give_colour(&mut self, what: &Coloured, colour: Option<u32>, cx: &mut Context<Self>) {
        let class = |id: u32| {
            let classes = &self.design.board.net_settings.classes;
            classes.iter().find(|class| class.id == id).cloned().map(Box::new)
        };
        let edit = match what {
            Coloured::SheetLine => return self.give_look(Look::Colour(colour), true, cx),
            Coloured::SheetFill => {
                let fill = colour.map_or(SchFill::None, |colour| SchFill::Colour(opaque(colour)));
                return self.give_look(Look::Fill(fill), true, cx);
            }
            Coloured::Nets(nets) => NetEdit::Colour {
                nets: nets.clone(),
                colour,
            },
            Coloured::ClassOnBoard(id) => {
                let Some(mut class) = class(*id) else { return };
                class.board_colour = colour;
                NetEdit::Class(class)
            }
            Coloured::ClassOnSheets(id) => {
                let Some(mut class) = class(*id) else { return };
                class.sheet_colour = colour;
                NetEdit::Class(class)
            }
        };
        self.edit_by_key(&Command::Nets(edit), cx);
    }
}

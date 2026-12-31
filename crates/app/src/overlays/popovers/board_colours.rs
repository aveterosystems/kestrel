//! The colours of the board: which ready-made ones they start from, and each of them. The Settings window shows them, and
//! they have a small window of their own as well, with the board in sight.

use gpui::{AnyElement, Context, Div, FontWeight, IntoElement, Styled, div, prelude::*, px};

use crate::{
    colouring::Coloured,
    theme::{BoardColour, ready_made},
    widgets::{Seg, choice, heading, named_colour, quiet, seg},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn layer_colours_popover(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        // No taller than the heading, so that nothing moves when it comes.
        let reset = quiet("reset", "Reset", false, &self.theme)
            .my(px(-4.))
            .font_weight(FontWeight::NORMAL)
            .on_click(cx.listener(|this, _, _, cx| this.restyle(cx, |looks| looks.reset_colours())));
        let reset = self.settings.looks.has_own_colours().then_some(reset);
        let mut out = vec![heading("Layer colours").children(reset).into_any_element()];
        out.push(
            div()
                .pb(px(6.))
                .child(self.ready_colours(Seg::Wide, cx))
                .into_any_element(),
        );
        out.extend(self.layer_colours(2, cx));
        out
    }

    /// Which of the ready-made colours the board starts from.
    pub(crate) fn ready_colours(&self, kind: Seg, cx: &mut Context<Self>) -> AnyElement {
        let looks = &self.settings.looks;
        let names = ready_made(looks.mode).iter().map(|(name, _)| choice(*name)).collect();
        let on = Some(looks.ready_place());
        seg(
            "readycolours",
            kind,
            names,
            on,
            &self.theme,
            cx,
            |this, place, _, cx| {
                this.restyle(cx, |looks| looks.start_from(place));
            },
        )
        .into_any_element()
    }

    /// The colours of the copper layers from the top down, and under them those of everything else, in rows of so many.
    /// Nothing without a board.
    pub(crate) fn layer_colours(&self, columns: u16, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (looks, design) = (&self.settings.looks, &self.design);
        let count = design.facts.copper.len();
        if count == 0 {
            return vec![];
        }
        let copper = design.facts.copper.iter().enumerate().map(|(i, &layer)| {
            let name = design.layer_name(layer).to_owned();
            let id = format!("layer colour {i}");
            self.colour_of_one(id, name, looks.layer(i, count), Coloured::Layer(i), cx)
        });
        let copper: Vec<_> = copper.collect();
        let others = BoardColour::ALL.into_iter().filter_map(|(what, name)| {
            let id = format!("board colour {name}");
            Some(self.colour_of_one(id, name.to_owned(), self.board_colour(what)?, Coloured::Board(what), cx))
        });
        let others: Vec<_> = others.collect();
        let grid = |list: Vec<AnyElement>| div().grid().grid_cols(columns).gap_x(px(12.)).children(list);
        let apart = |grid: Div| grid.mt(px(6.)).pt(px(6.)).border_t_1().border_color(self.theme.line);
        vec![grid(copper).into_any_element(), apart(grid(others)).into_any_element()]
    }

    fn colour_of_one(
        &self,
        id: String,
        name: String,
        colour: u32,
        what: Coloured,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let button = named_colour(
            gpui::SharedString::from(id.clone()),
            name.into(),
            colour,
            self.is_colouring(&what),
            &self.theme,
        );
        self.opens_picker(button.debug_selector(move || id), what, cx)
            .into_any_element()
    }
}

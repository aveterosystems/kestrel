//! Drawing the part browser: three columns in a window.
//!
//! - `top`: the search field and the buttons beside it
//! - `shelves`: which parts are listed
//! - `list`: the parts
//! - `banner`: what is asked about a part out of a zip
//! - `details`: the part that is chosen; `stage`: the three drawings of it; `checked`: what the checks say of it
//! - `footprints`: the list for the footprint of a symbol, which opens under the properties panel
//! - `choices`: a list to choose from, over the rest

mod banner;
mod checked;
mod choices;
mod details;
mod footprints;
mod list;
mod shelves;
mod stage;
mod top;

use gpui::{Context, Div, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{overlays::room_for_window, parts::stage::StageOf, workspace::Workspace};

/// The size of the window, if there is room for it.
const WIDE: f32 = 1180.;
const HIGH: f32 = 740.;
/// The width of the shelves. They become a list to open when the window is narrower than `NARROW`.
const SHELVES: f32 = 196.;
const NARROW: f32 = 880.;
/// A button below the details.
fn shaped(button: Stateful<Div>) -> Stateful<Div> {
    button.h(px(32.)).px(px(14.)).rounded(px(9.))
}

impl Workspace {
    /// Reads whatever has changed since the browser was last drawn.
    fn keep_parts_current(&mut self, cx: &mut Context<Self>) {
        self.need_libraries(cx);
        if !self.parts.used.is_of(&self.design) {
            self.find_parts(cx);
        }
        if let Some(part) = &self.parts.part {
            self.dress_stage(StageOf::Browser, &part.board.board, cx);
        }
    }

    pub(crate) fn parts_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.keep_parts_current(cx);
        let (wide, high) = room_for_window(window);
        let (wide, high) = (wide.min(WIDE), high.min(HIGH));
        let is_narrow = wide <= NARROW;
        let rest = if is_narrow { wide } else { wide - SHELVES };
        let list = (rest * 5. / 14.).max(250.);
        let top = self.parts_top(is_narrow, window, cx);
        let shelves = (!is_narrow).then(|| self.shelves(cx).w(px(SHELVES)));
        let parts = self.parts_list(cx).w(px(list));
        let details = self.part_details(window, cx).flex_1();
        let line = self.theme.line;
        let columns = div()
            .flex()
            .flex_1()
            .min_h_0()
            .children(shelves)
            .child(
                parts
                    .flex_none()
                    .when(!is_narrow, |s| s.border_l_1())
                    .border_r_1()
                    .border_color(line),
            )
            .child(details);
        let whole = self
            .window_frame("parts window", "Parts library", wide, cx)
            .h(px(high))
            .pb_0()
            .overflow_hidden()
            .child(top)
            .child(columns);
        div().child(whole)
    }
}

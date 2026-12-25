//! Drawing the part browser: three columns in a window, or one below the other in a panel.
//!
//! - `top`: the search field and the buttons beside it
//! - `shelves`: which parts are listed
//! - `list`: the parts
//! - `banner`: what is asked about a part out of a zip
//! - `details`: the part that is chosen; `stage`: the three drawings of it; `checked`: what the checks say of it
//! - `choices`: a list to choose from, over the rest

mod banner;
mod checked;
mod choices;
mod details;
mod list;
mod shelves;
mod stage;
mod top;

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{layout::Panel, workspace::Workspace};

/// The size of the window, if there is room for it.
const WIDE: f32 = 1180.;
const HIGH: f32 = 740.;
/// The width of the shelves. They become a list to open when the window is narrower than `NARROW`.
const SHELVES: f32 = 196.;
const NARROW: f32 = 880.;
/// The panel has room for the 3D model from this height on.
const TALL: f32 = 640.;
/// And for the symbol and the footprint from this one. Lower than that, the button to place the part comes first.
const DRAWN: f32 = 520.;

/// Where the part browser is, which decides how much it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Room {
    Window { is_narrow: bool },
    Panel { high: f32 },
}

impl Room {
    fn is_panel(self) -> bool {
        matches!(self, Self::Panel { .. })
    }

    fn has_drawings(self) -> bool {
        !matches!(self, Self::Panel { high } if high < DRAWN)
    }

    fn has_model(self) -> bool {
        !matches!(self, Self::Panel { high } if high < TALL)
    }

    /// A button below the details, in the size that fits.
    fn shaped(self, button: Stateful<Div>) -> Stateful<Div> {
        match self {
            Self::Window { .. } => button.h(px(32.)).px(px(14.)).rounded(px(9.)),
            Self::Panel { .. } => button.h(px(28.)).rounded(px(7.)),
        }
    }
}

impl Workspace {
    /// Reads whatever has changed since the browser was last drawn.
    fn keep_parts_current(&mut self, cx: &mut Context<Self>) {
        self.need_libraries(cx);
        if !self.parts.used.is_of(&self.design) {
            self.find_parts(cx);
        }
        self.dress_stage(cx);
    }

    pub(crate) fn parts_window(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.keep_parts_current(cx);
        let screen = window.viewport_size();
        let (wide, high) = (f32::from(screen.width) - 40., f32::from(screen.height) - 60.);
        let (wide, high) = (wide.min(WIDE), high.min(HIGH));
        let is_narrow = wide <= NARROW;
        let room = Room::Window { is_narrow };
        let rest = if is_narrow { wide } else { wide - SHELVES };
        let list = (rest * 5. / 14.).max(250.);
        let top = self.parts_top(room, window, cx);
        let shelves = (!is_narrow).then(|| self.shelves(cx).w(px(SHELVES)));
        let parts = self.parts_list(room, cx).w(px(list));
        let details = self.part_details(room, window, cx).flex_1();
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
            .window_frame("parts window", Panel::Library.title(), wide, cx)
            .h(px(high))
            .pb_0()
            .overflow_hidden()
            .child(top)
            .child(columns);
        div().child(whole)
    }

    /// The browser beside the drawings.
    pub(crate) fn parts_panel(&mut self, high: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.keep_parts_current(cx);
        let room = Room::Panel { high };
        let top = self.parts_top(room, window, cx);
        // A part out of a zip has more to say, and the others can wait until it is looked over.
        let parts = self
            .parts
            .import
            .is_none()
            .then(|| self.parts_list(room, cx).flex_1().min_h(px(66.)));
        let details = self.part_details(room, window, cx).flex_none();
        div()
            .debug_selector(|| "parts panel".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(top)
            .children(parts)
            .child(details.border_t_1().border_color(self.theme.line))
            .into_any_element()
    }
}

//! The history panel: every step since the design was opened, of the board or of the schematic, whichever was used
//! last. A click goes back to one, or forward again.

use gpui::{AnyElement, Context, IntoElement, ParentElement, Role, Styled, Window, div, prelude::*, px, uniform_list};
use gpui_base::Scrollbar;

use crate::{panels::section::list_line, workspace::Workspace};

impl Workspace {
    pub(super) fn history_body(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let scroll = &self.editing.steps_scroll;
        let count = self.steps().0.len() + 1;
        let list = uniform_list(
            "steps",
            count,
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| this.history_rows(range, cx)),
        )
        .track_scroll(scroll)
        .size_full()
        .pb(px(6.));
        div()
            .id("history")
            .role(Role::List)
            .aria_label("Steps")
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .child(div().absolute().inset_0().child(Scrollbar::vertical(scroll)))
            .into_any_element()
    }

    /// What the steps are called, oldest first, and how many of them are done.
    fn steps(&self) -> (Vec<&str>, usize) {
        if self.sheet_active() {
            let history = self.drafting.history();
            (history.labels().collect(), history.depth())
        } else {
            let history = self.editing.history();
            (history.labels().collect(), history.depth())
        }
    }

    /// The first row is the design as it was opened, and each of the others what one step made of it.
    fn history_rows(&self, range: std::ops::Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (theme, (steps, depth)) = (&self.theme, self.steps());
        let names = std::iter::once("Opened").chain(steps);
        let rows = names.enumerate().skip(range.start).take(range.len());
        let row = |(step, name): (usize, &str)| {
            let on = step == depth;
            let line = list_line(("step", step), name.to_owned(), "", on, self.row_height(), theme)
                .when(on, |s| s.bg(theme.pick))
                .when(step > depth, |s| s.text_color(theme.ink3))
                .on_click(cx.listener(move |this, _, _, cx| this.go_to_step(step, cx)));
            div().px(px(6.)).child(line).into_any_element()
        };
        rows.map(row).collect()
    }
}

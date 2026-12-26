//! What a part is included in: the board, the parts list, the assembly and the position files.

use gpui::{
    AnyElement, Context, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window, div, prelude::*, px,
};

use crate::{
    drafting::Mark,
    widgets::{chip, mixed_tick, tip},
    workspace::Workspace,
};

/// What is chosen for a part, with what the chip says when it is pointed at.
const CHIPS: [(Mark, &str, &str); 3] = [
    (Mark::NotOnBoard, "Board", "It gets a footprint on the board"),
    (
        Mark::NotInPartsList,
        "Parts list",
        "It is listed among the parts to buy",
    ),
    (Mark::DoNotPlace, "Assembly", "It is placed when the board is assembled"),
];

impl Workspace {
    /// The chips for all that is selected. `None` when none of it is a part or a child sheet.
    pub(super) fn include_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let chips: Vec<_> = CHIPS
            .into_iter()
            .filter_map(|(mark, name, means)| {
                let (on, included, all) = self.included(mark)?;
                let (shown, about) = match on {
                    None if all < 10 => (format!("{name} {included}/{all}"), String::new()),
                    // There is no room for more figures, so they are said when it is pointed at.
                    None => (name.to_owned(), format!("{included} of {all}. ")),
                    Some(_) => (name.to_owned(), String::new()),
                };
                let chip = chip(mark.command(), shown, on, &self.theme)
                    .debug_selector(move || format!("include {name}"))
                    .tooltip(tip(&self.theme, format!("{about}{means}"), String::new()))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_mark(mark, on == Some(true), cx)));
                Some(chip)
            })
            .collect();
        if chips.is_empty() {
            return None;
        }
        let chips = div().flex().flex_wrap().gap(px(5.)).pt(px(1.)).children(chips);
        Some(self.section("Include in", "", vec![chips.into_any_element()], window, cx))
    }

    /// Whether it is in the files that tell a machine where parts go.
    pub(super) fn position_tick(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (on, ..) = self.included(Mark::NotInPositions)?;
        let tick = mixed_tick("positions", "In the position files", on, &self.theme)
            .debug_selector(|| "include positions".into())
            .on_click(cx.listener(move |this, _, _, cx| this.set_mark(Mark::NotInPositions, on == Some(true), cx)));
        Some(div().flex().mb(px(4.)).child(tick).into_any_element())
    }

    /// Whether all of the selection lacks a mark, how many do, and how many could have it.
    fn included(&self, mark: Mark) -> Option<(Option<bool>, usize, usize)> {
        let marked = self.marked(mark);
        let included = marked.iter().filter(|marked| !**marked).count();
        let on = if included == marked.len() {
            Some(true)
        } else {
            (included == 0).then_some(false)
        };
        (!marked.is_empty()).then_some((on, included, marked.len()))
    }
}

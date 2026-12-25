//! A list to choose from, which opens over the rest of the browser.

use std::rc::Rc;

use gpui::{
    Anchor, AnyElement, Context, Div, IntoElement, ParentElement, Role, SharedString, Styled, anchored, deferred, div,
    prelude::*, px, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    panels::section::list_line,
    widgets::{MENU, floating},
    workspace::Workspace,
};

/// A line of the list.
pub(super) struct Choice {
    pub name: SharedString,
    pub small: SharedString,
    pub is_on: bool,
}

const LINE: f32 = 27.;
/// The narrowest and the widest list, and what a letter takes of it. The names of footprints often differ only at the end.
const WIDE: (f32, f32) = (300., 560.);
const LETTER: f32 = 7.3;
/// How many lines are in sight at once.
const MOST: usize = 12;

impl Workspace {
    /// The list, below the button it is put beside or above it, with an optional field on top.
    pub(super) fn choices(
        &self,
        rows: Vec<Choice>,
        top: Option<Div>,
        above: bool,
        cx: &mut Context<Self>,
        choose: impl Fn(&mut Self, usize, &mut Context<Self>) + 'static,
    ) -> AnyElement {
        let theme = self.theme.clone();
        let (count, choose) = (rows.len(), Rc::new(choose));
        let high = count.clamp(1, MOST) as f32 * LINE;
        let letters = rows
            .iter()
            .map(|row| row.name.chars().count() + row.small.chars().count());
        let wide = (letters.max().unwrap_or(0) as f32 * LETTER + 44.).clamp(WIDE.0, WIDE.1);
        let scroll = self.parts.choices.clone();
        let list = uniform_list(
            "choices",
            count,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                let line = |n: usize| {
                    let row = &rows[n];
                    let choose = choose.clone();
                    let label = format!("choice {}", row.name);
                    list_line(n, row.name.clone(), row.small.clone(), row.is_on, LINE, &this.theme)
                        .role(Role::ListBoxOption)
                        .debug_selector(move || label)
                        .when(row.is_on, |s| s.bg(this.theme.pick))
                        .on_click(cx.listener(move |this, _, _, cx| choose(this, n, cx)))
                };
                range.map(line).collect::<Vec<_>>()
            }),
        )
        .track_scroll(&scroll)
        .size_full();
        let body = floating(&theme, MENU)
            .relative()
            .occlude()
            .w(px(wide))
            .p(px(6.))
            .text_size(px(12.5))
            .line_height(px(17.5))
            .children(top)
            .when(count == 0, |s| {
                s.child(div().h(px(LINE)).px(px(9.)).text_color(theme.ink2).child("No match."))
            })
            .when(count > 0, |s| {
                let bar = div().absolute().inset_0().child(Scrollbar::vertical(&scroll));
                s.child(
                    div()
                        .id("choice list")
                        .role(Role::ListBox)
                        .relative()
                        .h(px(high))
                        .child(list)
                        .child(bar),
                )
            });
        // A press anywhere else only shuts the list, as with a menu.
        let around = div()
            .id("around choices")
            .absolute()
            .inset(px(-4000.))
            .occlude()
            .on_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.parts.choosing = None;
                cx.stop_propagation();
                cx.notify();
            }));
        // The place is worked out from the size of what is put there, so what reaches over the window is one level down.
        let shown = div().relative().child(around).child(body);
        let corner = if above { Anchor::BottomLeft } else { Anchor::TopLeft };
        div()
            .absolute()
            .left_0()
            .when(above, |s| s.top(px(-4.)))
            .when(!above, |s| s.bottom(px(-4.)))
            .child(deferred(
                anchored()
                    .anchor(corner)
                    .snap_to_window_with_margin(px(8.))
                    .child(shown),
            ))
            .into_any_element()
    }
}

//! Which parts are listed: places such as the user's own parts, and kinds such as sensors.

use ecad_parts::Kind;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Role, Stateful, Styled, div, prelude::*, px};

use crate::{
    overlays::INSET,
    parts::{finding::Shelf, view::choices::Choice},
    widgets::{follows, press, wash},
    workspace::Workspace,
};

impl Workspace {
    /// Every shelf with how many parts of the search are on it. Kinds that nothing has are left out.
    fn all_shelves(&self) -> Vec<(Shelf, usize)> {
        let rows = &self.parts.rows;
        let places = Shelf::PLACES.into_iter().zip(rows.on_places);
        let kinds = Kind::ALL.into_iter().map(Shelf::Kind).zip(rows.of_kinds);
        places.chain(kinds).collect()
    }

    pub(super) fn shelves(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        let scroll = self.scroll("shelves");
        let mut rows: Vec<AnyElement> = vec![];
        for (n, (shelf, count)) in self.all_shelves().into_iter().enumerate() {
            if n == Shelf::PLACES.len() {
                let heading = div()
                    .px(px(9.))
                    .pt(px(12.))
                    .pb(px(4.))
                    .text_size(px(12.))
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .text_color(self.theme.ink3)
                    .child("Kind");
                rows.push(heading.into_any_element());
            }
            rows.push(self.shelf_row(n, shelf, count, cx));
        }
        follows(
            div()
                .id("shelves")
                .role(Role::Navigation)
                .aria_label("Which parts")
                .h_full()
                .flex_none()
                .overflow_y_scroll()
                .pt(px(8.))
                .pb(px(10.)),
            &scroll,
            div().px(px(INSET - 9.)).children(rows),
        )
    }

    fn shelf_row(&self, n: usize, shelf: Shelf, count: usize, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let is_on = self.parts.shelf == shelf;
        let ink = match (is_on, count) {
            (true, _) => theme.pick_ink,
            (false, 0) => theme.ink3,
            (false, _) => theme.ink,
        };
        press(("shelf", n), shelf.label(), theme)
            .aria_selected(is_on)
            .debug_selector(move || format!("shelf {}", shelf.label()))
            .w_full()
            .h(px(self.row_height()))
            .px(px(9.))
            .gap(px(8.))
            .rounded(px(7.))
            .text_color(ink)
            .when(is_on, |s| s.bg(theme.pick))
            .when(!is_on, |s| s.child(wash(theme.raised, 7.)))
            .child(div().relative().flex_1().min_w_0().truncate().child(shelf.label()))
            .when(count > 0, |s| {
                let small = div().relative().flex_none().text_size(px(12.)).text_color(theme.ink3);
                s.child(small.child(count.to_string()))
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open_shelf(shelf, cx)))
            .into_any_element()
    }

    /// The shelves as a list to choose from.
    pub(super) fn shelf_choices(&self, cx: &mut Context<Self>) -> AnyElement {
        let shelves = self.all_shelves();
        let rows = shelves.iter().map(|&(shelf, count)| Choice {
            name: shelf.label().into(),
            small: if count > 0 { count.to_string().into() } else { "".into() },
            is_on: shelf == self.parts.shelf,
        });
        let rows = rows.collect();
        self.choices(rows, None, false, cx, move |this, n, cx| {
            if let Some((shelf, _)) = shelves.get(n) {
                this.open_shelf(*shelf, cx);
            }
        })
    }
}

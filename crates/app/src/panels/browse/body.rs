//! The browser panel: the tabs in its header, then the chooser of what it lists, the filter, the list, and the nets
//! of the class or pair chosen.

use gpui::{
    AnyElement, Context, Div, IntoElement, KeyDownEvent, ParentElement, Role, ScrollStrategy, Stateful, Styled, Window,
    div, prelude::*, px, uniform_list,
};
use gpui_base::Scrollbar;

use crate::{
    panels::{browse::BrowseList, section::scroller, tables::view::step},
    widgets::{field, glide_row, plate, ring, tabs},
    workspace::Workspace,
};

impl Workspace {
    pub(in crate::panels) fn browse_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.browser.list == BrowseList::Sheets {
            let rows = self.sheet_rows(cx);
            let scroll = self.scroll("browse");
            return scroller("sheets", &scroll, div().px(px(6.)).pb(px(6.)).children(rows)).into_any_element();
        }
        self.ask_for_browse_kind(window, cx);
        let theme = self.theme.clone();
        let top = div()
            .flex()
            .flex_none()
            .gap(px(6.))
            .mx(px(8.))
            .mb(px(6.))
            .child(self.browse_kind_chooser(cx))
            .child(field(&self.inputs.browse, &theme, window, cx).flex_1().min_w_0());
        let empty = self.browser.rows.is_empty().then(|| {
            let is_filtered = !self.inputs.browse.read(cx).value().trim().is_empty();
            let note = if is_filtered {
                "No match."
            } else {
                "None on this design."
            };
            div().px(px(14.)).py(px(10.)).text_color(theme.ink2).child(note)
        });
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(top)
            .children(empty)
            .child(self.browse_list(cx))
            .children(self.browse_members(cx))
            .into_any_element()
    }

    /// The rows, which keys step through as well as the pointer.
    fn browse_list(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let (scroll, high, focus) = (self.browser.scroll.clone(), self.row_height(), ring(theme));
        let list = uniform_list(
            "list",
            self.browser.rows.len(),
            cx.processor(|this, range: std::ops::Range<usize>, _, cx| {
                range.filter_map(|i| this.browse_row(i, cx)).collect()
            }),
        )
        .track_scroll(&scroll)
        .size_full()
        .pb(px(6.));
        div()
            .id("browse")
            .role(Role::ListBox)
            .aria_label(self.browser.kind.name())
            .relative()
            .flex_1()
            .min_h_0()
            .rounded(px(8.))
            .track_focus(&self.browser.focus)
            .tab_index(0)
            .focus_visible(move |s| s.shadow(focus))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                let Some(to) = step(this.selected_browse_row(), this.browser.rows.len(), e) else {
                    return;
                };
                cx.stop_propagation();
                this.browser.scroll.scroll_to_item(to, ScrollStrategy::Nearest);
                this.choose_browse_row(to, false, window, cx);
            }))
            .child(glide_row(
                self.selected_browse_row(),
                high,
                6.,
                scroll.clone(),
                plate(theme, theme.pick, 7., false),
            ))
            .child(list)
            .child(div().absolute().inset_0().child(Scrollbar::vertical(&scroll)))
    }

    /// What the design holds, and its sheets.
    pub(in crate::panels) fn browse_tabs(&mut self, cx: &mut Context<Self>) -> Stateful<Div> {
        // A footprint or a symbol has no sheets.
        let all = [(BrowseList::Design, "Design"), (BrowseList::Sheets, "Sheets")];
        let lists = &all[..if self.in_library_editor() { 1 } else { 2 }];
        let on = lists.iter().position(|l| l.0 == self.browser.list);
        let names: Vec<_> = lists.iter().map(|list| list.1).collect();
        let pick = move |this: &mut Self, i: usize, _: &mut Window, cx: &mut Context<Self>| {
            this.browser.list = all[i].0;
            this.fill_browser(cx);
        };
        tabs("lists", "Lists", names, on, &self.theme, cx, pick)
            .flex_1()
            .min_w_0()
    }
}

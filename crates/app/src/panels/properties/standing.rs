//! How the checks stand, at the top of the properties of a board or sheet with nothing selected.

use gpui::{
    AnyElement, Context, InteractiveElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div, px,
};

use crate::{
    checks::{CheckMark, Set},
    panels::tables::found::Show,
    widgets::link,
    workspace::Workspace,
};

impl Workspace {
    /// The errors and warnings with a link to them, or what else there is to say of the checks.
    pub(super) fn checks_line(&self, set: Set, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let marks = self.checks_status();
        let link = link("show checks", "Show", theme)
            .debug_selector(|| "show checks".into())
            .flex_none()
            .on_click(cx.listener(move |this, _, window, cx| this.list_findings(set, Show::All, window, cx)));
        let words = |mark: &CheckMark| mark.with(mark.words.clone()).into_any_element();
        div()
            .flex()
            .items_center()
            .gap(px(12.))
            .px(px(14.))
            .py(px(8.))
            .border_t_1()
            .border_color(theme.line)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(12.))
                    .gap_y(px(4.))
                    .children(marks.iter().map(words)),
            )
            .child(link)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use gpui::{Modifiers, TestAppContext, px, size};

    use crate::workspace::tests::open;

    /// What is wrong and what is left to do come before the title block, which is filled in once.
    #[gpui::test]
    fn the_board_begins_with_its_checks_and_ends_with_its_page(cx: &mut TestAppContext) {
        let (_, cx) = open(crate::example::design(), cx);
        cx.simulate_resize(size(px(1480.), px(1400.)));
        cx.run_until_parked();
        let tops = ["show checks", "Routing", "Copper by layer", "Title block", "Page"]
            .map(|name| cx.debug_bounds(name).unwrap_or_else(|| panic!("no {name}")).top());
        assert!(tops.is_sorted(), "{tops:?}");
        let show = cx.debug_bounds("show checks").expect("the link").center();
        cx.simulate_click(show, Modifiers::none());
        cx.run_until_parked();
        assert!(cx.debug_bounds("close tables").is_some());
    }
}

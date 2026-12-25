//! The search field and the buttons beside it.

use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, Stateful, Styled, Window, div, prelude::*, px};

use crate::{
    overlays::INSET,
    parts::Choosing,
    widgets::{button, chooser, field},
    workspace::Workspace,
};

impl Workspace {
    pub(super) fn parts_top(&mut self, is_narrow: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let theme = self.theme.clone();
        let shelf = is_narrow.then(|| self.shelf_chooser(32., cx));
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(6.))
            .px(px(INSET))
            .pt(px(6.))
            .pb(px(12.))
            .border_b_1()
            .border_color(theme.line)
            .child(
                field(&self.inputs.parts, &theme, window, cx)
                    .flex_1()
                    .min_w_0()
                    .h(px(32.))
                    .rounded(px(9.)),
            )
            .children(shelf.map(|shelf| div().w(px(170.)).child(shelf)))
            .child(self.import_button(cx).h(px(32.)).rounded(px(9.)))
    }

    fn import_button(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        button("import", "Import a part", &self.theme)
            .debug_selector(|| "import part".into())
            .on_click(cx.listener(|this, _, window, cx| this.ask_for_zip(window, cx)))
    }

    /// The shelves as a list to open, where there is no room for all of them.
    fn shelf_chooser(&mut self, high: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = &self.theme;
        let button = chooser("shelf", "Which parts", self.parts.shelf.label(), theme)
            .debug_selector(|| "part shelf".into())
            .w_full()
            .h(px(high))
            .px(px(9.))
            .justify_between()
            .rounded(px(7.))
            .bg(theme.field)
            .shadow(theme.edge())
            .on_click(cx.listener(|this, _, window, cx| this.toggle_choosing(Choosing::Shelf, window, cx)));
        let list = (self.parts.choosing == Some(Choosing::Shelf)).then(|| self.shelf_choices(cx));
        div().relative().child(button).children(list).into_any_element()
    }
}

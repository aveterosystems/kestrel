//! Empty fields, offered as buttons to open them, and a new one of any name.

use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::fields::FieldRow;
use crate::{
    drafting::Word,
    widgets::{rows::named, small_button},
    workspace::Workspace,
};

impl Workspace {
    /// The fields that say nothing yet, each a button that opens it. `names_one` shows the box for the name of another.
    pub(super) fn add_fields(
        &mut self,
        empty: &[FieldRow],
        names_one: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = names_one.then(|| {
            let body = self.word_row(Word::NewField, window, cx);
            named(&self.theme, "New field", body)
        });
        let theme = &self.theme;
        let field = |field: &FieldRow| {
            let name = field.name.clone();
            small_button(SharedString::from(format!("add {name}")), name.to_string(), theme)
                .debug_selector(|| format!("add {name}"))
                .on_click(cx.listener(move |this, _, _, cx| this.open_field(name.clone(), cx)))
        };
        let fields: Vec<_> = empty.iter().map(field).collect();
        let other = (!names_one).then(|| {
            small_button("add other", "Other…", theme)
                .debug_selector(|| "add other".into())
                .on_click(cx.listener(|this, _, _, cx| this.ask_field_name(cx)))
        });
        let has_any = !fields.is_empty() || other.is_some();
        let add = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(4.))
            .pt(px(3.))
            .text_color(theme.ink3)
            .child("Add")
            .children(fields)
            .children(other);
        div().children(name).when(has_any, |s| s.child(add)).into_any_element()
    }
}

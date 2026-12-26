//! What can be done with a field besides typing: showing it on the sheet, and taking it away. It stands at the end of its
//! row, or below its values where they differ.

use ecad_edit::schematic::{Command, FieldSetting, Setting, SheetItem};
use gpui::{
    AnyElement, Context, Div, IntoElement, MouseButton, ParentElement, SharedString, Styled, div, prelude::*, px,
};

use super::fields::FieldRow;
use crate::{
    panels::section::list_line,
    widgets::{icon_button, icons, press, rows::ROW, tip},
    workspace::Workspace,
};

/// Fields that belong to every part, so they cannot be taken away.
const KEPT: [&str; 5] = ["Reference", "Value", "Footprint", "Datasheet", "Description"];

const REMOVE: &str = "Remove this field";

impl FieldRow {
    fn can_go(&self) -> bool {
        !KEPT.contains(&&*self.name)
    }

    fn set(&self, symbols: &[SheetItem], to: FieldSetting) -> Command {
        let name = self.name.clone();
        Command::Set {
            items: symbols.to_vec(),
            to: Setting::Field { name, to },
        }
    }
}

impl Workspace {
    /// It is there while the row is pointed at, or while the keyboard goes from one thing to the next.
    pub(super) fn field_end(&self, field: &FieldRow, symbols: &[SheetItem], cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let id = |what: &str| SharedString::from(format!("{what} {}", field.name));
        let show = field.is_shown.map(|is_shown| {
            let name = if is_shown { "On sheet" } else { "Hidden" };
            let (over, about) = (theme.ink, showing(is_shown));
            let to = field.set(symbols, FieldSetting::Visible(!is_shown));
            press(id("show"), about, theme)
                .debug_selector(|| format!("show {}", field.name))
                .px(px(5.))
                .rounded(px(5.))
                .text_size(px(12.))
                .text_color(theme.ink3)
                .hover(move |s| s.text_color(over))
                .tooltip(tip(theme, about, String::new()))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| drop(this.draft(&to, cx))))
        });
        let remove = field.can_go().then(|| {
            let (field, symbols) = (field.clone(), symbols.to_vec());
            icon_button(id("remove"), REMOVE, icons::CLOSE, true, theme)
                .debug_selector(|| format!("remove {}", field.name))
                .size(px(20.))
                .tooltip(tip(theme, REMOVE, String::new()))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_field(&field, &symbols, cx)))
        });
        div()
            .absolute()
            .top(px(1.))
            .right(px(1.))
            .h(px(25.))
            .pl(px(4.))
            .pr(px(3.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .bg(theme.field)
            // It must not hide the row from the pointer, which would take it away again, but a press is not for the box.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(!self.by_tab, |s| s.opacity(0.).group_hover(ROW, |s| s.opacity(1.)))
            .children(show)
            .children(remove)
    }

    /// The same as lines of a list.
    pub(super) fn field_lines(
        &self,
        field: &FieldRow,
        symbols: &[SheetItem],
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let line = |id: &'static str, name| list_line(id, name, "", false, 26., &self.theme);
        let show = field.is_shown.map(|is_shown| {
            let to = field.set(symbols, FieldSetting::Visible(!is_shown));
            line("show all", if is_shown { "Hide on sheet" } else { "Show on sheet" })
                .debug_selector(|| format!("show {}", field.name))
                .on_click(cx.listener(move |this, _, _, cx| drop(this.draft(&to, cx))))
                .into_any_element()
        });
        let remove = field.can_go().then(|| {
            let (field, symbols) = (field.clone(), symbols.to_vec());
            line("remove all", REMOVE)
                .debug_selector(|| format!("remove {}", field.name))
                .on_click(cx.listener(move |this, _, _, cx| this.remove_field(&field, &symbols, cx)))
                .into_any_element()
        });
        show.into_iter().chain(remove).collect()
    }

    fn remove_field(&mut self, field: &FieldRow, symbols: &[SheetItem], cx: &mut Context<Self>) {
        self.shut_field(&field.name, cx);
        if field.is_shown.is_some() {
            self.draft(&field.set(symbols, FieldSetting::Remove), cx);
        }
    }
}

fn showing(is_shown: bool) -> &'static str {
    if is_shown {
        "Hide on the sheet"
    } else {
        "Show on the sheet"
    }
}

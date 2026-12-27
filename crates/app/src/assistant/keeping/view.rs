//! The list of conversations on the start page.

use gpui::{Context, Div, ParentElement, Styled, div, prelude::*, px};

use super::file::Entry;
use crate::{
    assistant::{
        dates::listed,
        start::{grey, line, title},
    },
    widgets::{button, icon_button, icons, link, press, tip, wash},
    workspace::Workspace,
};

/// So many are listed until the user wants all.
const FEW: usize = 3;

impl Workspace {
    /// Nothing if there are none.
    pub(in crate::assistant) fn conversations_part(&self, cx: &mut Context<Self>) -> Option<Div> {
        let kept = &self.assistant.kept;
        let list = kept.list.as_ref().filter(|list| !list.is_empty())?;
        let most = if kept.lists_all { list.len() } else { FEW };
        let mut part = div().child(title("Earlier conversations"));
        for (at, entry) in list.iter().take(most).enumerate() {
            part = part.child(match kept.deleting.as_ref() == Some(&entry.folder) {
                true => self.delete_question(entry, cx),
                false => self.conversation_line(at, entry, cx),
            });
        }
        let more = (list.len() > most).then(|| {
            link("allconversations", format!("Show all {}", list.len()), &self.theme)
                .py(px(4.))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.assistant.kept.lists_all = true;
                    cx.notify();
                }))
        });
        Some(part.children(more))
    }

    fn conversation_line(&self, at: usize, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let when = listed(entry.changed);
        let (opened, deleted) = (entry.folder.clone(), entry.folder.clone());
        let open = press(("conversation", at), format!("{}, {when}", entry.title), theme)
            .flex_1()
            .min_w_0()
            .flex_col()
            .items_start()
            .ml(px(-6.))
            .px(px(6.))
            .py(px(4.))
            .rounded(px(6.))
            .child(wash(theme.raised, 6.))
            .child(div().relative().w_full().truncate().child(entry.title.clone()))
            .child(grey(when, theme).relative().text_size(px(12.)))
            .on_click(cx.listener(move |this, _, window, cx| this.open_conversation(opened.clone(), window, cx)));
        let delete = icon_button(("deleteconversation", at), "Delete", icons::CLOSE, true, theme)
            .tooltip(tip(theme, "Delete", String::new()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.assistant.kept.deleting = Some(deleted.clone());
                cx.notify();
            }));
        div().flex().items_center().gap(px(4.)).child(open).child(delete)
    }

    /// It can't be brought back, so this asks first.
    fn delete_question(&self, entry: &Entry, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let folder = entry.folder.clone();
        let delete = button("reallydelete", "Delete", theme)
            .text_color(theme.err)
            .on_click(cx.listener(move |this, _, _, cx| this.delete_conversation(folder.clone(), cx)));
        let keep = button("keepconversation", "Keep", theme).on_click(cx.listener(|this, _, _, cx| {
            this.assistant.kept.deleting = None;
            cx.notify();
        }));
        line()
            .min_h(px(43.))
            .child(div().flex_1().min_w_0().truncate().child("Delete for good?"))
            .child(delete)
            .child(keep)
    }
}

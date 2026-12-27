//! Finding words in the document that the window shows: the pages that say something about them. Of a document that its
//! maker keeps from programs, the passages that the maker's own server gives.

use std::sync::atomic::AtomicBool;

use ecad_documents::{Passage, Web, host, passages};
use gpui::{Context, Div, Focusable, FontWeight, IntoElement, ParentElement, Styled, Window, div, prelude::*, px};

use super::grey;
use crate::{
    assistant::documents::Documents,
    background::in_background,
    overlays::INSET,
    widgets::{link, press},
    workspace::Workspace,
};

/// How many pages are named for some words.
const PAGES: usize = 8;

/// What came of looking for some words.
#[derive(Clone)]
pub(super) enum Finds {
    Looking,
    /// The best first.
    Pages(Vec<usize>),
    Passages(Vec<Passage>),
    /// There is nothing, and why.
    Nothing(String),
}

impl Workspace {
    /// Looks for the words in the box of the window.
    pub(crate) fn search_document(&mut self, cx: &mut Context<Self>) {
        let words = self.inputs.document.read(cx).value().trim().to_owned();
        let Some(shown) = self.datasheets.page.as_mut() else {
            return;
        };
        if words.is_empty() {
            shown.finds = None;
            return cx.notify();
        }
        shown.finds = Some(Finds::Looking);
        let (documents, source) = (self.assistant.documents.clone(), shown.source.clone());
        let looked_for = words.clone();
        let find = {
            let source = source.clone();
            move || finds(&documents, &source.of, source.part(), &looked_for)
        };
        let found = in_background(find, cx);
        cx.spawn(async move |this, cx| {
            let found = found
                .await
                .unwrap_or_else(|| Finds::Nothing("Internal error.".to_owned()));
            let _ = this.update(cx, |this, cx| {
                let is_asked = *words == *this.inputs.document.read(cx).value().trim();
                let shown = this.datasheets.page.as_mut().filter(|shown| shown.source == source);
                let Some(shown) = shown.filter(|_| is_asked) else {
                    return;
                };
                shown.finds = Some(found.clone());
                if let Finds::Pages(pages) = found
                    && let Some(best) = pages.first()
                {
                    this.turn_to(source, *best, cx);
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Whether the keyboard is in the box, where the arrows move the caret and don't turn pages.
    pub(crate) fn is_in_document_box(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.inputs.document.read(cx).focus_handle(cx).is_focused(window)
    }

    /// What was found, under the box.
    pub(super) fn finds_line(&self, finds: &Finds, page: usize, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let line = div()
            .flex()
            .flex_none()
            .flex_wrap()
            .items_center()
            .gap(px(2.))
            .px(px(INSET))
            .pb(px(8.));
        match finds {
            Finds::Looking => line.child(grey("Looking…", theme)),
            Finds::Nothing(why) => line.child(grey(why.clone(), theme)),
            Finds::Passages(all) => line.child(grey(
                match all.len() {
                    1 => "1 passage from Microchip’s server".to_owned(),
                    count => format!("{count} passages from Microchip’s server"),
                },
                theme,
            )),
            Finds::Pages(pages) => {
                let button = |&to: &usize| {
                    press(("foundpage", to), format!("Page {to}"), theme)
                        .px(px(6.))
                        .py(px(2.))
                        .rounded(px(5.))
                        .when(to == page, |s| s.bg(theme.pick))
                        .when(to != page, |s| s.text_color(theme.link))
                        .child(to.to_string())
                        .on_click(cx.listener(move |this, _, _, cx| this.turn_to_found(to, cx)))
                };
                line.child(grey("Found on page ", theme))
                    .children(pages.iter().map(button))
            }
        }
    }

    fn turn_to_found(&mut self, page: usize, cx: &mut Context<Self>) {
        if let Some(shown) = &self.datasheets.page {
            self.turn_to(shown.source.clone(), page, cx);
        }
    }

    /// The passages one below the other, each with where it stands.
    pub(super) fn passages_view(&self, all: &[Passage], cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let one = |(at, passage): (usize, &Passage)| {
            let page = passage.page.map_or(String::new(), |page| format!(", page {page}"));
            let open = passage.address.clone().map(|address| {
                let address = passage
                    .page
                    .map_or(address.clone(), |page| format!("{address}#page={page}"));
                link(("passage", at), "Open in browser", theme)
                    .flex_none()
                    .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&address)))
            });
            let head = div()
                .flex()
                .gap(px(12.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{}{page}", passage.title)),
                )
                .children(open);
            div()
                .py(px(10.))
                .border_t_1()
                .border_color(theme.line)
                .child(head)
                .child(div().mt(px(4.)).text_color(theme.ink2).child(plain(&passage.text)))
                .into_any_element()
        };
        div().children(all.iter().enumerate().map(one))
    }
}

/// The text without the marks of its headings.
fn plain(text: &str) -> String {
    let lines = text.lines().map(|line| match line.strip_prefix('#') {
        Some(heading) => heading.trim_start_matches(['#', ' ']),
        None => line,
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// What a document says about some words, or the maker's server if the document isn't here. Asking is the leave for that.
fn finds(documents: &Documents, of: &str, part: Option<&str>, words: &str) -> Finds {
    let go_on = AtomicBool::new(false);
    let found = match (documents.has(of), part) {
        (true, _) => documents.document(of).and_then(|document| {
            let found = document.find(words, PAGES, &go_on)?;
            Ok(Finds::Pages(found.iter().map(|found| found.page).collect()))
        }),
        (false, Some(part)) if host(of).is_some() => {
            passages(part, &[words.to_owned()], Web::Allowed, &go_on).map(Finds::Passages)
        }
        _ => Err("This document isn't on this computer.".to_owned()),
    };
    match found {
        Ok(Finds::Pages(pages)) if pages.is_empty() => Finds::Nothing(format!("Nothing on “{words}”.")),
        Ok(Finds::Passages(all)) if all.is_empty() => Finds::Nothing(format!("Nothing on “{words}”.")),
        Ok(finds) => finds,
        Err(why) => Finds::Nothing(why),
    }
}

#[cfg(test)]
mod tests {
    use super::plain;

    #[test]
    fn headings_lose_their_marks_and_lists_keep_their_shape() {
        assert_eq!(
            plain("## 2.2 FEATURES\n\n- One\n  - #2"),
            "2.2 FEATURES\n\n- One\n  - #2"
        );
    }
}

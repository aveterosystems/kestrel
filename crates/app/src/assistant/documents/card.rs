//! What the panel shows of a document that is waited for: why the user is needed, and what they can do about it.

use gpui::{Context, Div, FontWeight, ParentElement, SharedString, Styled, div, prelude::*, px};

use super::getting::{Given, Wanted, Why};
use crate::{
    assistant::start::grey,
    widgets::{button, link, main_button},
    workspace::Workspace,
};

impl Workspace {
    /// One part of the card for each document that is waited for.
    pub(in crate::assistant) fn wanted_documents(&self, cx: &mut Context<Self>) -> Vec<Div> {
        let waiting = self.assistant.documents.waiting();
        waiting.iter().map(|wanted| self.wanted_document(wanted, cx)).collect()
    }

    fn wanted_document(&self, wanted: &Wanted, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let id = |what: &str| SharedString::from(format!("{what} {}", wanted.asked.of));
        let of = wanted.asked.of.clone();
        let fetch = {
            let of = of.clone();
            cx.listener(move |this, _, window, cx| this.answer_document(&of, Given::Fetch, window, cx))
        };
        let nothing = cx.listener(move |this, _, window, cx| this.answer_document(&of, Given::Nothing, window, cx));
        let main = match wanted.why {
            Why::WebOff => Some(main_button(id("allow"), "Allow the web", theme).on_click(cx.listener(
                |this, _, window, cx| {
                    this.set_web(true, cx);
                    this.focus_assistant(window, cx);
                },
            ))),
            Why::Unusual => Some(main_button(id("fetch"), "Fetch it", theme).on_click(fetch)),
            Why::NoAddress | Why::Refused(_) => None,
        };
        let choose = match main {
            Some(_) => button(id("choose"), "Choose PDF…", theme),
            None => main_button(id("choose"), "Choose PDF…", theme),
        };
        let choose = choose.on_click(cx.listener({
            let wanted = wanted.clone();
            move |this, _, window, cx| this.choose_document(wanted.asked.clone(), window, cx)
        }));
        let open = wanted.asked.address.clone().map(|address| {
            link(id("browse"), "Open in browser", theme).on_click(cx.listener(move |_, _, _, cx| cx.open_url(&address)))
        });
        let without = link(id("without"), "Go on without", theme).on_click(nothing);
        div()
            .flex()
            .flex_col()
            .gap(px(6.))
            .px(px(12.))
            .py(px(8.))
            .child(div().font_weight(FontWeight::SEMIBOLD).child(wanted.asked.name.clone()))
            .child(grey(reason(wanted, self.agent_kind().can_search()), theme))
            .child(grey("After 10 minutes it looks for another part, or asks you.", theme))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(6.))
                    .mt(px(2.))
                    .children(main)
                    .child(choose),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(12.))
                    .gap_y(px(4.))
                    .children(open)
                    .child(without),
            )
    }
}

fn reason(wanted: &Wanted, can_search: bool) -> String {
    let address = wanted.asked.address.as_deref().unwrap_or_default();
    match &wanted.why {
        Why::WebOff if can_search => {
            "The web is off for this project. Allow it to search for datasheets and fetch them, or drop the PDF in. \
             Part names, search words and the addresses of PDFs go out."
                .to_owned()
        }
        Why::WebOff => {
            "The web is off for this project. Allow it to fetch datasheets, or drop the PDF in. Only the addresses of \
             PDFs go out."
                .to_owned()
        }
        Why::NoAddress => "The symbol has no web address for it. Drop the PDF in.".to_owned(),
        Why::Unusual => format!("Neither the design nor KiCad's libraries name this address: {address}"),
        Why::Refused(why) => why.clone(),
    }
}

//! The Datasheet section of the Properties panel: whether it is here, and what can be done about it.

use ecad_documents::host;
use gpui::{AnyElement, Context, Div, IntoElement, ParentElement, SharedString, Styled, Window, div, prelude::*, px};

use super::{Getting, getting::is_in_passages, grey};
use crate::{
    assistant::documents::{Asked, wants_datasheet},
    widgets::{button, link},
    workspace::Workspace,
};

impl Workspace {
    /// None for a part that has no datasheet and needs none, such as a resistor.
    pub(crate) fn datasheet_section(
        &mut self,
        reference: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let asked = self.datasheet_of(reference)?;
        let is_here = self.assistant.documents.has(&asked.of);
        if !is_here && asked.address.is_none() && !wants_datasheet(reference, &asked) {
            return None;
        }
        let rows = vec![
            self.datasheet_state(&asked, is_here).into_any_element(),
            self.datasheet_buttons(&asked, is_here, cx).into_any_element(),
            self.datasheet_links(&asked, is_here, cx).into_any_element(),
        ];
        Some(self.section("Datasheet", "", rows, window, cx))
    }

    fn datasheet_state(&self, asked: &Asked, is_here: bool) -> Div {
        let theme = &self.theme;
        let server = asked.address.as_deref().and_then(host);
        match self.datasheets.getting.get(&asked.of) {
            _ if is_here => {
                let origin = self
                    .assistant
                    .documents
                    .shelf()
                    .and_then(|shelf| shelf.origin(&asked.of));
                // Another address may have given another document.
                match origin
                    .as_deref()
                    .and_then(host)
                    .filter(|from| Some(from) != server.as_ref())
                {
                    Some(from) => grey(format!("On this computer, from {from}"), theme),
                    None => grey("On this computer", theme),
                }
            }
            Some(Getting::UnderWay) => grey(format!("Getting it from {}…", server.unwrap_or_default()), theme),
            Some(Getting::Failed { why, .. }) => div().text_color(theme.warn).child(why.clone()),
            None => match server {
                Some(server) => grey(format!("Not here yet. At {server}"), theme),
                None => grey("The part names none", theme),
            },
        }
    }

    fn datasheet_buttons(&self, asked: &Asked, is_here: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let add_name = if is_here { "Replace…" } else { "Add PDF…" };
        let add = button("adddatasheet", add_name, theme)
            .debug_selector(|| "add datasheet".into())
            .on_click(cx.listener({
                let asked = asked.clone();
                move |this, _, window, cx| this.choose_document(asked.clone(), window, cx)
            }));
        let is_busy = matches!(self.datasheets.getting.get(&asked.of), Some(Getting::UnderWay));
        let open = (is_here || asked.address.is_some()).then(|| {
            let asked = asked.clone();
            button("opendatasheet", if is_here { "Open" } else { "Get" }, theme)
                .debug_selector(|| "open datasheet".into())
                .when(is_busy, |s| s.opacity(0.5))
                .on_click(cx.listener(move |this, _, window, cx| match is_here {
                    true => this.show_datasheet(&asked, window, cx),
                    false => this.get_datasheet(asked.clone(), false, window, cx),
                }))
        });
        div().flex().gap(px(6.)).my(px(6.)).children(open).child(add)
    }

    /// Other ways to it.
    fn datasheet_links(&self, asked: &Asked, is_here: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let failed = match self.datasheets.getting.get(&asked.of) {
            Some(Getting::Failed { links, .. }) if !is_here => &links[..],
            _ => &[],
        };
        let linked = failed.iter().map(|address| {
            let name = address.rsplit('/').next().unwrap_or(address);
            let elsewhere = Asked {
                address: Some(address.clone()),
                ..asked.clone()
            };
            link(
                SharedString::from(format!("get {address}")),
                format!("Get {name}"),
                theme,
            )
            .max_w_full()
            .truncate()
            .on_click(cx.listener(move |this, _, window, cx| {
                this.get_datasheet(elsewhere.clone(), false, window, cx);
            }))
        });
        let passages = (!is_here && is_in_passages(asked)).then(|| {
            let asked = asked.clone();
            link("askmaker", "Search Microchip’s documents", theme)
                .on_click(cx.listener(move |this, _, window, cx| this.show_datasheet(&asked, window, cx)))
        });
        let browse = asked.address.clone().map(|address| {
            link("browsedatasheet", "Open in browser", theme)
                .on_click(cx.listener(move |_, _, _, cx| cx.open_url(&address)))
        });
        let search = asked.part().filter(|_| !is_here).map(|part| {
            let part = part.to_owned();
            link("searchdatasheet", "Search the web", theme)
                .on_click(cx.listener(move |this, _, _, cx| this.search_web_for(&part, cx)))
        });
        div()
            .flex()
            .flex_wrap()
            .gap_x(px(12.))
            .gap_y(px(4.))
            .children(linked)
            .children(passages)
            .children(browse)
            .children(search)
    }
}

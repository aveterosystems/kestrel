//! A page of a document in a window: the datasheet of a part, or where a figure of an answer comes from.

use std::sync::{Arc, atomic::AtomicBool};

use gpui::{Context, Div, Image, ImageFormat, ImageSource, ObjectFit, Styled, Window, div, img, prelude::*, px};

use ecad_documents::{Part, gives_passages, host};

use super::{grey, search::Finds};
use crate::{
    assistant::documents::{Documents, Source},
    background::in_background,
    layout::Rect,
    overlays::{INSET, OverlayContent, room_for_window},
    panels::section::scroller,
    widgets::{field, icon_button, icons, link},
    workspace::Workspace,
};

const WIDE: f32 = 760.;
const GONE: &str = "This document isn't on this computer. Open it in the browser, or add its PDF.";
const ASK: &str = "Microchip doesn't give this PDF to programs, but its own server has passages of its documents. Type \
                   what you look for above, such as “absolute maximum ratings”.";

/// The page on show.
pub(super) struct PageShown {
    pub source: Source,
    page: usize,
    /// `None` until it is drawn. An error says why it can't be.
    drawn: Option<Result<Drawn, String>>,
    /// What was looked for in it.
    pub finds: Option<Finds>,
}

pub(crate) struct Drawn {
    /// How many pages the document has.
    count: usize,
    pub image: Arc<Image>,
    /// Its height for its width.
    shape: f32,
}

/// Draws a page of a document that is kept, or a part of it.
pub(crate) fn drawn(documents: &Documents, of: &str, page: usize, part: Option<Part>) -> Result<Drawn, String> {
    let document = documents.document(of)?;
    let picture = document.picture(page, part, &AtomicBool::new(false))?;
    Ok(Drawn {
        count: document.page_count(),
        shape: picture.height as f32 / picture.width.max(1) as f32,
        image: Arc::new(Image::from_bytes(ImageFormat::Png, picture.png)),
    })
}

impl Workspace {
    /// Opens the window at a page.
    pub(crate) fn show_page(&mut self, source: Source, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.inputs
            .document
            .update(cx, |input, cx| input.set_value("", window, cx));
        if let Some(shown) = &mut self.datasheets.page {
            shown.finds = None;
        }
        self.turn_to(source, page, cx);
        self.open_overlay(OverlayContent::Page, Rect::default(), window, cx);
    }

    pub(super) fn turn_to(&mut self, source: Source, page: usize, cx: &mut Context<Self>) {
        self.scrolls.remove("page");
        let (documents, of) = (self.assistant.documents.clone(), source.of.clone());
        let picture = in_background(move || drawn(&documents, &of, page, None), cx);
        let finds = self.datasheets.page.as_mut().and_then(|shown| shown.finds.take());
        let before = self.datasheets.page.replace(PageShown {
            source: source.clone(),
            page,
            drawn: None,
            finds,
        });
        // A page takes some megabytes for as long as it is remembered.
        if let Some(Ok(drawn)) = before.and_then(|shown| shown.drawn) {
            drawn.image.remove_asset(cx);
        }
        cx.spawn(async move |this, cx| {
            let drawn = picture
                .await
                .unwrap_or_else(|| Err("Couldn't draw this page.".to_owned()));
            let _ = this.update(cx, |this, cx| {
                let is_it = |shown: &&mut PageShown| shown.page == page && shown.source == source;
                if let Some(shown) = this.datasheets.page.as_mut().filter(is_it) {
                    shown.drawn = Some(drawn);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// One page on or back, if there is one.
    pub(crate) fn turn_page(&mut self, is_on: bool, cx: &mut Context<Self>) {
        let Some(shown) = &self.datasheets.page else {
            return;
        };
        let Some(Ok(Drawn { count, .. })) = shown.drawn else {
            return;
        };
        let to = if is_on { shown.page + 1 } else { shown.page - 1 };
        if (1..=count).contains(&to) {
            self.turn_to(shown.source.clone(), to, cx);
        }
    }

    pub(crate) fn page_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let scroll = self.scroll("page");
        let Some(shown) = &self.datasheets.page else {
            return div();
        };
        let theme = &self.theme;
        let (room, high) = room_for_window(window);
        let wide = WIDE.min(room);
        let count = shown.drawn.as_ref().and_then(|drawn| Some(drawn.as_ref().ok()?.count));
        let turn = |id: &'static str, name: &'static str, icon, is_on, can: bool| {
            icon_button(id, name, icon, false, theme)
                .when(!can, |s| s.opacity(0.35))
                .on_click(cx.listener(move |this, _, _, cx| this.turn_page(is_on, cx)))
        };
        let place = match count {
            Some(count) => format!("Page {} of {count}", shown.page),
            None => format!("Page {}", shown.page),
        };
        let is_here = self.assistant.documents.has(&shown.source.of);
        let of = shown.source.of.clone();
        let open = match is_here {
            true => Some(link("openpdf", "Open the PDF", theme)),
            false => host(&of).map(|_| link("openpdf", "Open in browser", theme)),
        };
        let open = open.map(|open| {
            open.on_click(cx.listener(move |this, _, _, cx| {
                match this.assistant.documents.shelf().and_then(|shelf| shelf.kept(&of)) {
                    Some(kept) => cx.open_with_system(&kept.path),
                    None => cx.open_url(&of),
                }
            }))
        });
        // Without the document only the maker's server can say something, and that takes the name of a part.
        let can_search = is_here || (shown.source.part().is_some() && gives_passages(&shown.source.of));
        let search = can_search.then(|| {
            field(&self.inputs.document, theme, window, cx)
                .debug_selector(|| "document words".into())
                .flex_1()
                .min_w(px(80.))
                .max_w(px(260.))
        });
        let has_next = count.is_some_and(|count| shown.page < count);
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .pl(px(INSET - 6.))
            .pr(px(INSET))
            .pb(px(8.));
        let turns = [
            turn("pageback", "Previous page", icons::PREVIOUS, false, shown.page > 1),
            turn("pageon", "Next page", icons::NEXT, true, has_next),
        ];
        let bar = bar
            .when(is_here, |s| s.children(turns).child(div().flex_none().child(place)))
            .when(!is_here, |s| s.pl(px(INSET)))
            .child(div().flex_1())
            .children(search)
            .children(open.map(|open| open.flex_none().ml(px(10.))));
        let line = shown.finds.as_ref().map(|finds| self.finds_line(finds, shown.page, cx));
        let page = div().px(px(INSET));
        let page = match &shown.drawn {
            _ if !is_here => match &shown.finds {
                Some(Finds::Passages(all)) => page.child(self.passages_view(all, cx)),
                _ if can_search => page.child(grey(ASK, theme)),
                _ => page.child(grey(GONE, theme)),
            },
            None => page.child(grey("Drawing…", theme)),
            Some(Err(why)) => page.child(grey(why.clone(), theme)),
            Some(Ok(Drawn { image, shape, .. })) => {
                let wide = wide - 2. * INSET;
                let picture = img(ImageSource::Image(image.clone())).object_fit(ObjectFit::Contain);
                page.child(picture.w(px(wide)).h(px(wide * shape)))
            }
        };
        let frame = self.window_frame("page", shown.source.name.clone(), wide, cx);
        div().child(
            frame
                .h(px(high))
                .child(bar)
                .children(line)
                .child(scroller("page", &scroll, page)),
        )
    }
}

//! A page of a document in a window, for whoever wants to see where a figure comes from.

use std::sync::{Arc, atomic::AtomicBool};

use gpui::{Context, Div, Image, ImageFormat, ImageSource, ObjectFit, Styled, Window, div, img, prelude::*, px};

use super::{Documents, Source};
use crate::{
    assistant::start::grey,
    background::in_background,
    layout::Rect,
    overlays::{INSET, OverlayContent, room_for_window},
    panels::section::scroller,
    widgets::{icon_button, icons, link},
    workspace::Workspace,
};

const WIDE: f32 = 760.;

/// The page on show.
pub(crate) struct PageShown {
    source: Source,
    page: usize,
    /// `None` until it is drawn. An error says why it can't be.
    drawn: Option<Result<Drawn, String>>,
}

struct Drawn {
    /// How many pages the document has.
    count: usize,
    image: Arc<Image>,
    /// Its height for its width.
    shape: f32,
}

impl Documents {
    /// The source that a text such as "TPS54202 datasheet, page 14" names, with its page.
    pub(in crate::assistant) fn named(&self, text: &str) -> Option<(Source, usize)> {
        let (name, page) = text.rsplit_once(", page ")?;
        let source = self.sources().into_iter().find(|source| source.name == name)?;
        Some((source, page.parse().ok()?))
    }

    /// Whether a text names a page of one of them somewhere.
    pub(in crate::assistant) fn has_page(&self, text: &str) -> bool {
        let mut names = self.sources().into_iter().map(|source| source.name);
        names.any(|name| text.contains(&format!("{name}, page ")))
    }

    fn drawn(&self, of: &str, page: usize) -> Result<Drawn, String> {
        let stop = AtomicBool::new(false);
        let kept = self.shelf.as_ref().and_then(|shelf| shelf.kept(of));
        let kept = kept.ok_or("This document isn't on this computer any more.")?;
        let document = self.opened(&kept.path, &stop)?;
        let picture = document.picture(page, None, &stop)?;
        Ok(Drawn {
            count: document.page_count(),
            shape: picture.height as f32 / picture.width.max(1) as f32,
            image: Arc::new(Image::from_bytes(ImageFormat::Png, picture.png)),
        })
    }
}

impl Workspace {
    /// Opens the window at a page.
    pub(in crate::assistant) fn show_page(
        &mut self,
        source: Source,
        page: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.turn_to(source, page, cx);
        self.open_overlay(OverlayContent::Page, Rect::default(), window, cx);
    }

    fn turn_to(&mut self, source: Source, page: usize, cx: &mut Context<Self>) {
        self.scrolls.remove("page");
        let (documents, of) = (self.assistant.documents.clone(), source.of.clone());
        let drawn = in_background(move || documents.drawn(&of, page), cx);
        let before = self.assistant.page_shown.replace(PageShown {
            source: source.clone(),
            page,
            drawn: None,
        });
        // A page takes some megabytes for as long as it is remembered.
        if let Some(Ok(drawn)) = before.and_then(|shown| shown.drawn) {
            drawn.image.remove_asset(cx);
        }
        cx.spawn(async move |this, cx| {
            let drawn = drawn
                .await
                .unwrap_or_else(|| Err("Couldn't draw this page.".to_owned()));
            let _ = this.update(cx, |this, cx| {
                let is_it = |shown: &&mut PageShown| shown.page == page && shown.source == source;
                if let Some(shown) = this.assistant.page_shown.as_mut().filter(is_it) {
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
        let Some(shown) = &self.assistant.page_shown else {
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
        let Some(shown) = &self.assistant.page_shown else {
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
        let of = shown.source.of.clone();
        let open = link("openpdf", "Open the PDF", theme).on_click(cx.listener(move |this, _, _, cx| {
            let shelf = this.assistant.documents.shelf.as_ref();
            if let Some(kept) = shelf.and_then(|shelf| shelf.kept(&of)) {
                cx.open_with_system(&kept.path);
            }
        }));
        let has_next = count.is_some_and(|count| shown.page < count);
        let bar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(4.))
            .px(px(INSET - 6.))
            .pb(px(8.));
        let bar = bar
            .child(turn(
                "pageback",
                "Previous page",
                icons::PREVIOUS,
                false,
                shown.page > 1,
            ))
            .child(turn("pageon", "Next page", icons::NEXT, true, has_next))
            .child(div().flex_1().child(place))
            .child(open);
        let page = div().px(px(INSET));
        let page = match &shown.drawn {
            None => page.child(grey("Drawing…", theme)),
            Some(Err(why)) => page.child(grey(why.clone(), theme)),
            Some(Ok(Drawn { image, shape, .. })) => {
                let wide = wide - 2. * INSET;
                let picture = img(ImageSource::Image(image.clone())).object_fit(ObjectFit::Contain);
                page.child(picture.w(px(wide)).h(px(wide * shape)))
            }
        };
        let frame = self.window_frame("page", shown.source.name.clone(), wide, cx);
        div().child(frame.h(px(high)).child(bar).child(scroller("page", &scroll, page)))
    }
}

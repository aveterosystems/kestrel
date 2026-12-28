//! What the window for new parts says of a 3D model that was made: its solids with their sizes, the pages those are
//! from, and the drawing they were read in.

use ecad_make::body::{Body, Origin};
use ecad_parts::MadePart;
use gpui::{
    Context, Div, ImageSource, ObjectFit, ParentElement, SharedString, Stateful, Styled, div, img, prelude::*, px,
};

use crate::{
    assistant::documents::{Documents, Source},
    datasheets::page::{Drawn, drawn},
    parts::RADIUS,
    widgets::heading,
    workspace::Workspace,
};

/// The drawing that a model was made from.
pub(super) struct ModelDrawing {
    source: Source,
    page: usize,
    pub(super) page_shown: Drawn,
}

/// `None` if no page is known, or if it can't be drawn: the words name it all the same.
pub(super) fn drawing_of(documents: &Documents, part: &MadePart) -> Option<ModelDrawing> {
    let body = Body::read(&part.model.as_ref()?.lines).ok()?;
    let sources: Vec<String> = body.sources.iter().map(Origin::to_string).collect();
    let (source, page, seen) = documents.drawing_in(&sources.join("\n"))?;
    let page_shown = drawn(documents, &source.of, page, seen).ok()?;
    Some(ModelDrawing {
        source,
        page,
        page_shown,
    })
}

impl Workspace {
    /// The solids of a model that was made, and below them where their sizes are from, by number.
    pub(super) fn words_on_model(&self, part: &MadePart, cx: &mut Context<Self>) -> Option<Div> {
        let theme = &self.theme;
        let body = Body::read(&part.model.as_ref()?.lines).ok()?;
        let grey = |words: String| div().text_size(px(12.)).text_color(theme.ink3).child(words);
        let numbers = |from: &[usize]| {
            let all: Vec<String> = from.iter().map(|source| (source + 1).to_string()).collect();
            all.join(", ")
        };
        let rows = body.told().into_iter().map(|told| {
            let head = div()
                .flex()
                .justify_between()
                .gap(px(8.))
                .child(div().min_w_0().child(told.what))
                .child(grey(numbers(&told.from)).flex_none());
            let size = div().text_color(theme.ink2).child(told.size);
            div().mt(px(6.)).child(head).child(size)
        });
        let rows: Vec<Div> = rows.collect();
        let sources = body.sources.iter().enumerate().map(|(at, source)| {
            let words = match source {
                // Two kinds have been numbered already in this window.
                Origin::Document(name) => self.with_pages(at + 2, name, cx),
                Origin::User => div().child("Given by you"),
                Origin::Assumed(why) => div().text_color(theme.ink2).child(format!("Assumed: {why}")),
            };
            let number = grey((at + 1).to_string()).flex_none().w(px(14.)).pt(px(1.));
            div().flex().mt(px(4.)).child(number).child(words.flex_1().min_w_0())
        });
        let sources: Vec<Div> = sources.collect();
        let differs = body.differs.as_ref().map(|why| {
            let words = format!("Not as the footprint draws it: {why}");
            div().mt(px(6.)).text_color(theme.warn).child(words)
        });
        Some(
            div()
                .child(heading("3D model"))
                .children(rows)
                .children(differs)
                .child(heading("Sizes from"))
                .children(sources),
        )
    }

    /// The drawing of the datasheet, to hold the model against. A click opens its page.
    pub(super) fn model_drawing(&self, drawing: &ModelDrawing, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let (source, page) = (drawing.source.clone(), drawing.page);
        let caption: SharedString = format!("{}, page {page}", source.name).into();
        let picture = img(ImageSource::Image(drawing.page_shown.image.clone())).object_fit(ObjectFit::Contain);
        div()
            .id("model drawing")
            .debug_selector(|| "model drawing".into())
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .rounded(px(RADIUS))
            .bg(theme.ground)
            .cursor_pointer()
            .child(
                div()
                    .flex_none()
                    .px(px(11.))
                    .pt(px(8.))
                    .pb(px(4.))
                    .text_size(px(12.))
                    .text_color(theme.link)
                    .truncate()
                    .child(caption),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .m(px(8.))
                    .p(px(6.))
                    .rounded(px(6.))
                    // Paper is white in any theme.
                    .bg(gpui::white())
                    .child(
                        div()
                            .relative()
                            .size_full()
                            .child(picture.absolute().inset_0().size_full()),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.show_page(source.clone(), page, window, cx)))
    }
}

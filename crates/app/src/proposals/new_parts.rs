//! The window to look at the symbols and footprints of a proposal before it is accepted: their drawings, the documents
//! and pages that their figures are from, and how they were made.

use std::sync::Arc;

use ecad_model::Board;
use ecad_parts::{Bench, Libraries, MadeBody, MadePart, MadeParts, plain_layers};
use ecad_render::{Scene, SheetScene};
use gpui::{Context, Div, ParentElement, Stateful, Styled, Task, Window, div, prelude::*, px};

use super::new_models::{ModelDrawing, drawing_of};
use crate::{
    assistant::documents::Documents,
    background::in_background,
    layout::Rect,
    overlays::{INSET, OverlayContent, room_for_window},
    panels::section::scroller,
    parts::{Drawing, Stage, StageOf},
    widgets::{button, heading, quiet},
    workspace::Workspace,
};

const WIDE: f32 = 980.;
const HIGH: f32 = 640.;
/// The width of the words beside the drawings.
const WORDS: f32 = 300.;

/// What the window shows.
#[derive(Default)]
pub(crate) struct LookedAt {
    /// A place among the [`pairs`].
    at: usize,
    /// Made when the window first opens.
    pub(crate) stage: Option<Stage>,
    drawn: Option<Drawn>,
    work: Option<Task<()>>,
}

/// A symbol with its footprint, ready to show.
struct Drawn {
    board: Board,
    sheet: Option<Arc<SheetScene>>,
    scene: Arc<Scene>,
    has_body: bool,
    /// What the 3D model was made from.
    drawing: Option<ModelDrawing>,
}

/// A symbol with the footprint that was made for it, or one of them alone.
type Pair<'a> = [Option<&'a MadePart>; 2];

/// What belongs together of the parts that were made, in their order.
fn pairs(made: &MadeParts) -> Vec<Pair<'_>> {
    let mut pairs: Vec<Pair> = vec![];
    for part in made.all() {
        if let MadeBody::Symbol(_, entry) = &part.body {
            pairs.push([Some(part), made.find(&entry.footprint, false)]);
        }
    }
    let is_paired = |part: &MadePart| {
        let mut all = pairs.iter().filter_map(|pair| pair[1]);
        all.any(|other| other.name == part.name)
    };
    let alone = made.all().iter().filter(|part| !part.is_symbol() && !is_paired(part));
    let alone: Vec<Pair> = alone.map(|part| [None, Some(part)]).collect();
    pairs.extend(alone);
    pairs
}

fn drawn(symbol: Option<MadePart>, footprint: Option<MadePart>, libraries: &Libraries, documents: &Documents) -> Drawn {
    let drawing = footprint.as_ref().and_then(|part| drawing_of(documents, part));
    let (symbol, id) = match symbol.map(|part| part.body) {
        Some(MadeBody::Symbol(symbol, entry)) => (Some(symbol), Some(Arc::from(&*entry.footprint))),
        _ => (None, None),
    };
    let footprint = match footprint.map(|part| part.body) {
        Some(MadeBody::Footprint(read, _)) => Some(read),
        // It was made for a footprint that a library has.
        _ => id.and_then(|id: Arc<str>| {
            let mut found = libraries.footprints(&Arc::new(plain_layers()), std::slice::from_ref(&id));
            found.by_name.remove(&id)?.ok()
        }),
    };
    let footprint = footprint.as_ref().map(|read| &read.footprint);
    let bench = Bench::new(symbol.as_deref(), footprint);
    Drawn {
        has_body: footprint.is_some_and(|footprint| !footprint.models.is_empty()),
        sheet: SheetScene::without_frame(&bench.schematic, 0, &bench.nets).map(Arc::new),
        scene: Arc::new(Scene::build(&bench.board)),
        board: bench.board,
        drawing,
    }
}

impl Workspace {
    /// Opens the window, if the proposal has new parts.
    pub(super) fn new_parts_button(&self, cx: &mut Context<Self>) -> Option<Div> {
        let count = pairs(self.proposals.made()?).len();
        let name = match count {
            1 => "Look at the new part".to_owned(),
            count => format!("Look at {count} new parts"),
        };
        let open = button("newparts", name, &self.theme)
            .debug_selector(|| "new parts".into())
            .on_click(cx.listener(|this, _, window, cx| this.open_new_parts(window, cx)));
        Some(div().flex().child(open))
    }

    /// Names the new parts whose figures are from no page that was read, as from memory they are often wrong.
    pub(super) fn unchecked_parts(&self) -> Option<Div> {
        let is_unread = |part: &&MadePart| !self.names_a_page(&part.source);
        let pairs = pairs(self.proposals.made()?).into_iter();
        let unread = pairs.filter(|pair| pair.iter().flatten().any(is_unread));
        let names: Vec<&str> = unread
            .filter_map(|pair| pair.into_iter().flatten().next().map(|part| &*part.name))
            .collect();
        let words = format!("Not from a datasheet: {}. Check before you accept.", names.join(", "));
        (!names.is_empty()).then(|| div().text_color(self.theme.warn).child(words))
    }

    /// Names the parts whose values may be from memory.
    pub(super) fn unread_parts(&self) -> Option<Div> {
        let unread = &self.proposals.open.as_ref()?.unread;
        let words = format!(
            "Datasheet not read: {}. Check the values round them.",
            unread.join(", ")
        );
        (!unread.is_empty()).then(|| div().text_color(self.theme.warn).child(words))
    }

    pub(crate) fn open_new_parts(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.proposals.looked_at.stage.is_none() {
            self.proposals.looked_at.stage = Some(Stage::new(cx));
        }
        self.open_overlay(OverlayContent::NewParts, Rect::default(), window, cx);
        self.look_at_part(self.proposals.looked_at.at, cx);
    }

    fn look_at_part(&mut self, at: usize, cx: &mut Context<Self>) {
        let Some(made) = self.proposals.made() else { return };
        let Some(&[symbol, footprint]) = pairs(made).get(at) else {
            return;
        };
        let (symbol, footprint, libraries) = (symbol.cloned(), footprint.cloned(), self.libraries());
        let documents = self.assistant.documents.clone();
        let done = in_background(move || Ok(drawn(symbol, footprint, &libraries, &documents)), cx);
        self.scrolls.remove("new parts");
        self.proposals.looked_at.at = at;
        self.proposals.looked_at.work = Some(cx.spawn(async move |this, cx| {
            let done: Option<Result<Drawn, String>> = done.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                let Some(Ok(drawn)) = done else {
                    return this.flash("Couldn't draw this part.", cx);
                };
                let library = this.design.library.clone();
                if let Some(stage) = &mut this.proposals.looked_at.stage {
                    stage.show(drawn.sheet.clone(), drawn.scene.clone(), &library, cx);
                }
                let before = this.proposals.looked_at.drawn.replace(drawn);
                // A page takes some megabytes for as long as it is remembered.
                if let Some(drawing) = before.and_then(|drawn| drawn.drawing) {
                    drawing.page_shown.image.remove_asset(cx);
                }
                cx.notify();
            });
        }));
        cx.notify();
    }

    pub(crate) fn new_parts_view(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (wide, high) = room_for_window(window);
        let (wide, high) = (wide.min(WIDE), high.min(HIGH));
        let scroll = self.scroll("new parts");
        let words = div()
            .pl(px(INSET))
            .pr(px(18.))
            .pb(px(16.))
            .children(self.words_on_parts(cx));
        let body = div()
            .flex()
            .flex_1()
            .min_h_0()
            .child(
                scroller("new parts", &scroll, words)
                    .flex_none()
                    .w(px(WORDS.min(wide * 0.4)))
                    .h_full(),
            )
            .child(self.new_part_drawings(cx));
        let whole = self
            .window_frame("new parts window", "New parts", wide, cx)
            .h(px(high))
            .child(body);
        div().child(whole)
    }

    /// The parts to choose from, and what there is to say of the one on show.
    fn words_on_parts(&self, cx: &mut Context<Self>) -> Option<Div> {
        let theme = &self.theme;
        let pairs = pairs(self.proposals.made()?);
        let at = self.proposals.looked_at.at;
        let name = |pair: &Pair| pair.iter().flatten().next().map(|part| part.name.to_string());
        let rows = pairs.iter().enumerate().filter_map(|(row, pair)| {
            let choose = cx.listener(move |this, _, _, cx| this.look_at_part(row, cx));
            Some(quiet(("new part", row), name(pair)?, row == at, theme).on_click(choose))
        });
        let rows: Vec<Stateful<Div>> = rows.collect();
        let note = "They go into the project's library, Project_parts, when you accept.";
        let shown = pairs.get(at)?;
        let kinds = shown.iter().zip(["Symbol", "Footprint"]).enumerate();
        let words = kinds.filter_map(|(n, (part, kind))| {
            let part = (*part)?;
            let line = |words: String| div().mt(px(4.)).text_color(theme.ink2).child(words);
            Some(
                div()
                    .child(heading(kind))
                    .child(div().child(part.name.to_string()))
                    .child(div().mt(px(4.)).child(self.with_pages(n, &part.source, cx)))
                    .when(!self.names_a_page(&part.source), |s| {
                        let words = "Not from a datasheet. Check it before you accept.";
                        s.child(div().mt(px(4.)).text_color(theme.warn).child(words))
                    })
                    .children(part.notes.iter().cloned().map(line)),
            )
        });
        let mut words: Vec<Div> = words.collect();
        words.extend(shown[1].and_then(|part| self.words_on_model(part, cx)));
        // One of a library was made by nobody here, but which it is has to be seen.
        if let [
            Some(MadePart {
                body: MadeBody::Symbol(_, entry),
                ..
            }),
            None,
        ] = shown
        {
            words.push(div().child(heading("Footprint")).child(entry.footprint.to_string()));
        }
        Some(
            div()
                .when(rows.len() > 1, |s| s.child(div().flex().flex_col().children(rows)))
                .children(words)
                .child(div().mt(px(14.)).text_size(px(12.)).text_color(theme.ink3).child(note)),
        )
    }

    fn new_part_drawings(&self, cx: &mut Context<Self>) -> Div {
        let looked_at = &self.proposals.looked_at;
        let drawn = looked_at.drawn.as_ref();
        self.dress_stage(
            StageOf::Proposed,
            drawn.map_or(&Board::default(), |drawn| &drawn.board),
            cx,
        );
        let drawings = div().flex().flex_1().min_w_0().gap(px(6.)).pt(px(8.)).pr(px(INSET));
        let Some(stage) = &looked_at.stage else {
            return drawings;
        };
        let has = |is: fn(&Drawn) -> bool| drawn.is_none_or(is);
        let no_symbol = (!has(|drawn| drawn.sheet.is_some())).then_some("No symbol was made");
        let no_body = (!has(|drawn| drawn.has_body)).then_some("No 3D model for this package");
        let mut figure = |drawing, missing| self.figure(StageOf::Proposed, stage, drawing, missing, cx);
        let drawing = drawn.and_then(|drawn| drawn.drawing.as_ref());
        let symbol = (drawing.is_none() || no_symbol.is_none()).then(|| figure(Drawing::Symbol, no_symbol));
        let (footprint, model) = (figure(Drawing::Footprint, None), figure(Drawing::Model, no_body));
        let part = || div().flex().flex_1().min_w_0().min_h_0().gap(px(6.));
        match drawing.map(|drawing| self.model_drawing(drawing, cx)) {
            None => drawings
                .child(part().children(symbol))
                .child(part().flex_col().child(footprint).child(model)),
            // Most drawings of datasheets are wide, with the views beside each other.
            Some(drawing) => drawings
                .flex_col()
                .child(part().children(symbol).child(drawing))
                .child(part().child(footprint).child(model)),
        }
    }
}

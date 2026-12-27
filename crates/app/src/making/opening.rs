//! Opening a window, making the part anew whenever something changes, and going on to the editor.

use std::sync::Arc;

use ecad_kicad::new_symbol_library;
use ecad_make::{
    footprint::{self, Limits, Package},
    symbol::{self, Part},
};
use ecad_parts::Bench;
use ecad_render::{Scene, SheetScene};
use gpui::{Context, Window};

use super::{Made, Maker, Making, boxes::Asked, package_form::Field};
use crate::{
    background::in_background, layout::Rect, overlays::OverlayContent, parts::Stage, symbol_editor::Opened,
    workspace::Workspace,
};

/// What there is to make.
enum Job {
    Footprint(Box<Package>, Limits),
    Symbol(Part),
}

/// A part with its drawings.
type Drawn = (Made, Option<Arc<SheetScene>>, Arc<Scene>);

impl Job {
    fn done(self) -> Result<Drawn, String> {
        let made = match self {
            Self::Footprint(package, limits) => {
                let made = footprint::make(&package, &limits)?;
                let bench = Bench::new(None, Some(&made.read.footprint));
                Made::Footprint(Box::new(made), bench)
            }
            Self::Symbol(part) => {
                let made = symbol::make(&part)?;
                let bench = Bench::new(Some(&made.symbol), None);
                Made::Symbol(Box::new(made), bench)
            }
        };
        let bench = made.bench();
        let sheet = SheetScene::without_frame(&bench.schematic, 0, &bench.nets).map(Arc::new);
        let board = Arc::new(Scene::build(&bench.board));
        Ok((made, sheet, board))
    }
}

impl Maker {
    pub(super) fn words(&self, asked: Asked) -> &str {
        match asked {
            Asked::Package(_, field) => self.package.words(field),
            Asked::Part(detail) => self.part.words(detail),
        }
    }

    /// The name of a table, what is in it, and what it says while it is empty.
    pub(super) fn table(&self, what: Making) -> (&'static str, String, &'static str) {
        match what {
            Making::Footprint => (
                "Pads",
                self.package.words(Field::Pads).to_owned(),
                "Number, x, y, width, height",
            ),
            Making::Symbol => ("Pins", self.part.pins.clone(), "Number, name, type"),
        }
    }

    /// Whether there is nothing to make yet, which is no mistake.
    pub(super) fn is_empty(&self) -> bool {
        use ecad_make::footprint::Style;
        match self.what {
            Making::Footprint => self.package.style == Style::Drawn && self.package.words(Field::Pads).is_empty(),
            Making::Symbol => self.part.pins.trim().is_empty(),
        }
    }
}

impl Workspace {
    pub(crate) fn open_making(&mut self, what: Making, window: &mut Window, cx: &mut Context<Self>) {
        self.making.what = what;
        if self.making.stage.is_none() {
            self.making.stage = Some(Stage::new(cx));
        }
        self.scrolls.remove("making");
        self.open_overlay(OverlayContent::Making, Rect::default(), window, cx);
        self.make_again(cx);
    }

    /// Makes the part by what is typed now, and puts it on show.
    pub(super) fn make_again(&mut self, cx: &mut Context<Self>) {
        let job = match self.making.what {
            Making::Footprint => {
                let limits = self.limits_of_board();
                self.making
                    .package
                    .package()
                    .map(|package| Job::Footprint(Box::new(package), limits))
            }
            Making::Symbol => self.making.part.part().map(Job::Symbol),
        };
        cx.notify();
        if self.making.is_empty() {
            let making = &mut self.making;
            (making.made, making.wrong, making.work) = (None, None, None);
            return self.show_made(None, Arc::new(Scene::build(&Default::default())), cx);
        }
        let job = match job {
            Ok(job) => job,
            Err(why) => {
                (self.making.wrong, self.making.work) = (Some(why), None);
                return;
            }
        };
        let done = in_background(|| job.done(), cx);
        self.making.work = Some(cx.spawn(async move |this, cx| {
            let done = done.await.unwrap_or_else(|| Err("Couldn't make this part.".into()));
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| this.land_made(done, cx));
        }));
    }

    fn land_made(&mut self, done: Result<Drawn, String>, cx: &mut Context<Self>) {
        self.making.work = None;
        cx.notify();
        match done {
            Ok((made, sheet, board)) => {
                let is_new = self
                    .making
                    .made
                    .as_ref()
                    .is_none_or(|before| before.text() != made.text());
                (self.making.made, self.making.wrong) = (Some(made), None);
                if is_new {
                    self.show_made(sheet, board, cx);
                }
            }
            Err(why) => self.making.wrong = Some(why),
        }
    }

    fn show_made(&mut self, sheet: Option<Arc<SheetScene>>, board: Arc<Scene>, cx: &mut Context<Self>) {
        let library = self.design.library.clone();
        if let Some(stage) = &mut self.making.stage {
            stage.show(sheet, board, &library, cx);
        }
    }

    /// What the board that is open can be made with.
    fn limits_of_board(&self) -> Limits {
        let usual = Limits::default();
        let board = &self.design.board.limits;
        Limits {
            clearance: board.clearance.unwrap_or(usual.clearance),
            hole: board.hole.unwrap_or(usual.hole),
            ring: board.annular_ring.unwrap_or(usual.ring),
        }
    }

    /// Whether the part on show is what is typed, and can go to the editor.
    pub(super) fn can_open_made(&self) -> bool {
        self.making.made.is_some() && self.making.wrong.is_none() && self.making.work.is_none()
    }

    /// Goes on with the part in the footprint or symbol editor.
    pub(crate) fn open_made(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_open_made() {
            return;
        }
        let Some(made) = self.making.made.take() else { return };
        self.close_overlay(window, cx);
        match made {
            Made::Footprint(made, _) => {
                let read = made.read;
                self.start_footprint(None, read.text, read.footprint, window, cx)
            }
            Made::Symbol(made, _) => {
                let mut symbol = made.symbol;
                let name = symbol.id.rsplit(':').next().unwrap_or_default();
                symbol.id = format!("New_library:{name}").into();
                let opened = Opened {
                    file: None,
                    text: new_symbol_library().into(),
                    symbol,
                    old_name: None,
                    base: None,
                    names: vec![],
                };
                self.start_symbol(opened, window, cx);
            }
        }
    }
}

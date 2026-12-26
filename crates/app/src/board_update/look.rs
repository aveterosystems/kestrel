//! Finding what differs between the board and its schematic.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::{Arc, Mutex, PoisonError},
};

use ecad_check::parity::{Change, Difference, Match, compare};
use ecad_kicad::{FootprintFiles, KicadFolders};
use ecad_model::{Board, LibraryFootprints};
use ecad_update::{Proposal, back};
use gpui::{AppContext, Context, Window};

use super::review::Review;
use crate::{design::Design, layout::Rect, overlays::OverlayContent, workspace::Workspace};

const FAULT: &str = "The board could not be compared with its schematic, because of a fault in this program.";

impl Workspace {
    /// Why the board cannot be updated, in words for the user.
    pub(crate) fn why_no_update(&self) -> Option<String> {
        if self.design.schematic.instances.is_empty() {
            return Some("There is no schematic to update the board from.".into());
        }
        let has_board = self.design.has_board || self.design.file.is_some();
        (!has_board).then(|| "There is no board file beside this schematic.".into())
    }

    /// Why the schematic cannot be updated from the board, in words for the user.
    pub(crate) fn why_no_back(&self) -> Option<String> {
        if self.design.schematic.instances.is_empty() {
            return Some("There is no schematic to update.".into());
        }
        (!self.design.has_board).then(|| "There is no board to update the schematic from.".into())
    }

    /// Looks for what differs and lists it as changes to the board. Without anything to list no window opens.
    pub(crate) fn review_update(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review(false, window, cx);
    }

    /// The same, as changes to the schematic.
    pub(crate) fn review_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.review(true, window, cx);
    }

    pub(super) fn review(&mut self, toward_schematic: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.put_back(cx);
        self.board_update.is_offered = false;
        self.board_update.toward_schematic = toward_schematic;
        let design = self.design.clone();
        let files = self.checks.footprint_files();
        let by = self.board_update.matching();
        let state = self.update_state();
        let work = move || match toward_schematic {
            true => look_back(&design),
            false => look(&design, by, &files),
        };
        let found = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)).ok() });
        self.board_update.working = Some(cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |this, window, cx| match found {
                None => this.flash(FAULT, cx),
                // Something was changed while it looked.
                Some(_) if this.update_state() != state => this.review(toward_schematic, window, cx),
                Some((proposals, footprints)) => {
                    this.list_update(Review::new(proposals, footprints, state), window, cx)
                }
            });
        }));
    }

    fn list_update(&mut self, review: Review, window: &mut Window, cx: &mut Context<Self>) {
        let is_open = self.shows_update();
        if review.is_empty() && !is_open {
            self.flash(self.board_update.matches(), cx);
            return;
        }
        self.board_update.review = Some(review);
        if !is_open {
            // Its list shows parts on either side of the board, and may take some away.
            self.stop_building(cx);
            self.open_overlay(OverlayContent::Update, Rect::default(), window, cx);
        }
        cx.notify();
    }

    /// Goes by the design and its board: another one after every change.
    pub(super) fn update_state(&self) -> (u32, u64, u64) {
        (self.edition, self.editing.revision, self.drafting.revision)
    }
}

/// Everything that differs, and the footprints that it takes to put it right.
fn look(design: &Design, by: Match, files: &Mutex<FootprintFiles>) -> (Vec<Proposal>, LibraryFootprints) {
    // Without a board to look at, the design's own is made up from the schematic.
    let empty = design
        .file
        .as_ref()
        .filter(|_| !design.has_board)
        .map(|file| file.board());
    let board = empty.unwrap_or(&design.board);
    let differences = compare(&design.schematic, &design.nets, board, by);
    let footprints = footprints(design, board, &differences, files);
    (Proposal::list(differences, board, &footprints), footprints)
}

/// Everything that differs, as changes to the schematic. Parts go by the symbols they are linked to, so that they
/// keep their footprints under new references.
fn look_back(design: &Design) -> (Vec<Proposal>, LibraryFootprints) {
    let differences = compare(&design.schematic, &design.nets, &design.board, Match::Links);
    let proposals = back::list(differences, &design.schematic, &design.board);
    (proposals, LibraryFootprints::default())
}

fn footprints(
    design: &Design,
    board: &Board,
    differences: &[Difference],
    files: &Mutex<FootprintFiles>,
) -> LibraryFootprints {
    let names = differences.iter().filter_map(|difference| match &difference.change {
        Change::Add => Some(difference.part.as_ref()?.footprint.as_str()),
        Change::Replace(name) => Some(name),
        _ => None,
    });
    let names: Vec<Arc<str>> = names.map(Arc::from).collect();
    let path = design.demands.board_file.as_deref().unwrap_or(Path::new(""));
    // Without KiCad there are still the libraries of the project itself.
    let folders = KicadFolders::installed().unwrap_or_else(|| KicadFolders {
        settings: Path::new("").into(),
        shared: Path::new("").into(),
    });
    // Whatever went wrong while someone else had it, the files in it are sound.
    let mut files = files.lock().unwrap_or_else(PoisonError::into_inner);
    let found = files.find(path, &board.layers, &names, &folders, &|| false);
    found.unwrap_or_default()
}

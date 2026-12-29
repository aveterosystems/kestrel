//! Making the accepted changes, as one step.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_check::parity::Difference;
use ecad_edit::{Command, History, Item, Update};
use ecad_model::{LibraryFootprints, NetClasses, NetId, Rect};
use ecad_update::Kind;
use gpui::{AppContext, Context, Window};

use super::review::Review;
use crate::{
    design::Design,
    drawings::board::CLOSE,
    workspace::{Selection, View, Workspace},
};

const FAULT: &str = "Couldn't prepare the changes (internal error). Nothing was changed.";

impl Workspace {
    /// Closes the window and makes what was accepted.
    pub(crate) fn make_changes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = self
            .board_update
            .review
            .as_ref()
            .filter(|r| r.accepted().next().is_some())
        else {
            return;
        };
        if self.board_update.toward_schematic {
            return self.make_back(window, cx);
        }
        let (accepted, footprints, state) = (review.differences(), review.footprints.clone(), review.state);
        let words = words(review);
        self.close_overlay(window, cx);
        let design = self.design.clone();
        let work = move || work_out(design, &accepted, &footprints);
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)).ok() });
        self.board_update.working = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                None => this.flash(FAULT, cx),
                Some(_) if this.update_state() != state => {
                    this.flash("The board changed in the meantime. Try the update again.", cx);
                }
                Some((begun, update)) => this.take_update(begun, update, words, cx),
            });
        }));
    }

    /// Makes what was accepted on the way back, as one step on the schematic.
    fn make_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(review) = &self.board_update.review else {
            return;
        };
        let (accepted, state, words) = (
            review.accepted().cloned().collect::<Vec<_>>(),
            review.state,
            words(review),
        );
        self.close_overlay(window, cx);
        let schematic = self.design.schematic.clone();
        let work = move || ecad_update::back::plan(&schematic, &accepted);
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)).ok() });
        self.board_update.working = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                None => this.flash(FAULT, cx),
                Some(_) if this.update_state() != state => {
                    this.flash("The schematic changed in the meantime. Try the update again.", cx);
                }
                Some(Err(why)) => this.flash(format!("Nothing changed: {why}"), cx),
                Some(Ok(outcomes)) => {
                    this.draft_as_one(&outcomes, "Update schematic from board", cx);
                    if matches!(this.view, View::Board) {
                        this.set_view(View::Schematic, cx);
                    }
                    this.flash(words, cx);
                }
            });
        }));
    }

    /// `begun` is the design with an empty board, if there was none to look at before.
    fn take_update(&mut self, begun: Option<Design>, update: Update, words: String, cx: &mut Context<Self>) {
        if let Some(begun) = begun {
            let history = History::new(begun.board.clone());
            self.go_to_board(Arc::new(begun), history, cx);
        }
        let (added, removes) = (update.add.len(), !update.remove.is_empty());
        let pin = self.pin_of_selected_net();
        if self.edit(&Command::Update(Arc::new(update)), cx).is_none() {
            return;
        }
        if matches!(self.view, View::Schematic | View::Simulate) {
            self.set_view(View::Board, cx);
        }
        self.split_in_3d = false;
        let count = self.design.board.footprints.len();
        if added > 0 {
            self.show_new_parts(count - added..count, cx);
        } else if removes {
            // All that got another number is selected otherwise.
            self.select(Selection::Nothing, true, cx);
        } else if let Some(net) = pin.and_then(|(part, pad)| self.net_of_pin(part, pad)) {
            // With another name it is another net, and the one that was selected has no copper any more.
            self.select(Selection::Net(net), false, cx);
        }
        self.flash(words, cx);
    }

    /// A part and a pad of it that are on the net selected as such.
    fn pin_of_selected_net(&self) -> Option<(usize, usize)> {
        let Selection::Net(net) = self.selection else {
            return None;
        };
        self.design.net(net).pins.first().copied()
    }

    fn net_of_pin(&self, part: usize, pad: usize) -> Option<NetId> {
        let net = self.design.board.footprints.get(part)?.pads.get(pad)?.net;
        (net != NetId::NONE).then_some(net)
    }

    /// Selects the new parts, to be dragged onto the board, and brings them into view.
    fn show_new_parts(&mut self, parts: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let board = &self.design.board;
        let area = parts.clone().fold(Rect::EMPTY, |area, part| {
            area.union(ecad_edit::body(board, Item::Footprint(part as u32)))
        });
        self.see_board_side(false, cx);
        self.selection = Selection::Parts(parts.collect());
        self.update_board(cx, |board| {
            board.eye.reaches(area);
            board.eye.look_into(area, CLOSE);
        });
    }
}

fn work_out(design: Arc<Design>, accepted: &[Difference], footprints: &LibraryFootprints) -> (Option<Design>, Update) {
    let begun = design.begun();
    let board = &begun.as_ref().unwrap_or(&design).board;
    let mut classes = NetClasses::new(board.net_settings.clone());
    let update = ecad_update::plan(board, accepted, footprints, &mut |net| classes.of(net));
    (begun, update)
}

/// What was done, to tell the user.
fn words(review: &Review) -> String {
    let named = |kind: Kind| -> Vec<&str> {
        let own = review.accepted().filter(|p| p.kind == kind);
        own.map(|p| p.subject.as_str()).collect()
    };
    let parts = |done: &str, names: Vec<&str>| match names[..] {
        [] => None,
        [one] => Some(format!("{done} {one}")),
        [one, two] => Some(format!("{done} {one} and {two}")),
        _ => Some(format!("{done} {} parts", names.len())),
    };
    let lists = [parts("Added", named(Kind::Add)), parts("Removed", named(Kind::Remove))];
    let others = review
        .accepted()
        .filter(|p| !matches!(p.kind, Kind::Add | Kind::Remove))
        .count();
    let others = match others {
        0 => None,
        1 => Some("Made one other change".to_owned()),
        n => Some(format!("Made {n} other changes")),
    };
    let said: Vec<String> = lists.into_iter().flatten().collect();
    let others = others.map(|words| {
        if said.is_empty() {
            words.replace(" other", "")
        } else {
            words
        }
    });
    said.into_iter()
        .chain(others)
        .map(|words| words + ".")
        .collect::<Vec<_>>()
        .join(" ")
}

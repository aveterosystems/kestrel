//! Drawing the changed board at once, and working the rest out again in the background.
//!
//! The scene of a whole board takes longer than a frame to make. So the last one stays, without what has changed,
//! and small scenes of what there is now go over it. When nothing has changed for a moment, a new one takes over.

use std::{
    collections::BTreeSet,
    panic::{AssertUnwindSafe, catch_unwind},
    sync::Arc,
};

use ecad_edit::{Change, Item, Touched};
use ecad_model::{NetId, Point};
use ecad_nets::{net_changes, net_short};
use ecad_render::{Patch, Scene};
use gpui::{AppContext, Context};

use crate::{
    checks::Set,
    design::{Design, facts::Facts, sheet_files::SheetsAgain},
    drawings::board::shown::Moment,
    workspace::{Selection, View, Workspace, drawn},
};

impl Workspace {
    /// Draws the board as it is now, with what is carried in a scene of its own that can move by itself.
    pub(crate) fn patch_board(&mut self, cx: &mut Context<Self>) {
        let editing = &mut self.editing;
        if editing.patching.is_some() {
            editing.patch_again = true;
            return;
        }
        let version = editing.version;
        let scene = self.design.scene.clone();
        let mut changes = editing.since.clone();
        let mut board = editing.history.board().clone();
        let mut moving = vec![];
        if let Some(carried) = &editing.carried {
            let now = carried.now(&board);
            changes.extend(now.changes);
            (board, moving) = (now.board, now.moving);
        }
        let hidden = self.routing.hidden();
        if let Some(hidden) = hidden {
            changes.push(hidden.change.clone());
            board = hidden.board.clone();
        }
        let carries = editing.carried.is_some() || hidden.is_some();
        let design = self.design.clone();
        let made = cx.background_spawn(async move {
            let board = design.fitted(&board);
            let patch = patch(&scene, &board, &changes, &moving);
            Moment {
                scene,
                patch,
                changes: Arc::new(changes),
                carries,
                version,
            }
        });
        editing.patching = Some(cx.spawn(async move |this, cx| {
            let moment = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| this.patched(moment, cx));
        }));
    }

    fn patched(&mut self, moment: Moment, cx: &mut Context<Self>) {
        self.editing.patching = None;
        let again = std::mem::take(&mut self.editing.patch_again);
        let current = moment.version == self.editing.version;
        let same = Arc::ptr_eq(&moment.scene, &self.design.scene);
        // Someone who holds a key down has changed the board again by now, and still wants to see it move.
        if same && (current || !moment.carries && self.editing.carried.is_none()) {
            let by = self.editing.carried.as_ref().map_or(Point::ZERO, |c| c.by);
            let known = moment.changes.len();
            let later = self.editing.since.get(known..).unwrap_or_default().to_vec();
            self.update_board(cx, |b| {
                b.go_to(moment, by);
                later.into_iter().for_each(|c| b.changed(c));
            });
        }
        if again || !current || !same {
            self.patch_board(cx);
        }
        cx.notify();
    }

    /// Works out the scene and the facts for the board as it is now.
    pub(crate) fn catch_up(&mut self, cx: &mut Context<Self>) {
        if self.editing.catching_up.is_some() || self.editing.since.is_empty() || self.editing.carried.is_some() {
            return;
        }
        let revision = self.editing.revision;
        let design = self.design.clone();
        let work = move || {
            let facts = Arc::new(Facts::new(&design.board, &design.schematic, &design.nets));
            (facts, Arc::new(Scene::build(&design.fitted(&design.board))))
        };
        // A fault in this must not take down a board with changes that are not saved.
        let made = cx.background_spawn(async move { catch_unwind(AssertUnwindSafe(work)) });
        self.editing.catching_up = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| {
                this.editing.catching_up = None;
                match made {
                    Ok((facts, scene)) if this.editing.revision == revision && this.editing.carried.is_none() => {
                        this.caught_up(facts, scene, cx);
                    }
                    // The next one is of the board as it is by then.
                    Ok(_) => this.catch_up(cx),
                    Err(_) => this.flash("Couldn't refresh the board. Save it and reopen it.", cx),
                }
            });
        }));
    }

    /// Goes over to a schematic that was read again, for the board as it is now. There is nothing to undo about that.
    pub(crate) fn schematic_changed(&mut self, again: SheetsAgain, cx: &mut Context<Self>) {
        // Parts keep their numbers unless the board's parts are replaced, and two may share a reference.
        let names = self
            .selected_names()
            .filter(|(parts, _)| again.parts.is_some() || parts.is_empty());
        let names = names.map(|(parts, net)| (parts, net.map(|net| self.net_called_now(&again).unwrap_or(net))));
        match again.parts {
            Some(parts) => self.editing.replace_board(parts),
            None => self.editing.add_nets(again.new_nets),
        }
        let known = || (self.design.schematic_file.clone(), self.design.sheet_files.clone());
        let (file, files) = again.files.map_or_else(known, |(file, files)| (Some(file), files));
        self.design = Arc::new(Design {
            board: self.editing.history.board().clone(),
            schematic: again.schematic,
            schematic_file: file,
            sheet_files: files,
            nets: again.nets,
            sheets: again.sheets,
            ..(*self.design).clone()
        });
        self.caught_up(again.facts, again.scene, cx);
        // Parts and nets may have other numbers now.
        if let Some((parts, net)) = names {
            let facts = &self.design.facts;
            let part = |name: &Arc<str>| facts.part_of.get(name).copied();
            let is_it = |n: &&NetId| Some(self.design.net_name(**n)) == net;
            self.selection = match facts.net_list.iter().find(is_it) {
                Some(net) => Selection::Net(*net),
                None => Selection::of(parts.iter().filter_map(part).map(|p| Item::Footprint(p as u32))),
            };
        }
        self.light_selected(None, cx);
        self.show_draft(cx);
        self.light_sheet(None, cx);
        self.rules_changed(cx);
        self.follow_sheet_style(cx);
    }

    /// The new name of the net that is selected, when an edit of the schematic gave it one. On a board its copper has the
    /// old one until the board is updated, so that stays selected there.
    fn net_called_now(&self, again: &SheetsAgain) -> Option<String> {
        let design = &self.design;
        if again.parts.is_none() && !self.sheet_active() {
            return None;
        }
        let Selection::Net(net) = self.selection else {
            return None;
        };
        let name = &*design.board.nets.get(net.0 as usize)?.name;
        let net = design.nets.named(name).filter(|_| again.nets.named(name).is_none())?;
        let changes = net_changes((&design.schematic, &design.nets), (&again.schematic, &again.nets));
        let its = changes.iter().find(|change| change.before.contains(&net));
        match its.map(|change| &change.after[..]) {
            Some([after]) => Some(net_short(again.nets.name(*after))),
            _ => None,
        }
    }

    /// The names of the parts or the net that are selected as such. `None` for anything else.
    fn selected_names(&self) -> Option<(Vec<Arc<str>>, Option<String>)> {
        match &self.selection {
            Selection::Net(net) => Some((vec![], Some(self.design.net_name(*net).to_string()))),
            Selection::Parts(parts) => {
                let name = |p: &usize| Some(self.design.board.footprints.get(*p)?.reference().into());
                Some((parts.iter().filter_map(name).collect(), None))
            }
            _ => None,
        }
    }

    fn caught_up(&mut self, facts: Arc<Facts>, scene: Arc<Scene>, cx: &mut Context<Self>) {
        // There was nothing to look at before the proposal, so the view is not of anything the user chose.
        let begins = self.is_trying() && self.design.scene.outline.is_empty();
        self.design = Arc::new(Design {
            facts,
            scene: scene.clone(),
            ..(*self.design).clone()
        });
        self.editing.since.clear();
        self.editing.caught_up += 1;
        let moment = Moment {
            scene: scene.clone(),
            patch: None,
            changes: Arc::default(),
            carries: false,
            version: self.editing.version,
        };
        self.update_board(cx, |b| {
            if begins {
                b.eye.show(scene.outline);
            } else {
                b.eye.reaches(scene.outline);
            }
            b.go_to(moment, Point::ZERO);
        });
        self.update_board_3d(cx, |s| s.go_to(scene));
        self.supplies_follow();
        self.fill_browser(cx);
        self.light_selected(None, cx);
        self.board_settled(cx);
        self.catch_up_draft(cx);
        cx.notify();
    }

    /// Goes on with what reads the whole board, once that has caught up and its areas are filled.
    pub(crate) fn board_settled(&mut self, cx: &mut Context<Self>) {
        if self.editing.is_behind() || self.will_refill() {
            return;
        }
        if self.view == View::Simulate {
            self.ask_for_loops(cx);
            self.ask_for_network(cx);
            self.ask_for_emissions(cx);
            self.signals_follow_edit(cx);
            self.paint_results(cx);
        }
        self.look_at_ground(cx);
        if std::mem::take(&mut self.refilling.check_after) {
            self.run_checks(Set::Board, cx);
        } else {
            self.check_changes(cx);
        }
    }
}

/// What to draw over a scene after some changes. Some of it moves by itself, and has the numbers of `board`.
fn patch(scene: &Scene, board: &ecad_model::Board, changes: &[Change], moving: &[Item]) -> Option<Arc<Patch>> {
    if changes.is_empty() && moving.is_empty() {
        return None;
    }
    let Touched { before, after } = Touched::by(changes);
    let back = |item: Item| changes.iter().rev().try_fold(item, |i, c| c.reversed().follow(i));
    let was = moving.iter().filter_map(|&i| back(i));
    let all = |items: &mut dyn Iterator<Item = Item>| -> BTreeSet<Item> { items.map(whole).collect() };
    let gone = all(&mut before.into_iter().chain(was));
    let moves = all(&mut moving.iter().copied());
    let fresh = &all(&mut after.into_iter()) - &moves;
    let [gone, fresh, moves] = [gone, fresh, moves].map(|s| s.into_iter().map(drawn).collect::<Vec<_>>());
    Some(Arc::new(Patch::new(scene, board, &gone, &fresh, &moves)))
}

/// A text of a part is drawn with its part.
fn whole(item: Item) -> Item {
    match item {
        Item::Property(f, _) => Item::Footprint(f),
        item => item,
    }
}

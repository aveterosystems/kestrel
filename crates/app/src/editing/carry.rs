//! Things that go with the pointer: dragged from their place, moved by the keyboard, or on their way off the
//! clipboard. The board itself only changes when they land, which is one step.

use std::collections::HashSet;

use ecad_edit::{Command, Item, Outcome, Pivot, grip, movable};
use ecad_model::{Point, mm};
use gpui::{Context, Modifiers, Window};

use crate::{
    drawings::DrawingId,
    editing::{
        carried::Carried,
        places::{is_on_edge, kept, snapped, way},
    },
    keys::{KeySet, Press},
    workspace::{Selection, View, Workspace, drawn, editable},
};

impl Workspace {
    /// Takes up what is under a pointer that was pressed and moved: the selection if it is part of that, and
    /// otherwise the thing alone. False when a box is meant.
    pub(crate) fn pick_up(&mut self, at: Point, modifiers: Modifiers, cx: &mut Context<Self>) -> bool {
        if modifiers.shift || !self.can_edit() {
            return false;
        }
        let Some(thing) = self.board_thing_at(at, cx).map(editable) else {
            return false;
        };
        if self.is_for_router(thing) {
            self.drag_with_router(thing, at, true, cx);
            return true;
        }
        let selected = self.selection.things().contains(&thing);
        if let Item::Zone(n) = thing {
            // An area lies under everything else, so pressing in the middle of it means a box.
            let near = self.board_canvas.read(cx).drawer().near();
            let zone = &self.design.board.zones[n as usize];
            if !selected || !is_on_edge(&zone.outline, at, near) {
                return false;
            }
        }
        if !selected {
            self.pointer.clicked = Some((DrawingId::Board, at));
            self.select(self.with_groups(Selection::of([thing])), false, cx);
        }
        self.carry(self.selection.things(), vec![], "Move", Some(at), true, cx);
        true
    }

    /// Whether something is carried for as long as the button is down.
    pub(crate) fn is_held(&self) -> bool {
        self.editing.carried.as_ref().is_some_and(|c| c.held)
            || self.drafting.carried.as_ref().is_some_and(|c| c.held)
            || self.router_is_held()
    }

    /// Whether something goes with the pointer, on the board or on a sheet.
    pub(crate) fn in_hand(&self) -> bool {
        self.editing.carried.is_some() || self.drafting.carried.is_some()
    }

    /// Moves the selection with the pointer until it is placed.
    pub(super) fn carry_selection(&mut self, cx: &mut Context<Self>) {
        let at = self.pointer_on_board();
        self.carry(self.selection.things(), vec![], "Move", at, false, cx);
    }

    /// Carries what a command has just put on the board, until it is placed.
    pub(crate) fn carry_new(
        &mut self,
        command: &Command,
        name: &'static str,
        about: Option<Point>,
        cx: &mut Context<Self>,
    ) {
        match command.on(self.editing.history.board()) {
            Ok(made) => {
                let items = made.change.added.clone();
                self.carry(items, vec![made], name, about, false, cx);
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    fn carry(
        &mut self,
        items: Vec<Item>,
        outcomes: Vec<Outcome>,
        name: &'static str,
        grab: Option<Point>,
        held: bool,
        cx: &mut Context<Self>,
    ) {
        let board = outcomes.last().map_or(self.editing.history.board(), |o| &o.board);
        let (items, locked) = match movable(board, &items) {
            Ok(found) => found,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        if items.is_empty() {
            return self.say_locked(&locked, false, cx);
        }
        self.pointer.over = None;
        self.editing.pulled = Point::ZERO;
        self.editing.carried = Some(Carried {
            items,
            outcomes,
            name,
            grab,
            at: None,
            by: Point::ZERO,
            along: None,
            held,
            locked,
        });
        self.carried_changed(cx);
    }

    /// Follows the pointer.
    pub(crate) fn carry_to(&mut self, at: Point, modifiers: Modifiers, cx: &mut Context<Self>) {
        if self.editing.carried.is_none() {
            return self.drag_to_place(at, cx);
        }
        // KiCad lets go of the grid for that key, and Altium has none that does.
        let free = self.settings.key_set == KeySet::Kicad && (modifiers.control || modifiers.platform);
        let grid = if free { 1 } else { mm(f64::from(self.board_shows.grid)) };
        let Some(carried) = &mut self.editing.carried else {
            return;
        };
        carried.at = Some((at, modifiers));
        let by = at - *carried.grab.get_or_insert(at);
        carried.along = modifiers.alt.then(|| carried.along.or(way(by))).flatten();
        let place = grip(carried.board(self.editing.history.board()), carried.items[0]);
        let along = carried.along;
        let by = kept(along, snapped(place + kept(along, by), grid) - place);
        if by == carried.by {
            return;
        }
        carried.by = by;
        let has_texts = carried.items.iter().any(|i| matches!(i, Item::Property(..)));
        self.editing.pulled = by;
        self.update_board(cx, |b| b.carry(by));
        if has_texts {
            self.patch_board(cx);
        }
        self.connect_changed(cx);
        cx.notify();
    }

    /// A key while something is carried. True when it was one that means something then.
    pub(crate) fn carry_key(&mut self, chord: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.editing.carried.is_none() {
            return false;
        }
        let bound = match self.keys.press(None, chord, |c| self.applies_here(c)) {
            Press::Run(id) => id,
            _ => "",
        };
        match (chord, bound) {
            ("Escape", _) => self.put_back(cx),
            ("Enter", _) => {
                self.land(cx);
                self.end_drag(false, window, cx);
            }
            ("Space", _) | (_, "rotate") => self.turn_carried(Some(90.), cx),
            ("Shift+Space", _) | (_, "rotateback") => self.turn_carried(Some(-90.), cx),
            (_, "side") => self.turn_carried(None, cx),
            // In KiCad that key locks.
            ("L", _) if self.settings.key_set != KeySet::Kicad => self.turn_carried(None, cx),
            _ => return false,
        }
        true
    }

    /// Turns what is carried about the pointer, or to the other side of the board without an angle.
    fn turn_carried(&mut self, angle: Option<f64>, cx: &mut Context<Self>) {
        let below = self.board_shows.flipped;
        let base = self.editing.history.board();
        let Some(carried) = &self.editing.carried else { return };
        let board = carried.board(base);
        // The place that was taken hold of stays under the pointer.
        let about = Pivot::Point(carried.grab.unwrap_or(grip(board, carried.items[0])));
        let items = carried.items.clone();
        let command = match angle {
            Some(angle) => Command::Rotate {
                items,
                angle: if below { -angle } else { angle },
                about,
            },
            None => Command::TurnOver { items, about },
        };
        match command.on(board) {
            Ok(turned) => {
                if let Some(carried) = &mut self.editing.carried {
                    carried.outcomes.push(turned);
                    if let Some((at, modifiers)) = carried.at {
                        self.carry_to(at, modifiers, cx);
                    }
                }
                self.carried_changed(cx);
            }
            Err(why) => self.flash(why.to_string(), cx),
        }
    }

    /// Leaves what is carried where it is now, as one step.
    pub(crate) fn land(&mut self, cx: &mut Context<Self>) {
        if self.drafting.carried.is_some() {
            return self.land_on_sheet(cx);
        }
        let Some(mut carried) = self.editing.carried.take() else {
            return self.land_drag(cx);
        };
        let moved = carried.shift().on(carried.board(self.editing.history.board()));
        match moved {
            Ok(moved) => carried.outcomes.push(moved),
            Err(why) => {
                self.flash(why.to_string(), cx);
                return self.nothing_carried(cx);
            }
        }
        let change = self.editing.history.apply_as_one(&carried.outcomes, carried.name);
        self.say_locked(&carried.locked, true, cx);
        if change.is_empty() {
            self.nothing_carried(cx);
        } else {
            self.changed(&change, cx);
        }
    }

    /// Puts what is carried back where it came from, and ends a track that is on its way.
    pub(crate) fn put_back(&mut self, cx: &mut Context<Self>) {
        self.put_back_on_sheet(cx);
        self.stop_routing(cx);
        if let Some(carried) = self.editing.carried.take() {
            // The button may still be down, and drags nothing any more.
            self.drag = self.drag.take().filter(|_| !carried.held);
            self.nothing_carried(cx);
        }
    }

    /// Draws the board as it was, and works out what had to wait while something was carried.
    fn nothing_carried(&mut self, cx: &mut Context<Self>) {
        self.editing.pulled = Point::ZERO;
        self.carried_changed(cx);
        self.catch_up(cx);
        self.refill_next(cx);
    }

    /// Draws what is carried anew.
    fn carried_changed(&mut self, cx: &mut Context<Self>) {
        self.editing.version += 1;
        self.patch_board(cx);
        self.connect_changed(cx);
        cx.notify();
    }

    /// Where the pointer is on the flat board, if it is over it.
    pub(crate) fn pointer_on_board(&self) -> Option<Point> {
        self.pointer.spot.filter(|s| s.0 == DrawingId::Board).map(|s| s.1)
    }

    /// What the drawing outlines: what is carried, or else what is selected or looked at in a list.
    pub(crate) fn outlined(&self) -> Vec<ecad_render::Item> {
        if self.editing.carried.is_none()
            && let Some(outlines) = self.outlines_to_place()
        {
            return outlines;
        }
        let selected = self.selection.things();
        let things = match &self.editing.carried {
            Some(c) if c.is_new() => c.items.clone(),
            // Those that are locked stay behind, and so would their outlines have to.
            Some(c) => {
                let selected: HashSet<Item> = selected.into_iter().collect();
                c.items.iter().copied().filter(|i| selected.contains(i)).collect()
            }
            // What is dragged is not on the drawing, so the rest has other numbers there.
            None => {
                let selected = self.selected_items();
                return selected.iter().filter_map(|&item| self.unless_dragged(item)).collect();
            }
        };
        things.into_iter().map(drawn).collect()
    }

    /// Whether the board is on show and can be changed.
    pub(crate) fn can_edit(&self) -> bool {
        self.design.has_board && matches!(self.view, View::Split | View::Board) && !self.is_trying()
    }
}

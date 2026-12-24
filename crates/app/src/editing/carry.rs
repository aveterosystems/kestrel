//! Things that go with the pointer: dragged from their place, moved by the keyboard, or on their way off the
//! clipboard. The board itself only changes when they land, which is one step.

use ecad_edit::{Axis, Change, Command, Item, Outcome, Pivot, grip, movable};
use ecad_model::{Board, Point, mm};
use gpui::{Context, Modifiers, Window};

use crate::{
    drawings::DrawingId,
    keys::{KeySet, Press},
    workspace::{Selection, View, Workspace, drawn, editable},
};

/// What goes with the pointer.
#[derive(Clone)]
pub(crate) struct Carried {
    /// By the numbers of the board they are on now, which has whatever was pasted.
    items: Vec<Item>,
    /// What has already happened to them, each from the board of the one before.
    outcomes: Vec<Outcome>,
    /// What the step will be called.
    name: &'static str,
    /// Where the pointer took hold of them. `None` until it is over the board.
    grab: Option<Point>,
    /// Where the pointer was last, and the keys held then.
    at: Option<(Point, Modifiers)>,
    /// How far they are from their place.
    pub by: Point,
    /// The way they keep to while Alt is held.
    along: Option<Axis>,
    /// They stay with the pointer only as long as its button is down.
    pub held: bool,
    /// Things that were to come along but are locked.
    locked: Vec<Item>,
}

/// The board with what is carried, as far as it is drawn from the board.
pub(super) struct Now {
    pub board: Board,
    pub changes: Vec<Change>,
    /// These are at their old place, and are drawn as far from it as they are carried.
    pub moving: Vec<Item>,
}

impl Carried {
    pub(super) fn board<'a>(&'a self, base: &'a Board) -> &'a Board {
        self.outcomes.last().map_or(base, |o| &o.board)
    }

    /// Whether they are not on the board of the design yet.
    pub(super) fn is_new(&self) -> bool {
        self.outcomes.first().is_some_and(|o| !o.change.added.is_empty())
    }

    /// A text of a part cannot be drawn apart from its part, so it is moved on the board for every step.
    pub(super) fn now(&self, base: &Board) -> Now {
        let is_text = |i: &Item| matches!(i, Item::Property(..));
        let (texts, moving): (Vec<Item>, Vec<Item>) = self.items.iter().partition(|i| is_text(i));
        let mut now = Now {
            board: self.board(base).clone(),
            changes: self.outcomes.iter().map(|o| o.change.clone()).collect(),
            moving,
        };
        if !texts.is_empty()
            && let Ok(moved) = (Command::Move {
                items: texts,
                by: self.by,
            })
            .on(&now.board)
        {
            now.board = moved.board;
            now.changes.push(moved.change);
        }
        now
    }

    /// The whole board as it would be if they landed here, for what is worked out from it.
    pub(crate) fn landed(&self, base: &Board) -> Board {
        let board = self.board(base);
        self.shift().on(board).map_or_else(|_| board.clone(), |o| o.board)
    }

    fn shift(&self) -> Command {
        Command::Move {
            items: self.items.clone(),
            by: self.by,
        }
    }

    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }
}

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
            self.select(Selection::of([thing]), false, cx);
        }
        self.carry(self.selection.things(), vec![], "Move", Some(at), true, cx);
        true
    }

    /// Whether something is carried for as long as the button is down.
    pub(crate) fn is_held(&self) -> bool {
        self.editing.carried.as_ref().is_some_and(|c| c.held)
    }

    /// Moves the selection with the pointer until it is placed.
    pub(super) fn carry_selection(&mut self, cx: &mut Context<Self>) {
        let at = self.pointer_on_board();
        self.carry(self.selection.things(), vec![], "Move", at, false, cx);
    }

    /// Carries what a command has just put on the board, until it is placed.
    pub(super) fn carry_new(&mut self, command: &Command, about: Option<Point>, cx: &mut Context<Self>) {
        match command.on(self.editing.history.board()) {
            Ok(made) => {
                let items = made.change.added.clone();
                self.carry(items, vec![made], command.name(), about, false, cx);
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
            ("Escape", _) => {
                self.end_drag(false, window, cx);
                self.put_back(cx);
            }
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
        let Some(mut carried) = self.editing.carried.take() else {
            return;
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

    /// Puts what is carried back where it came from.
    pub(crate) fn put_back(&mut self, cx: &mut Context<Self>) {
        if self.editing.carried.take().is_some() {
            self.nothing_carried(cx);
        }
    }

    /// Draws the board as it was, and works out what had to wait while something was carried.
    fn nothing_carried(&mut self, cx: &mut Context<Self>) {
        self.editing.pulled = Point::ZERO;
        self.carried_changed(cx);
        self.catch_up(cx);
    }

    /// Draws what is carried anew.
    fn carried_changed(&mut self, cx: &mut Context<Self>) {
        self.editing.version += 1;
        self.patch_board(cx);
        self.connect_changed(cx);
        cx.notify();
    }

    /// Where the pointer is on the flat board, if it is over it.
    pub(super) fn pointer_on_board(&self) -> Option<Point> {
        self.pointer.spot.filter(|s| s.0 == DrawingId::Board).map(|s| s.1)
    }

    /// What the drawing outlines: what is carried, or what is selected.
    pub(crate) fn outlined(&self) -> Vec<ecad_render::Item> {
        let selected = self.selection.things();
        let things = match &self.editing.carried {
            Some(c) if c.is_new() => c.items.clone(),
            // Those that are locked stay behind, and so would their outlines have to.
            Some(c) => c.items.iter().copied().filter(|i| selected.contains(i)).collect(),
            None => selected,
        };
        things.into_iter().map(drawn).collect()
    }

    /// Whether the board is on show and can be changed.
    pub(super) fn can_edit(&self) -> bool {
        self.design.has_board && matches!(self.view, View::Split | View::Board)
    }
}

/// The way something has gone the furthest.
fn way(by: Point) -> Option<Axis> {
    (by != Point::ZERO).then(|| if by.x.abs() >= by.y.abs() { Axis::X } else { Axis::Y })
}

/// The part of a move that goes one way.
fn kept(along: Option<Axis>, by: Point) -> Point {
    match along {
        Some(Axis::X) => Point::new(by.x, 0),
        Some(Axis::Y) => Point::new(0, by.y),
        None => by,
    }
}

/// The nearest point of the grid, which starts at the corner of the page.
pub(super) fn snapped(p: Point, grid: i64) -> Point {
    let near = |v: i64| (v + grid / 2).div_euclid(grid.max(1)) * grid;
    Point::new(near(p.x), near(p.y))
}

/// Whether a place is within reach of the outline of an area.
fn is_on_edge(outline: &[Vec<Point>], at: Point, near: f64) -> bool {
    outline.iter().any(|ring| {
        let ends = ring.iter().zip(ring.iter().cycle().skip(1));
        ends.into_iter().any(|(&a, &b)| {
            let (along, to) = (b - a, at - a);
            let long = (along.x as f64).powi(2) + (along.y as f64).powi(2);
            let share = (to.x as f64 * along.x as f64 + to.y as f64 * along.y as f64) / long.max(1.);
            let share = share.clamp(0., 1.);
            let off = [
                to.x as f64 - along.x as f64 * share,
                to.y as f64 - along.y as f64 * share,
            ];
            off[0].hypot(off[1]) <= near
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_go_to_the_nearest_point_of_the_grid() {
        let at = |x, y| snapped(Point::new(x, y), 100);
        assert_eq!(at(149, 151), Point::new(100, 200));
        assert_eq!(at(-149, -151), Point::new(-100, -200));
        assert_eq!(at(0, -30), Point::ZERO);
    }

    #[test]
    fn an_area_is_held_by_its_edge() {
        let ring = [(0, 0), (1000, 0), (1000, 1000), (0, 1000)].map(|(x, y)| Point::new(x, y));
        let on = |x, y| is_on_edge(&[ring.to_vec()], Point::new(x, y), 20.);
        assert!(on(500, 15) && on(-10, 500) && on(5, 990));
        assert!(!on(500, 500) && !on(500, -30) && !on(1100, 0));
    }
}

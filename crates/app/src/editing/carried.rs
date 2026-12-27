//! What goes with the pointer, and the board with that on it.

use std::collections::HashSet;

use ecad_edit::{Axis, Change, Command, Item, Outcome, Pivot};
use ecad_model::{Board, Point};
use ecad_route::Brought;
use gpui::Modifiers;

use crate::routing::follow::taken_away;

/// What goes with the pointer.
#[derive(Clone)]
pub(crate) struct Carried {
    /// By the numbers of the board they are on now, which has whatever was pasted.
    pub(super) items: Vec<Item>,
    /// How many of them were taken hold of. The rest are tracks and vias that go along with parts.
    pub(super) taken: usize,
    /// What has already happened to them, each from the board of the one before.
    pub(super) outcomes: Vec<Outcome>,
    pub(super) turns: Vec<Turn>,
    /// Whether parts take their tracks along.
    pub follows: bool,
    /// The tracks that are laid again to where the parts are.
    pub brought: Brought,
    /// The board without those that they replace.
    pub(super) hidden: Option<Change>,
    /// What the step will be called.
    pub(super) name: &'static str,
    /// Where the pointer took hold of them. `None` until it is over the board.
    pub(super) grab: Option<Point>,
    /// Where the pointer was last, and the keys held then.
    pub(super) at: Option<(Point, Modifiers)>,
    /// How far they are from their place.
    pub by: Point,
    /// The way they keep to while Alt is held.
    pub(super) along: Option<Axis>,
    /// They stay with the pointer only as long as its button is down.
    pub held: bool,
    /// Things that were to come along but are locked.
    pub(super) locked: Vec<Item>,
}

/// A turn of what is carried about a place, or to the other side of the board without an angle.
#[derive(Clone, Copy)]
pub(super) struct Turn {
    pub angle: Option<f64>,
    pub about: Point,
}

impl Turn {
    pub(super) fn command(self, items: Vec<Item>) -> Command {
        let about = Pivot::Point(self.about);
        match self.angle {
            Some(angle) => Command::Rotate { items, angle, about },
            None => Command::TurnOver { items, about },
        }
    }
}

/// The board with what is carried, as far as it is drawn from the board.
pub(super) struct Now {
    pub board: Board,
    pub changes: Vec<Change>,
    /// These are at their old place, and are drawn as far from it as they are carried.
    pub moving: Vec<Item>,
}

impl Carried {
    pub(crate) fn board<'a>(&'a self, base: &'a Board) -> &'a Board {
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
        if !self.brought.replaced.is_empty()
            && let Ok(left) = taken_away(&self.brought.replaced).on(&now.board)
        {
            now.moving = now.moving.iter().filter_map(|&item| left.change.follow(item)).collect();
            now.board = left.board;
            now.changes.push(left.change);
        }
        now
    }

    /// The whole board as it would be if they landed here, for what is worked out from it, and what they are there.
    pub(crate) fn landed(&self, base: &Board) -> (Board, HashSet<Item>) {
        let mut landed = self.landing(base).unwrap_or_default();
        let last = landed.pop();
        let is_there = |item: &Item| match &last {
            Some(last) => last.change.follow(*item),
            None => Some(*item),
        };
        let items = self.items.iter().filter_map(is_there).collect();
        (last.map_or_else(|| self.board(base).clone(), |last| last.board), items)
    }

    /// The steps that leave them where they are now, with their tracks.
    pub(super) fn landing(&self, base: &Board) -> Result<Vec<Outcome>, ecad_edit::Error> {
        let mut steps = vec![self.shift().on(self.board(base))?];
        if let Some(command) = self.brought.command() {
            steps.push(command.on(&steps[0].board)?);
        }
        Ok(steps)
    }

    /// Whether there are parts among them that are to take their tracks along.
    pub(crate) fn wants_tracks(&self) -> bool {
        // Parts that have been gathered have not moved as one.
        let is_as_it_was = self.outcomes.len() == self.turns.len();
        self.follows && is_as_it_was && self.own().iter().any(|item| matches!(item, Item::Footprint(_)))
    }

    /// Those that were taken hold of.
    pub(crate) fn own(&self) -> &[Item] {
        &self.items[..self.taken]
    }

    /// Other tracks and vias go along, as if they had from the start.
    pub(crate) fn take_along(&mut self, base: &Board, whole: Vec<Item>) {
        if whole.is_empty() && self.taken == self.items.len() {
            return;
        }
        let mut items = self.own().to_vec();
        items.extend(whole);
        let mut outcomes: Vec<Outcome> = Vec::new();
        for turn in &self.turns {
            let board = outcomes.last().map_or(base, |outcome| &outcome.board);
            // What has turned once turns again.
            let Ok(turned) = turn.command(items.clone()).on(board) else {
                return;
            };
            outcomes.push(turned);
        }
        (self.items, self.outcomes) = (items, outcomes);
    }

    /// What one of them is on the drawing, which is without the tracks that are laid again.
    pub(super) fn drawn(&self, item: Item) -> Option<Item> {
        self.hidden.as_ref().map_or(Some(item), |change| change.follow(item))
    }

    pub(super) fn shift(&self) -> Command {
        Command::Move {
            items: self.items.clone(),
            by: self.by,
        }
    }
}

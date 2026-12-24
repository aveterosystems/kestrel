//! What goes with the pointer, and the board with that on it.

use ecad_edit::{Axis, Change, Command, Item, Outcome};
use ecad_model::{Board, Point};
use gpui::Modifiers;

/// What goes with the pointer.
#[derive(Clone)]
pub(crate) struct Carried {
    /// By the numbers of the board they are on now, which has whatever was pasted.
    pub(super) items: Vec<Item>,
    /// What has already happened to them, each from the board of the one before.
    pub(super) outcomes: Vec<Outcome>,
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

    pub(super) fn shift(&self) -> Command {
        Command::Move {
            items: self.items.clone(),
            by: self.by,
        }
    }

    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }
}

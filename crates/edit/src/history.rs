//! The board, and the way back and forward through its steps.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use crate::change::Change;
use crate::command::{Command, Error, Outcome, add_net};
use crate::copper::{self, Copper};
use crate::label::{REFILL, label};
use crate::step::{State, Step};

/// A board with its undo and redo steps. A step holds only the items it touched.
#[derive(Clone, Debug, Default)]
pub struct History {
    board: Board,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// The state before every step.
    first: State,
    /// The board that the areas were last filled for. They have that copper still, but for what was undone since.
    filled_for: Board,
    /// How many states there have ever been, without the first.
    states: u64,
    /// How many files the board has been read from again, see [`History::file`].
    files: usize,
    /// Nets that the board has in every state.
    known: Vec<(Arc<str>, NetClass)>,
}

impl History {
    pub fn new(board: Board) -> Self {
        Self {
            first: State {
                number: 0,
                copper: Some(Copper::of(&board)),
                file: 0,
            },
            filled_for: board.clone(),
            board,
            ..Default::default()
        }
    }

    /// The board as it is now. A clone of it is a snapshot that costs nothing.
    pub fn board(&self) -> &Board {
        &self.board
    }

    /// Carries out a command as one step. When it changes nothing there is no step, and when it fails the
    /// board stays as it was.
    pub fn apply(&mut self, command: &Command) -> Result<Outcome, Error> {
        let outcome = command.on(&self.board)?;
        self.keep(&outcome, command.name());
        Ok(outcome)
    }

    /// Carries out a command as part of the last step, if that was the same with the same things. Otherwise it is a
    /// step of its own. So a thing that is moved by many short steps goes back in one.
    pub fn apply_more(&mut self, command: &Command) -> Result<Outcome, Error> {
        let outcome = command.on(&self.board)?;
        match self.done.last_mut() {
            Some(step) if step.goes_on(&outcome.change, command.name()) => {
                self.states += 1;
                let copper = outcome.change.keeps_copper().then(|| step.state.copper.clone());
                step.state = State {
                    number: self.states,
                    copper: copper.flatten(),
                    ..step.state
                };
                step.change.after = outcome.change.after;
                self.undone.clear();
                self.board = outcome.board.clone();
            }
            _ => self.keep(&outcome, command.name()),
        }
        Ok(outcome)
    }

    /// Keeps what several commands led to as one step, which is what a drag that also turned things is.
    /// `outcomes` are theirs, each worked out from the board of the one before and the first from this one.
    pub fn apply_as_one(&mut self, outcomes: &[Outcome], name: &'static str) -> Change {
        self.apply_with(outcomes, &[], name)
    }

    /// The same with outcomes that only follow from the others, such as new teardrops. The step isn't called after
    /// what those touched.
    pub fn apply_with(&mut self, outcomes: &[Outcome], following: &[Outcome], name: &'static str) -> Change {
        let Some(main) = Outcome::joined(&self.board, outcomes) else {
            return Change::default();
        };
        let label = label(name, &main.change, &self.board, &main.board);
        let all = [outcomes, following].concat();
        let whole = Outcome::joined(&self.board, &all).unwrap_or(main);
        self.keep_as(&whole, name, label);
        whole.change
    }

    /// Adds nets that are only on the schematic so far, with their classes, but for those the board has. That is no
    /// step, as nothing is on them yet, and they stay whichever way the steps go.
    pub fn add_nets(&mut self, nets: Vec<(Arc<str>, NetClass)>) {
        self.known.extend(nets);
        self.add_known();
    }

    fn add_known(&mut self) {
        if self.known.is_empty() {
            return;
        }
        let mut names: HashSet<Arc<str>> = self.board.nets.iter().map(|net| net.name.clone()).collect();
        for (name, class) in &self.known {
            if names.insert(name.clone()) {
                add_net(&mut self.board, name, class);
            }
        }
    }

    /// Gives the nets that are only on the schematic so far the classes they have after a change.
    fn known_follow(&mut self, change: &Change) {
        if change.reclassed && !self.known.is_empty() {
            let mut classes = NetClasses::new(self.board.net_settings.clone());
            for (name, class) in &mut self.known {
                *class = classes.of(name);
            }
        }
    }

    fn keep(&mut self, outcome: &Outcome, name: &'static str) {
        let label = label(name, &outcome.change, &self.board, &outcome.board);
        self.keep_as(outcome, name, label);
    }

    fn keep_as(&mut self, outcome: &Outcome, name: &'static str, label: String) {
        if outcome.change.is_empty() {
            return;
        }
        self.states += 1;
        let mut step = Step::new(&self.board, &outcome.change, (name, label), self.states);
        step.state.file = self.state().file;
        // The change alone doesn't tell the project's rules from what KiCad has no place for.
        let has_same_rules = self.board.custom_rules == outcome.board.custom_rules;
        if outcome.change.keeps_copper() && has_same_rules {
            step.state.copper.clone_from(&self.state().copper);
        }
        self.done.push(step);
        self.undone.clear();
        self.board = outcome.board.clone();
        self.known_follow(&outcome.change);
        if self.is_filled() {
            self.filled_for = self.board.clone();
        }
    }

    /// Takes over the board as it was read again from a file with other copper layers, as one step. `is_filled` says
    /// whether its areas have the copper they should.
    pub fn replace(&mut self, board: Board, is_filled: bool, name: &'static str) -> Change {
        let copper = is_filled.then(|| Copper::of(&board));
        let change = Change {
            restacked: true,
            relayered: true,
            ..Change::default()
        };
        self.states += 1;
        self.files += 1;
        let mut step = Step::new(&self.board, &change, (name, name.to_owned()), self.states);
        step.whole = Some(Box::new(std::mem::replace(&mut self.board, board)));
        (step.state.copper, step.state.file) = (copper, self.files);
        self.done.push(step);
        self.undone.clear();
        self.add_known();
        self.arrived(change)
    }

    /// Which file the `src` numbers of the board belong to: 0 for the one it was opened from, and one more for each
    /// time it was [replaced](Self::replace).
    pub fn file(&self) -> usize {
        self.state().file
    }

    /// The same for the board after so many steps, or after the last if there are fewer.
    pub fn file_at(&self, depth: usize) -> usize {
        let steps = || self.done.iter().chain(self.undone.iter().rev());
        let after = depth.checked_sub(1).and_then(|n| steps().nth(n).or(steps().last()));
        after.map_or(self.first.file, |step| step.state.file)
    }

    /// Goes by the state of the board: another one after every step, and the same one again when that step is
    /// undone. So it says whether there is anything to save.
    pub fn version(&self) -> u64 {
        self.state().number
    }

    /// Takes the last step back. `None` when there is none.
    pub fn undo(&mut self) -> Option<Change> {
        let mut step = self.done.pop()?;
        let change = step.reverse(&mut self.board);
        self.known_follow(&change);
        self.add_known();
        self.undone.push(step);
        Some(self.arrived(change))
    }

    /// Does the last step that was taken back again. `None` when there is none.
    pub fn redo(&mut self) -> Option<Change> {
        let mut step = self.undone.pop()?;
        let change = step.reverse(&mut self.board);
        self.known_follow(&change);
        self.add_known();
        self.done.push(step);
        Some(self.arrived(change))
    }

    fn state(&self) -> &State {
        self.done.last().map_or(&self.first, |step| &step.state)
    }

    /// Brings back the copper of the state that an undo or redo has led to, if it was ever filled.
    fn arrived(&mut self, mut change: Change) -> Change {
        let Some(copper) = self.state().copper.clone() else {
            if change.relayered {
                self.filled_for = copper::without(&self.board);
            }
            return change;
        };
        let before = self.board.clone();
        copper.put_into(&mut self.board);
        self.filled_for = self.board.clone();
        if change.relayered {
            return change;
        }
        change.refilled = copper::refilled(&before, &self.board);
        change
            .refilled
            .retain(|item| !change.changed.contains(item) && !change.added.contains(item));
        change
    }

    /// Whether the areas have been filled since anything else has changed. What was opened counts as filled.
    pub fn is_filled(&self) -> bool {
        self.state().copper.is_some()
    }

    /// Takes the copper of the areas for old, as nobody knows whether it was filled for the board as it is. It stays
    /// until there is other copper. Only for a board without steps.
    pub fn forget_copper(&mut self) {
        self.first.copper = None;
        self.filled_for = copper::without(&self.board);
    }

    /// The board that the areas were last filled for, with that copper.
    pub fn filled_for(&self) -> &Board {
        &self.filled_for
    }

    /// Takes over the board as it is now with its areas filled again. This is no step: from now on that copper comes
    /// and goes with the last one.
    pub fn follow(&mut self, filled: Board) -> Change {
        let change = copper::change(&filled, copper::refilled(&self.board, &filled));
        if !change.is_empty() {
            self.states += 1;
        }
        let state = State {
            number: if change.is_empty() { self.version() } else { self.states },
            copper: Some(Copper::of(&filled)),
            file: self.file(),
        };
        match self.done.last_mut() {
            Some(step) => step.state = state,
            None => self.first = state,
        }
        self.filled_for = filled.clone();
        self.board = filled;
        // They may have come while the areas were being filled.
        self.add_known();
        change
    }

    /// Takes over the board as it is now with some or all areas filled again, as a step of its own because the user
    /// asked for it. `is_whole` says that no area is left with copper from before the last change.
    pub fn refill(&mut self, filled: Board, is_whole: bool) -> Change {
        let refilled = copper::refilled(&self.board, &filled);
        let outcome = Outcome {
            change: Change::between(&self.board, &filled, refilled, vec![], vec![]),
            board: filled.clone(),
            locked: vec![],
        };
        self.keep(&outcome, REFILL);
        self.add_known();
        if is_whole {
            self.follow(filled);
        }
        outcome.change
    }

    /// What an undo would take back, such as "Move".
    pub fn to_undo(&self) -> Option<&'static str> {
        self.done.last().map(|s| s.name)
    }

    pub fn to_redo(&self) -> Option<&'static str> {
        self.undone.last().map(|s| s.name)
    }

    /// What every step did, such as "Move R1", from the first to the last. Those that were taken back come after the
    /// others.
    pub fn labels(&self) -> impl Iterator<Item = &str> {
        self.done.iter().chain(self.undone.iter().rev()).map(|s| &*s.label)
    }

    /// How many steps the board is away from how it was at first.
    pub fn depth(&self) -> usize {
        self.done.len()
    }

    /// Goes back or forward until so many steps are done, as far as there are any.
    pub fn go_to(&mut self, depth: usize) -> Vec<Change> {
        let way = |h: &mut Self| match h.depth().cmp(&depth) {
            Ordering::Less => h.redo(),
            Ordering::Equal => None,
            Ordering::Greater => h.undo(),
        };
        std::iter::from_fn(|| way(self)).collect()
    }
}

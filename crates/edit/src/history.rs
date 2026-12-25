//! The board, and the way back and forward through its steps.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use crate::change::Change;
use crate::command::{Command, Error, Outcome, add_net};
use crate::copper::{self, Copper};
use crate::item::Item;
use crate::label::{REFILL, label};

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
    /// Nets that the board has in every state.
    known: Vec<(Arc<str>, NetClass)>,
}

/// What there is to know about a state of the board, which is there after a step or before all of them.
#[derive(Clone, Debug, Default)]
struct State {
    /// Tells it from every other state there has ever been.
    number: u64,
    /// `None` until the areas have been filled for it.
    copper: Option<Copper>,
}

impl History {
    pub fn new(board: Board) -> Self {
        Self {
            first: State {
                number: 0,
                copper: Some(Copper::of(&board)),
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
                step.state = State {
                    number: self.states,
                    copper: None,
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
    /// Commands that delete cannot be among others.
    pub fn apply_as_one(&mut self, outcomes: &[Outcome], name: &'static str) -> Change {
        let Some(last) = outcomes.last() else {
            return Change::joined(&self.board, &self.board, &[]);
        };
        let changes: Vec<Change> = outcomes.iter().map(|o| o.change.clone()).collect();
        let whole = Outcome {
            change: Change::joined(&self.board, &last.board, &changes),
            ..last.clone()
        };
        self.keep(&whole, name);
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

    fn keep(&mut self, outcome: &Outcome, name: &'static str) {
        if outcome.change.is_empty() {
            return;
        }
        self.states += 1;
        let label = label(name, &outcome.change, &self.board, &outcome.board);
        let mut step = Step::new(&self.board, &outcome.change, (name, label), self.states);
        // Groups and the layer stack have no say in where copper runs, so areas that were filled still are.
        if outcome.change.touches_nothing() {
            step.state.copper.clone_from(&self.state().copper);
        }
        self.done.push(step);
        self.undone.clear();
        self.board = outcome.board.clone();
        if self.is_filled() {
            self.filled_for = self.board.clone();
        }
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
        self.add_known();
        self.undone.push(step);
        Some(self.arrived(change))
    }

    /// Does the last step that was taken back again. `None` when there is none.
    pub fn redo(&mut self) -> Option<Change> {
        let mut step = self.undone.pop()?;
        let change = step.reverse(&mut self.board);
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
            return change;
        };
        let before = self.board.clone();
        copper.put_into(&mut self.board);
        self.filled_for = self.board.clone();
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

/// What it takes to reverse one change: the items as they are on the other side of it.
#[derive(Clone, Debug)]
struct Step {
    name: &'static str,
    label: String,
    /// The board after it.
    state: State,
    /// The change that led to the board as it is now.
    change: Change,
    tracks: Held<Track>,
    vias: Held<Via>,
    zones: Held<Arc<Zone>>,
    footprints: Held<Arc<Footprint>>,
    shapes: Held<Shape>,
    texts: Held<Text>,
    nets: Arc<Vec<Net>>,
    classes: Arc<Vec<NetClass>>,
    groups: Arc<Vec<Group>>,
    made: Arc<Vec<Source>>,
    locked: Arc<HashSet<u32>>,
    free_texts: Arc<HashSet<u32>>,
    thickness: Nm,
    layers: Arc<Vec<Layer>>,
    stackup: Arc<Vec<StackLayer>>,
}

/// The items of one list that a step touched, with the numbers they go back to.
#[derive(Clone, Debug)]
struct Held<T> {
    changed: Vec<(u32, T)>,
    removed: Vec<(u32, T)>,
}

/// Runs a macro for each kind of item with its list, as the lists all hold another type.
macro_rules! each_list {
    ($run:ident) => {
        $run!(Track, tracks);
        $run!(Via, vias);
        $run!(Zone, zones);
        $run!(Footprint, footprints);
        $run!(Shape, shapes);
        $run!(Text, texts);
    };
}

macro_rules! numbers {
    ($items:expr, $kind:ident) => {
        $items.iter().filter_map(|i| match i {
            Item::$kind(n) => Some(*n),
            _ => None,
        })
    };
}

impl Step {
    fn new(before: &Board, change: &Change, (name, label): (&'static str, String), number: u64) -> Self {
        macro_rules! held {
            ($kind:ident, $list:ident) => {
                Held {
                    changed: numbers!(change.changed, $kind)
                        .map(|n| (n, before.$list[n as usize].clone()))
                        .collect(),
                    removed: numbers!(change.removed, $kind)
                        .map(|n| (n, before.$list[n as usize].clone()))
                        .collect(),
                }
            };
        }
        Self {
            name,
            label,
            state: State { number, copper: None },
            change: change.clone(),
            tracks: held!(Track, tracks),
            vias: held!(Via, vias),
            zones: held!(Zone, zones),
            footprints: held!(Footprint, footprints),
            shapes: held!(Shape, shapes),
            texts: held!(Text, texts),
            nets: before.nets.clone(),
            classes: before.classes.clone(),
            groups: before.groups.clone(),
            made: before.made.clone(),
            locked: before.locked.clone(),
            free_texts: before.free_texts.clone(),
            thickness: before.thickness,
            layers: before.layers.clone(),
            stackup: before.stackup.clone(),
        }
    }

    /// Whether a change is more of the same. What the step holds is then what it takes to reverse both.
    fn goes_on(&self, more: &Change, name: &str) -> bool {
        let same = self.change.changed == more.changed && self.name == name;
        let only_changes = |c: &Change| c.removed.is_empty() && c.added.is_empty() && !c.regrouped && !c.restacked;
        same && only_changes(&self.change) && only_changes(more) && !more.is_empty()
    }

    /// Goes back over the change, and turns the step into the one that goes forward again.
    fn reverse(&mut self, board: &mut Board) -> Change {
        macro_rules! reverse {
            ($kind:ident, $list:ident) => {
                let gone: Vec<u32> = numbers!(self.change.added, $kind).collect();
                self.$list.reverse(&mut board.$list, &gone);
            };
        }
        each_list!(reverse);
        std::mem::swap(&mut self.nets, &mut board.nets);
        std::mem::swap(&mut self.classes, &mut board.classes);
        std::mem::swap(&mut self.groups, &mut board.groups);
        std::mem::swap(&mut self.made, &mut board.made);
        std::mem::swap(&mut self.locked, &mut board.locked);
        std::mem::swap(&mut self.free_texts, &mut board.free_texts);
        std::mem::swap(&mut self.thickness, &mut board.thickness);
        std::mem::swap(&mut self.layers, &mut board.layers);
        std::mem::swap(&mut self.stackup, &mut board.stackup);
        self.change = self.change.reversed();
        self.change.clone()
    }
}

impl<T: Clone> Held<T> {
    /// Puts back what the step changed or removed, and holds what stood there instead. `gone` are the
    /// numbers of what it added.
    fn reverse(&mut self, list: &mut Arc<Vec<T>>, gone: &[u32]) {
        if self.changed.is_empty() && self.removed.is_empty() && gone.is_empty() {
            return;
        }
        let list = Arc::make_mut(list);
        for (n, item) in &mut self.changed {
            std::mem::swap(item, &mut list[*n as usize]);
        }
        let removed = take_out(list, gone);
        put_in(list, std::mem::replace(&mut self.removed, removed));
    }
}

/// Takes items out by their numbers, which must be in order.
fn take_out<T>(list: &mut Vec<T>, numbers: &[u32]) -> Vec<(u32, T)> {
    let Some(&first) = numbers.first() else {
        return Vec::new();
    };
    let (mut taken, mut next) = (Vec::with_capacity(numbers.len()), numbers.iter().peekable());
    let rest = list.split_off(first as usize);
    for (n, item) in (first..).zip(rest) {
        if next.next_if_eq(&&n).is_some() {
            taken.push((n, item));
        } else {
            list.push(item);
        }
    }
    taken
}

/// Puts items in, in order, so that each has its number afterwards.
fn put_in<T>(list: &mut Vec<T>, items: Vec<(u32, T)>) {
    let Some(first) = items.first().map(|(n, _)| *n as usize) else {
        return;
    };
    let mut rest = list.split_off(first).into_iter();
    for (n, item) in items {
        let before = n as usize - list.len();
        list.extend(rest.by_ref().take(before));
        list.push(item);
    }
    list.extend(rest);
}

/// The board without the items with these numbers.
pub(crate) fn without(board: &mut Board, items: &[Item]) {
    macro_rules! remove {
        ($kind:ident, $list:ident) => {
            let numbers: Vec<u32> = numbers!(items, $kind).collect();
            if !numbers.is_empty() {
                take_out(Arc::make_mut(&mut board.$list), &numbers);
            }
        };
    }
    each_list!(remove);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_go_back_where_they_were() {
        for numbers in [&[][..], &[0], &[4], &[0, 1, 2, 3, 4], &[1, 3, 4], &[0, 2]] {
            let whole: Vec<u32> = (10..15).collect();
            let mut list = whole.clone();
            let taken = take_out(&mut list, numbers);
            assert_eq!(list.len(), 5 - numbers.len());
            assert!(taken.iter().all(|(n, v)| *v == n + 10));
            put_in(&mut list, taken);
            assert_eq!(list, whole);
        }
    }
}

//! The board, and the way back and forward through its steps.

use std::cmp::Ordering;
use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use crate::change::Change;
use crate::command::{Command, Error, Outcome, add_net};
use crate::item::Item;
use crate::label::label;

/// A board with its undo and redo steps. A step holds only the items it touched.
#[derive(Clone, Debug, Default)]
pub struct History {
    board: Board,
    done: Vec<Step>,
    undone: Vec<Step>,
    /// Nets that the board has in every state.
    known: Vec<(Arc<str>, NetClass)>,
    /// How many steps there have ever been.
    steps: u64,
}

impl History {
    pub fn new(board: Board) -> Self {
        Self {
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
                self.steps += 1;
                step.number = self.steps;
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
        self.steps += 1;
        let label = label(name, &outcome.change, &self.board, &outcome.board);
        self.done
            .push(Step::new(&self.board, &outcome.change, (name, label), self.steps));
        self.undone.clear();
        self.board = outcome.board.clone();
    }

    /// Goes by the state of the board: another one after every step, and the same one again when that step is
    /// undone. So it says whether there is anything to save.
    pub fn version(&self) -> u64 {
        self.done.last().map_or(0, |s| s.number)
    }

    /// Takes the last step back. `None` when there is none.
    pub fn undo(&mut self) -> Option<Change> {
        let mut step = self.done.pop()?;
        let change = step.reverse(&mut self.board);
        self.add_known();
        self.undone.push(step);
        Some(change)
    }

    /// Does the last step that was taken back again. `None` when there is none.
    pub fn redo(&mut self) -> Option<Change> {
        let mut step = self.undone.pop()?;
        let change = step.reverse(&mut self.board);
        self.add_known();
        self.done.push(step);
        Some(change)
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
    /// Its place among all steps there have ever been, from 1.
    number: u64,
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
            number,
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
        }
    }

    /// Whether a change is more of the same. What the step holds is then what it takes to reverse both.
    fn goes_on(&self, more: &Change, name: &str) -> bool {
        let same = self.change.changed == more.changed && self.name == name;
        let only_changes = |c: &Change| c.removed.is_empty() && c.added.is_empty() && !c.regrouped;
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

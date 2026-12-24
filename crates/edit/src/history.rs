//! The board, and the way back and forward through its steps.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use crate::change::Change;
use crate::command::{Command, Error, Outcome};
use crate::item::Item;

/// A board with its undo and redo steps. A step holds only the items it touched.
#[derive(Clone, Debug, Default)]
pub struct History {
    board: Board,
    done: Vec<Step>,
    undone: Vec<Step>,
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
        if !outcome.change.is_empty() {
            self.done.push(Step::new(&self.board, &outcome.change, command.name()));
            self.undone.clear();
            self.board = outcome.board.clone();
        }
        Ok(outcome)
    }

    /// Takes the last step back. `None` when there is none.
    pub fn undo(&mut self) -> Option<Change> {
        let mut step = self.done.pop()?;
        let change = step.reverse(&mut self.board);
        self.undone.push(step);
        Some(change)
    }

    /// Does the last step that was taken back again. `None` when there is none.
    pub fn redo(&mut self) -> Option<Change> {
        let mut step = self.undone.pop()?;
        let change = step.reverse(&mut self.board);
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
}

/// What it takes to reverse one change: the items as they are on the other side of it.
#[derive(Clone, Debug)]
struct Step {
    name: &'static str,
    /// The change that led to the board as it is now.
    change: Change,
    tracks: Held<Track>,
    vias: Held<Via>,
    zones: Held<Arc<Zone>>,
    footprints: Held<Arc<Footprint>>,
    shapes: Held<Shape>,
    texts: Held<Text>,
    nets: Arc<Vec<Net>>,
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
    fn new(before: &Board, change: &Change, name: &'static str) -> Self {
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
            change: change.clone(),
            tracks: held!(Track, tracks),
            vias: held!(Via, vias),
            zones: held!(Zone, zones),
            footprints: held!(Footprint, footprints),
            shapes: held!(Shape, shapes),
            texts: held!(Text, texts),
            nets: before.nets.clone(),
            made: before.made.clone(),
            locked: before.locked.clone(),
            free_texts: before.free_texts.clone(),
        }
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

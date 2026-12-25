//! What somebody has placed so far while building a board by hand, and what comes next.

use std::collections::BTreeMap;

use ecad_model::{Board, Footprint};
use serde::{Deserialize, Serialize};

#[cfg(test)]
mod tests;

use super::column::filled;
use super::list::{PartsList, letters};

/// The parts that have been placed. Each is held by its reference with the value it had, variables filled in, so this
/// still holds after the board has changed, and a part that got another value has to be placed again.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Placed(BTreeMap<String, String>);

impl Placed {
    pub fn has(&self, board: &Board, part: &Footprint) -> bool {
        let is_same = |value: &String| *value == filled(part.value(), part, board);
        self.0.get(part.reference()).is_some_and(is_same)
    }

    /// Ticks a part off, or takes the tick away.
    pub fn set(&mut self, board: &Board, part: &Footprint, is_placed: bool) {
        if is_placed {
            let value = filled(part.value(), part, board);
            self.0.insert(part.reference().to_owned(), value);
        } else {
            self.0.remove(part.reference());
        }
    }

    /// Whether nothing has been placed yet.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Those of some parts that are still to be placed.
    pub fn left(&self, board: &Board, parts: &[u32]) -> Vec<u32> {
        let is_left = |part: &u32| {
            board
                .footprints
                .get(*part as usize)
                .is_some_and(|part| !self.has(board, part))
        };
        parts.iter().copied().filter(is_left).collect()
    }

    /// How many parts of a list are placed, and how many it has.
    pub fn count(&self, board: &Board, list: &PartsList) -> (usize, usize) {
        let all: usize = list.lines.iter().map(|line| line.parts.len()).sum();
        let left: usize = list.lines.iter().map(|line| self.left(board, &line.parts).len()).sum();
        (all - left, all)
    }

    /// The first line after `at` with parts still to place, going on from the top after the last one. `order` has the
    /// lines as they are gone through.
    pub fn next_line(&self, board: &Board, list: &PartsList, order: &[usize], at: Option<usize>) -> Option<usize> {
        let start = at.and_then(|at| order.iter().position(|line| *line == at));
        let (before, after) = order.split_at(start.map_or(0, |start| start + 1));
        let has_work = |line: &&usize| {
            let line = list.lines.get(**line);
            line.is_some_and(|line| !self.left(board, &line.parts).is_empty())
        };
        after.iter().chain(before).find(has_work).copied()
    }
}

/// The pad that shows which way round a part goes, which is its first. `None` for parts that can be placed either way
/// round, so that their boards are not full of marks.
pub fn first_pad(part: &Footprint) -> Option<usize> {
    let first = part.pads.iter().position(|pad| matches!(&*pad.number, "1" | "A1"))?;
    let either_way = match letters(part.reference()) {
        "R" | "L" | "F" | "FB" => true,
        // KiCad names footprints of capacitors with a plus side this way.
        "C" => !part
            .library
            .rsplit(':')
            .next()
            .is_some_and(|name| name.starts_with("CP")),
        _ => false,
    };
    if !either_way {
        return Some(first);
    }
    let mut numbers: Vec<_> = part
        .pads
        .iter()
        .map(|pad| &pad.number)
        .filter(|n| !n.is_empty())
        .collect();
    numbers.sort_unstable();
    numbers.dedup();
    (numbers.len() > 2).then_some(first)
}

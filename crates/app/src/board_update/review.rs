//! What an update would change, and what of it the user has accepted.

use std::sync::Arc;

use ecad_check::parity::Difference;
use ecad_model::LibraryFootprints;
use ecad_update::{Kind, Proposal};
use gpui::{Context, ScrollStrategy, Window};

use crate::workspace::Workspace;

/// The list of an update.
pub(super) struct Review {
    all: Vec<Proposal>,
    /// For each of them, whether it is to be made.
    accepted: Vec<bool>,
    pub footprints: Arc<LibraryFootprints>,
    pub lines: Vec<Line>,
    /// The one that is looked at, as a place among all.
    pub chosen: Option<usize>,
    /// The design and board that the list is of.
    pub state: (u32, u64, u64),
}

/// One line of the list.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Line {
    /// The name of a kind of change, over all of that kind.
    Kind(Kind),
    /// A change, as a place among all.
    Change(usize),
}

impl Review {
    pub fn new(all: Vec<Proposal>, footprints: LibraryFootprints, state: (u32, u64, u64)) -> Self {
        let mut lines = vec![];
        for (at, proposal) in all.iter().enumerate() {
            if at == 0 || all[at - 1].kind != proposal.kind {
                lines.push(Line::Kind(proposal.kind));
            }
            lines.push(Line::Change(at));
        }
        Self {
            accepted: all.iter().map(Proposal::is_usual).collect(),
            footprints: Arc::new(footprints),
            lines,
            chosen: None,
            state,
            all,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn proposal(&self, at: usize) -> Option<&Proposal> {
        self.all.get(at)
    }

    pub fn is_accepted(&self, at: usize) -> bool {
        self.accepted.get(at).copied().unwrap_or(false)
    }

    pub fn accepted(&self) -> impl Iterator<Item = &Proposal> {
        let both = self.all.iter().zip(&self.accepted);
        both.filter(|(_, accepted)| **accepted).map(|(proposal, _)| proposal)
    }

    pub fn differences(&self) -> Vec<Difference> {
        self.accepted().map(|proposal| proposal.difference.clone()).collect()
    }

    /// How many there are of a kind.
    pub fn count(&self, kind: Kind) -> usize {
        self.all.iter().filter(|p| p.kind == kind).count()
    }

    /// Whether all of a kind that can be made are accepted. `None` when none can.
    pub fn has_all(&self, kind: Kind) -> Option<bool> {
        let mut can = self.of_kind(kind).peekable();
        can.peek()?;
        Some(can.all(|at| self.accepted[at]))
    }

    fn of_kind(&self, kind: Kind) -> impl Iterator<Item = usize> {
        let can = move |p: &Proposal| p.kind == kind && p.obstacle.is_none();
        self.all
            .iter()
            .enumerate()
            .filter(move |(_, p)| can(p))
            .map(|(at, _)| at)
    }

    fn accept(&mut self, at: usize, on: bool) {
        // What stands in the way of a change does not go by accepting it.
        if self.all.get(at).is_some_and(|p| p.obstacle.is_none()) {
            self.accepted[at] = on;
        }
    }

    fn accept_kind(&mut self, kind: Kind, on: bool) {
        for at in self.of_kind(kind).collect::<Vec<_>>() {
            self.accepted[at] = on;
        }
    }
}

impl Workspace {
    pub(super) fn accept_change(&mut self, at: usize, on: bool, cx: &mut Context<Self>) {
        if let Some(review) = &mut self.board_update.review {
            review.accept(at, on);
            cx.notify();
        }
    }

    pub(super) fn accept_kind(&mut self, kind: Kind, on: bool, cx: &mut Context<Self>) {
        if let Some(review) = &mut self.board_update.review {
            review.accept_kind(kind, on);
            cx.notify();
        }
    }

    /// Says how parts are to find their footprints, and looks again.
    pub(super) fn match_parts(&mut self, by_reference: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.board_update.by_reference != by_reference {
            self.board_update.by_reference = by_reference;
            self.review(false, window, cx);
        }
    }

    /// The keys of the window that do not belong to one of its buttons. True when it was one of those.
    pub(crate) fn update_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match key {
            "down" => self.step_change(1, cx),
            "up" => self.step_change(-1, cx),
            // With the keyboard on a button, that is what these press.
            _ if !self.overlay_has_keyboard(window) => return false,
            "space" => {
                let chosen = self.board_update.review.as_ref().and_then(|r| Some((r.chosen?, r)));
                if let Some((at, on)) = chosen.map(|(at, review)| (at, !review.is_accepted(at))) {
                    self.accept_change(at, on, cx);
                }
            }
            "enter" => self.make_changes(window, cx),
            _ => return false,
        }
        true
    }

    /// Goes to the next change in the list, or the one before.
    fn step_change(&mut self, by: isize, cx: &mut Context<Self>) {
        let Some(review) = &self.board_update.review else {
            return;
        };
        let changes = |line: &(usize, &Line)| matches!(line.1, Line::Change(_));
        let lines: Vec<(usize, &Line)> = review.lines.iter().enumerate().filter(changes).collect();
        let now = lines
            .iter()
            .position(|(_, line)| review.chosen.is_some_and(|at| **line == Line::Change(at)));
        let next = match now {
            Some(now) => now.saturating_add_signed(by).min(lines.len().saturating_sub(1)),
            None => 0,
        };
        if let Some(&(line, &Line::Change(at))) = lines.get(next) {
            self.scroll_overlay_to(line, ScrollStrategy::Nearest);
            self.choose_change(at, cx);
        }
    }
}

//! What the circuit needs of its layout, for the designer to see and to correct, and what looks unfinished on it.
//!
//! What is needed and how a correction is taken in is up to `ecad_actions::needs`. This holds the list with what the
//! board makes of each, worked out away from the interface.
//!
//! - `choosing`: looking at one of them, and saying that it isn't needed
//! - `adding`: the popover for adding one by hand, and `sorts`: which boxes it has for each sort
//! - `rooms`: the areas kept for the parts of a circuit, drawn on the board
//! - `section`: those of a part in Properties
//!
//! The table of all of them is in `panels::tables`.

mod adding;
mod choosing;
mod rooms;
mod section;
mod sorts;
#[cfg(test)]
mod tests;

use std::sync::Arc;

use ecad_actions::{
    finish::unfinished,
    needs::{all_of, figure, heading, is_missed, source, wanted},
};
use ecad_check::finish::Unfinished;
use ecad_model::{Board, Nm, Schematic};
use ecad_needs::{Judgement, Key, Measured, Need, Origin, judge, part_with};
use gpui::{Context, Task};

use crate::{background::in_background, checks::standing::capital, settings::Unit, workspace::Workspace};

/// The list of the board that is open.
#[derive(Default)]
pub(crate) struct LayoutNeeds {
    /// `None` until it has been worked out once.
    pub list: Option<Arc<Vec<Listed>>>,
    /// What looks unfinished though no rule forbids it. `None` until it has been worked out once.
    pub unfinished: Option<Arc<Vec<Unfinished>>>,
    /// Goes up with each new list.
    pub made: u32,
    /// The state of the board and the schematic it is of.
    of: Option<(u64, Arc<Schematic>)>,
    working: Option<Task<()>>,
    /// The one that is looked at.
    chosen: Option<Key>,
    adding: Option<adding::Adding>,
}

/// One need, and what the board makes of it.
pub(crate) struct Listed {
    pub need: Need,
    /// The user says that it isn't needed.
    pub is_wrong: bool,
    pub judged: Judgement,
    /// Such as "C4 close to U2.4".
    pub name: String,
    /// The numbers of its parts on the board.
    pub parts: Vec<usize>,
}

impl Listed {
    pub(crate) fn is_missed(&self) -> bool {
        !self.is_wrong && is_missed(&self.judged)
    }

    /// What the board has of it, and what is asked for.
    pub(crate) fn figures(&self, unit: Unit) -> [String; 2] {
        let length = |nm| format!("{} {}", unit.short(nm as f64), unit.name());
        [figure(&self.judged.measured, &length), wanted(&self.need.ask, &length)].map(|words| capital(&words))
    }

    /// Who says that it is needed.
    pub(crate) fn source(&self) -> String {
        said_by(&self.need.origin)
    }
}

impl Workspace {
    /// Works the list out again if the board or the schematic has changed since. What is on show stays until then.
    pub(crate) fn follow_layout_needs(&mut self, cx: &mut Context<Self>) {
        let now = (self.editing.revision, self.design.schematic.clone());
        let is_current = |of: &(u64, Arc<Schematic>)| of.0 == now.0 && Arc::ptr_eq(&of.1, &now.1);
        let is_known = self.layout_needs.of.as_ref().is_some_and(is_current);
        if is_known || self.layout_needs.working.is_some() || !self.design.has_board {
            return;
        }
        let (board, schematic) = (self.editing.history().board().clone(), now.1.clone());
        let made = in_background(move || (listed(&board, &schematic), unfinished(&board, &schematic)), cx);
        self.layout_needs.working = Some(cx.spawn(async move |this, cx| {
            let made = made.await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                let needs = &mut this.layout_needs;
                (needs.working, needs.of) = (None, Some(now));
                match made {
                    Some((list, unfinished)) => {
                        needs.list = Some(Arc::new(list));
                        needs.unfinished = Some(Arc::new(unfinished));
                        needs.made += 1;
                    }
                    None => this.flash("Couldn't work out the layout needs.", cx),
                }
                cx.notify();
            });
        }));
    }

    /// Whether the first list is still being worked out.
    pub(crate) fn awaits_layout_needs(&self) -> bool {
        self.layout_needs.list.is_none() && self.layout_needs.working.is_some()
    }

    /// How many there are without those that are said to be wrong.
    pub(crate) fn layout_needs_in_use(&self) -> Option<usize> {
        let list = self.layout_needs.list.as_ref()?;
        Some(list.iter().filter(|one| !one.is_wrong).count())
    }

    /// How many of them the board doesn't meet.
    pub(crate) fn missed_layout_needs(&self) -> Option<usize> {
        let list = self.layout_needs.list.as_ref()?;
        Some(list.iter().filter(|one| one.is_missed()).count())
    }
}

/// The source as it stands by itself. A title such as "dsPIC33 data sheet" keeps its own spelling.
fn said_by(origin: &Origin) -> String {
    if matches!(origin, Origin::User) {
        return "Added by hand".to_owned();
    }
    let source = source(origin);
    let first = source.split(' ').next().unwrap_or_default();
    if first.contains(char::is_uppercase) {
        source
    } else {
        capital(&source)
    }
}

/// Those that aren't met first, then those nobody gave a figure for with the furthest off first, those that are met, and
/// at the end those that aren't needed.
fn listed(board: &Board, schematic: &Schematic) -> Vec<Listed> {
    let all = all_of(board, schematic);
    let needs: Vec<Need> = all.iter().map(|one| one.need.clone()).collect();
    let judged = judge(board, &needs);
    let listed = all.into_iter().zip(judged).map(|(one, judged)| {
        let ids = one.need.ask.parts();
        let mut parts: Vec<usize> = ids.into_iter().filter_map(|id| part_with(board, id)).collect();
        parts.sort_unstable();
        parts.dedup();
        Listed {
            name: heading(board, &one.need),
            is_wrong: one.is_wrong,
            need: one.need,
            judged,
            parts,
        }
    });
    let mut listed: Vec<Listed> = listed.collect();
    listed.sort_by_key(|one| {
        (
            one.is_wrong,
            [Some(false), None, Some(true)]
                .iter()
                .position(|met| *met == one.judged.met),
            match (one.judged.met, one.judged.measured) {
                (None, Measured::Gap(gap)) => -(gap as Nm),
                _ => 0,
            },
        )
    });
    listed
}

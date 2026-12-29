//! The Design panel: finding one part or one net by its name. Nothing is measured here, as the tables below the
//! drawing compare many. In the footprint and symbol editors it lists what the part open there holds.
//!
//! - `groups`: groups that fold, and the rows left of them on screen; `parts` and `nets`: which groups there are, and
//!   what each row says; `signals`: nets joined by parts in series
//! - `fill`: working the groups out for the design as it is now
//! - `folds`: which groups are folded, which one opens for what is selected, and keeping that from one start to the next
//! - `body`: the panel itself: its tabs, the search and the list; `rows`: one row
//! - `choose`: what choosing a row does, with the pointer or with keys

mod body;
mod choose;
mod fill;
mod folds;
pub(crate) mod groups;
mod nets;
mod parts;
mod rows;
mod signals;
#[cfg(test)]
mod tests;

use gpui::{Context, FocusHandle, UniformListScrollHandle};

pub(crate) use folds::Kept;

use crate::{
    panels::browse::groups::{Group, Row},
    workspace::Workspace,
};

/// The tabs of the panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum BrowseTab {
    #[default]
    Parts,
    Nets,
    Rules,
}

/// What the panel lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowseKind {
    Parts,
    Nets,
    /// The design rules, which are drawn in `design_rules`.
    Rules,
    /// What the footprint open in the footprint editor holds.
    Footprint,
    /// What the symbol open in the symbol editor holds.
    Symbol,
}

/// A row that keeps its place when the groups are worked out again: the key of its group or line, and the number of its
/// part or net unless it is the heading.
pub(crate) type Place = (String, Option<u32>);

/// The state of the panel.
pub(crate) struct Browser {
    pub tab: BrowseTab,
    /// The groups of each tab. The rules have none.
    pub groups: [Vec<Group>; 3],
    /// The rows on show. In a library editor there are none, as its rows are those of the editor.
    pub rows: Vec<Row>,
    /// The rows of a library editor that match what was typed, by their number there.
    pub things: Vec<u32>,
    /// How many match on the other tab.
    pub elsewhere: usize,
    /// The search field is open.
    pub searching: bool,
    /// What was on show and which groups were turned, for each project.
    pub kept: Kept,
    /// The groups that are open because they hold what is selected, for each tab.
    pub opened: [Vec<String>; 3],
    /// The row the user went to last.
    pub cursor: Option<Place>,
    /// What the search field last asked for.
    asked: Option<BrowseKind>,
    /// The pair each net is one half of, by its number.
    pub pairs: Vec<Option<ecad_rules::Pair>>,
    /// The signals of the board, in name order.
    pub signals: Vec<ecad_connect::Signal>,
    pub scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
}

impl Browser {
    pub(crate) fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            tab: BrowseTab::Parts,
            groups: Default::default(),
            rows: vec![],
            things: vec![],
            elsewhere: 0,
            searching: false,
            kept: Kept::default(),
            opened: Default::default(),
            cursor: None,
            asked: None,
            pairs: vec![],
            signals: vec![],
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }
}

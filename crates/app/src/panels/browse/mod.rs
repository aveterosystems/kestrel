//! The browser on the left: what the design holds, one kind at a time as in Altium's PCB panel, and its sheets.
//! A new kind of thing to browse is a new kind here, never a new panel or tab.
//!
//! - `kinds`: the kinds it lists, which of them make sense in a view, and the chooser between them
//! - `fill`: the rows of the kind chosen that match what was typed, and the holes grouped by size
//! - `body`: the panel itself: the chooser, the filter, the list and the header tabs
//! - `rows`: one row, and what choosing it does
//! - `members`: under the list, the nets of the class or pair chosen
//! - `sheets`: the list of sheets

mod body;
mod fill;
mod kinds;
mod members;
mod rows;
mod sheets;

use ecad_edit::Item;
use ecad_model::Nm;
use gpui::{Context, FocusHandle, UniformListScrollHandle};

pub(crate) use kinds::BrowseKind;

use crate::workspace::Workspace;

/// The two tabs of the browser.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BrowseList {
    /// What the design holds, of the kind chosen.
    Design,
    Sheets,
}

/// Holes of one size, plated or not, in pads and vias.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hole {
    /// Width and height; the same for a round hole.
    pub size: (Nm, Nm),
    pub count: usize,
    /// The vias, and the parts with a pad, that have a hole of this size: what choosing it selects.
    pub items: Vec<Item>,
}

/// The state of the browser.
pub(crate) struct Browser {
    pub list: BrowseList,
    pub kind: BrowseKind,
    /// The rows that match what was typed. What a number means depends on the kind.
    pub rows: Vec<u32>,
    /// The class or pair whose nets show under the list.
    pub chosen: Option<u32>,
    /// Every size of hole on the board, smallest first.
    pub holes: Vec<Hole>,
    /// The kind the filter last asked for.
    pub asked: Option<BrowseKind>,
    /// The pair each net is one half of, by net number.
    pub pairs: Vec<Option<ecad_rules::Pair>>,
    pub scroll: UniformListScrollHandle,
    pub focus: FocusHandle,
}

impl Browser {
    pub(crate) fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            list: BrowseList::Design,
            kind: BrowseKind::Parts,
            rows: vec![],
            chosen: None,
            holes: vec![],
            asked: None,
            pairs: vec![],
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }
}

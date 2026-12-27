//! The bill of materials in the window: which columns it has, and the lines they give.
//!
//! The lines themselves are made by `ecad-fab`, in the same way as those of the exported file.
//!
//! - `columns`: a set of columns, and changing it
//! - `presets`: sets that come with the app and those the user saved
//! - `change`: what the user does to the columns on show and to the presets
//! - `popover`: the small window to choose columns and presets in
//! - `doubts`: the way to the lines that are in doubt, and what is said over the table
//! - `titles`: the titles over the columns, which sort, move and resize them
//! - `timing`: how long large boards take

mod change;
mod columns;
mod doubts;
mod popover;
mod presets;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod timing;
mod titles;

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::Arc,
};

use ecad_fab::{Column, ListChoice, PartsList, Review, columns_of};
use ecad_model::Side;

use crate::{layout::Rect, workspace::Workspace};

pub(crate) use columns::ColumnSet;
pub(crate) use presets::BomSettings;
pub(crate) use titles::TitleDrag;

/// The lines for the design that is open and the columns on show.
#[derive(Default)]
pub(crate) struct Bom {
    pub list: Arc<PartsList>,
    /// What is in doubt about those lines.
    pub review: Arc<Review>,
    /// How many lines of the whole list are in doubt, also while only one side is listed.
    pub in_doubt: usize,
    /// Only the lines in doubt are listed.
    pub only_doubts: bool,
    /// Every column that this design can fill.
    pub offered: Vec<Column>,
    /// Goes up with every new list.
    pub made: u32,
    stamp: Option<Stamp>,
    /// The preset that is being given another name.
    renaming: Option<String>,
    /// Where each title is in the window, for a title that is dragged over the others.
    titles: Rc<RefCell<BTreeMap<usize, Rect>>>,
}

/// The lines as a table shows them.
#[derive(Clone, Copy)]
pub(crate) struct BomRows<'a> {
    pub list: &'a PartsList,
    pub review: &'a Review,
    pub set: &'a ColumnSet,
    /// Only the lines in doubt, each with what is in doubt about it.
    pub only_doubts: bool,
    /// Only these lines, as their parts have no datasheet here.
    pub only: Option<&'a BTreeSet<usize>>,
    /// Each line has a box to tick it off, while the board is built by hand.
    pub has_boxes: bool,
}

impl Bom {
    pub(crate) fn rows<'a>(&'a self, set: &'a ColumnSet) -> BomRows<'a> {
        BomRows {
            list: &self.list,
            review: &self.review,
            set,
            // Nobody is left with an empty table once the last doubt is gone.
            only_doubts: self.only_doubts && !self.review.doubts.is_empty(),
            only: None,
            has_boxes: self.stamp.as_ref().is_some_and(|stamp| stamp.side.is_some()),
        }
    }
}

/// What the lines depend on.
#[derive(PartialEq)]
struct Stamp {
    /// Which design, and which state of its board.
    board: (u32, u64),
    choice: ListChoice,
    /// The only side that is listed.
    side: Option<Side>,
    /// The design variant it lists.
    variant: Option<Arc<str>>,
}

impl Workspace {
    /// Makes the lines again if the board or the columns have changed since.
    pub(crate) fn list_parts(&mut self) {
        let board = (self.edition, self.editing.revision);
        let choice = self.list_choice();
        let side = self.assembly.as_ref().map(|assembly| assembly.side);
        let variant = self.design.sheet_style.variant.clone();
        let stamp = Stamp {
            board,
            choice,
            side,
            variant,
        };
        if self.bom.stamp.as_ref() == Some(&stamp) {
            return;
        }
        let fitted = self.design.fitted(&self.design.board);
        if self.bom.stamp.as_ref().is_none_or(|was| was.board != board) {
            self.bom.offered = columns_of(&fitted);
        }
        // shortcut: 5,000 parts take 26 ms here and 20,000 take 240 ms, make the list in the background when boards get that
        // large.
        self.bom.list = Arc::new(PartsList::new(&fitted, &stamp.choice, side));
        // Doubts are for whoever buys the parts, so they are of the whole list and not marked while a board is built.
        let review = match side {
            Some(_) => {
                let whole = PartsList::new(&fitted, &self.settings.bom.now.choice(), None);
                Review::new(&fitted, &whole)
            }
            None => Review::new(&fitted, &self.bom.list),
        };
        self.bom.in_doubt = review.doubts.len();
        self.bom.review = Arc::new(if side.is_none() { review } else { Review::default() });
        self.bom.made += 1;
        self.bom.stamp = Some(stamp);
    }

    /// What is asked of the list now. Nobody places a part that is not fitted.
    pub(crate) fn list_choice(&self) -> ListChoice {
        let choice = self.settings.bom.now.choice();
        ListChoice {
            not_fitted: choice.not_fitted && self.assembly.is_none(),
            ..choice
        }
    }
}

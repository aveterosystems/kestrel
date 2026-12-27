//! Datasheets for whoever designs the board, with the assistant or without it: getting the one of a part from its maker,
//! adding a PDF, reading and searching it, and finding the parts that have none. They are on the same shelf as those the
//! assistant reads, which `assistant::documents` looks after.
//!
//! - `getting`: getting, adding and opening the datasheet of the selected part
//! - `section`: the Datasheet section of the Properties panel
//! - `page`: the window with a page of a document; `search`: finding words in it
//! - `missing`: the lines of the parts list without a datasheet

mod getting;
mod missing;
pub(crate) mod page;
mod search;
mod section;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;

use gpui::{Div, ParentElement, SharedString, Styled, div};

use missing::Missing;
use page::PageShown;

use crate::theme::Theme;

/// What is going on with the datasheets of the open design.
#[derive(Default)]
pub(crate) struct Datasheets {
    /// What came of getting each, by what it is kept under. One that is here has nothing in this.
    getting: BTreeMap<String, Getting>,
    /// The page that the window shows.
    page: Option<PageShown>,
    pub missing: Missing,
}

enum Getting {
    UnderWay,
    /// Why there is none, and the PDFs that came in its place.
    Failed {
        why: String,
        links: Vec<String>,
    },
}

/// What there is to say in place of something.
fn grey(words: impl Into<SharedString>, theme: &Theme) -> Div {
    div().text_color(theme.ink3).child(words.into())
}

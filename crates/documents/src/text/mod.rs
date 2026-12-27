//! The words of a page in the order they are read in, with the rows of its tables.
//!
//! A PDF only says which letter stands where. So this puts letters together again:
//!
//! - `reader`: the letters of a page with their places
//! - `signs`: letters that fonts call by names of their own
//! - `rows`: letters into pieces of text, and pieces into rows
//! - `columns`: whether a page is set in two columns, which are read one after the other
//! - `grid`: rows written out so that what is below each other in a table stays so

mod columns;
mod grid;
mod reader;
mod rows;
mod signs;
#[cfg(test)]
mod tests;

pub(crate) use reader::{Gone, Page as RawPage, read};
pub(crate) use signs::plain;

/// Stands above what is turned on a page.
pub(crate) const TURNED: &str = "[Turned on the page:]";

/// A letter, or several that a font draws as one.
#[derive(Clone, Debug)]
pub(crate) struct Letter {
    pub text: String,
    pub left: f64,
    pub right: f64,
    /// Where it stands on, growing downwards.
    pub base: f64,
    pub size: f64,
}

/// A line of a page as it is handed over.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Line {
    pub text: String,
    /// The height of its letters, in points. Nothing for an empty line.
    pub size: f64,
}

/// The lines of a page: first the upright ones, then those that are turned, such as the names of the axes of a graph.
pub(crate) fn lines(page: &RawPage) -> Vec<Line> {
    let mut lines = Vec::new();
    for (direction, letters) in page
        .letters
        .iter()
        .enumerate()
        .filter(|(_, letters)| !letters.is_empty())
    {
        if !lines.is_empty() {
            lines.push(Line::empty());
        }
        if direction > 0 {
            // These can be the headings of columns, which would otherwise seem to have none.
            lines.push(Line {
                text: TURNED.to_owned(),
                size: 0.0,
            });
        }
        for part in columns::in_order(rows::rows(letters.clone())) {
            grid::write(&part, &mut lines);
        }
    }
    while lines.last().is_some_and(|line| line.text.is_empty()) {
        lines.pop();
    }
    lines
}

impl Line {
    fn empty() -> Self {
        Self {
            text: String::new(),
            size: 0.0,
        }
    }
}

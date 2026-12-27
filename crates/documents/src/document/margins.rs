//! What stands at the top and the bottom of page after page, such as the name of the maker and the date of the document.
//! It says nothing of a page, and is left out when one is read.

use std::collections::HashMap;

use crate::text::{Line, TURNED};

/// How many lines at the top and the bottom of a page are looked at.
const TOP: usize = 3;
const BOTTOM: usize = 4;
/// On how many pages it stands at least, and on which part of all: makers have other lines on left and right pages.
const PAGES: usize = 4;
const PART: usize = 4;
/// It begins on one of the first pages and is still there in the second half, as the head of a table that goes on over
/// some pages isn't. The last pages can be drawings of packages with margins of their own.
const FIRST: usize = 3;
/// A line with one of these is the head of a table, or says what its figures hold for.
const FIGURES: [&str; 8] = ["min", "typ", "max", "unit", "symbol", "parameter", "condition", "="];

/// The lines in the margins of a document, with a sign in place of the number of the page.
#[derive(Default)]
pub(super) struct Margins(Vec<String>);

impl Margins {
    pub fn of(pages: &[Result<Vec<Line>, String>]) -> Self {
        let mut found: HashMap<String, Vec<usize>> = HashMap::new();
        for (number, page) in pages.iter().enumerate() {
            let lines = page.as_deref().unwrap_or_default();
            for place in edges(lines) {
                let on = found.entry(plain(&lines[place].text, number)).or_default();
                if on.last() != Some(&number) {
                    on.push(number);
                }
            }
        }
        let is_margin = |text: &str, on: &[usize]| {
            let is_through = on[0] < FIRST && on[on.len() - 1] * 2 >= pages.len();
            let text = text.to_lowercase();
            on.len() >= PAGES
                && on.len() * PART >= pages.len()
                && is_through
                && !FIGURES.iter().any(|f| text.contains(f))
        };
        let all = found.into_iter().filter(|(text, on)| is_margin(text, on));
        Self(all.map(|(text, _)| text).collect())
    }

    /// The lines of a page without those. The number of the page counts from 0.
    pub fn without<'a>(&self, number: usize, lines: &'a [Line]) -> Vec<&'a Line> {
        let edges = edges(lines);
        let is_margin = |place: usize| edges.contains(&place) && self.0.contains(&plain(&lines[place].text, number));
        let left = (0..lines.len()).filter(|place| !is_margin(*place));
        let mut left: Vec<&Line> = left.map(|place| &lines[place]).collect();
        let first = left.iter().position(|line| !line.text.is_empty()).unwrap_or(left.len());
        left.drain(..first);
        while left.last().is_some_and(|line| line.text.is_empty()) {
            left.pop();
        }
        left
    }
}

/// The places of the first and last lines of a page that say something. Turned texts come after them.
fn edges(lines: &[Line]) -> Vec<usize> {
    let upright = lines.iter().take_while(|line| line.text != TURNED);
    let full = upright.enumerate().filter(|(_, line)| !line.text.is_empty());
    let mut full: Vec<usize> = full.map(|(place, _)| place).collect();
    if full.len() > TOP + BOTTOM {
        full.drain(TOP..full.len() - BOTTOM);
    }
    full
}

/// A line with its words alone, as the gaps differ, and so does the number of the page. Any other figure has to be the
/// same.
fn plain(text: &str, number: usize) -> String {
    let own = (number + 1).to_string();
    let words = text.split_whitespace().map(|word| if word == own { "#" } else { word });
    words.collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(text: &str) -> Result<Vec<Line>, String> {
        let line = |text: &str| Line {
            text: text.to_owned(),
            size: 9.0,
        };
        Ok(text.lines().map(line).collect())
    }

    #[test]
    fn margins_go_and_the_heads_of_tables_stay() {
        let pages: Vec<_> = (1..=8)
            .map(|n| {
                page(&format!(
                    "ABC123   www.maker.com\nSymbol  Min  Max\nVIN {} V\n{n}a\n{n}b\n{n}c\n{n}d\n{n}e\n{n}f\n\nRev. 2   Page {n} of 8",
                    n + 10
                ))
            })
            .collect();
        let margins = Margins::of(&pages);
        let left = margins.without(4, pages[4].as_ref().unwrap());
        let left: Vec<&str> = left.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(left[..3], ["Symbol  Min  Max", "VIN 15 V", "5a"]);
        assert_eq!(left.last(), Some(&"5f"));
    }

    #[test]
    fn what_stands_on_some_pages_only_is_no_margin() {
        let words = |n: usize| (0..8).map(|k| format!("{n} {k}")).collect::<Vec<_>>().join("\n");
        let head = |n| {
            if (3..8).contains(&n) {
                "At 25 degrees, continued\n"
            } else {
                ""
            }
        };
        let pages: Vec<_> = (0..12)
            .map(|n| page(&format!("{}{}", head(n), words(n + 20))))
            .collect();
        let margins = Margins::of(&pages);
        assert_eq!(margins.without(4, pages[4].as_ref().unwrap()).len(), 9);
    }
}

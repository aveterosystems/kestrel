//! What an assembler needs: where each part goes and which parts to buy.
//!
//! - `positions`: where each part sits and how it is turned.
//! - `parts`: the parts list.
//! - `csv`: rows of texts as a CSV file.

mod csv;
mod parts;
mod positions;

pub use parts::Column;
pub(crate) use parts::list;
pub(crate) use positions::Positions;

use std::cmp::Ordering;

/// Orders `R2` before `R10`.
fn natural(a: &str, b: &str) -> Ordering {
    let (mut a, mut b) = (a, b);
    while !a.is_empty() && !b.is_empty() {
        let (one, two) = (chunk(&mut a), chunk(&mut b));
        let numbers = (one.parse::<u64>(), two.parse::<u64>());
        let order = match numbers {
            (Ok(x), Ok(y)) => x.cmp(&y),
            _ => one.cmp(two),
        };
        if order.is_ne() {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// Takes the digits or the other characters at the start.
fn chunk<'a>(text: &mut &'a str) -> &'a str {
    let digits = text.starts_with(|c: char| c.is_ascii_digit());
    let end = text.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(text.len());
    let (first, rest) = text.split_at(end);
    *text = rest;
    first
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_names_count() {
        let mut names = ["R10", "R2", "C1", "R", "R2A", "é3", "R99999999999999999999999"];
        names.sort_by(|a, b| natural(a, b));
        assert_eq!(names, ["C1", "R", "R2", "R2A", "R10", "R99999999999999999999999", "é3"]);
    }
}

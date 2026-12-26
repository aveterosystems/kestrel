//! The parts of a board as a list to buy and to build from. The table on screen and the exported file are both made
//! here, so that they never disagree.
//!
//! - `column`: what a column shows of a part.
//! - `names`: the names that projects give to the same property.
//! - `value`: reading values, to tell that `4k7` and `4.7 kΩ` are the same.
//! - `list`: grouping parts into lines, and sorting those.
//! - `placing`: what has been placed while building a board by hand, and what comes next.
//! - `review`: what is in doubt about the lines before parts are ordered.

mod column;
mod list;
mod names;
mod placing;
mod review;
mod value;

pub use column::Column;
pub use list::{ListChoice, ListColumn, PartsLine, PartsList};
pub use names::columns_of;
pub use placing::{Placed, first_pad};
pub use review::Review;
pub use value::plain_value;

#[cfg(test)]
mod tests;

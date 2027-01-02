//! The cheapest way for one net.
//!
//! - `way`: a way over the grid and through vias
//! - `prices`: what makes one way dearer than another
//! - `lanes`: what a search sees of one width or one kind of via
//! - `field`: what it looks at and does not change
//! - `look`: where it may go on from a place, and for how much
//! - `guide`: about how much is still to pay, which leads it round what is in the way
//! - `seek`: the way between two groups of places
//! - `join`: all pieces of one net
//! - `run`: the same for a supply, with its longest run first

pub(in crate::many) mod field;
pub(in crate::many) mod guide;
pub(in crate::many) mod join;
pub(in crate::many) mod lanes;
pub(in crate::many) mod look;
pub(in crate::many) mod prices;
mod run;
pub(in crate::many) mod seek;
pub(in crate::many) mod way;

#[cfg(test)]
mod tests;

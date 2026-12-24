//! Solving large sets of linear equations: conjugate gradients, sped up by algebraic multigrid.
//!
//! Results do not depend on the number of threads.
//!
//! - `matrix` holds sparse matrices, and `parallel` the sums over them.
//! - `multigrid` gives a rough answer quickly. `grouping` picks the values of each smaller matrix,
//!   and `dense` solves the smallest.
//! - `gradients` improves the answer until it is good enough.

mod dense;
mod gradients;
mod grouping;
mod matrix;
mod multigrid;
mod parallel;
#[cfg(test)]
mod tests;

pub(crate) use gradients::solve;
pub(crate) use matrix::{Csr, Entry};
pub(crate) use multigrid::Multigrid;

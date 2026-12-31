//! The 3D view on a small board where the right answer can be worked out by hand, and its stored pictures.
//!
//! - `board`: the board, with a model on each side
//! - `places`: straight down it looks as in 2D
//! - `cut`: the layers in a cut
//! - `pointer`: what is under the pointer
//! - `placed`: parts that are marked "Do not place"
//! - `results`: the colours of what was worked out
//! - `veils`: a field over the board and the doughnut it radiates in
//! - `another`: one board after another
//! - `pictures`: the stored pictures
//!
//! `PICTURES=write cargo test -p ecad-render --test three` stores new ones. Look at them before committing.

mod another;
mod board;
mod cut;
#[path = "../support/gpu.rs"]
mod gpu;
mod pictures;
mod placed;
mod places;
mod pointer;
mod results;
mod veils;

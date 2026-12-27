//! Pictures from files, such as logos and photographs: how large they are, what is on them, and turning them.
//!
//! - `file`: takes in a file and finds its size
//! - `density`: how many pixels an inch has
//! - `pixels`: the colours of each pixel
//! - `turn`: turning and mirroring, which gives another file

mod density;
mod file;
mod pixels;
mod turn;

#[cfg(test)]
mod tests;

pub use file::{EXTENSIONS, read};
pub use pixels::{Pixels, colours, pixels};
pub use turn::{Turn, turned};

//! What the long tests share.
#![allow(dead_code)]

pub mod bookshelf;
pub mod demos;
pub mod paper;

use ecad_model::{Board, Footprint, Text};
use ecad_rules::shape::Strokes;

/// A number from the environment.
pub fn number(name: &str, usual: usize) -> usize {
    std::env::var(name).ok().and_then(|n| n.parse().ok()).unwrap_or(usual)
}

pub fn no_text(_: &Board, _: &Text, _: Option<&Footprint>) -> Strokes {
    Strokes::default()
}

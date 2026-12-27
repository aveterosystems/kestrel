//! The board and its rules as the router needs them.

use std::sync::Arc;

use ecad_model::{Board, DesignSettings, Footprint, Text};
use ecad_route::World;
use ecad_rules::{Rules, shape::Strokes};

/// The strokes of a text, with what it stands for filled in.
pub fn strokes_of(board: &Board, text: &Text, footprint: Option<&Footprint>) -> Strokes {
    let words = ecad_text::says(text, footprint, board).text;
    let place = |line: &Vec<[f64; 2]>| line.iter().map(|&at| ecad_text::place(text, at)).collect();
    Strokes {
        lines: ecad_text::strokes(&words, &text.style).iter().map(place).collect(),
        width: ecad_text::pen(&text.style),
    }
}

/// The board as the router sees it. It takes a moment on a large one.
pub fn world_of(board: &Board, settings: &DesignSettings) -> Arc<World> {
    Arc::new(World::new(Arc::new(Rules::new(board, settings, strokes_of))))
}

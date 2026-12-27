//! The board and its rules as the router needs them.

use std::sync::Arc;

use ecad_fill::Control;
use ecad_model::{Board, DesignSettings, Footprint, Text};
use ecad_route::World;
use ecad_rules::{Rules, shape::Strokes};

use crate::Watch;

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

/// The same for a board that has changed since `rules`, with its areas filled. `None` when it was stopped.
pub(crate) fn filled(rules: &Rules, board: &Board, watch: Watch) -> Option<Arc<World>> {
    let control = Control {
        stop: watch.stop,
        progress: None,
    };
    let filled = ecad_fill::fill(rules.after(board), &control)?;
    let mut board = board.clone();
    filled.put_into(&mut board, &filled.areas());
    Some(Arc::new(World::new(Arc::new(filled.rules().after(&board)))))
}

//! KiCad's own boards, and how texts on them are drawn.

// Each test has its own need of this.
#![allow(dead_code)]

pub mod names;

use std::path::{Path, PathBuf};

use ecad_model::{Board, Footprint, Text};
use ecad_rules::shape::Strokes;

pub fn draw(board: &Board, text: &Text, footprint: Option<&Footprint>) -> Strokes {
    let words = ecad_text::fill_in(&text.text, text.layer, footprint, board).text;
    let lines = ecad_text::strokes(&words, &text.style);
    let place = |line: &Vec<[f64; 2]>| line.iter().map(|&at| ecad_text::place(text, at)).collect();
    Strokes {
        lines: lines.iter().map(place).collect(),
        width: ecad_text::pen(&text.style),
    }
}

pub fn corpus() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::env::var("ECAD_CORPUS").map_or_else(|_| Path::new(&home).join(".cache/ecad-corpus"), PathBuf::from)
}

//! How a line is drawn, and colours.

use ecad_model::{LineStyle, Nm};

use super::{first_length, first_raw};
use crate::Node;
use crate::notes::Notes;

#[derive(Clone, Copy)]
pub(crate) struct Stroke {
    pub width: Nm,
    pub style: Option<LineStyle>,
    pub colour: Option<[u8; 4]>,
}

impl Stroke {
    /// For a line the file says nothing about.
    pub const NONE: Self = Self {
        width: 0,
        style: None,
        colour: None,
    };
}

pub(crate) fn stroke<'a>(node: Node<'a>, notes: &mut Notes<'a>) -> Stroke {
    let mut stroke = Stroke::NONE;
    for word in node.args() {
        match word.head() {
            b"width" => stroke.width = first_length(word).unwrap_or(0),
            b"type" => stroke.style = line_style(first_raw(word)),
            b"color" => stroke.colour = colour(word),
            _ => notes.unknown(word),
        }
    }
    stroke
}

fn line_style(word: &[u8]) -> Option<LineStyle> {
    Some(match word {
        b"solid" => LineStyle::Solid,
        b"dash" => LineStyle::Dash,
        b"dot" => LineStyle::Dot,
        b"dash_dot" => LineStyle::DashDot,
        b"dash_dot_dot" => LineStyle::DashDotDot,
        _ => return None,
    })
}

/// Red, green and blue to 255 and opacity to 1. All zero means that no colour was chosen.
pub(crate) fn colour(node: Node) -> Option<[u8; 4]> {
    let mut parts = node.args().map(|n| n.number().unwrap_or(0.0));
    let mut next = || parts.next().unwrap_or(0.0);
    let rgba = [next() as u8, next() as u8, next() as u8, (next() * 255.0).round() as u8];
    (rgba != [0; 4]).then_some(rgba)
}

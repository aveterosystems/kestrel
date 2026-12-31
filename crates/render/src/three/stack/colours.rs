//! What mask, printing and bare copper look like, by the names fabrication has for them.

use ecad_model::*;

use super::Finish;
use crate::colour::{Colour, contrast, rgb};

/// The colours that board makers have for solder mask and printing, by their names in KiCad's files.
pub const COVERS: [(&str, u32); 7] = [
    ("Green", 0x0b5a33),
    ("Red", 0x9c1a1e),
    ("Blue", 0x0d3f8f),
    ("Purple", 0x3c1468),
    ("Black", 0x15171a),
    ("White", 0xe9ebea),
    ("Yellow", 0xb99a12),
];

/// The colour of the solder mask or the printing on one side, from the stack in the board's file. Without one there, the
/// mask is green and the printing whatever can be read on the mask.
pub fn cover_colour(board: &Board, kind: LayerKind, side: Side) -> Colour {
    let is_it = |sheet: &&StackLayer| {
        let layer = board.layers.iter().find(|l| l.name == sheet.name);
        layer.is_some_and(|l| l.kind == kind && l.side == side)
    };
    let own = board
        .stackup
        .iter()
        .find(is_it)
        .and_then(|sheet| sheet.colour.as_deref());
    own.and_then(named).unwrap_or_else(|| match kind {
        LayerKind::Silk => print_on(cover_colour(board, LayerKind::Mask, side)),
        _ => rgb(COVERS[0].1),
    })
}

/// What makers print with if nothing else is asked for: white, and black on a pale mask, where white could not be read.
pub(crate) fn print_on(mask: Colour) -> Colour {
    if contrast(WHITE, mask) < 2.0 {
        rgb(0x1a1d1f)
    } else {
        WHITE
    }
}

const WHITE: Colour = rgb(0xf1f3f2);

/// A colour as fabrication names it, or as `#RRGGBB`.
pub(super) fn named(name: &str) -> Option<Colour> {
    if let Some(hex) = name.strip_prefix('#')
        && let Some(digits) = hex.get(..6)
        && let Ok(v) = u32::from_str_radix(digits, 16)
    {
        return Some(rgb(v));
    }
    let known = COVERS.iter().find(|(known, _)| known.eq_ignore_ascii_case(name));
    known.map(|(_, colour)| rgb(*colour))
}

/// The nearest of the finishes there are.
pub(super) fn finish(name: Option<&str>) -> Finish {
    let name = name.unwrap_or_default().to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    if has(&["hasl", "hal", "tin"]) {
        Finish::Tin
    } else if has(&["silver"]) {
        Finish::Silver
    } else if has(&["osp", "bare", "copper"]) {
        Finish::Copper
    } else {
        // Most boards are gilded, and so is one that does not say.
        Finish::Gold
    }
}

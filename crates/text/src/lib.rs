//! Texts on a board or a sheet: what they say, and the lines a pen draws for them in KiCad's stroke
//! font.
//!
//! In reading order:
//! - `variables`: filling in `${REFERENCE}` and the like on a board. Those of a sheet need its nets, so
//!   `ecad-nets` does that.
//! - `escapes`: `{slash}` and the like, which stand for one character.
//! - `layout`: a text of one or more lines, with its pen and its place.
//! - `wrap`: breaking lines that are too long for a box.
//! - `line`: setting one line, letter by letter.
//! - `markup`: bars over, raised and lowered letters.
//! - `glyphs`: the letters themselves, from `newstroke.txt`.

mod escapes;
mod glyphs;
mod layout;
mod line;
mod markup;
mod variables;
mod wrap;

pub use escapes::unescape;
pub use glyphs::{Glyph, glyph, missing};
pub use layout::{Stroke, extent, pen, place, segments, strokes, width};
pub use markup::{Piece, Script, pieces, plain};
pub use variables::{Filled, fill_in};
pub use wrap::wrap;

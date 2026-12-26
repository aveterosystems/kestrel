//! Texts on a board or a sheet: what they say, where each letter goes, and the lines a pen draws for them in
//! KiCad's stroke font.
//!
//! In reading order:
//! - `variables`: filling in `${REFERENCE}` and the like on a board. Those of a sheet need its nets, so
//!   `ecad-nets` does that.
//! - `evaluate`: working out the sums in `@{...}`.
//! - `escapes`: `{slash}` and the like, which stand for one character.
//! - `layout`: a text of one or more lines, with its pen and its place.
//! - `wrap`: breaking lines that are too long for a box.
//! - `line`: setting one line, letter by letter.
//! - `markup`: bars over, raised and lowered letters.
//! - `glyphs`: the letters themselves, from `newstroke.txt`.
//! - `value`: reading the values of parts, to tell that `4k7` and `4.7 kΩ` are the same.
//! - `plex`: the letters of IBM Plex Sans Condensed as outlines, for whoever puts them where KiCad's would go.

mod escapes;
mod evaluate;
mod glyphs;
mod layout;
mod line;
mod markup;
pub mod plex;
mod value;
mod variables;
mod wrap;

pub use escapes::unescape;
pub use evaluate::evaluate;
pub use glyphs::{Glyph, glyph, missing};
pub use layout::{Stroke, TILT, bounds, extent, letter_strokes, marks, pen, place, segments, strokes, width};
pub use line::Mark;
pub use markup::{Piece, Script, pieces, plain};
pub use value::{Value, plain_value};
pub use variables::{Filled, fill_in, says};
pub use wrap::wrap;

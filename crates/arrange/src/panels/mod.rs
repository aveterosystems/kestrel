//! The blocks of a sheet as panels: a frame with the title of the block at its upper left, what belongs to it in the
//! middle, and its notes at the bottom.
//!
//! A reader has to see at once which parts belong together. IEC 61082-1 has boundary frames for that (clause 7.1.5), and
//! the checklist of A. Greenberg asks for "whitespace or a box" around blocks with clear titles. docs/SCHEMATIC_STYLE.md
//! has these rules and where they come from.
//!
//! Nothing in a KiCad file says that a rectangle is such a frame. It is one if a title stands right where ours do.
//!
//! In reading order:
//! - `found`: the panels of a sheet.
//! - `put`: moving them, each with all that is in it.
//! - `spread`: room around each of them, for what is to be added.
//! - `settle`: where they all go in the end, on which paper.
//! - `further`: another sheet, in a panel of the first one.
//! - `framing`: a frame around parts that a person has drawn.
//! - `rows`: panels in bands and stacks that fill the paper, and `search` for the best way to have them.
//! - `reading`: how well a reader follows them, which is what the best way goes by.

mod found;
mod framing;
mod further;
mod listed;
mod put;
mod reading;
mod rows;
mod search;
mod settle;
mod spread;

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::Item;

use crate::squares::{Area, Cell, STEP};
use crate::symbols::{SIZE, extent, letters};
use crate::writing::TITLE;

pub use found::empty_blocks;
pub(crate) use found::{Found, found};
pub use framing::{block_of, frame_block};
pub use further::add_sheet;
pub use listed::{Block, blocks};
pub(crate) use settle::{Settling, settle};
pub(crate) use spread::spread;

/// What keeps clear of the frame at its sides, below the title and at the bottom.
const SIDE: i32 = 3;
const HEAD: i32 = 5;
const FOOT: i32 = 3;
/// The title from the upper left corner, and the notes from the lower left one.
const TITLE_AT: Cell = Cell::new(2, 3);
const NOTE_AT: Cell = Cell::new(2, -2);
/// The width that notes are broken to where the block is narrower, about 60 mm.
const NOTE_WIDTH: i32 = 48;

/// A block of a sheet.
#[derive(Clone, Debug)]
pub(crate) struct Panel {
    pub name: Arc<str>,
    /// Places in the lists of the sheet.
    pub frame: usize,
    pub title: usize,
    pub note: Option<usize>,
    /// Everything else in the frame, and what that covers.
    pub items: Vec<Item>,
    pub content: Area,
    /// The frame.
    pub area: Area,
    /// The least room for its title and its notes.
    title_wide: i32,
    note_size: Cell,
}

impl Panel {
    /// Whether somebody put more into it than a circuit, such as a drawing or another text. Then it stays when its parts
    /// are drawn again.
    pub fn has_more(&self) -> bool {
        let is_more = |item: &Item| {
            matches!(
                item,
                Item::Text(_) | Item::Shape(_) | Item::Sheet(_) | Item::Picture(_) | Item::Table(_)
            )
        };
        self.items.iter().any(is_more)
    }

    /// The smallest frame that holds it.
    pub fn least(&self) -> Cell {
        least(self.content.size(), self.title_wide, self.note_size)
    }
}

/// The smallest frame around something with a title and notes.
fn least(content: Cell, title_wide: i32, note: Cell) -> Cell {
    let texts = title_wide.max(note.x) + 2 * TITLE_AT.x;
    Cell::new(
        (content.x + 2 * SIDE).max(texts),
        HEAD + content.y + FOOT + if note.y > 0 { note.y + 1 } else { 0 },
    )
}

/// The frame right around what a new block covers, with the places of its title and its notes.
pub(crate) fn around(content: Area, title: &SchText, note: Option<&SchText>) -> (Area, Point, Point) {
    let note = note.map_or(Cell::default(), size);
    let size = least(content.size(), size(title).x, note);
    let min = content.min - Cell::new(SIDE, HEAD);
    let area = Area {
        min,
        max: min + size - Cell::new(1, 1),
    };
    (area, title_place(area), note_place(area))
}

fn title_place(frame: Area) -> Point {
    (frame.min + TITLE_AT).point()
}

fn note_place(frame: Area) -> Point {
    (Cell::new(frame.min.x, frame.max.y) + NOTE_AT).point()
}

/// How many squares a text takes.
fn size(text: &SchText) -> Cell {
    let room = extent(&text.text, Point::ZERO, 0.0, &text.style);
    let up = |v: Nm| ((v + STEP - 1) / STEP) as i32;
    Cell::new(up(room.max.x - room.min.x), up(room.max.y - room.min.y))
}

/// The frame of a block on the sheet.
fn shape(frame: Area) -> ShapeKind {
    ShapeKind::Rect {
        a: frame.min.point(),
        b: frame.max.point(),
        radius: 0,
    }
}

/// The same as something new, in the line that the sheet has for drawings.
pub(crate) fn frame_shape(frame: Area) -> SchShape {
    SchShape {
        kind: shape(frame),
        width: 0,
        style: LineStyle::Solid,
        fill: SchFill::None,
        colour: None,
        src: None,
    }
}

/// No line ends between the two words of “p. 26”.
const PAGE: (&str, &str) = ("p. ", "p.\u{a0}");

/// The notes of a block that is about so many squares wide, with its lines broken to that.
pub(crate) fn note(text: &str, wide: i32) -> SchText {
    let wide = Nm::from(wide.max(NOTE_WIDTH)) * STEP;
    let style = letters(SIZE, HAlign::Left, VAlign::Bottom);
    let fits = |line: &str| {
        let room = extent(line, Point::ZERO, 0.0, &style);
        room.max.x - room.min.x <= wide
    };
    let mut lines: Vec<String> = Vec::new();
    for line in text.trim().replace(PAGE.0, PAGE.1).lines() {
        lines.push(String::new());
        for word in line.split_ascii_whitespace() {
            let last = lines.last_mut().expect("one was just added");
            let longer = if last.is_empty() {
                word.to_owned()
            } else {
                format!("{last} {word}")
            };
            if last.is_empty() || fits(&longer) {
                *last = longer;
            } else {
                lines.push(word.to_owned());
            }
        }
    }
    SchText {
        text: lines.join("\n").replace(PAGE.1, PAGE.0).into(),
        at: Point::ZERO,
        angle: 0.0,
        style,
        visible: true,
        boxed: None,
        src: None,
    }
}

/// Whether a text is set like the title of one of our blocks.
fn is_title(text: &SchText) -> bool {
    text.visible && text.style.bold && text.style.size.1 == TITLE && text.boxed.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_are_broken_where_the_block_ends() {
        let text = "VREF is 0.8 V, so R1 / R2 = 52.3 kΩ / 10 kΩ gives 5.0 V (datasheet, page 12).\nInput 7 to 12 V.";
        let narrow = note(text, 0);
        assert!(narrow.text.lines().count() > 2);
        assert!(size(&narrow).x <= NOTE_WIDTH);
        assert_eq!(note(text, 200).text.lines().count(), 2);
    }

    #[test]
    fn a_page_stays_with_its_number() {
        for words in 1..30 {
            let text = note(&format!("{}datasheet p. 26", "of ".repeat(words)), 0).text;
            assert!(!text.contains("p.\n") && text.ends_with("p. 26"), "{text}");
        }
    }
}

//! PDF drawings of a schematic and of a board, for reading, sharing and printing. Their lines stay lines and their texts
//! stay text, so they are sharp at any size and the words in them can be found.
//!
//! A sheet is drawn by `ecad-render` exactly as on screen, and a layer is what `ecad-fab` puts in its Gerber file.
//! Both are written with `krilla`.
//!
//! In reading order:
//! - `schematic`: every use of a sheet on a page, with bookmarks and links between the pages.
//! - `board`: layers of a board on one page or several.
//! - `copper`: the copper of one layer in the colours of its nets, for somebody who has to see what is what.
//! - `letters`: texts as real text in IBM Plex Sans Condensed.
//! - `pictures`: pictures from files.
//! - `shapes` and `ink`: lines and areas as paths of the PDF, and their colours.

mod board;
mod copper;
mod ink;
mod letters;
mod pictures;
mod schematic;
mod shapes;

use krilla::metadata::Metadata;

pub use board::{BoardLook, board};
pub use copper::{CopperLook, copper};
pub use schematic::{SheetLook, page_order, schematic};

/// What a PDF says about itself.
#[derive(Clone, Debug, Default)]
pub struct About {
    /// The name of the design.
    pub title: String,
    /// The program that made it.
    pub creator: String,
}

impl About {
    fn metadata(&self) -> Metadata {
        Metadata::new()
            .title(self.title.clone())
            .creator(self.creator.clone())
            .producer(self.creator.clone())
    }
}

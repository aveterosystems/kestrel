//! Datasheets and application notes: getting them, their text by page, and pictures of pages.
//!
//! Everything in a document is somebody else's words. It is handed over as a [`Quoted`], which says so when it is put
//! into words for a model.
//!
//! In reading order:
//! - `fetch`: getting a document from the web, if the caller allows it, and keeping it
//! - `document`: a PDF that is open: its title, its chapters, and the way to its text and pictures
//! - `text`: the words of a page in the order they are read in, with the rows of its tables
//! - `find`: the pages that say something about what is asked for
//! - `picture`: a page, or a part of it, as a PNG
//! - `quoted`: text of a document, marked as such
//! - `watch`: work that a hostile file could make last for ever
//! - `made`: small PDFs for the tests

mod document;
mod fetch;
mod find;
#[cfg(test)]
mod made;
mod picture;
mod quoted;
mod text;
mod watch;

pub use document::{Chapter, Document};
pub use fetch::{Kept, LINKS, Passage, Shelf, Web, gives_passages, host, passages, refuses};
pub use find::Found;
pub use picture::{Part, Picture};
pub use quoted::Quoted;

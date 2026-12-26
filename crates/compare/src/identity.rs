//! The uuid of an item, as its file gives it. KiCad's files before version 6 call it `tstamp`.

use ecad_kicad::Tree;
use ecad_model::{MADE, Source};

/// A version of a board: the board, and the file it was read from, which holds the uuids. Without a file, nothing
/// has a uuid and only what is the same in every respect is the same item.
#[derive(Clone, Copy)]
pub struct Version<'a> {
    pub board: &'a ecad_model::Board,
    pub tree: Option<&'a Tree>,
}

impl Version<'_> {
    /// `None` for something made in the app, which has no uuid until it is saved.
    pub(crate) fn uuid(&self, src: Source) -> Option<String> {
        let src = src.filter(|&n| n < MADE)?;
        let node = self.tree?.node(src)?;
        let uuid = node.get("uuid").or_else(|| node.get("tstamp"))?.arg(0)?;
        Some(uuid.text().into_owned())
    }
}

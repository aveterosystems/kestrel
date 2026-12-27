//! What a folder of footprints says, without the drawings.

use std::path::Path;

use ecad_kicad::{Error, Node, Tree};

use super::{FootprintEntry, each_once};

/// Reads the file of a footprint.
pub(super) fn read_footprint(path: &Path) -> Result<FootprintEntry, Error> {
    footprint_in(&Tree::read(path)?, path)
}

/// The same for the text of such a file, which would be at `path`.
pub(crate) fn footprint_in(tree: &Tree, path: &Path) -> Result<FootprintEntry, Error> {
    let root = tree.root();
    if !matches!(root.head(), b"footprint" | b"module") {
        return Err(Error::WrongKind {
            path: path.to_owned(),
            wanted: "footprint",
        });
    }
    let said = |name| root.get(name).and_then(|node: Node| node.arg(0));
    let text = |name| said(name).map(|word| word.text().trim().into()).unwrap_or_default();
    let numbers = root.all("pad").filter_map(|pad| pad.arg(0)).map(|number| number.text());
    Ok(FootprintEntry {
        // KiCad goes by the name of the file, whatever the file itself says.
        name: path.file_stem().unwrap_or_default().to_string_lossy().into(),
        description: text("descr"),
        tags: text("tags"),
        pads: each_once(numbers),
    })
}

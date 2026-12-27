//! Telling KiCad about the user's own library, by a line in each of its lists of libraries.
//!
//! These lists are KiCad's settings, so this is only done once the user has agreed. A copy of each list as it was stays
//! beside it.

use std::path::PathBuf;

use ecad_kicad::{KicadFolders, LibraryKind, ListedLibrary, Node, Tree, listed_libraries, quote, save};

use super::OwnLibrary;

/// Whether KiCad finds the user's own library.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
    Listed,
    /// It does not, and can be told.
    Missing,
    /// There is no KiCad here that was ever started, so there is no list.
    NoKicad,
}

impl OwnLibrary {
    /// Whether KiCad's own lists have the library's parts.
    pub fn listing(&self, folders: &KicadFolders) -> Listing {
        listing(&self.listed(), folders)
    }

    /// Whether KiCad's own list of blocks has the library's.
    pub fn listing_of_blocks(&self, folders: &KicadFolders) -> Listing {
        listing(&[(LibraryKind::Blocks, self.listed_blocks())], folders)
    }

    /// Adds the library's parts to KiCad's lists, and gives the copies of the lists as they were. Everything else in
    /// them stays as it is written.
    pub fn list_in_kicad(&self, folders: &KicadFolders) -> Result<Vec<PathBuf>, String> {
        list(&self.listed(), "My parts", folders)
    }

    /// The same for its blocks.
    pub fn list_blocks_in_kicad(&self, folders: &KicadFolders) -> Result<Vec<PathBuf>, String> {
        list(&[(LibraryKind::Blocks, self.listed_blocks())], "My blocks", folders)
    }
}

fn listing(own: &[(LibraryKind, ListedLibrary)], folders: &KicadFolders) -> Listing {
    if own
        .iter()
        .any(|(kind, _)| !folders.settings.join(kind.table()).is_file())
    {
        return Listing::NoKicad;
    }
    if own.iter().all(|(kind, own)| is_listed(*kind, own, folders)) {
        Listing::Listed
    } else {
        Listing::Missing
    }
}

/// Looks in the user's lists alone, which is what a project without its own has.
fn is_listed(kind: LibraryKind, own: &ListedLibrary, folders: &KicadFolders) -> bool {
    let listed = listed_libraries(&folders.settings, folders, kind);
    listed.iter().any(|library| library.path == own.path)
}

fn list(own: &[(LibraryKind, ListedLibrary)], what: &str, folders: &KicadFolders) -> Result<Vec<PathBuf>, String> {
    let mut changed = vec![];
    // All are made before any is written.
    for (kind, own) in own.iter().filter(|(kind, own)| !is_listed(*kind, own, folders)) {
        let file = folders.settings.join(kind.table());
        let mut tree = Tree::read(&file).map_err(|why| why.to_string())?;
        let root = tree.root();
        if !tree.repairs().is_empty() || !root.head().ends_with(b"_lib_table") {
            return Err("KiCad’s library table is damaged. Open it in KiCad first.".into());
        }
        let has_name = |line: Node| {
            let name = line.get("name").and_then(|name| name.arg(0));
            name.is_some_and(|name| name.text() == *own.name)
        };
        if root.all("lib").any(has_name) {
            return Err(format!("KiCad already has another library called {}.", own.name));
        }
        let path = own.path.to_string_lossy().replace('\\', "/");
        let line = format!(
            "(lib (name {})(type \"KiCad\")(uri {})(options \"\")(descr {}))",
            quote(&own.name),
            quote(&path),
            quote(what)
        );
        let root = root.id();
        tree.insert(root, None, &line).map_err(|why| why.to_string())?;
        changed.push((file, tree));
    }
    let saved = changed.iter().map(|(file, tree)| save(tree, file));
    let copies: Result<Vec<_>, _> = saved.map(|saved| saved.map(|saved| saved.backup)).collect();
    Ok(copies.map_err(|why| why.to_string())?.into_iter().flatten().collect())
}

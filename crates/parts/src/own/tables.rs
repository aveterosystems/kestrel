//! Telling KiCad about the user's own library, by a line in each of its two lists of libraries.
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
    /// Whether KiCad's own lists have the library.
    pub fn listing(&self, folders: &KicadFolders) -> Listing {
        let kinds = [LibraryKind::Symbols, LibraryKind::Footprints];
        if kinds.iter().any(|kind| !folders.settings.join(kind.table()).is_file()) {
            return Listing::NoKicad;
        }
        let is_listed = |(kind, own): &(LibraryKind, ListedLibrary)| {
            // The user's lists alone, which is what a project without its own has.
            let listed = listed_libraries(&folders.settings, folders, *kind);
            listed.iter().any(|library| library.path == own.path)
        };
        if self.listed().iter().all(is_listed) {
            Listing::Listed
        } else {
            Listing::Missing
        }
    }

    /// Adds the library to KiCad's lists, and gives the copies of the lists as they were. Everything else in them stays
    /// as it is written.
    pub fn list_in_kicad(&self, folders: &KicadFolders) -> Result<Vec<PathBuf>, String> {
        let mut changed = vec![];
        // Both are made before either is written.
        for (kind, own) in self.listed() {
            let listed = listed_libraries(&folders.settings, folders, kind);
            if listed.iter().any(|library| library.path == own.path) {
                continue;
            }
            let file = folders.settings.join(kind.table());
            let mut tree = Tree::read(&file).map_err(|why| why.to_string())?;
            let root = tree.root();
            if !tree.repairs().is_empty() || !root.head().ends_with(b"_lib_table") {
                return Err("KiCad’s list of libraries is damaged. Open it in KiCad first.".into());
            }
            let has_name = |line: Node| {
                let name = line.get("name").and_then(|name| name.arg(0));
                name.is_some_and(|name| name.text() == Self::NAME)
            };
            if root.all("lib").any(has_name) {
                return Err(format!("KiCad already has another library called {}.", Self::NAME));
            }
            let path = own.path.to_string_lossy().replace('\\', "/");
            let line = format!(
                "(lib (name {})(type \"KiCad\")(uri {})(options \"\")(descr \"My parts\"))",
                quote(Self::NAME),
                quote(&path)
            );
            let root = root.id();
            tree.insert(root, None, &line).map_err(|why| why.to_string())?;
            changed.push((file, tree));
        }
        let saved = changed.iter().map(|(file, tree)| save(tree, file));
        let copies: Result<Vec<_>, _> = saved.map(|saved| saved.map(|saved| saved.backup)).collect();
        Ok(copies.map_err(|why| why.to_string())?.into_iter().flatten().collect())
    }
}

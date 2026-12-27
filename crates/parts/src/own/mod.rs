//! The user's own library, for the parts that came from elsewhere and for blocks. It is in KiCad's format and in the
//! folders where KiCad proposes to keep such libraries.
//!
//! - this file: where it is
//! - [`add`]: putting a part in it
//! - [`tables`]: telling KiCad about it

mod add;
mod tables;
#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use ecad_kicad::{KicadFolders, LibraryKind, ListedLibrary};

pub use add::NotAdded;
pub use tables::Listing;

/// Where the parts of the user's own library are.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnLibrary {
    /// A file.
    pub symbols: PathBuf,
    /// Folders.
    pub footprints: PathBuf,
    pub models: PathBuf,
    /// Pieces of circuits with their layouts.
    pub blocks: PathBuf,
}

impl OwnLibrary {
    /// What projects call it.
    pub const NAME: &str = "My_parts";
    /// What they call its blocks.
    pub const BLOCKS: &str = "My_blocks";

    /// The one for the version of KiCad that these folders belong to. `None` when the system gives no home folder.
    pub fn of(folders: &KicadFolders) -> Option<Self> {
        let is_version = |name: &str| {
            name.split_once('.')
                .is_some_and(|(a, b)| a.parse::<u32>().is_ok() && b.parse::<u32>().is_ok())
        };
        let version = folders.settings.file_name().and_then(|name| name.to_str());
        let version = version.filter(|name| is_version(name)).unwrap_or("10.0");
        Some(Self::in_folder(&documents()?.join(version)))
    }

    /// The one in a folder with a folder for each kind of library.
    pub fn in_folder(folder: &Path) -> Self {
        let place = |kind: &str, end: &str| folder.join(kind).join(format!("{}.{end}", Self::NAME));
        Self {
            symbols: place("symbols", "kicad_sym"),
            footprints: place("footprints", "pretty"),
            models: place("3dmodels", "3dshapes"),
            blocks: folder.join("blocks").join(format!("{}.kicad_blocks", Self::BLOCKS)),
        }
    }

    /// It as a line of a table of libraries, for [`read_index`](crate::read_index).
    pub fn listed(&self) -> [(LibraryKind, ListedLibrary); 2] {
        let kinds = [
            (LibraryKind::Symbols, &self.symbols),
            (LibraryKind::Footprints, &self.footprints),
        ];
        kinds.map(|(kind, path)| (kind, line(Self::NAME, path)))
    }

    /// Its blocks as a line of KiCad's table of those.
    pub fn listed_blocks(&self) -> ListedLibrary {
        line(Self::BLOCKS, &self.blocks)
    }
}

fn line(name: &str, path: &Path) -> ListedLibrary {
    ListedLibrary {
        name: name.into(),
        path: path.to_owned(),
        is_kicads: true,
    }
}

/// The folder for the user's own files of all versions of KiCad.
fn documents() -> Option<PathBuf> {
    let folder = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let name = if cfg!(any(target_os = "macos", windows)) {
        "KiCad"
    } else {
        "kicad"
    };
    let base = folder("KICAD_DOCUMENTS_HOME").or_else(|| {
        if cfg!(target_os = "macos") {
            Some(folder("HOME")?.join("Documents"))
        } else if cfg!(windows) {
            Some(folder("USERPROFILE")?.join("Documents"))
        } else {
            folder("XDG_DATA_HOME").or_else(|| Some(folder("HOME")?.join(".local/share")))
        }
    })?;
    Some(base.join(name))
}

//! Where the libraries are.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use ecad_kicad::KicadFolders;
use ecad_parts::{OwnLibrary, Search, read_index};

use crate::settings;

/// Where the libraries are, and where what is known of them is kept.
#[derive(Clone, Debug)]
pub(crate) struct Places {
    pub folders: KicadFolders,
    /// The user's own parts. `None` when there is no home folder for them.
    pub own: Option<OwnLibrary>,
    /// The file for the index of all parts.
    pub index: PathBuf,
}

impl Places {
    /// Those of the KiCad on this computer. Without one, a project still has its own libraries.
    pub(crate) fn usual() -> Self {
        let folders = KicadFolders::installed().unwrap_or_else(|| Self::nowhere().folders);
        Self {
            own: OwnLibrary::of(&folders),
            folders,
            index: settings::cache("parts.json").unwrap_or_default(),
        }
    }

    /// Reads all that a project can use. What hasn't changed since the last time takes no time.
    pub(super) fn read(&self, project: &Path) -> Search {
        let own = self.own.as_ref().map(|own| own.listed()).into_iter().flatten();
        let index = read_index(project, &self.folders, &own.collect::<Vec<_>>(), &self.index);
        Search::new(Arc::new(index))
    }

    /// No libraries at all, and nothing kept.
    pub(crate) fn nowhere() -> Self {
        let nowhere = Path::new("/nowhere");
        Self {
            folders: KicadFolders {
                settings: nowhere.to_owned(),
                shared: nowhere.to_owned(),
            },
            own: None,
            index: nowhere.join("parts.json"),
        }
    }
}

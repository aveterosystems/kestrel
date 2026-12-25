//! Where the libraries are.

use std::path::{Path, PathBuf};

use ecad_kicad::KicadFolders;
use ecad_parts::OwnLibrary;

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
    pub(super) fn usual() -> Self {
        let folders = KicadFolders::installed().unwrap_or_else(|| Self::nowhere().folders);
        Self {
            own: OwnLibrary::of(&folders),
            folders,
            index: settings::cache("parts.json").unwrap_or_default(),
        }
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

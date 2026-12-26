//! Reading the earlier version and finding what differs, away from the window.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use ecad_compare::{Difference, board::Version, boards, schematics, versions};
use ecad_kicad::LoadedBoard;
use ecad_model::Schematic;

use crate::design::Design;

/// Where the earlier version is.
#[derive(Clone, Debug)]
pub(crate) enum From {
    /// A board, schematic or project file, with the others of the same name beside it.
    File(PathBuf),
    /// A version git keeps, with the words to call it by.
    Git(versions::Revision),
}

/// The earlier version, as it was read.
pub(crate) struct Earlier {
    /// For the user, such as `the version of 2026-12-24` or a file name.
    pub name: String,
    pub board: Option<LoadedBoard>,
    pub schematic: Option<Schematic>,
}

/// A folder for a copy of an earlier version, which goes away with this.
pub(crate) struct Scratch(pub PathBuf);

impl Scratch {
    pub(crate) fn new() -> Self {
        // Several versions may be read at once.
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        Self(std::env::temp_dir().join(format!("kestrel-version-{}-{number}", std::process::id())))
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Reads the earlier version of the board and schematic of the design. Says why, in words for the user, when there
/// is nothing to compare with.
pub(crate) fn read(design: &Design, from: &From) -> Result<Earlier, String> {
    let (board_file, top_sheet) = (
        design.demands.board_file.as_deref(),
        design.demands.top_sheet.as_deref(),
    );
    let mine = board_file.or(top_sheet).ok_or("Save the design before comparing.")?;
    let folder = Scratch::new();
    let (copy, name) = match from {
        From::File(path) => (None, file_name(path)),
        From::Git(revision) => {
            let copy = versions::copy_at(mine, &revision.id, &folder.0)?;
            (Some(copy), format!("the version of {}", revision.date))
        }
    };
    // The board and the top sheet stand side by side in the project's folder.
    let beside = |own: Option<&Path>, end: &str| -> Option<PathBuf> {
        let path = match (from, &copy) {
            (From::File(path), _) => path.with_extension(end),
            (From::Git(_), Some(copy)) => copy.with_file_name(own?.file_name()?),
            (From::Git(_), None) => return None,
        };
        path.exists().then_some(path)
    };
    let board = beside(board_file, "kicad_pcb").filter(|_| design.has_board);
    let sheet = beside(top_sheet, "kicad_sch").filter(|_| !design.schematic.instances.is_empty());
    let earlier = Earlier {
        board: board.and_then(|path| ecad_kicad::load_board(&path).ok()),
        schematic: sheet
            .and_then(|path| ecad_kicad::load_schematic(&path).ok())
            .map(|l| l.schematic),
        name,
    };
    if earlier.board.is_none() && earlier.schematic.is_none() {
        return Err("No board or schematic there to compare with.".to_owned());
    }
    Ok(earlier)
}

/// Everything that differs between the earlier version and the design as it is now.
pub(crate) fn differences(design: &Design, earlier: &Earlier) -> Vec<Difference> {
    let mut all = Vec::new();
    if let (Some(before), true) = (&earlier.board, design.has_board) {
        let now = Version {
            board: &design.board,
            tree: design.file.as_deref().map(|file| file.tree()),
        };
        all.extend(boards(
            Version {
                board: &before.board,
                tree: Some(&before.tree),
            },
            now,
        ));
    }
    if let Some(before) = &earlier.schematic {
        all.extend(schematics(before, &design.schematic));
    }
    all
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

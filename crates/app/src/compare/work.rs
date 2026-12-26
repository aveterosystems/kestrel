//! Reading the earlier version and finding what differs, away from the window.

use std::path::{Path, PathBuf};

use ecad_compare::{Difference, board::Version, boards, earlier, schematics};
use ecad_kicad::LoadedBoard;
use ecad_model::Schematic;

use crate::design::Design;

/// Where the earlier version is.
#[derive(Clone, Debug)]
pub(super) enum From {
    /// A board, schematic or project file, with the others of the same name beside it.
    File(PathBuf),
    /// A version git keeps, with the words to call it by.
    Git(earlier::Revision),
}

/// The earlier version, as it was read.
pub(super) struct Earlier {
    /// For the user, such as `the version of 2026-12-24` or a file name.
    pub name: String,
    pub board: Option<LoadedBoard>,
    pub schematic: Option<Schematic>,
}

/// Reads the earlier version of the board and schematic of the design. Says why, in words for the user, when there
/// is nothing to compare with.
pub(super) fn read(design: &Design, from: &From) -> Result<Earlier, String> {
    let (board_file, top_sheet) = (
        design.demands.board_file.as_deref(),
        design.demands.top_sheet.as_deref(),
    );
    let mine = board_file
        .or(top_sheet)
        .ok_or("Save the design first, then compare it.")?;
    let folder = std::env::temp_dir().join(format!("kestrel-compare-{}", std::process::id()));
    let (copy, name) = match from {
        From::File(path) => (None, file_name(path)),
        From::Git(revision) => {
            let _ = std::fs::remove_dir_all(&folder);
            let copy = earlier::copy_at(mine, &revision.id, &folder)?;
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
    if copy.is_some() {
        let _ = std::fs::remove_dir_all(&folder);
    }
    if earlier.board.is_none() && earlier.schematic.is_none() {
        return Err("There is no board or schematic there to compare with.".to_owned());
    }
    Ok(earlier)
}

/// Everything that differs between the earlier version and the design as it is now.
pub(super) fn differences(design: &Design, earlier: &Earlier) -> Vec<Difference> {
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

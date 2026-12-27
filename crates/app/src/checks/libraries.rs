//! The libraries that the footprints of a board come from.

use std::sync::{Arc, Mutex, PoisonError};

use ecad_check::drc::{Kind, Progress};
use ecad_kicad::{FootprintFiles, KicadFolders};
use ecad_model::{DesignSettings, LibraryFootprints, Severity};

use crate::design::Design;

const NO_KICAD: &str = "KiCad isn't installed, so footprints weren't compared with their libraries.";

/// Reads the footprints of the board in their libraries, but for those in `files`, which are read already. `None`
/// when the project does not want them compared, when there is no KiCad, and when it was stopped.
pub(super) fn read(
    design: &Design,
    files: &Mutex<FootprintFiles>,
    progress: &Progress,
) -> Option<Arc<LibraryFootprints>> {
    let board = design.demands.board_file.as_ref().filter(|_| is_wanted(design))?;
    let folders = KicadFolders::installed()?;
    // Whatever went wrong while someone else had it, the files in it are sound.
    let mut files = files.lock().unwrap_or_else(PoisonError::into_inner);
    let wanted: Vec<_> = design.board.footprints.iter().map(|f| f.library.clone()).collect();
    let layers = &design.board.layers;
    let mut found = files.find(board, layers, &wanted, &folders, &|| progress.is_stopped())?;
    design.made.add_footprints(&mut found, layers, &wanted);
    Some(Arc::new(found))
}

/// Names the libraries that nothing was compared with.
pub(super) fn unread(design: &Design, settings: &DesignSettings) -> Vec<String> {
    let is_from_library = |id: &str| id.split_once(':').is_some_and(|(library, _)| !library.is_empty());
    let mut footprints = design.board.footprints.iter();
    if design.demands.board_file.is_none() || !is_wanted(design) || !footprints.any(|f| is_from_library(&f.library)) {
        return vec![];
    }
    let Some(found) = &settings.library_footprints else {
        return vec![NO_KICAD.to_owned()];
    };
    let note = |name| format!("Couldn't read the library {name}. Items from it weren't compared.");
    found.unread.iter().map(note).collect()
}

fn is_wanted(design: &Design) -> bool {
    let checks = design.check_settings();
    let kinds = [Kind::LibraryMissing, Kind::LibraryMismatch];
    kinds.iter().any(|kind| kind.severity_in(&checks) != Severity::Ignore)
}

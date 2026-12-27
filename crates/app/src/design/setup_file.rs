//! The simulation setup beside the project. Its loads belong to the board and are written when that is saved. The rest of
//! it, such as the air, is written soon after it changes.

use std::{
    fs,
    io::{self, ErrorKind},
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use ecad_actions::loads::loads_of;
use ecad_model::Board;
use ecad_sim::Setup;

use super::project_file::write_whole;

pub(crate) const ENDING: &str = "simulation.json";

/// Both halves are written by whoever has changed them, each after reading the other, and one waits for the other.
static WRITING: Mutex<()> = Mutex::new(());

/// Where the file belongs, for any file of a project.
pub(crate) fn beside(path: &Path) -> PathBuf {
    path.with_extension(ENDING)
}

/// What the file says. Nothing is set up when there is none.
pub(super) fn read(file: &Path) -> Result<Setup, String> {
    match fs::read_to_string(file) {
        Ok(text) => Setup::from_json(&text),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Setup::default()),
        Err(e) => Err(format!("Couldn't read the simulation setup: {e}.")),
    }
}

/// The text of the file with the loads of a board. `None` when it has them already, or can't be read, as it's left alone
/// then and the user was told so.
pub(crate) fn text(board: &Board, file: &Path) -> Option<String> {
    let mut setup = read(file).ok()?;
    let loads = loads_of(board);
    if setup.loads() == loads {
        return None;
    }
    setup.set_loads(loads);
    Some(setup.to_json())
}

/// Writes the loads of a board into the file.
pub(super) fn save_loads(board: &Board, file: &Path) -> io::Result<()> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    text(board, file).map_or(Ok(()), |text| write_whole(text.as_bytes(), file))
}

/// Writes all but the loads into the file, which keeps those it has.
pub(crate) fn save_rest(setup: &Setup, file: &Path) -> io::Result<()> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut whole = setup.clone();
    whole.set_loads(read(file).map_err(io::Error::other)?.loads());
    write_whole(whole.to_json().as_bytes(), file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::example;

    #[test]
    fn the_loads_and_the_rest_are_written_each_by_itself() {
        let file = std::env::temp_dir().join(format!("ecad-setup-{}.{ENDING}", std::process::id()));
        let _ = fs::remove_file(&file);
        let design = example::design();
        let mut setup = design.setup.clone();
        setup.air.ambient_c = 40.;
        save_rest(&setup, &file).unwrap();
        let there = read(&file).unwrap();
        assert!(there.loads().is_empty(), "nobody has saved the board");
        assert_eq!(there.air.ambient_c, 40.);
        save_loads(&design.board, &file).unwrap();
        assert_eq!(read(&file).unwrap(), setup);
        assert_eq!(text(&design.board, &file), None);
        save_rest(&Setup::default(), &file).unwrap();
        assert_eq!(read(&file).unwrap().loads(), setup.loads());
        // One that can't be read is never written over.
        fs::write(&file, "{").unwrap();
        assert_eq!(text(&design.board, &file), None);
        save_loads(&design.board, &file).unwrap();
        assert!(save_rest(&setup, &file).is_err());
        assert_eq!(fs::read_to_string(&file).unwrap(), "{");
        let _ = fs::remove_file(&file);
    }
}

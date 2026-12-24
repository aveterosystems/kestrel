//! Where the files of each design went, and which of the files there are ours.

use std::path::{Path, PathBuf};

use ecad_fab::{Sums, Target};
use serde::{Deserialize, Serialize};

/// How many designs and how many targets are remembered.
const MOST: usize = 20;

/// The newest stand first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Places {
    chosen: Vec<Chosen>,
    written: Vec<Written>,
}

/// Where the user wants the files of one design.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Chosen {
    /// The board's file, or nothing for the example.
    design: PathBuf,
    folder: Option<PathBuf>,
    zip: Option<PathBuf>,
}

/// What exports have left in a folder or as a zip file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Written {
    target: PathBuf,
    sums: Sums,
}

impl Places {
    /// Where the files of a board go: where the user said, or else beside the board. A design without a file has an
    /// empty path, and then the user has to say.
    pub(super) fn target(&self, board: &Path, name: &str, zip: bool) -> Option<Target> {
        let chosen = self.chosen.iter().find(|chosen| chosen.design == board);
        let beside = |name: &str| (board != Path::new("")).then(|| board.with_file_name(name));
        if zip {
            let path = chosen.and_then(|chosen| chosen.zip.clone());
            path.or_else(|| beside(&format!("{name}-fab.zip"))).map(Target::Zip)
        } else {
            let path = chosen.and_then(|chosen| chosen.folder.clone());
            path.or_else(|| beside("fab")).map(Target::Folder)
        }
    }

    /// Remembers where the user wants the files of a board.
    pub(super) fn choose(&mut self, board: &Path, target: &Target) {
        let at = self.chosen.iter().position(|chosen| chosen.design == board);
        let mut chosen = at.map(|at| self.chosen.remove(at)).unwrap_or_default();
        chosen.design = board.to_owned();
        match target {
            Target::Folder(path) => chosen.folder = Some(path.clone()),
            Target::Zip(path) => chosen.zip = Some(path.clone()),
        }
        self.chosen.insert(0, chosen);
        self.chosen.truncate(MOST);
    }

    /// What the files of earlier exports to a target are known by.
    pub(super) fn sums(&self, target: &Target) -> Sums {
        let written = self.written.iter().find(|written| written.target == path_of(target));
        written.map(|written| written.sums.clone()).unwrap_or_default()
    }

    /// Remembers the files that were just written. Those that are left from before stay known.
    pub(super) fn wrote(&mut self, target: &Target, sums: &Sums) {
        let mut all = self.sums(target);
        all.extend(sums.clone());
        self.written.retain(|written| written.target != path_of(target));
        let target = path_of(target).to_owned();
        self.written.insert(0, Written { target, sums: all });
        self.written.truncate(MOST);
    }
}

pub(super) fn path_of(target: &Target) -> &Path {
    match target {
        Target::Folder(path) | Target::Zip(path) => path,
    }
}

/// The name of the folder or the zip file.
pub(super) fn name_of(target: &Target) -> String {
    let path = path_of(target);
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_and_sums_are_kept_for_each_board_and_come_back() {
        let mut places = Places::default();
        let (board, other) = (Path::new("/a/one.kicad_pcb"), Path::new("/b/two.kicad_pcb"));
        let folder = |path: &str| Some(Target::Folder(path.into()));
        assert_eq!(places.target(board, "one", false), folder("/a/fab"));
        assert_eq!(
            places.target(board, "one", true),
            Some(Target::Zip("/a/one-fab.zip".into()))
        );
        assert_eq!(places.target(Path::new(""), "example", false), None);

        let chosen = Target::Folder("/c".into());
        places.choose(board, &chosen);
        places.wrote(&chosen, &[("a.gbr".to_owned(), 7)].into());
        places.wrote(&chosen, &[("b.gbr".to_owned(), 8)].into());
        let text = serde_json::to_string(&places).unwrap();
        let places: Places = serde_json::from_str(&text).unwrap();
        assert_eq!(places.target(board, "one", false), Some(chosen.clone()));
        assert_eq!(places.target(other, "two", false), folder("/b/fab"));
        // Files that an export with fewer kinds of files leaves are still ours.
        assert_eq!(places.sums(&chosen).len(), 2);
    }
}

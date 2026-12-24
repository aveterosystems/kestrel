//! Finding the copies of a board that were left behind.

use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{
    design::board_file::Stamp,
    editing::recovery::copy::{About, RecoveryCopy},
};

/// How long something that is not a whole copy may still be one that is being made.
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The newest copy of the board in this file that nobody is working on.
///
/// shortcut: copies of projects that are never opened again stay, clear them after some months once they add up.
pub(super) fn find(root: &Path, path: &Path) -> Option<RecoveryCopy> {
    let path = real(path);
    let now = Stamp::of(&path);
    let folders = fs::read_dir(root).ok()?.filter_map(|e| Some(e.ok()?.path()));
    let mut found: Vec<RecoveryCopy> = folders
        .filter_map(|folder| {
            let copy = RecoveryCopy::left_behind(folder.clone());
            if copy.is_none() {
                clear(&folder);
            }
            copy.filter(|c| is_of(&c.about, &path, now))
        })
        .collect();
    found.sort_by_key(|c| Reverse(c.written()));
    found.into_iter().next()
}

/// The place a file has whatever links lead to it.
pub(super) fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// Whether a copy belongs to a file: the one it names, or if that is gone, one that must be the same one moved.
fn is_of(about: &About, path: &Path, now: Option<Stamp>) -> bool {
    if about.path == path {
        return true;
    }
    let (Some(then), Some(now)) = (about.stamp, now) else {
        return false;
    };
    let alike = then == now || about.path.file_name() == path.file_name() && then.length == now.length;
    alike && matches!(about.path.try_exists(), Ok(false))
}

/// Removes what a crash left of a copy that never had a whole board in it.
fn clear(folder: &Path) {
    let written = |p: &Path| fs::metadata(p).ok()?.modified().ok();
    let old = written(folder).is_some_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age > A_DAY));
    if old && !folder.join("board.kicad_pcb").exists() {
        let _ = fs::remove_dir_all(folder);
    }
}

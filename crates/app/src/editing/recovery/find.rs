//! Finding the copies of a project that were left behind.

use std::{
    cmp::Reverse,
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{
    design::board_file::Stamp,
    editing::recovery::copy::{About, Kept, RecoveryCopy},
};

/// How long something that is not a whole copy may still be one that is being made.
const A_DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// The newest copy of the project with this file that nobody is working on.
///
/// shortcut: copies of projects that are never opened again stay, clear them after some months once they add up.
pub(super) fn find(root: &Path, path: &Path) -> Option<RecoveryCopy> {
    let folders = fs::read_dir(root).ok()?.filter_map(|e| Some(e.ok()?.path()));
    let mut found: Vec<RecoveryCopy> = folders
        .filter_map(|folder| {
            let copy = RecoveryCopy::left_behind(folder.clone());
            if copy.is_none() {
                clear(&folder);
            }
            copy.and_then(|copy| belonging(copy, path))
        })
        .collect();
    found.sort_by_key(|c| Reverse(c.written()));
    found.into_iter().next()
}

/// The place a file has whatever links lead to it.
fn real(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// The copy if it belongs to a file: the one it names, or if that is gone, one that must be the same one moved. Then
/// its files belong beside that.
fn belonging(mut copy: RecoveryCopy, path: &Path) -> Option<RecoveryCopy> {
    let About { path: then, files, .. } = &mut copy.about;
    if real(then) != real(path) {
        if !matches!(then.try_exists(), Ok(false)) || !files.iter().any(|file| is_moved(file, then, path)) {
            return None;
        }
        for file in files {
            file.path = beside(&file.path, then, path)?;
        }
        *then = path.to_owned();
    }
    Some(copy)
}

/// Where a file of a project is once the file `then` of it is `now`.
fn beside(file: &Path, then: &Path, now: &Path) -> Option<PathBuf> {
    if file == then {
        return Some(now.to_owned());
    }
    Some(now.parent()?.join(file.strip_prefix(then.parent()?).ok()?))
}

/// Whether a file is in its new place just as it was when the copy was made.
fn is_moved(file: &Kept, then: &Path, now: &Path) -> bool {
    let there = beside(&file.path, then, now);
    let (Some(was), Some(there)) = (file.stamp, there) else {
        return false;
    };
    let same_name = file.path.file_name() == there.file_name();
    Stamp::of(&there).is_some_and(|now| was == now || same_name && was.length == now.length)
}

/// Removes what a crash left of a copy that never was a whole one.
fn clear(folder: &Path) {
    let written = |p: &Path| fs::metadata(p).ok()?.modified().ok();
    let old = written(folder).is_some_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age > A_DAY));
    if old && !folder.join("about.json").exists() {
        let _ = fs::remove_dir_all(folder);
    }
}

//! Putting files in a folder, all of them or none.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{File, go_on};
use crate::progress::Progress;

/// Endings of files a board maker would take for part of the set.
const ENDINGS: [&str; 3] = ["gbr", "drl", "gbrjob"];

/// Writes the files, and gives the names of others in the folder that could be taken for part of the
/// set.
pub(super) fn write(folder: &Path, files: &[File], progress: &Progress) -> io::Result<Vec<String>> {
    let is_new = !folder.exists();
    // Beside or inside the folder, so moving never copies.
    let draft = Draft::new(if is_new {
        beside(folder)?
    } else {
        folder.join(part_name())
    })?;
    for file in files {
        go_on(progress)?;
        fs::write(draft.0.join(&file.name), &file.contents)?;
    }
    if is_new {
        fs::rename(&draft.0, folder)?;
        return Ok(vec![]);
    }
    let old = draft.0.join("old");
    fs::create_dir(&old)?;
    let names: Vec<&str> = files.iter().map(|f| f.name.as_str()).collect();
    swap(folder, &draft.0, &old, &names)?;
    fs::remove_dir_all(&old)?;
    others(folder, &names)
}

/// A name for a file or folder that is not finished.
fn part_name() -> OsString {
    format!(".part-{}", std::process::id()).into()
}

/// A place next to a path to prepare it in. The folder they are in is made if it is not there.
pub(super) fn beside(path: &Path) -> io::Result<PathBuf> {
    let Some(name) = path.file_name() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "there is no name to write to",
        ));
    };
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut hidden = OsString::from(".");
    hidden.push(name);
    hidden.push(part_name());
    Ok(path.with_file_name(hidden))
}

/// A folder that goes when the work ends, whether or not that went well.
struct Draft(PathBuf);

impl Draft {
    fn new(path: PathBuf) -> io::Result<Self> {
        match fs::remove_dir_all(&path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => fs::create_dir(&path)?,
        }
        Ok(Self(path))
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        // Replaced files that could not be put back are still in here, and then all of it stays.
        let old = self.0.join("old");
        let _ = fs::remove_dir(&old);
        if !old.exists() {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// Moves the new files in and the ones they replace out. On an error everything goes back.
pub(super) fn swap(folder: &Path, new: &Path, old: &Path, names: &[&str]) -> io::Result<()> {
    let mut done = 0;
    let result = names.iter().try_for_each(|name| {
        if folder.join(name).exists() {
            fs::rename(folder.join(name), old.join(name))?;
        }
        done += 1;
        fs::rename(new.join(name), folder.join(name))
    });
    let Err(error) = result else { return Ok(()) };
    for name in &names[..done] {
        // The first error is the one worth telling.
        let _ = fs::remove_file(folder.join(name));
        if old.join(name).exists() {
            let _ = fs::rename(old.join(name), folder.join(name));
        }
    }
    Err(error)
}

fn others(folder: &Path, names: &[&str]) -> io::Result<Vec<String>> {
    let mut out = vec![];
    for entry in fs::read_dir(folder)? {
        let name = entry?.file_name().to_string_lossy().into_owned();
        let ending = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
        if ENDINGS.contains(&&*ending) && !names.contains(&&*name) {
            out.push(name);
        }
    }
    out.sort();
    Ok(out)
}

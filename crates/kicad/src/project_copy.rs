//! Copying a whole project under a new name, so that KiCad opens the copy like the original.
//!
//! As KiCad does it: everything in the project's folder goes along, the files named after the project get the new
//! name, and so does the project where the sheets name it, as they keep the references of their symbols by it.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use crate::{Error, quote};

/// The files that go by the name of their project.
const NAMED: [&str; 7] = [
    "kicad_pro",
    "kicad_prl",
    "kicad_pcb",
    "kicad_sch",
    "kicad_dru",
    "simulation.json",
    "kestrel",
];

/// Everything that a copy of a project takes along.
#[derive(Clone, Debug)]
pub struct ProjectFiles {
    folder: PathBuf,
    name: String,
    /// From the folder on.
    files: Vec<PathBuf>,
    /// How long they are together.
    pub bytes: u64,
}

impl ProjectFiles {
    /// Finds the files of the project that one of them belongs to.
    pub fn beside(file: &Path) -> Result<Self, Error> {
        let folder = fs::canonicalize(file).map_err(|e| Error::file(file, e))?;
        let folder = folder.parent().unwrap_or(Path::new("")).to_owned();
        let mut found = Self {
            name: file.file_stem().unwrap_or_default().to_string_lossy().into_owned(),
            files: vec![],
            bytes: 0,
            folder: folder.clone(),
        };
        // A link may lead back to a folder it is in.
        let (mut left, mut seen) = (vec![folder], HashSet::new());
        while let Some(folder) = left.pop() {
            let fail = |e| Error::file(&folder, e);
            if !seen.insert(fs::canonicalize(&folder).map_err(fail)?) {
                continue;
            }
            for entry in fs::read_dir(&folder).map_err(fail)? {
                let path = entry.map_err(fail)?.path();
                if stays_behind(&path) {
                    continue;
                }
                let about = match fs::metadata(&path) {
                    Ok(about) => about,
                    // A link to nothing.
                    Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                    Err(e) => return Err(Error::file(&path, e)),
                };
                if about.is_dir() {
                    left.push(path);
                } else {
                    found.bytes += about.len();
                    found.files.extend(path.strip_prefix(&found.folder).map(Path::to_owned));
                }
            }
        }
        Ok(found)
    }

    pub fn count(&self) -> usize {
        self.files.len()
    }

    /// Makes the copy in a new folder with the name of the new project. `edited` are files with what they are to
    /// hold, where that is not what they hold now. Nothing is left behind when it fails.
    pub fn copy_to(&self, folder: &Path, edited: Vec<(PathBuf, Vec<u8>)>) -> Result<(), Error> {
        let there = |e: io::ErrorKind| Error::file(folder, e.into());
        let name = folder
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or_else(|| there(io::ErrorKind::InvalidFilename))?;
        if fs::symlink_metadata(folder).is_ok() {
            return Err(there(io::ErrorKind::AlreadyExists));
        }
        let unfinished = folder.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
        fs::create_dir(&unfinished).map_err(|e| Error::file(folder, e))?;
        let done = self
            .fill(&unfinished, folder, name, self.inside(edited)?)
            .and_then(|()| fs::rename(&unfinished, folder).map_err(|e| Error::file(folder, e)));
        if done.is_err() {
            let _ = fs::remove_dir_all(&unfinished);
        }
        done
    }

    /// Edited files by where they are from the project's folder on.
    fn inside(&self, edited: Vec<(PathBuf, Vec<u8>)>) -> Result<BTreeMap<PathBuf, Vec<u8>>, Error> {
        let place = |(path, text): (PathBuf, Vec<u8>)| {
            // It need not be there yet, but the folder it goes into is.
            let folder = fs::canonicalize(path.parent().unwrap_or(Path::new(""))).map_err(|e| Error::file(&path, e))?;
            let whole = folder.join(path.file_name().unwrap_or_default());
            let whole = fs::canonicalize(&whole).unwrap_or(whole);
            let inside = whole.strip_prefix(&self.folder);
            let inside = inside.map_err(|_| Error::Outside(path.to_string_lossy().into()))?;
            Ok((inside.to_owned(), text))
        };
        edited.into_iter().map(place).collect()
    }

    /// Puts every file into `to`, which will be `folder` in the end.
    fn fill(&self, to: &Path, folder: &Path, name: &str, mut edited: BTreeMap<PathBuf, Vec<u8>>) -> Result<(), Error> {
        let mut taken = HashSet::new();
        let new = edited.keys().filter(|file| !self.files.contains(file));
        let new: Vec<PathBuf> = new.cloned().collect();
        for file in self.files.iter().chain(&new) {
            let (from, new) = (self.folder.join(file), self.renamed(file, name));
            // The folder may hold another project of just that name. Not all systems tell capitals apart.
            if !taken.insert(new.to_string_lossy().to_lowercase()) {
                return Err(Error::file(&folder.join(new), io::ErrorKind::AlreadyExists.into()));
            }
            let to = to.join(&new);
            let place = |e| Error::file(&folder.join(&new), e);
            fs::create_dir_all(to.parent().unwrap_or(Path::new(""))).map_err(place)?;
            let edited = edited.remove(file);
            if edited.is_none() && !names_things(file) {
                fs::copy(&from, &to).map_err(place)?;
                continue;
            }
            let bytes = edited.map_or_else(|| fs::read(&from), Ok);
            let text = bytes.and_then(|b| String::from_utf8(b).map_err(io::Error::other));
            let text = text.map_err(|e| Error::file(&from, e))?;
            let text = self.with_new_names(file, text, folder, name)?;
            let written = File::create(&to).and_then(|mut f| f.write_all(text.as_bytes()).and_then(|()| f.sync_all()));
            written.map_err(place)?;
        }
        Ok(())
    }

    fn renamed(&self, file: &Path, name: &str) -> PathBuf {
        let kind = file
            .to_str()
            .and_then(|f| f.strip_prefix(&self.name)?.strip_prefix('.'));
        match kind.filter(|kind| NAMED.contains(kind)) {
            Some(kind) => format!("{name}.{kind}").into(),
            None => file.to_owned(),
        }
    }

    /// The text of a file in which the project goes by its new name, and what is outside its folder is still found.
    fn with_new_names(&self, file: &Path, text: String, folder: &Path, name: &str) -> Result<String, Error> {
        let kind = kind_of(file);
        let old = plain(&self.folder);
        let mut text = text.replace("\"${KIPRJMOD}/../", &format!("\"{old}/../"));
        if kind == "kicad_sch" {
            let project = |name: &str| format!("(project {}", quote(name));
            text = text.replace(&project(&self.name), &project(name));
            self.check_sheets(file, &text)?;
        } else if kind == "kicad_pro" || kind == "kicad_prl" {
            let key = "\"page_layout_descr_file\": \"";
            text = text.replace(&format!("{key}../"), &format!("{key}{old}/../"));
            for kind in NAMED {
                let file = |name: &str| quote(&format!("{name}.{kind}"));
                text = text.replace(&file(&self.name), &file(name));
            }
        } else if is_table(file) {
            text = text.replace(&format!("\"{old}/"), &format!("\"{}/", plain(folder)));
        }
        Ok(text)
    }

    /// A sheet from outside of the folder would be missing in the copy, or be shared with the original.
    fn check_sheets(&self, file: &Path, text: &str) -> Result<(), Error> {
        let names = ["\"Sheetfile\" \"", "\"Sheet file\" \""];
        let sheets = names.iter().flat_map(|name| text.split(name).skip(1));
        for sheet in sheets.filter_map(|rest| rest.split('"').next()) {
            let place = file.parent().unwrap_or(Path::new("")).join(sheet);
            if !is_inside(&place) {
                return Err(Error::Outside(sheet.into()));
            }
        }
        Ok(())
    }
}

/// Whether a path from the project's folder on stays in there.
fn is_inside(path: &Path) -> bool {
    let mut depth = 0;
    path.components().all(|part| {
        depth += match part {
            Component::Normal(_) => 1,
            Component::CurDir => 0,
            Component::ParentDir => -1,
            Component::RootDir | Component::Prefix(_) => return false,
        };
        depth >= 0
    })
}

/// What belongs to the original alone: hidden files, locks, copies that KiCad keeps, and what it can make anew.
fn stays_behind(path: &Path) -> bool {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with(['.', '~', '#'])
        || name.starts_with("_autosave-")
        || name.ends_with("-bak")
        || name.ends_with("-backups")
        || name == "fp-info-cache"
}

fn kind_of(file: &Path) -> &str {
    file.extension().and_then(|e| e.to_str()).unwrap_or_default()
}

fn is_table(file: &Path) -> bool {
    file.to_string_lossy().ends_with("lib-table")
}

/// Whether a file may hold the name of the project or places outside of it.
fn names_things(file: &Path) -> bool {
    ["kicad_pro", "kicad_prl", "kicad_sch", "kicad_pcb"].contains(&kind_of(file)) || is_table(file)
}

/// A folder as KiCad writes it inside a string.
fn plain(folder: &Path) -> String {
    // Windows marks whole paths, and those on another computer with one mark more.
    let path = folder.to_string_lossy().replace(r"\\?\UNC\", r"\\");
    let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
    let quoted = quote(&path.replace('\\', "/"));
    quoted[1..quoted.len() - 1].to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_are_written_as_kicad_writes_them() {
        let written = |path: &str| plain(Path::new(path));
        assert_eq!(written(r"\\?\C:\boards\a"), "C:/boards/a");
        assert_eq!(written(r"\\?\UNC\office\boards\a"), "//office/boards/a");
        assert_eq!(written("/boards/a \"b\""), "/boards/a \\\"b\\\"");
    }
}

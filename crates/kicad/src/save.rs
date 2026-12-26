//! Saving so that a crash, a full disk or a newer KiCad never costs a file.

use std::fs::{self, File, OpenOptions, Permissions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::tree::head_and_version;
use crate::versions::known_version;
use crate::{Error, Tree};

/// Who has a file open in KiCad.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Lock {
    pub path: PathBuf,
    pub user: Option<String>,
    pub host: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    /// The version that was there before, if there was one.
    pub backup: Option<PathBuf>,
    /// KiCad has the file open, and may write over what was saved.
    pub lock: Option<Lock>,
}

/// KiCad's lock on a file, if there is one. The lock is only ever read.
pub fn lock_on(path: &Path) -> Option<Lock> {
    let name = path.file_name()?.to_str()?;
    let lock = path.with_file_name(format!("~{name}.lck"));
    if !lock.try_exists().unwrap_or(false) {
        return None;
    }
    let who: serde_json::Value = fs::read(&lock)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let field = |key: &str| who.get(key).and_then(|v| v.as_str()).map(str::to_owned);
    Some(Lock {
        user: field("username"),
        host: field("hostname"),
        path: lock,
    })
}

fn refuse_newer(head: &[u8], version: u32, path: &Path) -> Result<(), Error> {
    match known_version(head) {
        Some(known) if version > known => Err(Error::Newer {
            path: path.to_owned(),
            version,
        }),
        _ => Ok(()),
    }
}

/// Writes the file with its edits beside the target, keeps the previous version with `-bak` after
/// its name as KiCad does, and only then puts the new one in place.
pub fn save(tree: &Tree, path: &Path) -> Result<Saved, Error> {
    let fail = |e| Error::file(path, e);
    let target = behind_links(path).map_err(fail)?;
    refuse_newer(tree.root().head(), tree.version(), path)?;
    let previous = Previous::read(&target).map_err(fail)?;
    let permissions = previous.as_ref().map(|p| &p.permissions);
    if permissions.is_some_and(Permissions::readonly) {
        return Err(Error::ReadOnly(path.to_owned()));
    }
    let mut backup = None;
    if let Some(previous) = &previous {
        // A newer KiCad may have saved the file since it was read here.
        let (head, version) = head_and_version(&previous.bytes);
        refuse_newer(head, version, path)?;
        // The backup goes in by a rename too, so the last good one is never half written over.
        let kept = with_ending(&target, "-bak");
        put_in_place(&previous.bytes, &kept, &target, permissions).map_err(fail)?;
        backup = Some(kept);
    }
    put_in_place(&tree.to_bytes(), &target, &target, permissions).map_err(fail)?;
    // The rename itself lasts once the folder is written. Not every system lets a folder be opened.
    if let Some(folder) = target.parent()
        && let Ok(folder) = File::open(folder)
    {
        let _ = folder.sync_all();
    }
    Ok(Saved {
        backup,
        lock: lock_on(&target),
    })
}

/// Puts other bytes in a file, or in a new one, so that there is never half a file under its name.
pub(crate) fn write_over(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let fail = |e| Error::file(path, e);
    let target = behind_links(path).map_err(fail)?;
    let permissions = fs::metadata(&target).ok().map(|about| about.permissions());
    if permissions.as_ref().is_some_and(Permissions::readonly) {
        return Err(Error::ReadOnly(path.to_owned()));
    }
    put_in_place(bytes, &target, &target, permissions.as_ref()).map_err(fail)
}

/// The file as it was before it is saved.
struct Previous {
    bytes: Vec<u8>,
    permissions: Permissions,
}

impl Previous {
    /// `None` when there is no such file yet.
    fn read(path: &Path) -> io::Result<Option<Self>> {
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let permissions = fs::metadata(path)?.permissions();
        Ok(Some(Self { bytes, permissions }))
    }
}

/// Saving through a link must change the file it points to and leave the link.
fn behind_links(path: &Path) -> io::Result<PathBuf> {
    match fs::canonicalize(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(path.to_owned()),
        found => found,
    }
}

fn with_ending(path: &Path, ending: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_owned();
    name.push(ending);
    path.with_file_name(name)
}

/// Writes a temporary file beside `target` and gives it the name `to`, so that there is never half
/// a file under that name.
fn put_in_place(bytes: &[u8], to: &Path, target: &Path, permissions: Option<&Permissions>) -> io::Result<()> {
    let temporary = with_ending(target, &format!(".{}.tmp", std::process::id()));
    let mut file = OpenOptions::new().write(true).create_new(true).open(&temporary)?;
    let written = file.write_all(bytes).and_then(|()| file.sync_all());
    drop(file);
    written
        .and_then(|()| permissions.map_or(Ok(()), |p| fs::set_permissions(&temporary, p.clone())))
        .and_then(|()| fs::rename(&temporary, to))
        .inspect_err(|_| {
            let _ = fs::remove_file(&temporary);
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let path = std::env::temp_dir().join(format!("ecad-save-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn names(&self) -> Vec<String> {
            let files = fs::read_dir(&self.0).unwrap();
            let mut names: Vec<_> = files.map(|f| f.unwrap().file_name().into_string().unwrap()).collect();
            names.sort();
            names
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const OLD: &str = "(kicad_pcb\n\t(version 20241229)\n\t(paper \"A4\")\n)\n";

    #[test]
    fn a_save_keeps_the_previous_version_and_leaves_nothing_behind() {
        let dir = Folder::new("backup");
        let file = dir.0.join("a.kicad_pcb");
        let mut tree = Tree::parse(OLD.into()).unwrap();
        assert_eq!(
            save(&tree, &file).unwrap(),
            Saved {
                backup: None,
                lock: None
            }
        );
        let paper = tree.root().get("paper").unwrap().arg(0).unwrap().id();
        tree.replace(paper, "\"A3\"").unwrap();
        fs::write(
            dir.0.join("~a.kicad_pcb.lck"),
            r#"{"hostname":"desk","username":"sam"}"#,
        )
        .unwrap();
        let saved = save(&tree, &file).unwrap();
        assert_eq!(fs::read_to_string(saved.backup.unwrap()).unwrap(), OLD);
        assert_eq!(fs::read_to_string(&file).unwrap(), OLD.replace("A4", "A3"));
        assert_eq!(saved.lock.unwrap().user.as_deref(), Some("sam"));
        assert_eq!(dir.names(), ["a.kicad_pcb", "a.kicad_pcb-bak", "~a.kicad_pcb.lck"]);
    }

    #[test]
    fn newer_files_are_never_written_over() {
        let dir = Folder::new("newer");
        let file = dir.0.join("a.kicad_pcb");
        let newer = OLD.replace("20241229", "20991231");
        let refused = |tree: &Tree| matches!(save(tree, &file), Err(Error::Newer { version: 20991231, .. }));
        assert!(refused(&Tree::parse(newer.clone().into()).unwrap()));
        assert!(dir.names().is_empty());
        fs::write(&file, &newer).unwrap();
        assert!(refused(&Tree::parse(OLD.into()).unwrap()));
        assert_eq!(fs::read_to_string(&file).unwrap(), newer);
        assert_eq!(dir.names(), ["a.kicad_pcb"]);
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_survive() {
        use std::os::unix::fs::PermissionsExt;
        let dir = Folder::new("link");
        let (real, link) = (dir.0.join("real.kicad_pcb"), dir.0.join("link.kicad_pcb"));
        fs::write(&real, "(kicad_pcb)").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        save(&Tree::parse(OLD.into()).unwrap(), &link).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&real).unwrap(), OLD);
        assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
        fs::set_permissions(&real, fs::Permissions::from_mode(0o440)).unwrap();
        assert!(matches!(
            save(&Tree::parse(OLD.into()).unwrap(), &link),
            Err(Error::ReadOnly(_))
        ));
    }
}

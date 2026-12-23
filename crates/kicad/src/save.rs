//! Saving so that a crash, a full disk or a newer KiCad never costs a file.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::tree::head_and_version;
use crate::{Error, Tree, known_version};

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
    // Saving through a link must change the file it points to and leave the link.
    let target = match fs::canonicalize(path) {
        Ok(real) => real,
        Err(e) if e.kind() == io::ErrorKind::NotFound => path.to_owned(),
        Err(e) => return Err(fail(e)),
    };
    refuse_newer(tree.root().head(), tree.version(), path)?;
    let before = match fs::read(&target) {
        Ok(bytes) => Some(bytes),
        Err(e) if e.kind() == io::ErrorKind::NotFound => None,
        Err(e) => return Err(fail(e)),
    };
    let permissions = match before {
        Some(_) => Some(fs::metadata(&target).map_err(fail)?.permissions()),
        None => None,
    };
    if permissions.as_ref().is_some_and(|p| p.readonly()) {
        return Err(Error::ReadOnly(path.to_owned()));
    }
    // A newer KiCad may have saved the file since it was read here.
    if let Some(old) = &before {
        let (head, version) = head_and_version(old);
        refuse_newer(head, version, path)?;
    }

    let name = target.file_name().unwrap_or_default().to_owned();
    let beside = |suffix: String| {
        let mut n = name.clone();
        n.push(suffix);
        target.with_file_name(n)
    };
    let temporary = beside(format!(".{}.tmp", std::process::id()));
    let write = |to: &Path, bytes: &[u8]| -> io::Result<()> {
        let mut file = OpenOptions::new().write(true).create_new(true).open(to)?;
        let done = file.write_all(bytes).and_then(|()| file.sync_all());
        drop(file);
        let done = done.and_then(|()| permissions.clone().map_or(Ok(()), |p| fs::set_permissions(to, p)));
        if done.is_err() {
            let _ = fs::remove_file(to);
        }
        done
    };
    let place = |from: &Path, to: &Path| {
        fs::rename(from, to).inspect_err(|_| {
            let _ = fs::remove_file(from);
        })
    };
    let mut backup = None;
    if let Some(bytes) = &before {
        // The backup goes in by a rename too, so the last good one is never half written over.
        let kept = beside("-bak".into());
        write(&temporary, bytes)
            .and_then(|()| place(&temporary, &kept))
            .map_err(fail)?;
        backup = Some(kept);
    }
    write(&temporary, &tree.to_bytes())
        .and_then(|()| place(&temporary, &target))
        .map_err(fail)?;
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

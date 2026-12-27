//! One recovery copy on disk: a folder with what was changed, a note of what it is a copy of, and a lock.
//!
//! The note is written last and put in place as a whole, and only what it names counts. So there is a whole copy at any
//! time. The system lets go of the lock when a program ends, however that happens. So a copy that can be locked is one
//! that nobody is working on any more.

use std::{
    fs::{self, File, TryLockError},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU32, Ordering},
    },
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::design::board_file::Stamp;

const ABOUT: &str = "about.json";
const LOCK: &str = "lock";

/// What a copy is of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct About {
    /// The file of the project that it is found by.
    pub path: PathBuf,
    /// How many places in the files were damaged.
    pub repairs: usize,
    /// Whether the copper areas of the board were out of date.
    pub has_old_areas: bool,
    pub files: Vec<Kept>,
}

/// A file with changes that are not saved in it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Kept {
    /// Where it belongs.
    pub path: PathBuf,
    /// What it was known by when it was last read or saved.
    pub stamp: Option<Stamp>,
    /// What the copy of it is called in the folder.
    copy: String,
}

/// What a file will say once it is saved.
pub(crate) struct Unsaved {
    pub path: PathBuf,
    /// What the file is known by as it is on disk.
    pub stamp: Option<Stamp>,
    pub text: Vec<u8>,
}

/// A copy that this window holds. Letting go of it leaves it on disk.
pub(crate) struct RecoveryCopy {
    folder: PathBuf,
    pub about: About,
    held: Mutex<Held>,
}

enum Held {
    /// There is nothing on disk yet.
    New,
    Locked {
        _lock: File,
        /// How often it has been written.
        times: u32,
    },
    /// It is not wanted any more, and whoever is still writing it must not bring it back.
    Unwanted,
}

impl RecoveryCopy {
    /// Nothing is written yet.
    pub(super) fn new(root: &Path, path: PathBuf, repairs: usize) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let name = format!(
            "{}-{}-{number}",
            since.unwrap_or_default().as_nanos(),
            std::process::id()
        );
        Self {
            folder: root.join(name),
            about: About {
                path,
                repairs,
                has_old_areas: false,
                files: vec![],
            },
            held: Mutex::new(Held::New),
        }
    }

    /// Takes over a copy that was left behind. `None` when it is not a whole one, or somebody is working on it.
    pub(super) fn left_behind(folder: PathBuf) -> Option<Self> {
        let about: About = serde_json::from_slice(&fs::read(folder.join(ABOUT)).ok()?).ok()?;
        let is_whole = about.files.iter().all(|file| folder.join(&file.copy).is_file());
        if about.files.is_empty() || !is_whole {
            return None;
        }
        let lock = File::options().write(true).open(folder.join(LOCK)).ok()?;
        // Where the system has no locks, asking once too often is better than losing the changes.
        if let Err(TryLockError::WouldBlock) = lock.try_lock() {
            return None;
        }
        // Whatever it is written over with has another name.
        let times = about
            .files
            .iter()
            .filter_map(|file| file.copy.split('-').next()?.parse().ok());
        Some(Self {
            held: Mutex::new(Held::Locked {
                _lock: lock,
                times: times.max().unwrap_or(0),
            }),
            folder,
            about,
        })
    }

    /// The files that have a copy with this ending, and where that is.
    pub(crate) fn copies(&self, ending: &str) -> Vec<(PathBuf, PathBuf)> {
        let ending = format!(".{ending}");
        let is_one = |file: &&Kept| {
            let name = file.path.file_name().unwrap_or_default();
            name.to_string_lossy().ends_with(&ending)
        };
        let files = self.about.files.iter().filter(is_one);
        files
            .map(|file| (file.path.clone(), self.folder.join(&file.copy)))
            .collect()
    }

    /// When it was last written.
    pub(super) fn written(&self) -> Option<SystemTime> {
        fs::metadata(self.folder.join(ABOUT)).ok()?.modified().ok()
    }

    /// Writes the files beside those of the last time, and then the note that names them instead.
    pub(super) fn write(&self, files: Vec<Unsaved>, has_old_areas: bool) -> io::Result<()> {
        let Some(time) = self.begin()? else { return Ok(()) };
        let mut kept = vec![];
        let write = || -> io::Result<()> {
            for (number, Unsaved { path, stamp, text }) in files.into_iter().enumerate() {
                let copy = format!("{time}-{number}");
                put(&self.folder.join(&copy), &text)?;
                kept.push(Kept { path, stamp, copy });
            }
            let about = About {
                files: kept.clone(),
                has_old_areas,
                ..self.about.clone()
            };
            put(&self.folder.join("about.part"), &serde_json::to_vec_pretty(&about)?)
        };
        let written = write();
        let held = self.held();
        if matches!(*held, Held::Unwanted) {
            let _ = fs::remove_dir_all(&self.folder);
            return Ok(());
        }
        written.and_then(|()| fs::rename(self.folder.join("about.part"), self.folder.join(ABOUT)))?;
        self.clear(time);
        Ok(())
    }

    /// Removes what was written before. It does no harm if it stays.
    fn clear(&self, time: u32) {
        let entries = fs::read_dir(&self.folder).into_iter().flatten().flatten();
        for path in entries.map(|entry| entry.path()) {
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let of = name.split_once('-').and_then(|(time, _)| time.parse::<u32>().ok());
            if of.is_some_and(|of| of != time) {
                let _ = fs::remove_file(&path);
            }
        }
    }

    /// Makes the folder if there is none yet, and says which time this is. `None` when the copy is not wanted any more.
    fn begin(&self) -> io::Result<Option<u32>> {
        let mut held = self.held();
        if matches!(*held, Held::New) {
            fs::create_dir_all(&self.folder)?;
            let lock = File::create(self.folder.join(LOCK))?;
            // Without a lock another window may ask about it as well, which does no harm.
            let _ = lock.try_lock();
            *held = Held::Locked { _lock: lock, times: 0 };
        }
        Ok(match &mut *held {
            Held::Locked { times, .. } => {
                *times += 1;
                Some(*times)
            }
            _ => None,
        })
    }

    /// Takes it off the disk, for good.
    pub(super) fn remove(&self) {
        let mut held = self.held();
        if matches!(*held, Held::Locked { .. }) {
            // The note first: without it the rest is nothing that anyone would be asked about.
            let _ = fs::remove_file(self.folder.join(ABOUT));
        }
        // Windows removes a file only once nobody has it open.
        *held = Held::Unwanted;
        let _ = fs::remove_dir_all(&self.folder);
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn put(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Root(PathBuf);

    impl Root {
        fn new(name: &str) -> Self {
            Self(std::env::temp_dir().join(format!("ecad-recovery-{name}-{}", std::process::id())))
        }

        fn copy(&self) -> RecoveryCopy {
            RecoveryCopy::new(&self.0, "/a/b.kicad_pcb".into(), 2)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn files(all: &[(&str, &str)]) -> Vec<Unsaved> {
        all.iter()
            .map(|(path, text)| Unsaved {
                path: path.into(),
                stamp: None,
                text: (*text).into(),
            })
            .collect()
    }

    /// The text that the only file of a kind has in a copy.
    fn text(copy: &RecoveryCopy, ending: &str) -> Vec<u8> {
        let [(_, at)] = &copy.copies(ending)[..] else {
            panic!("one file")
        };
        fs::read(at).unwrap()
    }

    #[test]
    fn a_copy_can_be_taken_over_once_nobody_holds_it() {
        let root = Root::new("held");
        let copy = root.copy();
        assert!(!copy.folder.exists());
        copy.write(files(&[("/a/b.kicad_pcb", "one")]), false).unwrap();
        copy.write(files(&[("/a/b.kicad_sch", "sheet"), ("/a/b.kicad_pcb", "two")]), false)
            .unwrap();
        let folder = copy.folder.clone();
        assert!(RecoveryCopy::left_behind(folder.clone()).is_none());
        drop(copy);
        let found = RecoveryCopy::left_behind(folder.clone()).unwrap();
        assert_eq!(text(&found, "kicad_pcb"), b"two");
        assert_eq!(text(&found, "kicad_sch"), b"sheet");
        assert_eq!(found.about.repairs, 2);
        // The lock, the note and the two files.
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 4);
        found.write(files(&[("/a/b.kicad_pcb", "three")]), false).unwrap();
        drop(found);
        let found = RecoveryCopy::left_behind(folder.clone()).unwrap();
        assert_eq!(text(&found, "kicad_pcb"), b"three");
        assert!(found.copies("kicad_sch").is_empty());
        found.remove();
        assert!(!folder.exists());
    }

    #[test]
    fn what_was_only_half_written_is_not_taken_for_a_copy() {
        let root = Root::new("half");
        let copy = root.copy();
        assert_eq!(copy.begin().unwrap(), Some(1));
        fs::write(copy.folder.join("1-0"), "(kicad_pcb (ver").unwrap();
        let folder = copy.folder.clone();
        drop(copy);
        assert!(RecoveryCopy::left_behind(folder).is_none());

        // The last whole one stays when a later one fails.
        let copy = root.copy();
        copy.write(files(&[("/a/b.kicad_pcb", "whole")]), false).unwrap();
        fs::create_dir(copy.folder.join("2-1")).unwrap();
        let next = files(&[("/a/b.kicad_pcb", "next"), ("/a/b.kicad_sch", "next")]);
        assert!(copy.write(next, false).is_err());
        let folder = copy.folder.clone();
        drop(copy);
        let found = RecoveryCopy::left_behind(folder).unwrap();
        assert_eq!(text(&found, "kicad_pcb"), b"whole");
    }

    #[test]
    fn a_copy_says_whether_its_areas_are_old() {
        let root = Root::new("areas");
        let copy = root.copy();
        copy.write(files(&[("/a/b.kicad_pcb", "one")]), false).unwrap();
        copy.write(files(&[("/a/b.kicad_pcb", "two")]), true).unwrap();
        let folder = copy.folder.clone();
        drop(copy);
        assert!(RecoveryCopy::left_behind(folder).unwrap().about.has_old_areas);
    }

    #[test]
    fn a_copy_that_is_not_wanted_does_not_come_back() {
        let root = Root::new("gone");
        let copy = root.copy();
        copy.write(files(&[("/a/b.kicad_pcb", "one")]), false).unwrap();
        copy.remove();
        copy.write(files(&[("/a/b.kicad_pcb", "two")]), false).unwrap();
        assert!(!copy.folder.exists());
        // Nor one that had not been written when it was given up.
        let copy = root.copy();
        copy.remove();
        copy.write(files(&[("/a/b.kicad_pcb", "one")]), false).unwrap();
        assert!(!copy.folder.exists());
    }
}

//! One recovery copy on disk: a folder with the board, a note of what it is a copy of, and a lock.
//!
//! The system lets go of the lock when a program ends, however that happens. So a copy that can be locked is one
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
const BOARD: &str = "board.kicad_pcb";
/// This file is there when the copper areas of the board were out of date.
const OLD_AREAS: &str = "old-areas";

/// What a copy is of.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct About {
    /// The file of the user that the board belongs in.
    pub path: PathBuf,
    /// What that file was known by when it was last read or saved.
    pub stamp: Option<Stamp>,
    /// How many places in it were damaged.
    pub repairs: usize,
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
    },
    /// It is not wanted any more, and whoever is still writing it must not bring it back.
    Unwanted,
}

impl RecoveryCopy {
    /// Nothing is written yet.
    pub(super) fn new(root: &Path, about: About) -> Self {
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
            about,
            held: Mutex::new(Held::New),
        }
    }

    /// Takes over a copy that was left behind. `None` when it is not a whole one, or somebody is working on it.
    pub(super) fn left_behind(folder: PathBuf) -> Option<Self> {
        let about = serde_json::from_slice(&fs::read(folder.join(ABOUT)).ok()?).ok()?;
        if !folder.join(BOARD).is_file() {
            return None;
        }
        let lock = File::options().write(true).open(folder.join(LOCK)).ok()?;
        // Where the system has no locks, asking once too often is better than losing the changes.
        if let Err(TryLockError::WouldBlock) = lock.try_lock() {
            return None;
        }
        Some(Self {
            folder,
            about,
            held: Mutex::new(Held::Locked { _lock: lock }),
        })
    }

    pub(crate) fn board(&self) -> PathBuf {
        self.folder.join(BOARD)
    }

    /// When the board was last written.
    pub(super) fn written(&self) -> Option<SystemTime> {
        fs::metadata(self.board()).ok()?.modified().ok()
    }

    /// Whether the copper areas of the board were out of date when it was last written.
    pub(crate) fn has_old_areas(&self) -> bool {
        self.folder.join(OLD_AREAS).exists()
    }

    /// Writes the board beside the last one first, so there is a whole one at any time.
    pub(super) fn write(&self, board: &[u8], has_old_areas: bool) -> io::Result<()> {
        if !self.begin()? {
            return Ok(());
        }
        let part = self.folder.join("board.part");
        let write = || -> io::Result<()> {
            let mut file = File::create(&part)?;
            file.write_all(board)?;
            // Said before the board is there and taken back after, so that old copper never passes for new.
            if has_old_areas {
                fs::write(self.folder.join(OLD_AREAS), "")?;
            }
            file.sync_all()
        };
        let written = write();
        let held = self.held();
        if matches!(*held, Held::Unwanted) {
            let _ = fs::remove_dir_all(&self.folder);
            return Ok(());
        }
        written
            .and_then(|()| fs::rename(&part, self.board()))
            .inspect_err(|_| drop(fs::remove_file(&part)))?;
        if !has_old_areas {
            // Filling them once too often does no harm.
            let _ = fs::remove_file(self.folder.join(OLD_AREAS));
        }
        Ok(())
    }

    /// Makes the folder if there is none yet. False when the copy is not wanted any more.
    fn begin(&self) -> io::Result<bool> {
        let mut held = self.held();
        if matches!(*held, Held::New) {
            fs::create_dir_all(&self.folder)?;
            let lock = File::create(self.folder.join(LOCK))?;
            // Without a lock another window may ask about it as well, which does no harm.
            let _ = lock.try_lock();
            fs::write(self.folder.join(ABOUT), serde_json::to_vec_pretty(&self.about)?)?;
            *held = Held::Locked { _lock: lock };
        }
        Ok(!matches!(*held, Held::Unwanted))
    }

    /// Takes it off the disk, for good.
    pub(super) fn remove(&self) {
        let mut held = self.held();
        if matches!(*held, Held::Locked { .. }) {
            // The board first: without it the rest is nothing that anyone would be asked about.
            let _ = fs::remove_file(self.board());
        }
        // Windows removes a file only once nobody has it open.
        *held = Held::Unwanted;
        let _ = fs::remove_dir_all(&self.folder);
    }

    fn held(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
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
            let about = About {
                path: "/a/b.kicad_pcb".into(),
                stamp: None,
                repairs: 2,
            };
            RecoveryCopy::new(&self.0, about)
        }
    }

    impl Drop for Root {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_copy_can_be_taken_over_once_nobody_holds_it() {
        let root = Root::new("held");
        let copy = root.copy();
        assert!(!copy.folder.exists());
        copy.write(b"one", false).unwrap();
        copy.write(b"two", false).unwrap();
        let folder = copy.folder.clone();
        assert!(RecoveryCopy::left_behind(folder.clone()).is_none());
        drop(copy);
        let found = RecoveryCopy::left_behind(folder.clone()).unwrap();
        assert_eq!(fs::read(found.board()).unwrap(), b"two");
        assert_eq!(found.about.repairs, 2);
        found.remove();
        assert!(!folder.exists());
    }

    #[test]
    fn what_was_only_half_written_is_not_taken_for_a_copy() {
        let root = Root::new("half");
        let copy = root.copy();
        assert!(copy.begin().unwrap());
        fs::write(copy.folder.join("board.part"), "(kicad_pcb (ver").unwrap();
        let folder = copy.folder.clone();
        drop(copy);
        assert!(RecoveryCopy::left_behind(folder).is_none());

        // The last whole one stays when a later one fails.
        let copy = root.copy();
        copy.write(b"whole", false).unwrap();
        fs::create_dir(copy.folder.join("board.part")).unwrap();
        assert!(copy.write(b"next", false).is_err());
        assert_eq!(fs::read(copy.board()).unwrap(), b"whole");
    }

    #[test]
    fn a_copy_says_whether_its_areas_are_old() {
        let root = Root::new("areas");
        let copy = root.copy();
        for old in [true, false, true] {
            copy.write(b"board", old).unwrap();
            assert_eq!(copy.has_old_areas(), old);
        }
        let folder = copy.folder.clone();
        drop(copy);
        assert!(RecoveryCopy::left_behind(folder).unwrap().has_old_areas());
    }

    #[test]
    fn a_copy_that_is_not_wanted_does_not_come_back() {
        let root = Root::new("gone");
        let copy = root.copy();
        copy.write(b"one", false).unwrap();
        copy.remove();
        copy.write(b"two", false).unwrap();
        assert!(!copy.folder.exists());
        // Nor one that had not been written when it was given up.
        let copy = root.copy();
        copy.remove();
        copy.write(b"one", false).unwrap();
        assert!(!copy.folder.exists());
    }
}

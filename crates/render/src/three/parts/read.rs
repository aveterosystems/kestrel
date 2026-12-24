//! Reads a model, or what the cache kept of it.

use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    path::Path,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
};

use super::library::{Found, Library};
use crate::three::shape::{Shape, hash};

/// Goes in the names of files in the cache, so that a change to `Shape` makes new ones.
const VERSION: u32 = 1;

impl Library {
    /// Reads a model, from the cache if it is there.
    pub(in crate::three) fn read(&self, path: &str) -> Result<Shape, String> {
        let found = self.find(path)?;
        // A file is known by its place, size and age, which saves reading it.
        let name = match &found {
            Found::Inside(data) => hash(data),
            Found::File(file) => {
                let about = std::fs::metadata(file).map_err(|e| e.to_string())?;
                hash(format!("{} {} {:?}", file.display(), about.len(), about.modified().ok()).as_bytes())
            }
        };
        let kept = self
            .cache
            .as_ref()
            .map(|c| c.join(format!("{name:016x}-{VERSION}.shape")));
        if let Some(shape) = kept.as_ref().and_then(|k| Shape::from_bytes(&std::fs::read(k).ok()?)) {
            return Ok(shape);
        }
        let data = match found {
            Found::Inside(data) => data,
            Found::File(file) => std::fs::read(file).map_err(|e| e.to_string())?.into(),
        };
        let shape = catch_unwind(AssertUnwindSafe(|| Shape::read(&data)))
            .map_err(|_| "This model could not be read.".to_owned())?
            .map_err(|e| e.to_string())?;
        if let Some(kept) = kept {
            keep(&kept, &shape.to_bytes());
        }
        Ok(shape)
    }
}

/// Writes a file for the cache. Without it the view only takes longer the next time, so faults do not matter.
// shortcut: nothing ever leaves the cache, about 100 kB for each model used; drop the oldest once it has a limit
fn keep(file: &Path, data: &[u8]) {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let Some(folder) = file.parent() else { return };
    let part = folder.join(format!("{}-{}.part", std::process::id(), NEXT.fetch_add(1, Relaxed)));
    // Written aside and then renamed, so that another window never reads half of it.
    let written = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&part, data));
    if written.and_then(|()| std::fs::rename(&part, file)).is_err() {
        let _ = std::fs::remove_file(&part);
    }
}

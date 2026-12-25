//! The user's own folder.

use std::path::{Path, PathBuf};

/// The user's own folder, or an empty path when the system names none.
pub(crate) fn home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

/// A path as people write it, with `~` for their own folder.
pub(crate) fn from_home(path: &Path) -> String {
    let home = home();
    match path.strip_prefix(&home) {
        Ok(rest) if home != Path::new("") => Path::new("~").join(rest).display().to_string(),
        _ => path.display().to_string(),
    }
}

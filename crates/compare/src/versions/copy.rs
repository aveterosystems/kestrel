//! A copy of the project as it was in a version, beside the one that is open.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::git::{command, git, why};

/// The folder of a project file as it was in a revision, written into `into`. Gives where the same file is in the
/// copy, or what git said when it could not.
pub fn copy_at(file: &Path, revision: &str, into: &Path) -> Result<PathBuf, String> {
    let folder = file.parent().ok_or("The file isn't in a folder.")?;
    let name = file.file_name().ok_or("The file has no name.")?;
    let top = git(folder, &["rev-parse", "--show-toplevel"])?;
    let top = PathBuf::from(top.trim_end_matches(['\r', '\n']));
    // From git as well, since Windows spells the same folder in more than one way.
    let inside = git(folder, &["rev-parse", "--show-prefix"])?;
    let inside = Path::new(inside.trim_end_matches(['\r', '\n']));
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let mut archive = command(&top)
        .args(["archive", "--format=tar", revision, "--"])
        .arg(if inside.as_os_str().is_empty() {
            Path::new(".")
        } else {
            inside
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| why(&e))?;
    let tar_input = archive.stdout.take().ok_or("git returned nothing.")?;
    let unpacked = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(into)
        .stdin(tar_input)
        .output()
        .map_err(|e| e.to_string())?;
    let archived = archive.wait().map_err(|e| e.to_string())?;
    if !archived.success() || !unpacked.status.success() {
        return Err("Couldn't read that version from git.".to_owned());
    }
    let copy = into.join(inside).join(name);
    if copy.exists() {
        Ok(copy)
    } else {
        Err("The file didn't exist in that version.".to_owned())
    }
}

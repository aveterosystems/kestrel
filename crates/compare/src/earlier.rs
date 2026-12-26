//! Earlier versions of a project that git keeps: which there are, and a copy of the project as it was in one.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// How many of the latest versions are offered.
const LATEST: usize = 50;

/// A commit that changed something in the project's folder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub id: String,
    /// Such as `2026-12-24`.
    pub date: String,
    /// The first line of its message.
    pub subject: String,
}

/// The commits that changed the folder of a project file, newest first. Empty when it is not kept in git, or git
/// is not there.
pub fn revisions(file: &Path) -> Vec<Revision> {
    let Some(folder) = file.parent() else { return Vec::new() };
    let format = "--format=%H%x1f%cs%x1f%s";
    let Ok(out) = git(folder, &["log", format, &format!("-n{LATEST}"), "--", "."]) else {
        return Vec::new();
    };
    out.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '\u{1f}');
            Some(Revision {
                id: parts.next()?.to_owned(),
                date: parts.next()?.to_owned(),
                subject: parts.next().unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// The folder of a project file as it was in a revision, written into `into`. Gives where the same file is in the
/// copy, or what git said when it could not.
pub fn copy_at(file: &Path, revision: &str, into: &Path) -> Result<PathBuf, String> {
    let folder = file.parent().ok_or("The file is in no folder.")?;
    let name = file.file_name().ok_or("The file has no name.")?;
    let top = git(folder, &["rev-parse", "--show-toplevel"])?;
    let top = PathBuf::from(top.trim());
    let canonical = folder.canonicalize().map_err(|e| e.to_string())?;
    let inside = canonical
        .strip_prefix(&top)
        .map_err(|_| "The project is outside its git folder.")?;
    std::fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let mut archive = Command::new("git")
        .arg("-C")
        .arg(&top)
        .args(["archive", "--format=tar", revision, "--"])
        .arg(if inside.as_os_str().is_empty() {
            Path::new(".")
        } else {
            inside
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| e.to_string())?;
    let tar_input = archive.stdout.take().ok_or("git gave nothing.")?;
    let unpacked = Command::new("tar")
        .arg("-x")
        .arg("-C")
        .arg(into)
        .stdin(tar_input)
        .output()
        .map_err(|e| e.to_string())?;
    let archived = archive.wait().map_err(|e| e.to_string())?;
    if !archived.success() || !unpacked.status.success() {
        return Err("That version could not be taken out of git.".to_owned());
    }
    let copy = into.join(inside).join(name);
    if copy.exists() {
        Ok(copy)
    } else {
        Err("The file was not in the project then.".to_owned())
    }
}

/// What git writes, or why it could not be run.
fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(folder)
        .args(args)
        .output()
        .map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

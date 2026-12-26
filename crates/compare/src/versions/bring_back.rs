//! Bringing a version back: the project's files become what they were, as a version of its own. So the history only
//! ever grows, and going back can itself be taken back.

use std::path::Path;

use super::files::of_project;
use super::git::{git, git_on, names};
use super::keep::{changed, commit, keep, project};
use super::list::{Home, Revision, home};

/// Makes the project of a file what it was in a version. What has changed since the last version is saved as one first.
/// `false` when the project already is as it was then.
pub fn bring_back(file: &Path, version: &Revision) -> Result<bool, String> {
    let (folder, name) = project(file)?;
    if home(file)? == Home::Nowhere {
        return Err("This project isn't in git.".to_owned());
    }
    let then = of_project(
        name,
        names(&git(folder, &["ls-tree", "-r", "-z", "--name-only", &version.id])?),
    );
    let opens = ["kicad_pro", "kicad_pcb", "kicad_sch"];
    if !opens.iter().any(|kind| then.contains(&format!("{name}.{kind}"))) {
        return Err("The project didn't exist in that version.".to_owned());
    }
    keep(file, &format!("Before bringing back “{}”", version.subject))?;
    let now = of_project(name, names(&git(folder, &["ls-files", "-z"])?));
    let files: Vec<String> = then.union(&now).cloned().collect();
    restore(folder, &version.id, &files)?;
    let changed: Vec<String> = changed(folder, name)?.into_iter().collect();
    if changed.is_empty() {
        return Ok(false);
    }
    let done = commit(folder, &changed, &format!("Bring back “{}”", version.subject));
    if done.is_err() {
        // Half of it would be a project that no version has.
        restore(folder, "HEAD", &changed)?;
    }
    done.map(|()| true)
}

/// Writes files as they were in a commit, and takes away those it does not have.
fn restore(folder: &Path, commit: &str, files: &[String]) -> Result<(), String> {
    let source = format!("--source={commit}");
    git_on(folder, &["restore", &source, "--staged", "--worktree"], files).map(|_| ())
}

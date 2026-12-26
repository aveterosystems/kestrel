//! Saving a version: a commit of the project's own files, on the branch that is checked out.

use std::collections::BTreeSet;
use std::path::Path;

use super::files::of_project;
use super::git::{git, git_on, names};
use super::list::{Home, home};

/// Saves the files of a project as they are on the disk, under a message. Gives the new commit, or `None` when nothing
/// has changed since the last one. A project that is not in git yet gets a repository in its folder.
///
/// What else is in the repository stays as it is, and so does what the user has staged of it.
pub fn keep(file: &Path, message: &str) -> Result<Option<String>, String> {
    let (folder, name) = project(file)?;
    match home(file)? {
        Home::Branch(_) => {}
        Home::Detached => return Err("Git isn't on a branch. Check one out first.".to_owned()),
        Home::Nowhere => start(folder)?,
    }
    let changed: Vec<String> = changed(folder, name)?.into_iter().collect();
    if changed.is_empty() {
        let ignored = git(folder, &["check-ignore", "--quiet", "--", &file.to_string_lossy()]).is_ok();
        return match ignored {
            true => Err("Git ignores this project. Take it out of .gitignore first.".to_owned()),
            false => Ok(None),
        };
    }
    git_on(folder, &["add", "--all"], &changed)?;
    commit(folder, &changed, message)?;
    Ok(Some(git(folder, &["rev-parse", "HEAD"])?.trim().to_owned()))
}

/// Whether the files on the disk differ from the last version in any way, also one that a comparison doesn't show.
pub fn has_changed(file: &Path) -> Result<bool, String> {
    let (folder, name) = project(file)?;
    Ok(!changed(folder, name)?.is_empty())
}

/// The folder of a project, and what it is called.
pub(super) fn project(file: &Path) -> Result<(&Path, &str), String> {
    let folder = file.parent().ok_or("The file isn't in a folder.")?;
    let name = file.file_stem().and_then(|name| name.to_str());
    Ok((folder, name.ok_or("The file has no name git can read.")?))
}

/// The files of the project that are not as they are in the last commit: new, changed or gone.
pub(super) fn changed(folder: &Path, name: &str) -> Result<BTreeSet<String>, String> {
    let all = git(
        folder,
        &["ls-files", "-z", "--cached", "--others", "--exclude-standard"],
    )?;
    let open = git(
        folder,
        &[
            "ls-files",
            "-z",
            "--modified",
            "--deleted",
            "--others",
            "--exclude-standard",
        ],
    )?;
    // A renamed sheet is two files here: one that is new and one that is gone.
    let staged = git(
        folder,
        &["diff", "--cached", "--name-only", "--no-renames", "--relative", "-z"],
    )?;
    let changed: BTreeSet<String> = names(&open).chain(names(&staged)).collect();
    // Which belong is told from all, as the other projects need not have changed.
    let own = of_project(name, names(&all).chain(names(&staged)));
    Ok(own.intersection(&changed).cloned().collect())
}

/// Commits these files, which git knows of already, and nothing else.
pub(super) fn commit(folder: &Path, files: &[String], message: &str) -> Result<(), String> {
    let mut args = who(folder)?;
    let message = format!("--message={message}");
    args.extend(["commit", "--quiet", "--only", &message].map(str::to_owned));
    git_on(folder, &args, files).map(|_| ())
}

/// Who saves it. Whoever never told git their name goes by the one of their account, as nothing is sent anywhere.
fn who(folder: &Path) -> Result<Vec<String>, String> {
    if git(folder, &["var", "GIT_COMMITTER_IDENT"]).is_ok() {
        return Ok(vec![]);
    }
    if git(folder, &["config", "--type=bool", "--get", "user.useConfigOnly"]).is_ok_and(|only| only.trim() == "true") {
        return Err("Git needs your name and email for this project. Set user.name and user.email.".to_owned());
    }
    let account = ["USER", "USERNAME"].iter().find_map(|name| std::env::var(name).ok());
    let account = account.filter(|name| !name.is_empty()).unwrap_or("designer".to_owned());
    let settings = [
        format!("user.name={account}"),
        format!("user.email={}@localhost", account.replace(' ', ".")),
    ];
    Ok(settings
        .into_iter()
        .flat_map(|setting| ["-c".to_owned(), setting])
        .collect())
}

fn start(folder: &Path) -> Result<(), String> {
    let has_name = git(folder, &["config", "--get", "init.defaultBranch"]).is_ok();
    let args: &[&str] = match has_name {
        true => &["init", "--quiet"],
        false => &["-c", "init.defaultBranch=main", "init", "--quiet"],
    };
    git(folder, args).map(|_| ())
}

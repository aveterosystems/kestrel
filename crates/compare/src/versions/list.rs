//! The versions there are, and where a new one would go.

use std::path::Path;

use super::files::patterns;
use super::git::git;

/// How many of the latest versions are offered.
const LATEST: usize = 50;

/// A commit that changed something of a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Revision {
    pub id: String,
    /// When it was saved, by the clock of this computer, such as `2026-12-24 14:32`.
    pub date: String,
    pub author: String,
    /// The first line of its message.
    pub subject: String,
}

/// Where the next version of a project would go.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Home {
    /// The project isn't in git yet. Saving a version starts a repository in its folder.
    Nowhere,
    /// On this branch.
    Branch(String),
    /// On no branch, where a version would be lost with the next checkout.
    Detached,
}

/// Where the next version of the project of this file would go, or why git can't say.
pub fn home(file: &Path) -> Result<Home, String> {
    let folder = file.parent().ok_or("The file isn't in a folder.")?;
    // This one runs anywhere, so when it fails there is no git to ask.
    git(folder, &["--version"])?;
    match git(folder, &["rev-parse", "--is-inside-work-tree"]) {
        Err(why) if why.contains("not a git repository") => return Ok(Home::Nowhere),
        Err(why) => return Err(why),
        Ok(_) => {}
    }
    Ok(match git(folder, &["symbolic-ref", "--quiet", "--short", "HEAD"]) {
        Ok(branch) => Home::Branch(branch.trim().to_owned()),
        Err(_) => Home::Detached,
    })
}

/// The commits that changed the project of a file, newest first. Empty when it is not kept in git, or git is not
/// there. What came in with a merge counts as one, so that each is what became of the one after it in the list.
pub fn revisions(file: &Path) -> Vec<Revision> {
    let Some(folder) = file.parent() else { return Vec::new() };
    let latest = format!("-n{LATEST}");
    let (format, date) = ("--format=%H%x1f%cd%x1f%an%x1f%s", "--date=format-local:%Y-%m-%d %H:%M");
    let patterns = patterns();
    let mut args = vec!["log", "--first-parent", format, date, &latest, "--"];
    args.extend(patterns.iter().map(String::as_str));
    let Ok(out) = git(folder, &args) else {
        return Vec::new();
    };
    out.lines().filter_map(read).collect()
}

fn read(line: &str) -> Option<Revision> {
    let mut parts = line.splitn(4, '\u{1f}').map(str::to_owned);
    Some(Revision {
        id: parts.next()?,
        date: parts.next()?,
        author: parts.next()?,
        subject: parts.next().unwrap_or_default(),
    })
}

//! Running git, and what it says when it fails.

use std::ffi::OsStr;
use std::io::{ErrorKind, Write};
use std::path::Path;
use std::process::{Command, Stdio};

/// Git in a folder, saying what it says in English and never asking for a password.
pub(super) fn command(folder: &Path) -> Command {
    let mut git = Command::new("git");
    git.arg("-C").arg(folder).stdin(Stdio::null());
    git.env("LC_ALL", "C").env("GIT_TERMINAL_PROMPT", "0");
    // These would lead to another repository than the one of the folder.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        git.creation_flags(CREATE_NO_WINDOW);
    }
    git
}

/// What git writes, or why it could not be run.
pub(super) fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    ended(command(folder).args(args).output())
}

/// The same for a job on certain files, which are taken as they are called and not as patterns.
pub(super) fn git_on<S: AsRef<OsStr>>(folder: &Path, args: &[S], files: &[String]) -> Result<String, String> {
    let mut git = command(folder);
    git.arg("--literal-pathspecs").args(args);
    // As arguments, the files of a large project would be more than Windows takes.
    git.args(["--pathspec-from-file=-", "--pathspec-file-nul"]);
    git.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut running = git.spawn().map_err(|e| why(&e))?;
    if let Some(mut input) = running.stdin.take() {
        // When git has given up already, its own words say more than that it does not listen.
        let _ = input.write_all(files.join("\0").as_bytes());
    }
    ended(running.wait_with_output())
}

/// The files a listing names, each ended by a zero.
pub(super) fn names(listing: &str) -> impl Iterator<Item = String> + '_ {
    listing.split('\0').filter(|name| !name.is_empty()).map(str::to_owned)
}

fn ended(out: std::io::Result<std::process::Output>) -> Result<String, String> {
    let out = out.map_err(|e| why(&e))?;
    if out.status.success() {
        return Ok(String::from_utf8_lossy(&out.stdout).into_owned());
    }
    let said = String::from_utf8_lossy(&out.stderr);
    let line = said.lines().map(str::trim).find(|line| !line.is_empty());
    let line = line.unwrap_or("It gave no reason.");
    let line = ["fatal: ", "error: "]
        .iter()
        .find_map(|start| line.strip_prefix(start))
        .unwrap_or(line);
    Err(format!("Git: {line}"))
}

pub(super) fn why(e: &std::io::Error) -> String {
    match e.kind() {
        ErrorKind::NotFound => "Git isn't installed. Get it from git-scm.com.".to_owned(),
        _ => format!("Couldn't run git: {e}"),
    }
}

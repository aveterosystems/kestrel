//! Whether an agent is installed, new enough and signed in, and what mends it when it isn't.
//!
//! The program itself is asked, and everything it is asked has a time limit.
//!
//! - `finding`: where it is, and its version; `claude` and `codex`: what each says of its account, and how it signs in
//! - `running`: running it for one thing; `links`: which pages to sign in on are to be trusted

mod claude;
mod codex;
mod finding;
mod links;
mod running;
#[cfg(test)]
mod tests;

use std::{
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::Duration,
};

use crate::Kind;
use finding::Version;
pub use finding::find;
use running::ask;

/// How long a question about its state may take.
const PATIENCE: Duration = Duration::from_secs(20);
/// How long an update may take.
const UPDATE: Duration = Duration::from_secs(300);

/// How an agent stands on this computer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    /// It isn't installed.
    Missing,
    TooOld {
        program: PathBuf,
        has: String,
        needs: String,
    },
    SignedOut(PathBuf),
    /// It couldn't be told whether it is signed in, and why. It may well work.
    Unsure(PathBuf, String),
    SignedIn(PathBuf),
}

/// Finds out how it stands. This waits for the program, for the time of two questions at most.
pub fn look(kind: Kind) -> Standing {
    match find(kind) {
        Some(program) => stands(kind, program, PATIENCE),
        None => Standing::Missing,
    }
}

/// Has the program bring itself up to date.
pub fn update(kind: Kind, program: &Path) -> Result<(), String> {
    let why = match ask(kind, program, &["update"], UPDATE) {
        Ok((true, _)) => return Ok(()),
        Ok((false, _)) => format!("{} couldn't update itself.", kind.name()),
        Err(why) => why,
    };
    Err(format!("{why} Run “{} update” in a terminal.", kind.command()))
}

/// Has the program delete all it keeps of the conversations that ran in a folder.
pub fn forget(kind: Kind, program: &Path, folder: &Path) -> Result<(), String> {
    match kind {
        Kind::Claude => claude::forget(program, folder),
        // It never kept any.
        Kind::Codex => Ok(()),
    }
}

/// Has the program sign its user in. This waits until that is done, or until `given_up`. `tell` gets the link of the
/// page. When it is never told one, the program has opened the page itself.
pub fn sign_in(kind: Kind, program: &Path, given_up: &AtomicBool, tell: impl Fn(String)) -> Result<(), String> {
    match kind {
        Kind::Claude => claude::sign_in(program, given_up, tell),
        Kind::Codex => codex::sign_in(program, given_up, tell),
    }
}

fn stands(kind: Kind, program: PathBuf, patience: Duration) -> Standing {
    let has = match ask(kind, &program, &["--version"], patience) {
        Ok((_, said)) => Version::read(&said),
        // It would keep us waiting for the next answer as well.
        Err(why) => return Standing::Unsure(program, why),
    };
    // One that doesn't tell its version may still be new enough, and says so itself if it isn't.
    let needs = Version::needed(kind);
    if let Some(has) = has.filter(|has| *has < needs) {
        let (has, needs) = (has.to_string(), needs.to_string());
        return Standing::TooOld { program, has, needs };
    }
    let is_in = match kind {
        Kind::Claude => claude::is_signed_in(&program, patience),
        Kind::Codex => codex::is_signed_in(&program, patience),
    };
    match is_in {
        Ok(true) => Standing::SignedIn(program),
        Ok(false) => Standing::SignedOut(program),
        Err(why) => Standing::Unsure(program, why),
    }
}

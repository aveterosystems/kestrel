//! Whether an agent is installed, new enough and signed in, and what mends it when it isn't.
//!
//! The program itself is asked, and everything it is asked has a time limit.
//!
//! - `finding`: where it is, and its version; `claude`, `codex` and `gemini`: what each says of its account,
//!   and how it signs in
//! - `installing`: getting it with the script of its maker
//! - `running`: running it for one thing; `links`: which pages to sign in on are to be trusted

mod claude;
mod codex;
mod finding;
mod gemini;
mod installing;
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
pub use installing::install;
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

/// Finds out how it stands. This waits for the program, for the time of two questions at most. `home` is the folder for
/// its own login, of a kind that has one.
pub fn look(kind: Kind, home: Option<&Path>) -> Standing {
    match find(kind) {
        Some(program) => stands(kind, program, home, PATIENCE),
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
        // They never kept any.
        Kind::Codex | Kind::Gemini => Ok(()),
    }
}

/// Has the program sign its user in. This waits until that is done, or until `given_up`. `tell` gets the link of the
/// page. When it is never told one, the program has opened the page itself.
pub fn sign_in(
    kind: Kind,
    program: &Path,
    home: Option<&Path>,
    given_up: &AtomicBool,
    tell: impl Fn(String),
) -> Result<(), String> {
    match kind {
        Kind::Claude => claude::sign_in(program, given_up, tell),
        Kind::Codex => codex::sign_in(program, given_up, tell),
        Kind::Gemini => gemini::sign_in(program, home, given_up),
    }
}

/// Has the program end the login that it has for us. This is only for a kind with a login of its own.
pub fn sign_out(kind: Kind, program: &Path, home: Option<&Path>) -> Result<(), String> {
    match kind {
        Kind::Gemini => gemini::sign_out(program, home),
        Kind::Claude | Kind::Codex => Err(format!("Sign out of {} in a terminal.", kind.name())),
    }
}

fn stands(kind: Kind, program: PathBuf, home: Option<&Path>, patience: Duration) -> Standing {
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
        Kind::Gemini => gemini::is_signed_in(&program, home, patience),
    };
    match is_in {
        Ok(true) => Standing::SignedIn(program),
        Ok(false) => Standing::SignedOut(program),
        Err(why) => Standing::Unsure(program, why),
    }
}

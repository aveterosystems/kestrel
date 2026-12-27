//! What Claude Code says of its account, and having it sign its user in.

use std::{
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde_json::Value;

use super::{
    PATIENCE,
    links::leads_to,
    running::{ask, ends_well, no_start},
};
use crate::{Kind, agent::quiet};

/// Where the page to sign in may be.
const HOSTS: [&str; 3] = ["claude.ai", "claude.com", "anthropic.com"];

pub(super) fn is_signed_in(program: &Path, patience: Duration) -> Result<bool, String> {
    // It ends with an error when nobody is signed in, so only what it says counts.
    let (_, said) = ask(Kind::Claude, program, &["auth", "status"], patience)?;
    let said = serde_json::from_str::<Value>(&said).ok();
    let is_in = said.and_then(|said| said["loggedIn"].as_bool());
    is_in.ok_or_else(|| "Claude Code gave an answer that couldn't be read.".to_owned())
}

pub(super) fn forget(program: &Path, folder: &Path) -> Result<(), String> {
    let folder = folder.to_string_lossy();
    match ask(Kind::Claude, program, &["project", "purge", "--yes", &folder], PATIENCE) {
        Ok((true, _)) => Ok(()),
        _ => Err("Claude Code couldn't delete its own copy of the conversation.".to_owned()),
    }
}

/// Has it sign its user in, in the browser.
///
/// It opens the page with the program that `BROWSER` names. That is a small script of ours, which only writes down the
/// link, so that whoever signs in can open it in the browser they want. Nothing here sees what comes back.
pub(super) fn sign_in(program: &Path, given_up: &AtomicBool, tell: impl Fn(String)) -> Result<(), String> {
    let mut command = Command::new(program);
    quiet(command.args(["auth", "login"]).stdin(Stdio::null()));
    let silent = command.stdout(Stdio::null()).stderr(Stdio::null());
    let mut catcher = catch::Catcher::new();
    if let Some(catcher) = &catcher {
        silent.env("BROWSER", catcher.script());
    }
    let mut signing_in = silent.spawn().map_err(|e| no_start(Kind::Claude, &e))?;
    let is_in = ends_well(&mut signing_in, || {
        if let Some(link) = catcher.as_ref().and_then(|catcher| catcher.link()) {
            catcher = None;
            if leads_to(&link, &HOSTS) {
                tell(link);
            }
        }
        given_up.load(Ordering::Relaxed)
    });
    match is_in {
        Some(true) => Ok(()),
        _ => Err("Signing in didn't finish. Try again, or run “claude auth login” in a terminal.".to_owned()),
    }
}

#[cfg(unix)]
mod catch {
    use std::{
        fs::{self, DirBuilder, Permissions},
        os::unix::fs::{DirBuilderExt, PermissionsExt},
        path::PathBuf,
    };

    /// Writes the link beside itself, in one piece.
    const SCRIPT: &str = "#!/bin/sh\nprintf '%s' \"$1\" > \"$0.part\" && mv \"$0.part\" \"$0.link\"\n";

    /// A folder that only this user can read, with the script in it. It goes when this does.
    pub struct Catcher(PathBuf);

    impl Catcher {
        pub fn new() -> Option<Self> {
            let folder = std::env::temp_dir().join(format!("sign-in-{}", crate::new_id()));
            DirBuilder::new().mode(0o700).create(&folder).ok()?;
            let catcher = Self(folder);
            fs::write(catcher.script(), SCRIPT).ok()?;
            fs::set_permissions(catcher.script(), Permissions::from_mode(0o700)).ok()?;
            Some(catcher)
        }

        pub fn script(&self) -> PathBuf {
            self.0.join("open")
        }

        pub fn link(&self) -> Option<String> {
            fs::read_to_string(self.script().with_extension("link")).ok()
        }
    }

    impl Drop for Catcher {
        fn drop(&mut self) {
            // It is in the folder for temporary files, which is emptied in any case.
            let _ = fs::remove_dir_all(&self.0);
        }
    }
}

/// shortcut: on Windows the program opens the browser itself, so there is no link to copy. When it is known what it
/// does with `BROWSER` there, catch the link as well.
#[cfg(not(unix))]
mod catch {
    pub struct Catcher;

    impl Catcher {
        pub fn new() -> Option<Self> {
            None
        }

        pub fn script(&self) -> &'static str {
            ""
        }

        pub fn link(&self) -> Option<String> {
            None
        }
    }
}

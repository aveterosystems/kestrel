//! Where Claude Code is installed, and whether its user is signed in to it.

use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use serde_json::Value;

use super::quiet;

/// The program, where its installers put it. An app that isn't started from a terminal has a short search path.
pub fn find() -> Option<PathBuf> {
    let name = if cfg!(windows) { "claude.exe" } else { "claude" };
    let path = env::var_os("PATH").unwrap_or_default();
    let usual = usual_folders(env::home_dir().as_deref());
    let folders = env::split_paths(&path).chain(usual);
    folders.map(|folder| folder.join(name)).find(|file| file.is_file())
}

fn usual_folders(home: Option<&Path>) -> Vec<PathBuf> {
    let own = [
        ".local/bin",
        ".claude/local",
        ".npm-global/bin",
        ".bun/bin",
        ".volta/bin",
    ];
    let own = home.into_iter().flat_map(|home| own.map(|folder| home.join(folder)));
    own.chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
        .collect()
}

/// Whether it can be used as it is. It is the program that knows, so this asks it.
pub fn is_signed_in(program: &Path) -> Result<bool, String> {
    let mut command = Command::new(program);
    quiet(command.args(["auth", "status"]).stdin(Stdio::null()));
    let said = command
        .output()
        .map_err(|e| format!("Couldn't start Claude Code: {e}"))?;
    let status: Value = serde_json::from_slice(&said.stdout)
        .map_err(|_| "Couldn't tell whether Claude Code is signed in. Update it and try again.".to_owned())?;
    Ok(status["loggedIn"] == true)
}

/// Has the program sign its user in, which it does in the browser. This waits until that is done, or until `given_up`.
pub fn sign_in(program: &Path, given_up: &AtomicBool) -> Result<(), String> {
    let mut command = Command::new(program);
    quiet(command.args(["auth", "login"]).stdin(Stdio::null()));
    let silent = command.stdout(Stdio::null()).stderr(Stdio::null());
    let mut signing_in = silent.spawn().map_err(|e| format!("Couldn't start Claude Code: {e}"))?;
    loop {
        match signing_in.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(None) if !given_up.load(Ordering::Relaxed) => thread::sleep(Duration::from_millis(200)),
            _ => break,
        }
    }
    // It has ended already, or nobody waits for it any more.
    let _ = signing_in.kill();
    let _ = signing_in.wait();
    Err("Signing in didn't finish. Try again, or run “claude auth login” in a terminal.".to_owned())
}

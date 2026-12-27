//! Whether Claude Code is installed, new enough and signed in, and what mends it when it isn't.
//!
//! The program itself is asked, and everything it is asked has a time limit.

use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;

use crate::agent::quiet;

/// The first version that tells which messages it has read, and drops the others when it is stopped.
const OLDEST: Version = Version(2, 1, 280);
/// How long a question about its state may take.
const PATIENCE: Duration = Duration::from_secs(20);
/// How long an update may take.
const UPDATE: Duration = Duration::from_secs(300);
/// How often is looked whether it is done.
const BEAT: Duration = Duration::from_millis(100);

/// How Claude Code stands on this computer.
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
pub fn look() -> Standing {
    match find() {
        Some(program) => stands(program, PATIENCE),
        None => Standing::Missing,
    }
}

/// Has the program bring itself up to date.
pub fn update(program: &Path) -> Result<(), String> {
    let why = match ask(program, &["update"], UPDATE) {
        Ok((true, _)) => return Ok(()),
        Ok((false, _)) => "Claude Code couldn't update itself.".to_owned(),
        Err(why) => why,
    };
    Err(format!("{why} Run “claude update” in a terminal."))
}

/// Has the program sign its user in, which it does in the browser. This waits until that is done, or until `given_up`.
pub fn sign_in(program: &Path, given_up: &AtomicBool) -> Result<(), String> {
    let mut command = Command::new(program);
    quiet(command.args(["auth", "login"]).stdin(Stdio::null()));
    let silent = command.stdout(Stdio::null()).stderr(Stdio::null());
    let mut signing_in = silent.spawn().map_err(|e| no_start(&e))?;
    let is_in = ends_well(&mut signing_in, || given_up.load(Ordering::Relaxed));
    match is_in {
        Some(true) => Ok(()),
        _ => Err("Signing in didn't finish. Try again, or run “claude auth login” in a terminal.".to_owned()),
    }
}

/// The program, where its installers put it. An app that isn't started from a terminal has a short search path.
pub(crate) fn find() -> Option<PathBuf> {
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

fn stands(program: PathBuf, patience: Duration) -> Standing {
    let has = match ask(&program, &["--version"], patience) {
        Ok((_, said)) => Version::read(&said),
        // It would keep us waiting for the next answer as well.
        Err(why) => return Standing::Unsure(program, why),
    };
    // One that doesn't tell its version may still be new enough, and says so itself if it isn't.
    if let Some(has) = has.filter(|has| *has < OLDEST) {
        let (has, needs) = (has.to_string(), OLDEST.to_string());
        return Standing::TooOld { program, has, needs };
    }
    match ask(&program, &["auth", "status"], patience) {
        // It ends with an error when nobody is signed in, so only what it says counts.
        Ok((_, said)) => match serde_json::from_str::<Value>(&said).map(|said| said["loggedIn"].as_bool()) {
            Ok(Some(true)) => Standing::SignedIn(program),
            Ok(Some(false)) => Standing::SignedOut(program),
            _ => Standing::Unsure(program, "Claude Code gave an answer that couldn't be read.".to_owned()),
        },
        Err(why) => Standing::Unsure(program, why),
    }
}

/// What the program prints, and whether it ended well.
fn ask(program: &Path, arguments: &[&str], patience: Duration) -> Result<(bool, String), String> {
    let until = Instant::now() + patience;
    let mut command = Command::new(program);
    quiet(command.args(arguments).stdin(Stdio::null()));
    let piped = command.stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = piped.spawn().map_err(|e| no_start(&e))?;
    let output = child.stdout.take();
    let (tell, said) = mpsc::channel();
    // On a thread of its own, as something it has started may hold on to the pipe for longer than it lives.
    thread::spawn(move || {
        let mut all = Vec::new();
        // What was read before an error is judged like the rest.
        let _ = output.map(|mut output| output.read_to_end(&mut all));
        tell.send(String::from_utf8_lossy(&all).into_owned())
    });
    let late = "Claude Code didn't answer in time.";
    let is_well = ends_well(&mut child, || Instant::now() >= until).ok_or(late)?;
    let said = said.recv_timeout(until.saturating_duration_since(Instant::now()).max(BEAT));
    Ok((is_well, said.map_err(|_| late)?))
}

/// Waits until the program ends, and tells whether it ended well. `None` if it was given up, and then it is closed.
fn ends_well(child: &mut Child, is_given_up: impl Fn() -> bool) -> Option<bool> {
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status.success()),
            Ok(None) if !is_given_up() => thread::sleep(BEAT),
            _ => break,
        }
    }
    // If it has ended meanwhile, that is as well.
    let _ = child.kill();
    let _ = child.wait();
    None
}

fn no_start(why: &std::io::Error) -> String {
    format!("Couldn't start Claude Code: {why}.")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Version(u32, u32, u32);

impl Version {
    /// Reads "2.1.353 (Claude Code)".
    fn read(said: &str) -> Option<Self> {
        let mut parts = said.split_whitespace().next()?.split('.');
        let mut part = || {
            let digits = parts.next()?.split(|c: char| !c.is_ascii_digit()).next()?;
            digits.parse().ok()
        };
        Some(Self(part()?, part()?, part()?))
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_go_by_their_numbers() {
        let read = |said: &str| Version::read(said);
        assert_eq!(read("2.1.353 (Claude Code)\n"), Some(Version(2, 1, 353)));
        assert_eq!(read("2.2.0-beta.1 (Claude Code)"), Some(Version(2, 2, 0)));
        assert!(read("2.1.99").unwrap() < OLDEST && read("2.1.280").unwrap() >= OLDEST);
        assert!(read("10.0.0").unwrap() > OLDEST);
        assert_eq!((read(""), read("oh no")), (None, None));
    }

    /// A program that says what `script` says.
    #[cfg(unix)]
    fn stand_in(name: &str, script: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let file = env::temp_dir().join(format!("ecad-claude-{name}-{}", std::process::id()));
        std::fs::write(&file, format!("#!/bin/sh\n{script}\n")).unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        file
    }

    #[cfg(unix)]
    #[test]
    fn what_could_not_be_told_is_not_signed_out() {
        let stands = |name: &str, version: &str, status: &str| {
            let script = format!("case \"$1\" in --version) {version};; auth) {status};; esac");
            let program = stand_in(name, &script);
            let found = super::stands(program.clone(), Duration::from_millis(1500));
            std::fs::remove_file(&program).unwrap();
            (found, program)
        };
        let new = "echo '2.1.353 (Claude Code)'";
        let (found, program) = stands("in", new, r#"echo '{"loggedIn": true}'"#);
        assert_eq!(found, Standing::SignedIn(program));
        let (found, program) = stands("out", new, r#"echo '{"loggedIn": false}'; exit 1"#);
        assert_eq!(found, Standing::SignedOut(program));
        let (found, _) = stands("old", "echo '2.1.100 (Claude Code)'", "exit 1");
        assert!(matches!(found, Standing::TooOld { has, needs, .. } if has == "2.1.100" && needs == "2.1.280"));
        // One without a version isn't taken for an old one.
        let (found, program) = stands("odd", "exit 1", r#"echo '{"loggedIn": true}'"#);
        assert_eq!(found, Standing::SignedIn(program));
        let (found, _) = stands("strange", new, "echo 'oh no'; exit 1");
        assert!(matches!(found, Standing::Unsure(..)), "{found:?}");
        let begun = Instant::now();
        let (found, _) = stands("slow", new, "sleep 30");
        assert!(
            matches!(&found, Standing::Unsure(_, why) if why.contains("in time")),
            "{found:?}"
        );
        assert!(begun.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_program_that_does_not_start_is_not_signed_out() {
        let found = stands("/nowhere/claude".into(), PATIENCE);
        assert!(matches!(found, Standing::Unsure(_, why) if why.starts_with("Couldn't start")));
    }
}

//! Installing an agent the way its maker says to: with the maker's own script, which checks what it downloads and needs
//! no rights beyond the user's own.

use std::{process::Command, time::Duration};

use super::running::finish;
use crate::Kind;

/// How long it may take, over a slow connection as well.
const INSTALL: Duration = Duration::from_secs(20 * 60);

/// Installs the program for this user. It isn't signed in to yet.
pub fn install(kind: Kind) -> Result<(), String> {
    let mut command = match cfg!(windows) {
        true => on_windows(script(kind, "ps1")),
        false => in_shell(script(kind, "sh")),
    };
    // It would ask whether to start it at once.
    command.env("CODEX_NON_INTERACTIVE", "1");
    let (is_well, said) = finish(kind, command, INSTALL)?;
    outcome(kind, is_well, &said.unwrap_or_default())
}

/// Where the maker's script is, by the kind of system it is for.
fn script(kind: Kind, ending: &str) -> String {
    let address = match kind {
        Kind::Claude => "https://claude.ai/install",
        Kind::Codex => "https://chatgpt.com/codex/install",
        Kind::Gemini => "https://antigravity.google/cli/install",
    };
    format!("{address}.{ending}")
}

/// The script is there as a whole before any of it runs, as half of one could do harm. Nothing is said if it can't be
/// fetched.
fn in_shell(script: String) -> Command {
    let mut command = Command::new("bash");
    let all = "exec 2>&1; script=$(curl -fsL --proto =https \"$0\") && bash -c \"$script\"";
    command.args(["-c", all]).arg(script);
    command
}

fn on_windows(script: String) -> Command {
    let mut command = Command::new("powershell");
    let all = format!("$ErrorActionPreference = 'Stop'; Invoke-RestMethod '{script}' | Invoke-Expression");
    command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", &all]);
    command
}

/// The last line of a script that failed says why.
fn outcome(kind: Kind, is_well: bool, said: &str) -> Result<(), String> {
    if is_well {
        return Ok(());
    }
    let why = said.lines().map(str::trim).rfind(|line| !line.is_empty());
    let name = kind.name();
    Err(match why {
        Some(why) => format!("Couldn't install {name}. Its installer said: {why}"),
        None => format!("Couldn't install {name}. Are you online?"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_that_failed_says_why() {
        let said = "Detecting…\nFatal: Failed to download.\n\n";
        let why = outcome(Kind::Gemini, false, said).unwrap_err();
        assert_eq!(
            why,
            "Couldn't install Antigravity. Its installer said: Fatal: Failed to download."
        );
        assert_eq!(outcome(Kind::Gemini, true, said), Ok(()));
        assert!(
            outcome(Kind::Codex, false, "")
                .unwrap_err()
                .ends_with("Are you online?")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_script_that_cannot_be_fetched_is_not_run() {
        // Refused by the system at once, so this needs no network.
        let command = in_shell("https://127.0.0.1:1/install.sh".to_owned());
        let (is_well, said) = finish(Kind::Claude, command, Duration::from_secs(20)).unwrap();
        assert_eq!((is_well, said.as_deref()), (false, Some("")));
    }

    #[cfg(unix)]
    #[test]
    fn what_a_script_leaves_running_is_not_waited_for() {
        let mut command = Command::new("sh");
        command.args(["-c", "sleep 60 & echo done"]);
        let begun = std::time::Instant::now();
        let ended = finish(Kind::Claude, command, INSTALL).unwrap();
        assert_eq!(ended, (true, None));
        assert!(begun.elapsed() < Duration::from_secs(30));
    }

    /// `HOME=<an empty folder> PATH=/usr/bin:/bin`, as it installs them for real.
    #[test]
    #[ignore = "downloads the real programs"]
    fn every_agent_is_found_once_it_is_installed() {
        for kind in Kind::ALL {
            assert_eq!(crate::find(kind), None, "{kind:?} is there already");
            install(kind).unwrap();
            assert!(crate::find(kind).is_some(), "{kind:?}");
        }
    }
}

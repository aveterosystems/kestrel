//! Having Claude Code sign its user in, which it does in the browser.
//!
//! It opens the page with the program that `BROWSER` names. That is a small script of ours, which only writes down the
//! link, so that whoever signs in can open it in the browser they want. Nothing here sees what comes back.

use std::{
    path::Path,
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
};

use super::running::{ends_well, no_start};
use crate::agent::quiet;

/// Where the page to sign in may be.
const HOSTS: [&str; 3] = ["claude.ai", "claude.com", "anthropic.com"];

/// Has the program sign its user in. This waits until that is done, or until `given_up`. `tell` gets the link of the
/// page. When it is never told one, the program has opened the page itself.
pub fn sign_in(program: &Path, given_up: &AtomicBool, tell: impl Fn(String)) -> Result<(), String> {
    let mut command = Command::new(program);
    quiet(command.args(["auth", "login"]).stdin(Stdio::null()));
    let silent = command.stdout(Stdio::null()).stderr(Stdio::null());
    let mut catcher = catch::Catcher::new();
    if let Some(catcher) = &catcher {
        silent.env("BROWSER", catcher.script());
    }
    let mut signing_in = silent.spawn().map_err(|e| no_start(&e))?;
    let is_in = ends_well(&mut signing_in, || {
        if let Some(link) = catcher.as_ref().and_then(|catcher| catcher.link()) {
            catcher = None;
            if is_ours(&link) {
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

/// Whether a link leads to where one signs in to Claude, and nowhere else.
fn is_ours(link: &str) -> bool {
    let Some(rest) = link.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    let is_plain = host
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    let is_at = |ours: &str| {
        host.strip_suffix(ours)
            .is_some_and(|sub| sub.is_empty() || sub.ends_with('.'))
    };
    is_plain && HOSTS.iter().any(|ours| is_at(ours)) && !link.chars().any(|c| c.is_whitespace() || c.is_control())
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_links_to_claude_are_passed_on() {
        assert!(is_ours("https://claude.com/cai/oauth/authorize?code=true&state=a"));
        assert!(is_ours("https://console.anthropic.com"));
        for other in [
            "http://claude.ai/",
            "https://claude.ai@evil.example/",
            "https://evil.example/claude.ai",
            "https://evil.example?.claude.ai",
            "https://evil.example\\.claude.ai/",
            "https://notclaude.ai/",
            "file:///claude.ai",
            "https://claude.ai/ x",
        ] {
            assert!(!is_ours(other), "{other}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_link_is_told_and_giving_up_ends_the_program() {
        use std::{cell::RefCell, path::PathBuf};

        let program: PathBuf = crate::account::tests::stand_in(
            "login",
            r#"[ "$1 $2" = "auth login" ] && "$BROWSER" "https://claude.ai/oauth?a=b" && sleep 1"#,
        );
        let links = RefCell::new(vec![]);
        let done = sign_in(&program, &AtomicBool::new(false), |link| links.borrow_mut().push(link));
        assert_eq!(done, Ok(()));
        assert_eq!(*links.borrow(), ["https://claude.ai/oauth?a=b"]);
        let left = sign_in(&program, &AtomicBool::new(true), |_| {});
        assert!(left.is_err());
        std::fs::remove_file(program).unwrap();
    }
}

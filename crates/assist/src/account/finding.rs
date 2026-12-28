//! Where an agent's program is, and which version it is of.

use std::{
    env,
    path::{Path, PathBuf},
};

use crate::Kind;

/// The program, where its installers put it. An app that isn't started from a terminal has a short search path.
pub fn find(kind: Kind) -> Option<PathBuf> {
    let command = kind.command();
    let names = match cfg!(windows) {
        // What npm installs is a script.
        true => vec![format!("{command}.exe"), format!("{command}.cmd")],
        false => vec![command.to_owned()],
    };
    let path = env::var_os("PATH").unwrap_or_default();
    let usual = usual_folders(env::home_dir().as_deref());
    let folders = env::split_paths(&path).chain(usual);
    let mut files = folders.flat_map(|folder| names.iter().map(move |name| folder.join(name)).collect::<Vec<_>>());
    files.find(|file| file.is_file())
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
    // Where the installers for Windows put Antigravity and Codex.
    let local = env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let windows = local
        .into_iter()
        .flat_map(|local| ["agy/bin", "Programs/OpenAI/Codex/bin"].map(|folder| local.join(folder)));
    own.chain(["/opt/homebrew/bin", "/usr/local/bin"].map(PathBuf::from))
        .chain(windows)
        .collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Version(u32, u32, u32);

impl Version {
    /// The first one that can do all that is asked of it.
    pub fn needed(kind: Kind) -> Self {
        match kind {
            // It tells which messages it has read, and drops the others when it is stopped.
            Kind::Claude => Self(2, 1, 280),
            // It can have a thread with none of its own tools in it.
            Kind::Codex => Self(0, 179, 0),
            // It gives an agent the tools of a server at once, without being asked for them.
            Kind::Gemini => Self(1, 5, 30),
        }
    }

    /// Reads "2.1.353 (Claude Code)", "codex-cli 0.180.0" and "1.5.30".
    pub fn read(said: &str) -> Option<Self> {
        said.split_whitespace().find_map(Self::read_word)
    }

    fn read_word(word: &str) -> Option<Self> {
        let mut parts = word.split('.');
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

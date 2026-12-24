//! What can go wrong with a file, in words for the user.

use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    File(PathBuf, std::io::Error),
    /// Too broken to repair.
    Damaged {
        line: usize,
        why: &'static str,
    },
    /// The same, for a named file.
    DamagedFile {
        path: PathBuf,
        line: usize,
        why: &'static str,
    },
    /// Not the kind of file that was asked for.
    WrongKind {
        path: PathBuf,
        wanted: &'static str,
    },
    /// Saving would lose what a newer KiCad put there.
    Newer {
        path: PathBuf,
        version: u32,
    },
    ReadOnly(PathBuf),
    /// A project uses a sheet from outside its folder, so it cannot be copied as a whole.
    Outside(String),
    /// An edit that cannot be made.
    Edit(&'static str),
}

impl Error {
    pub(crate) fn file(path: &Path, e: std::io::Error) -> Self {
        Self::File(path.to_owned(), e)
    }

    /// Names the file a damage was found in.
    pub(crate) fn at(self, path: &Path) -> Self {
        match self {
            Self::Damaged { line, why } => Self::DamagedFile {
                path: path.to_owned(),
                line,
                why,
            },
            other => other,
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::File(path, e) => write!(f, "{}: {e}", path.display()),
            Self::Damaged { line, why } => write!(f, "The file is damaged at line {line}: {why}."),
            Self::DamagedFile { path, line, why } => {
                write!(f, "{} is damaged at line {line}: {why}.", path.display())
            }
            Self::WrongKind { path, wanted } => write!(f, "{} is not a KiCad {wanted}.", path.display()),
            Self::Newer { path, version } => write!(
                f,
                "{} is in a newer format ({version}) than this app knows, so it was not saved.",
                path.display()
            ),
            Self::ReadOnly(path) => write!(f, "{} is read-only.", path.display()),
            Self::Outside(sheet) => write!(f, "The sheet {sheet} is outside the project's folder."),
            Self::Edit(why) => write!(f, "The change could not be made: {why}."),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::File(_, e) => Some(e),
            _ => None,
        }
    }
}

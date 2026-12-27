//! What was fetched or given is kept, so that a document is asked for once.
//!
//! A document is a file named after its content, so that two links to the same one share it. Beside it is a note for
//! each address: where it came from, and when.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};

use crate::quoted::hash;

/// A document that is kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    /// The file, to be opened with [`crate::Document::open`].
    pub path: PathBuf,
    /// The address it came from in the end, which can differ from the one that was asked. For one from the user, what it
    /// was given for.
    pub address: String,
    /// When it came, in seconds since 1970.
    pub fetched: u64,
}

#[derive(Serialize, Deserialize)]
struct Note {
    asked: String,
    address: String,
    fetched: u64,
    /// The name of the document without its ending.
    content: String,
}

/// What the note for an address says, and the file it is about.
fn noted(folder: &Path, asked: &str) -> Option<(Note, PathBuf)> {
    let note: Note = serde_json::from_slice(&fs::read(note_path(folder, asked)).ok()?).ok()?;
    let path = folder.join(format!("{}.pdf", note.content));
    Some((note, path))
}

/// Whether there is something for an address. The file isn't read, as many are asked for at once.
pub(super) fn has(folder: &Path, asked: &str) -> bool {
    noted(folder, asked).is_some_and(|(_, path)| path.is_file())
}

/// What is kept for an address.
pub(super) fn kept(folder: &Path, asked: &str) -> Option<Kept> {
    let (note, path) = noted(folder, asked)?;
    // A document that was changed or cut since is fetched again.
    let is_whole = note.asked == asked && fs::read(&path).is_ok_and(|bytes| hash(&bytes) == note.content);
    is_whole.then_some(Kept {
        path,
        address: note.address,
        fetched: note.fetched,
    })
}

pub(super) fn keep(folder: &Path, asked: &str, from: &str, bytes: &[u8]) -> Result<Kept, String> {
    let note = Note {
        asked: asked.to_owned(),
        address: from.to_owned(),
        fetched: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs(),
        content: hash(bytes),
    };
    let path = folder.join(format!("{}.pdf", note.content));
    let written = fs::create_dir_all(folder)
        .and_then(|()| write(&path, bytes))
        .and_then(|()| {
            write(
                &note_path(folder, asked),
                serde_json::to_string_pretty(&note)?.as_bytes(),
            )
        });
    written.map_err(|e| format!("Couldn't keep the document: {e}"))?;
    Ok(Kept {
        path,
        address: note.address,
        fetched: note.fetched,
    })
}

fn note_path(folder: &Path, asked: &str) -> PathBuf {
    folder.join(format!("{}.json", hash(asked.as_bytes())))
}

/// Writes a file in one step, so that nobody finds half of it.
fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let unfinished = path.with_extension(format!("{}.part", std::process::id()));
    fs::write(&unfinished, bytes)?;
    fs::rename(&unfinished, path)
}

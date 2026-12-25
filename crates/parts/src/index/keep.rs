//! The file in which the index is kept from one start to the next.
//!
//! It is only a copy of what the libraries say: when it is missing, damaged or of another version, they are read
//! again.

use std::collections::HashMap;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{FootprintEntry, SymbolEntry};

/// To be raised with every change to what is kept or to how libraries are read.
const VERSION: u32 = 1;

/// What tells whether a library has changed: how many bytes it has, and a sum over names, sizes and times.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Stamp {
    pub size: u64,
    pub sum: u64,
}

/// The entries of a library as they were when it had this stamp.
#[derive(Clone, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>", serialize = "T: Serialize"))]
pub(super) struct Kept<T> {
    pub stamp: Stamp,
    #[serde(with = "shared")]
    pub entries: Arc<Vec<T>>,
    /// Files in it that could not be read.
    pub bad: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
pub(super) struct Keep {
    version: u32,
    pub symbols: HashMap<PathBuf, Kept<SymbolEntry>>,
    pub footprints: HashMap<PathBuf, Kept<FootprintEntry>>,
}

impl Keep {
    pub fn read(file: &Path) -> Self {
        let kept = std::fs::read(file)
            .ok()
            .and_then(|text| serde_json::from_slice(&text).ok());
        kept.filter(|kept: &Self| kept.version == VERSION).unwrap_or_default()
    }

    /// Through a file beside it, so that a second window never reads half an index.
    pub fn write(mut self, file: &Path) -> io::Result<()> {
        self.version = VERSION;
        std::fs::create_dir_all(file.parent().unwrap_or(Path::new("")))?;
        let draft = file.with_extension(format!("{}.draft", std::process::id()));
        let result = std::fs::write(&draft, serde_json::to_vec(&self)?).and_then(|()| std::fs::rename(&draft, file));
        if result.is_err() {
            let _ = std::fs::remove_file(&draft);
        }
        result
    }
}

mod shared {
    use super::*;

    pub fn serialize<S: serde::Serializer, T: Serialize>(entries: &Arc<Vec<T>>, to: S) -> Result<S::Ok, S::Error> {
        entries.as_slice().serialize(to)
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>, T: Deserialize<'de>>(
        from: D,
    ) -> Result<Arc<Vec<T>>, D::Error> {
        Vec::deserialize(from).map(Arc::new)
    }
}

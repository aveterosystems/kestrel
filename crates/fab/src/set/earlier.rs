//! Knowing the files of an earlier export again, so that nobody else's are written over unasked.

use std::collections::BTreeMap;
use std::fs;

use super::{Set, Target};

/// A sum over what each file held when it was written, by its name in the folder. A zip file has one.
pub type Sums = BTreeMap<String, u32>;

pub(super) fn sum(contents: &[u8]) -> u32 {
    crc32fast::hash(contents)
}

/// The files that `set` would write over although they are not as an export left them. `earlier` is what the
/// exports to this target gave as their [`Report::sums`](super::Report::sums).
pub fn strangers(set: &Set, target: &Target, earlier: &Sums) -> Vec<String> {
    let (folder, names) = match target {
        Target::Folder(path) => (Some(&**path), set.files.iter().map(|f| f.name.clone()).collect()),
        Target::Zip(path) => (path.parent(), Vec::from_iter(name_of(path))),
    };
    let is_strange = |name: &String| {
        let Some(path) = folder.map(|f| f.join(name)).filter(|p| p.exists()) else {
            return false;
        };
        // One that cannot be read is not known to be ours.
        let now = fs::read(path).ok().map(|contents| sum(&contents));
        now.is_none() || now != earlier.get(name).copied()
    };
    names.into_iter().filter(is_strange).collect()
}

/// A file's name as [`Sums`] has it.
pub(super) fn name_of(path: &std::path::Path) -> Option<String> {
    path.file_name().map(|name| name.to_string_lossy().into_owned())
}

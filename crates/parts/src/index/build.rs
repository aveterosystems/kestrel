//! Finds the libraries of a project, and reads those that are new or have changed.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_kicad::{KicadFolders, LibraryKind, ListedLibrary, listed_libraries};

use super::footprints::read_footprint;
use super::keep::{Keep, Kept, Stamp};
use super::symbols::read_symbols;
use super::{FootprintEntry, FootprintLibrary, Index, SymbolEntry, SymbolLibrary};

/// Reads what the libraries of a project hold. `kept` is the file for the index: what has not changed since it was
/// written is taken from there, and it is written anew when anything has. `own` are libraries to add that no table
/// needs to list.
pub fn read_index(project: &Path, folders: &KicadFolders, own: &[(LibraryKind, ListedLibrary)], kept: &Path) -> Index {
    let old = Keep::read(kept);
    let mut index = Index::default();
    let libraries = |kind, notes: &mut Vec<String>| {
        let mut all = listed_libraries(project, folders, kind);
        for (_, library) in own.iter().filter(|(k, library)| *k == kind && library.path.exists()) {
            if !all.iter().any(|listed| listed.path == library.path) {
                all.push(library.clone());
            }
        }
        let (known, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|library| library.is_kicads);
        notes.extend(
            others
                .iter()
                .map(|l| format!("{} is in an unsupported format.", l.name)),
        );
        known
    };
    let listed = libraries(LibraryKind::Symbols, &mut index.notes);
    let (symbols, new_symbols) = read_all(&listed, &old.symbols, symbol_library, &mut index.notes);
    index
        .symbols
        .extend(symbols.iter().map(|(library, kept)| SymbolLibrary {
            name: library.name.clone(),
            path: library.path.clone(),
            symbols: kept.entries.clone(),
            made: vec![],
        }));
    let listed = libraries(LibraryKind::Footprints, &mut index.notes);
    let (footprints, new_footprints) = read_all(&listed, &old.footprints, footprint_library, &mut index.notes);
    index
        .footprints
        .extend(footprints.iter().map(|(library, kept)| FootprintLibrary {
            name: library.name.clone(),
            path: library.path.clone(),
            footprints: kept.entries.clone(),
        }));
    let is_smaller = symbols.len() < old.symbols.len() || footprints.len() < old.footprints.len();
    if new_symbols || new_footprints || is_smaller {
        let mut keep = Keep::default();
        keep.symbols
            .extend(symbols.into_iter().map(|(library, kept)| (library.path.clone(), kept)));
        keep.footprints.extend(
            footprints
                .into_iter()
                .map(|(library, kept)| (library.path.clone(), kept)),
        );
        // Without it the next start takes longer, and nothing else.
        let _ = keep.write(kept);
    }
    index
}

const DAMAGED: &str = "The file is damaged. Some parts may be missing.";

type Read<T> = io::Result<Kept<T>>;

/// The entries of each library that can be read, and whether any had to be read from its files.
fn read_all<'a, T: Send + Sync + Clone>(
    libraries: &'a [ListedLibrary],
    old: &HashMap<PathBuf, Kept<T>>,
    read: impl Fn(&Path, Option<&Kept<T>>) -> Read<T> + Sync,
    notes: &mut Vec<String>,
) -> (Vec<(&'a ListedLibrary, Kept<T>)>, bool) {
    let entries = in_parallel(libraries, |library| read(&library.path, old.get(&library.path)));
    let mut is_new = false;
    let mut found = Vec::with_capacity(libraries.len());
    for (library, entries) in libraries.iter().zip(entries) {
        match entries {
            Ok(kept) => {
                is_new |= old.get(&library.path).is_none_or(|old| old.stamp != kept.stamp);
                notes.extend(kept.bad.iter().map(|bad| format!("{}: {bad}", library.name)));
                found.push((library, kept));
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                notes.push(format!("{} wasn't found at {}.", library.name, library.path.display()));
            }
            Err(e) => notes.push(format!("Couldn't read {}: {e}", library.name)),
        }
    }
    (found, is_new)
}

fn symbol_library(path: &Path, old: Option<&Kept<SymbolEntry>>) -> Read<SymbolEntry> {
    let about = std::fs::metadata(path)?;
    if about.is_dir() {
        // shortcut: a library that is a folder with one file for each symbol is only named, read it once KiCad's
        // own libraries come in that shape.
        return Err(io::Error::other("folders aren't supported yet"));
    }
    let mut sum = DefaultHasher::new();
    about.modified().ok().hash(&mut sum);
    let stamp = Stamp {
        size: about.len(),
        sum: sum.finish(),
    };
    if let Some(old) = old.filter(|old| old.stamp == stamp) {
        return Ok(old.clone());
    }
    let (entries, bad) = match read_symbols(path) {
        Ok((entries, true)) => (entries, vec![]),
        Ok((entries, false)) => (entries, vec![DAMAGED.into()]),
        Err(e) => (vec![], vec![e.to_string()]),
    };
    Ok(Kept {
        stamp,
        entries: Arc::new(entries),
        bad,
    })
}

fn footprint_library(path: &Path, old: Option<&Kept<FootprintEntry>>) -> Read<FootprintEntry> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(path)? {
        let entry = entry?;
        let file = entry.path();
        if file.extension().is_some_and(|e| e == "kicad_mod") {
            files.push((file, std::fs::metadata(entry.path())?));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut sum = DefaultHasher::new();
    for (file, about) in &files {
        (file.file_name(), about.len(), about.modified().ok()).hash(&mut sum);
    }
    let stamp = Stamp {
        size: files.iter().map(|(_, about)| about.len()).sum(),
        sum: sum.finish(),
    };
    if let Some(old) = old.filter(|old| old.stamp == stamp) {
        return Ok(old.clone());
    }
    let (mut entries, mut bad) = (Vec::with_capacity(files.len()), Vec::new());
    for (file, _) in &files {
        match read_footprint(file) {
            Ok(footprint) => entries.push(footprint),
            Err(e) => bad.push(e.to_string()),
        }
    }
    Ok(Kept {
        stamp,
        entries: Arc::new(entries),
        bad,
    })
}

/// Does the work for each of the items on all cores, and gives what came of it in their order.
fn in_parallel<T: Sync, R: Send>(items: &[T], work: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = AtomicUsize::new(0);
    let done = Mutex::new(Vec::with_capacity(items.len()));
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    std::thread::scope(|scope| {
        for _ in 0..cores.min(items.len()) {
            scope.spawn(|| {
                while let Some((n, item)) =
                    Some(next.fetch_add(1, Ordering::Relaxed)).and_then(|n| Some((n, items.get(n)?)))
                {
                    let result = work(item);
                    done.lock().unwrap_or_else(|e| e.into_inner()).push((n, result));
                }
            });
        }
    });
    let mut done = done.into_inner().unwrap_or_else(|e| e.into_inner());
    done.sort_by_key(|(n, _)| *n);
    done.into_iter().map(|(_, result)| result).collect()
}

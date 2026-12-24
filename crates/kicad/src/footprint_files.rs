//! Finding and reading the footprints of a board in the libraries they come from.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::SystemTime;

use ecad_model::{Board, DesignSettings, Layer, Library, LibraryFootprint, LibraryFootprints};

use crate::board::read_footprint;
use crate::libraries::{KicadFolders, Places};
use crate::settings::footprint_details;
use crate::tree::Tree;

/// The footprint files read so far. Kept from one check to the next, so that only those that have changed
/// are read again.
#[derive(Default)]
pub struct FootprintFiles {
    layers: Arc<Vec<Layer>>,
    read: HashMap<PathBuf, FootprintFile>,
}

/// One file, with nothing in it when it could not be read.
#[derive(Clone)]
struct FootprintFile {
    changed: Option<SystemTime>,
    footprint: Option<Arc<LibraryFootprint>>,
}

/// What the libraries have for the footprints of a board.
pub struct FoundFootprints {
    pub footprints: LibraryFootprints,
    /// The names of libraries of a kind that cannot be read, so that nobody knows what they hold.
    pub unread: Vec<Arc<str>>,
}

impl FootprintFiles {
    /// Looks up the footprints of the board at `path`, on all cores. `None` when `is_stopped` says so.
    pub fn find(
        &mut self,
        path: &Path,
        board: &Board,
        folders: &KicadFolders,
        is_stopped: &(dyn Fn() -> bool + Sync),
    ) -> Option<FoundFootprints> {
        if self.layers != board.layers {
            *self = Self {
                layers: board.layers.clone(),
                ..Self::default()
            };
        }
        let project = path.parent().unwrap_or(Path::new(""));
        let (mut found, files) = look_up(board, &Places { project, folders });
        self.read_changed(files.values(), is_stopped)?;
        for (id, file) in files {
            let read = self.read.get(&file).and_then(|file| file.footprint.clone());
            let unreadable = || format!("the file {} cannot be read", file.display()).into();
            found.footprints.insert(id, read.ok_or_else(unreadable));
        }
        Some(found)
    }

    fn read_changed<'a>(
        &mut self,
        files: impl Iterator<Item = &'a PathBuf>,
        is_stopped: &(dyn Fn() -> bool + Sync),
    ) -> Option<()> {
        let stale = files.filter_map(|path| {
            let changed = std::fs::metadata(path).and_then(|about| about.modified()).ok();
            let is_known = changed.is_some() && self.read.get(path).is_some_and(|file| file.changed == changed);
            (!is_known).then_some((path, changed))
        });
        let stale: Vec<_> = stale.collect();
        let layers = &*self.layers;
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::new();
            while let Some(&(path, changed)) = stale.get(next.fetch_add(1, Ordering::Relaxed)) {
                if is_stopped() {
                    break;
                }
                let footprint = read_file(path, layers).map(Arc::new);
                done.push((path.clone(), FootprintFile { changed, footprint }));
            }
            done
        };
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        let read: Vec<_> = std::thread::scope(|scope| {
            let threads: Vec<_> = (0..cores.min(stale.len())).map(|_| scope.spawn(work)).collect();
            let done = threads.into_iter().map(|thread| match thread.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            });
            done.flatten().collect()
        });
        self.read.extend(read);
        (!is_stopped()).then_some(())
    }
}

/// Finds the file of each footprint, by its library and name, and says why where there is none.
fn look_up(board: &Board, places: &Places) -> (FoundFootprints, BTreeMap<Arc<str>, PathBuf>) {
    let mut found = FoundFootprints {
        footprints: HashMap::new(),
        unread: Vec::new(),
    };
    let mut files = BTreeMap::new();
    let mut used: BTreeMap<&str, Vec<(&Arc<str>, &str)>> = BTreeMap::new();
    for footprint in board.footprints.iter() {
        // One that names no library was never taken from one.
        if let Some((library, name)) = footprint
            .library
            .split_once(':')
            .filter(|(library, _)| !library.is_empty())
        {
            used.entry(library).or_default().push((&footprint.library, name));
        }
    }
    let table = places.table("fp-lib-table");
    for (library, footprints) in used {
        let row = table.get(library);
        let why = match row.map(|row| places.footprints(row)) {
            None => format!("no list of libraries has {library}"),
            Some(Library::Off) => format!("the library {library} is switched off"),
            Some(Library::Missing(path)) => format!("the library {library} was not found at {path}"),
            Some(Library::Unknown) => {
                found.unread.push(library.into());
                continue;
            }
            Some(Library::Read(names)) => {
                let folder = row.map_or(Path::new(""), |row| Path::new(&row.path));
                for (id, name) in footprints {
                    if names.contains_key(name) {
                        files.insert(id.clone(), folder.join(format!("{name}.kicad_mod")));
                    } else {
                        let why = format!("the library {library} has no {name}");
                        found.footprints.insert(id.clone(), Err(why.into()));
                    }
                }
                continue;
            }
        };
        let why: Arc<str> = why.into();
        let missing = footprints.into_iter().map(|(id, _)| (id.clone(), Err(why.clone())));
        found.footprints.extend(missing);
    }
    (found, files)
}

fn read_file(path: &Path, layers: &[Layer]) -> Option<LibraryFootprint> {
    let tree = Tree::read(path).ok()?;
    let root = tree.root();
    if !matches!(root.head(), b"footprint" | b"module") {
        return None;
    }
    let footprint = read_footprint(&tree, layers)?;
    let mut settings = DesignSettings::default();
    footprint_details(root, &mut settings);
    Some(LibraryFootprint {
        footprint,
        details: settings.footprints.into_values().next().unwrap_or_default(),
        pads: settings.pads,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ecad_model::Footprint;

    const FOOTPRINT: &str = r#"(footprint "R" (version 20241229) (layer "F.Cu") (attr smd)
        (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu" "F.Mask") (die_length 0.5)))"#;

    fn board(folder: &Path, ids: &[&str]) -> Board {
        let text = ids
            .iter()
            .fold(String::from("(kicad_pcb (version 20241229)"), |text, id| {
                text + &format!(r#" (footprint "{id}" (layer "F.Cu") (at 1 2))"#)
            });
        let path = folder.join("board.kicad_pcb");
        std::fs::write(&path, text + ")").unwrap();
        crate::load_board(&path).unwrap().board
    }

    #[test]
    fn footprints_are_found_and_read_once_and_what_is_missing_is_named() {
        let folder = std::env::temp_dir().join(format!("footprint-files-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("own.pretty")).unwrap();
        let file = folder.join("own.pretty/R.kicad_mod");
        std::fs::write(&file, FOOTPRINT).unwrap();
        std::fs::write(folder.join("own.pretty/bad.kicad_mod"), "nothing").unwrap();
        let table = r#"(fp_lib_table (lib (name "own")(type "KiCad")(uri "${KIPRJMOD}/own.pretty"))
            (lib (name "gone")(type "KiCad")(uri "/nowhere")) (lib (name "off")(type "KiCad")(uri "/")(disabled))
            (lib (name "odd")(type "Eagle")(uri "/")))"#;
        std::fs::write(folder.join("fp-lib-table"), table).unwrap();
        let ids = ["own:R", "own:C", "own:bad", "gone:R", "off:R", "nobody:R", "odd:R", "R"];
        let board = board(&folder, &ids);
        let folders = KicadFolders {
            settings: folder.join("none"),
            shared: folder.join("none"),
        };
        let mut files = FootprintFiles::default();
        let mut find = |files: &mut FootprintFiles| files.find(&folder.join("b"), &board, &folders, &|| false).unwrap();
        let found = find(&mut files);
        let why = |id: &str| found.footprints[id].as_ref().map(|_| ()).unwrap_err().to_string();
        let read: &Arc<LibraryFootprint> = found.footprints["own:R"].as_ref().unwrap();
        let Footprint { pads, flags, .. } = &read.footprint;
        assert!(flags.smd && pads.len() == 1 && pads[0].layers.contains(board.layer("F.Mask").unwrap()));
        assert_eq!(read.pads[&pads[0].src.unwrap()].die_length, 500_000);
        assert_eq!(why("own:C"), "the library own has no C");
        assert!(
            why("own:bad").ends_with("bad.kicad_mod cannot be read"),
            "{}",
            why("own:bad")
        );
        assert_eq!(why("gone:R"), "the library gone was not found at /nowhere");
        assert_eq!(why("off:R"), "the library off is switched off");
        assert_eq!(why("nobody:R"), "no list of libraries has nobody");
        assert_eq!((found.unread.len(), found.footprints.len()), (1, 6));
        let again = find(&mut files);
        assert!(Arc::ptr_eq(read, again.footprints["own:R"].as_ref().unwrap()));
        std::fs::remove_file(&file).unwrap();
        assert!(find(&mut files).footprints["own:R"].is_err());
        assert!(files.find(&folder, &board, &folders, &|| true).is_none());
        std::fs::remove_dir_all(folder).unwrap();
    }
}

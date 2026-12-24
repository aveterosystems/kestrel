//! Finding and reading the libraries a schematic takes its parts from.
//!
//! KiCad lists libraries in tables: one of the user's own, and one beside the project that goes
//! before it. A table names each library and says where it is, with variables in the path.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_model::{Libraries, Library, Schematic, SymbolDef};

use crate::load_symbols;
use crate::tree::{Node, Tree};

/// Where KiCad keeps what belongs to no project.
#[derive(Clone, Debug)]
pub struct KicadFolders {
    /// The user's own tables, such as `~/Library/Preferences/kicad/10.0`.
    pub settings: PathBuf,
    /// The libraries KiCad comes with, in `symbols` and `footprints`.
    pub shared: PathBuf,
}

/// Reads the libraries that a schematic uses. This opens large files, so it takes a while.
pub fn load_libraries(top: &Path, schematic: &Schematic, folders: &KicadFolders) -> Libraries {
    let project = top.parent().unwrap_or(Path::new(""));
    let places = Places { project, folders };
    let all = || schematic.sheets.iter().flat_map(|s| s.symbols.iter());
    let symbols: HashSet<&str> = all().map(|s| &*s.id).collect();
    let properties = all().flat_map(|s| &s.properties);
    let footprints: HashSet<&str> = properties
        .filter(|p| &*p.name == "Footprint")
        .map(|p| &*p.text.text)
        .collect();
    let library = |id: &&str| id.split_once(':').map(|(library, _)| library.to_owned());
    let load = |table: &str, used: &HashSet<&str>| {
        let wanted: HashSet<String> = used.iter().filter_map(library).collect();
        let mut rows = places.table(table);
        rows.retain(|name, _| wanted.contains(&**name));
        rows
    };
    Libraries {
        symbols: load("sym-lib-table", &symbols)
            .into_iter()
            .map(|(name, row)| {
                let read = places.symbols(&name, &row, &symbols);
                (name, read)
            })
            .collect(),
        footprints: load("fp-lib-table", &footprints)
            .into_iter()
            .map(|(name, row)| (name, places.footprints(&row)))
            .collect(),
    }
}

/// A line of a table.
struct Row {
    kind: String,
    path: String,
    off: bool,
}

struct Places<'a> {
    project: &'a Path,
    folders: &'a KicadFolders,
}

impl Places<'_> {
    /// The rows of the user's table and the project's, whose rows go first.
    fn table(&self, file: &str) -> BTreeMap<Arc<str>, Row> {
        let mut rows = BTreeMap::new();
        for folder in [&*self.folders.settings, self.project] {
            self.read_table(&folder.join(file), &mut rows, 0);
        }
        rows
    }

    /// A table that is not there, or is damaged, lists nothing.
    fn read_table(&self, path: &Path, rows: &mut BTreeMap<Arc<str>, Row>, depth: u32) {
        let Ok(tree) = Tree::read(path) else { return };
        for line in tree.root().all("lib") {
            let word = |name| first(line, name).unwrap_or_default();
            let row = Row {
                kind: word("type"),
                path: self.expand(&word("uri")),
                off: line.has("disabled") || line.get("disabled").is_some_and(Node::is_on),
            };
            // A row can stand for a whole table. One that lists itself has to end.
            if row.kind == "Table" {
                if !row.off && depth < 8 {
                    self.read_table(Path::new(&row.path), rows, depth + 1);
                }
                continue;
            }
            rows.insert(word("name").into(), row);
        }
    }

    /// Fills in variables. Those nobody knows stay as written, so that the text says what is wrong.
    fn expand(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once("${") {
            out.push_str(before);
            let Some((name, after)) = after.split_once('}') else {
                rest = &rest[before.len()..];
                break;
            };
            match self.variable(name) {
                Some(value) => out.push_str(&value),
                None => out.push_str(&format!("${{{name}}}")),
            }
            rest = after;
        }
        out + rest
    }

    // shortcut: variables set in KiCad's own preferences are not read, read `kicad_common.json` once
    // someone has libraries behind one.
    fn variable(&self, name: &str) -> Option<String> {
        let text = |path: &Path| path.to_string_lossy().into_owned();
        if name == "KIPRJMOD" {
            return Some(text(self.project));
        }
        let own = std::env::var(name).ok();
        own.or_else(|| {
            // Each version has its own name for these, and every version knows those of the others.
            let what = name
                .strip_prefix("KICAD")?
                .trim_start_matches(|c: char| c.is_ascii_digit());
            match what {
                "_SYMBOL_DIR" => Some(text(&self.folders.shared.join("symbols"))),
                "_FOOTPRINT_DIR" => Some(text(&self.folders.shared.join("footprints"))),
                _ => None,
            }
        })
    }

    fn symbols(&self, name: &str, row: &Row, used: &HashSet<&str>) -> Library<SymbolDef> {
        let path = Path::new(&row.path);
        if row.off {
            return Library::Off;
        }
        if !path.exists() {
            return Library::Missing(row.path.clone());
        }
        // shortcut: only files of KiCad's own kind of version 6 and later are read, add folders
        // and older files when someone needs them.
        let Ok(loaded) = load_symbols(path) else {
            return Library::Unknown;
        };
        let named = loaded.symbols.into_iter().filter_map(|s| {
            // The file may have another name than the library.
            let short: Arc<str> = s.id.split_once(':')?.1.into();
            used.contains(&*format!("{name}:{short}")).then_some((short, s))
        });
        Library::Read(named.collect())
    }

    fn footprints(&self, row: &Row) -> Library<()> {
        if row.off {
            return Library::Off;
        }
        if row.kind != "KiCad" {
            return Library::Unknown;
        }
        let Ok(files) = std::fs::read_dir(&row.path) else {
            return Library::Missing(row.path.clone());
        };
        let names = files.filter_map(|f| {
            let name = f.ok()?.file_name().into_string().ok()?;
            Some((name.strip_suffix(".kicad_mod")?.into(), ()))
        });
        Library::Read(names.collect())
    }
}

fn first(node: Node, name: &str) -> Option<String> {
    Some(node.get(name)?.arg(0)?.text().into_owned())
}

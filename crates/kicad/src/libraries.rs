//! Finding and reading the libraries a schematic takes its parts from.
//!
//! KiCad lists libraries in tables: one of the user's own, and one beside the project that goes
//! before it. A table names each library and says where it is, with variables in the path.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_model::{Libraries, Library, Schematic, SymbolDef};

use crate::tree::{Node, Tree};
use crate::{Error, load_symbols};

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

/// Which of the tables of libraries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LibraryKind {
    Symbols,
    Footprints,
    /// Pieces of circuits with their layouts, which KiCad calls design blocks.
    Blocks,
}

impl LibraryKind {
    /// What KiCad calls the file of the table, in the user's settings and beside a project.
    pub fn table(self) -> &'static str {
        match self {
            Self::Symbols => "sym-lib-table",
            Self::Footprints => "fp-lib-table",
            Self::Blocks => "design-block-lib-table",
        }
    }
}

/// A library that is switched on in a table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListedLibrary {
    pub name: Arc<str>,
    /// With its variables filled in.
    pub path: PathBuf,
    /// Whether it is of KiCad's own kind, which is the only one that is read.
    pub is_kicads: bool,
}

/// The libraries that a project in this folder can use, by name: those of the user, and its own in place of any
/// with the same name.
pub fn listed_libraries(project: &Path, folders: &KicadFolders, kind: LibraryKind) -> Vec<ListedLibrary> {
    let rows = Places { project, folders }.table(kind.table());
    let on = rows.into_iter().filter(|(_, row)| !row.off);
    on.map(|(name, row)| ListedLibrary {
        name,
        is_kicads: row.kind == "KiCad",
        path: row.path.into(),
    })
    .collect()
}

/// A line of a table.
pub(crate) struct Row {
    kind: String,
    pub path: String,
    off: bool,
}

pub(crate) struct Places<'a> {
    pub project: &'a Path,
    pub folders: &'a KicadFolders,
}

impl Places<'_> {
    /// The rows of the user's table and the project's, whose rows go first.
    pub fn table(&self, file: &str) -> BTreeMap<Arc<str>, Row> {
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

    /// Fills in `${NAME}` and `$(NAME)`. Names nobody knows stay as written, so that the text says
    /// what is wrong.
    fn expand(&self, text: &str) -> String {
        let mut out = String::new();
        let mut rest = text;
        while let Some((before, after)) = rest.split_once('$') {
            out.push_str(before);
            let inner = after.strip_prefix('{').and_then(|a| a.split_once('}'));
            let inner = inner.or_else(|| after.strip_prefix('(')?.split_once(')'));
            let known = inner.and_then(|(name, after)| Some((self.variable(name)?, after)));
            let (value, after) = known.unwrap_or(("$".into(), after));
            out.push_str(&value);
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
                "_DESIGN_BLOCK_DIR" => Some(text(&self.folders.shared.join("blocks"))),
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
            // Old files name the library as well, which may be called otherwise now.
            let short: Arc<str> = s.id.rsplit(':').next()?.into();
            used.contains(&*format!("{name}:{short}")).then_some((short, s))
        });
        Library::Read(named.collect())
    }

    /// The names of the footprints in a library.
    pub fn footprints(&self, row: &Row) -> Library<()> {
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

const NO_SYMBOL: Error = Error::Edit("that symbol isn't in any enabled library");

/// One symbol by its full name, such as `Device:R`, as [`crate::LoadedSymbols::with_text`] gives it.
pub fn load_symbol(top: &Path, folders: &KicadFolders, id: &str) -> Result<SymbolDef, Error> {
    let project = top.parent().unwrap_or(Path::new(""));
    let (library, name) = id.split_once(':').ok_or(NO_SYMBOL)?;
    let mut rows = Places { project, folders }.table("sym-lib-table");
    let row = rows.remove(library).filter(|row| !row.off).ok_or(NO_SYMBOL)?;
    let loaded = load_symbols(Path::new(&row.path))?;
    let is_it = |s: &SymbolDef| s.id.rsplit(':').next() == Some(name);
    let at = loaded.symbols.iter().position(is_it).ok_or(NO_SYMBOL)?;
    // The project may call the library something else than its file is called.
    Ok(SymbolDef {
        id: id.into(),
        ..loaded.with_text(at)?
    })
}

fn first(node: Node, name: &str) -> Option<String> {
    Some(node.get(name)?.arg(0)?.text().into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variables_in_paths_are_filled_in() {
        let folders = KicadFolders {
            settings: "/settings".into(),
            shared: "/shared".into(),
        };
        let places = Places {
            project: Path::new("/project"),
            folders: &folders,
        };
        for (text, path) in [
            ("${KIPRJMOD}/a.pretty", "/project/a.pretty"),
            ("$(KIPRJMOD)/a.pretty", "/project/a.pretty"),
            ("${KICAD8_SYMBOL_DIR}/b", "/shared/symbols/b"),
            ("${KICAD10_FOOTPRINT_DIR}/b", "/shared/footprints/b"),
            ("${KICAD10_DESIGN_BLOCK_DIR}/b", "/shared/blocks/b"),
            (
                "a$b/${NOBODY_KNOWS_THIS}/${KIPRJMOD",
                "a$b/${NOBODY_KNOWS_THIS}/${KIPRJMOD",
            ),
            ("${é", "${é"),
            ("$é$é", "$é$é"),
            ("$", "$"),
        ] {
            // As paths, since Windows puts its own kind of slash between folders and takes both.
            assert_eq!(Path::new(&places.expand(text)), Path::new(path));
        }
    }
}

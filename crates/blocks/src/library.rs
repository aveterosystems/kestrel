//! The blocks that libraries hold. What they are called and what is said of them is known without reading the circuit,
//! which is only done for the one that is placed.
//!
//! A library is a folder that ends in `.kicad_blocks`, with a folder for each block, as in KiCad's
//! `common/design_block_io.cpp`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ecad_edit::Block;
use ecad_edit::schematic::{Clipboard, SheetItem};
use ecad_kicad::{ListedLibrary, load_board, load_schematic};
use ecad_model::{Board, Sheet};
use ecad_nets::Item;
use serde::{Deserialize, Serialize};

/// What the folder of a block ends in.
pub(crate) const ENDING: &str = "kicad_block";

/// What is said of a block, in the file beside its circuit.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct About {
    pub description: String,
    pub keywords: String,
    /// Kept for KiCad, which gives them to the sheet or group that the block becomes.
    pub fields: BTreeMap<String, String>,
}

impl About {
    /// What is said here, and of the rest what another one says.
    pub(crate) fn or(self, other: Self) -> Self {
        let text = |one: String, other: String| if one.is_empty() { other } else { one };
        let mut fields = other.fields;
        fields.extend(self.fields);
        Self {
            description: text(self.description, other.description),
            keywords: text(self.keywords, other.keywords),
            fields,
        }
    }
}

/// A block in a library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BlockEntry {
    pub library: Arc<str>,
    pub name: String,
    pub about: About,
    pub has_circuit: bool,
    pub has_layout: bool,
    folder: PathBuf,
}

/// A block that was read, ready to be placed.
#[derive(Clone, Debug)]
pub struct Content {
    /// `None` for one that is only a layout, as KiCad can make them.
    pub circuit: Option<Clipboard>,
    /// `None` without a board, or without parts on it.
    pub layout: Option<Arc<Block>>,
}

/// The blocks of all these libraries, in the order of their names. A library that can't be read has none.
pub fn list_blocks(libraries: &[ListedLibrary]) -> Vec<BlockEntry> {
    let mut all: Vec<BlockEntry> = libraries.iter().filter(|l| l.is_kicads).flat_map(blocks_of).collect();
    all.sort_by_key(|entry| (entry.name.to_lowercase(), entry.library.clone()));
    all
}

fn blocks_of(library: &ListedLibrary) -> Vec<BlockEntry> {
    let Ok(folders) = fs::read_dir(&library.path) else {
        return vec![];
    };
    let entry = |folder: PathBuf| {
        let is_block = folder.extension().is_some_and(|ending| ending == ENDING) && folder.is_dir();
        let name = folder.file_stem().filter(|_| is_block)?.to_str()?.to_owned();
        let about = fs::read(file(&folder, &name, "json")).ok();
        Some(BlockEntry {
            library: library.name.clone(),
            about: about
                .and_then(|text| serde_json::from_slice(&text).ok())
                .unwrap_or_default(),
            has_circuit: file(&folder, &name, "kicad_sch").is_file(),
            has_layout: file(&folder, &name, "kicad_pcb").is_file(),
            name,
            folder,
        })
    };
    let entries = folders.flatten().filter_map(|found| entry(found.path()));
    entries.collect()
}

pub(crate) fn file(folder: &Path, name: &str, ending: &str) -> PathBuf {
    folder.join(format!("{name}.{ending}"))
}

impl BlockEntry {
    /// Reads the circuit and the layout. An error is in words for the user.
    pub fn read(&self) -> Result<Content, String> {
        let failed = |why: String| format!("Couldn't read {}: {why}", self.name);
        let circuit = self.has_circuit.then(|| self.circuit().map_err(failed)).transpose()?;
        let layout = match self.has_layout {
            true => {
                let loaded = load_board(&file(&self.folder, &self.name, "kicad_pcb"));
                layout(&loaded.map_err(|why| failed(why.to_string()))?.board)
            }
            false => None,
        };
        Ok(Content { circuit, layout })
    }

    fn circuit(&self) -> Result<Clipboard, String> {
        let loaded = load_schematic(&file(&self.folder, &self.name, "kicad_sch")).map_err(|why| why.to_string())?;
        let sheet = loaded.schematic.sheets.first().ok_or("it has no sheet")?;
        if !sheet.children.is_empty() {
            return Err("it has sheets inside, which can't be placed yet".into());
        }
        let items = everything_on(sheet);
        if items.is_empty() {
            return Err("it's empty".into());
        }
        Clipboard::copy(&loaded.schematic, 0, &items).map_err(|why| why.to_string())
    }
}

/// All that is on the board of a block, as something to lay other parts out by.
fn layout(board: &Board) -> Option<Arc<Block>> {
    let all: Vec<_> = crate::layout::everything_on(board).collect();
    Block::new(board, &all).map(Arc::new)
}

/// All things on the first sheet.
fn everything_on(sheet: &Sheet) -> Vec<SheetItem> {
    fn each<T>(list: &[T], item: fn(u32) -> Item) -> impl Iterator<Item = Item> {
        (0..list.len() as u32).map(item)
    }
    let items = each(&sheet.symbols, Item::Symbol)
        .chain(each(&sheet.wires, Item::Wire))
        .chain(each(&sheet.junctions, Item::Junction))
        .chain(each(&sheet.no_connects, Item::NoConnect))
        .chain(each(&sheet.bus_entries, Item::BusEntry))
        .chain(each(&sheet.labels, Item::Label))
        .chain(each(&sheet.shapes, Item::Shape))
        .chain(each(&sheet.texts, Item::Text))
        .chain(each(&sheet.pictures, Item::Picture))
        .chain(each(&sheet.tables, Item::Table));
    items.map(|item| SheetItem { sheet: 0, item }).collect()
}

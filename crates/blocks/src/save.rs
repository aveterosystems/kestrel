//! Putting a block in a library. Its files are made aside and the folder is then renamed, so that there is never half
//! of one.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use ecad_edit::schematic::{self, Clipboard, References, SheetItem};
use ecad_edit::{Command, Error, History, Item};
use ecad_kicad::{LoadedBoard, Tree, load_schematic, new_project, save, write_board, write_schematic};
use ecad_model::{Board, Point, Schematic, Title};

use crate::About;
use crate::layout::everything_on;
use crate::library::{ENDING, file};

/// What becomes a block.
pub struct NewBlock<'a> {
    pub name: &'a str,
    pub about: About,
    pub schematic: &'a Schematic,
    /// The use of the sheet that is shown, whose references are taken.
    pub instance: usize,
    /// Things of one sheet.
    pub items: &'a [SheetItem],
    pub layout: Option<Laid<'a>>,
}

/// The layout of the parts.
pub struct Laid<'a> {
    /// The file the board is from, and the board as it is now.
    pub loaded: &'a LoadedBoard,
    pub board: &'a Board,
    /// What goes along, such as [`with_copper`](crate::with_copper) gives it.
    pub items: &'a [Item],
}

/// Why a block isn't in the library.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotSaved {
    /// There is one with this name, and nobody said that it may go.
    Taken,
    /// In words for the user.
    Failed(String),
}

/// Why a block can't have this name, which its folder and its files get. `None` if it can.
pub fn wrong_name(name: &str) -> Option<&'static str> {
    // KiCad takes what is before the first point for the name.
    let is_wrong = |c: char| c.is_control() || r#"/\:*?"<>|."#.contains(c);
    if name.trim().is_empty() {
        Some("Enter a name.")
    } else if name.trim() != name {
        Some("A name can't start or end with a space.")
    } else if name.chars().any(is_wrong) {
        Some(r#"A name can't have / \ : * ? " < > | or a point."#)
    } else {
        None
    }
}

/// Makes the block in the folder of a library, which is made if it isn't there. One that is replaced leaves the new
/// one what was said of it, where that says nothing.
pub fn save_block(library: &Path, new: &NewBlock, replaces: bool) -> Result<(), NotSaved> {
    if let Some(why) = wrong_name(new.name) {
        return Err(NotSaved::Failed(why.into()));
    }
    let folder = library.join(format!("{}.{ENDING}", new.name));
    if folder.exists() && !replaces {
        return Err(NotSaved::Taken);
    }
    let old = fs::read(file(&folder, new.name, "json")).ok();
    let old: Option<About> = old.and_then(|text| serde_json::from_slice(&text).ok());
    let about = new.about.clone().or(old.unwrap_or_default());
    let aside = library.join(format!(".new-{}", std::process::id()));
    let made = make(&aside, new, &about).and_then(|made| {
        // The old one is only gone once the new one is in its place.
        let old = aside.join("old");
        if folder.exists() {
            fs::rename(&folder, &old).map_err(words)?;
        }
        fs::rename(&made, &folder).map_err(|why| {
            let _ = fs::rename(&old, &folder);
            words(why)
        })
    });
    let _ = fs::remove_dir_all(&aside);
    made.map_err(|why| NotSaved::Failed(format!("Couldn't save the block: {why}")))
}

fn words(why: impl std::fmt::Display) -> String {
    why.to_string()
}

/// The files of the block in a folder of its own, inside another that is only for this.
fn make(aside: &Path, new: &NewBlock, about: &About) -> Result<PathBuf, String> {
    let _ = fs::remove_dir_all(aside);
    fs::create_dir_all(aside).map_err(words)?;
    let folder = aside.join(new.name);
    let project = new_project(&folder).map_err(words)?;
    fs::remove_file(&project).map_err(words)?;
    circuit(&file(&folder, new.name, "kicad_sch"), new)?;
    let board = file(&folder, new.name, "kicad_pcb");
    match &new.layout {
        Some(layout) => write(&laid(layout)?, &board)?,
        None => fs::remove_file(&board).map_err(words)?,
    }
    let about = serde_json::to_vec_pretty(about).map_err(words)?;
    fs::write(file(&folder, new.name, "json"), about).map_err(words)?;
    Ok(folder)
}

/// Saves a file in place of the empty one of a new project, of which no copy has to stay.
fn write(tree: &Tree, path: &Path) -> Result<(), String> {
    match save(tree, path).map_err(words)?.backup {
        Some(empty) => fs::remove_file(empty).map_err(words),
        None => Ok(()),
    }
}

/// Puts the circuit on the empty sheet in a file.
fn circuit(path: &Path, new: &NewBlock) -> Result<(), String> {
    let loaded = load_schematic(path).map_err(words)?;
    let mut history = schematic::History::new(loaded.schematic.clone());
    let clipboard = Clipboard::copy(new.schematic, new.instance, new.items).map_err(words)?;
    let paste = schematic::Command::Paste {
        clipboard: clipboard.into(),
        sheet: 0,
        by: Point::ZERO,
        references: References::Keep,
    };
    history.apply(&paste).map_err(words)?;
    let written = write_schematic(&loaded, history.schematic()).map_err(words)?;
    for sheet in written {
        write(&sheet.tree, &sheet.path)?;
    }
    Ok(())
}

/// The file of the board with nothing on it but the block. So it keeps its layers and what it is made of.
fn laid(layout: &Laid) -> Result<Tree, String> {
    let keeps: HashSet<Item> = layout.items.iter().copied().collect();
    let mut history = History::new(layout.board.clone());
    let others = |board: &Board| {
        everything_on(board)
            .filter(|item| !keeps.contains(item))
            .collect::<Vec<_>>()
    };
    let items = others(history.board());
    if !items.is_empty() {
        let unlock = Command::Lock {
            items: items.clone(),
            locked: false,
        };
        let done = history
            .apply(&unlock)
            .and_then(|_| history.apply(&Command::Delete { items }));
        done.map_err(|why: Error| words(why))?;
    }
    let mut board = history.board().clone();
    // The title block says who made the board it is from.
    board.title = Title {
        paper: board.title.paper,
        ..Title::default()
    };
    write_board(layout.loaded, &board).map_err(words)
}

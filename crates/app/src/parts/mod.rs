//! The part browser: every library in one list, with the symbol, the footprint and the 3D model of a part side by side.
//! It opens as a window, or stays beside the drawings as a panel.
//!
//! What the libraries hold, the search and the checks are worked out in `ecad_parts`. In reading order:
//!
//! - `places`: where the libraries are
//! - `reading`: reading them in the background
//! - `used`: the parts that this project has already
//! - `finding`: the shelves, the search and the list
//! - `chosen`: reading the part that is chosen, and checking it
//! - `picking`: another footprint for symbols, from a list that opens under their properties
//! - `footprint_files`: the file of a footprint, for the footprint editor
//! - `symbol_files`: the library of a symbol, for the symbol editor
//! - `stage`: the three drawings of it, with the pins that are pointed at lit in all of them
//! - `thumbs`: the small footprints in the list
//! - `importing`: parts out of the zips of part sites
//! - `opening`: as a window or as a panel
//! - `placing`: putting the part on the board
//! - `view`: drawing all this

mod chosen;
mod finding;
mod footprint_files;
mod importing;
mod opening;
mod picking;
pub(crate) mod places;
mod placing;
mod reading;
mod stage;
mod symbol_files;
#[cfg(test)]
pub(crate) mod tests;
mod thumbs;
mod used;
mod view;

pub(crate) use stage::{Drawing, RADIUS, Stage, StageOf};

use std::{collections::HashMap, path::PathBuf, sync::Arc};

use ecad_parts::{Search, SymbolPlace};
use gpui::{Context, FocusHandle, Task, UniformListScrollHandle};
use serde::{Deserialize, Serialize};

use crate::{
    parts::{
        chosen::Part,
        finding::{Rows, Shelf},
        importing::Import,
        picking::Picking,
        places::Places,
        thumbs::Thumbs,
        used::Used,
    },
    workspace::Workspace,
};

/// The state of the part browser.
pub(crate) struct PartBrowser {
    pub places: Places,
    /// All parts, once they are read.
    search: Option<Arc<Search>>,
    reading: Option<Task<()>>,
    /// The folder of the project they were read for.
    read_for: Option<PathBuf>,
    used: Used,
    shelf: Shelf,
    rows: Rows,
    /// The part chosen in the list.
    at: Option<SymbolPlace>,
    /// The part on show, which is the one chosen as soon as it has been read.
    part: Option<Part>,
    loading: Option<Task<()>>,
    /// Reads a zip, whatever is read besides.
    importing: Option<Task<()>>,
    /// The part of a zip that is on show in place of the chosen one.
    import: Option<Import>,
    /// Asks whether the user's own library may go on KiCad's list.
    asks_kicad: bool,
    /// The name of the part to choose once the libraries have been read again.
    wanted: Option<String>,
    /// The footprints chosen in place of the usual ones, by the name of the symbol.
    footprints: HashMap<String, String>,
    /// The pins that are pointed at, by their place in the part's joined pins.
    lit: Option<usize>,
    stage: Stage,
    thumbs: Thumbs,
    /// The list of footprints for symbols that is open, or was last.
    picking: Picking,
    /// The list of choices that is open inside the browser.
    choosing: Option<Choosing>,
    /// Shows what could not be read in place of the parts.
    shows_notes: bool,
    /// Parts go in the schematic and not on the board.
    for_sheet: bool,
    /// Reads the footprint that is about to be placed.
    placing: Option<Task<()>>,
    scroll: UniformListScrollHandle,
    choices: UniformListScrollHandle,
    focus: FocusHandle,
}

/// Which list of choices is open.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Choosing {
    Shelf,
    Footprint,
    /// Of a zip that holds several.
    Symbol,
}

/// What is remembered of the parts from one start to the next, by the names of their symbols.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct KeptParts {
    pub starred: Vec<String>,
    /// The last placed first.
    pub recent: Vec<String>,
}

impl PartBrowser {
    /// What the libraries hold, once they are read.
    pub(crate) fn index(&self) -> Option<&ecad_parts::Index> {
        self.search.as_ref().map(|search| &*search.index)
    }

    pub(crate) fn new(cx: &mut Context<Workspace>) -> Self {
        Self {
            places: Places::usual(),
            search: None,
            reading: None,
            read_for: None,
            used: Used::default(),
            shelf: Shelf::All,
            rows: Rows::default(),
            at: None,
            part: None,
            loading: None,
            importing: None,
            import: None,
            asks_kicad: false,
            wanted: None,
            footprints: HashMap::new(),
            lit: None,
            stage: Stage::new(cx),
            thumbs: Thumbs::default(),
            picking: Picking::default(),
            choosing: None,
            shows_notes: false,
            for_sheet: false,
            placing: None,
            scroll: UniformListScrollHandle::new(),
            choices: UniformListScrollHandle::new(),
            focus: cx.focus_handle(),
        }
    }
}

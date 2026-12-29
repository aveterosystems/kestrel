//! What is remembered between runs, in one file that people can read.
//!
//! - `home`: the user's own folder
//! - `unit`: millimetres or mils
//! - `keep`: saving soon after a change
//! - `pointing`: what the mouse wheel and the trackpad do

pub(crate) mod home;
pub(crate) mod keep;
mod pointing;
#[cfg(test)]
mod tests;
mod unit;

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use ecad_fab::Placed;
use ecad_model::Nm;
use ecad_render::SymbolStyle;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    NAME,
    assistant::AssistantChoice,
    bom::BomSettings,
    drawings::net_colours::NetColourMode,
    drawings::schematic::{GRID, Signs},
    drawings::seeing::Seeing,
    drawings::shows::OtherLayers,
    export::Choices,
    grids::Grids,
    keys::KeySet,
    layout::Layout,
    outlines::{AreaCorners, OutlineChoices},
    panels::browse::Kept,
    part_names::Turned,
    parts::KeptParts,
    routing::RoutingChoices,
    sheet_tools::USUAL_GAP,
    start::Glance,
    symbol_editor::SYMBOL_GRIDS,
    theme::Looks,
};

pub(crate) use pointing::{Pointing, Scrolling};
pub(crate) use unit::Unit;

const RECENT: usize = 10;

/// Everything that is remembered between runs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Settings {
    pub layout: Layout,
    /// Layouts the user named.
    pub layouts: BTreeMap<String, Layout>,
    /// The layout of each view, if each has its own.
    pub by_view: Option<BTreeMap<String, Layout>>,
    /// Views of the board the user named.
    pub views: BTreeMap<String, BoardView>,
    pub looks: Looks,
    /// Nothing slides or fades.
    pub less_motion: bool,
    pub key_set: KeySet,
    /// Shortcuts the user changed, by command. Several are split by `|`.
    pub keys: BTreeMap<String, String>,
    pub unit: Unit,
    /// The grid of the board, and what coordinates are measured from.
    pub grids: Grids,
    /// The grid of symbols that are drawn.
    pub symbol_grid: Nm,
    /// How the copper layers that aren't worked on show when a board is opened, and how strongly if they are dimmed.
    pub other_layers: OtherLayers,
    pub dimmed: f32,
    /// Pads keep their round corners and printed lines their width, which are otherwise drawn easier to read.
    pub exact_shapes: bool,
    /// What is drawn so that one thing can be seen among many.
    pub seeing: Seeing,
    pub pointing: Pointing,
    /// Schematics are drawn with KiCad's strokes in place of the program's own letters.
    pub kicad_letters: bool,
    /// How resistors and the like are drawn in schematics. It has no part in any design or its files.
    pub symbol_style: SymbolStyle,
    /// What the sheets show of their nets.
    pub signs: Signs,
    /// What is drawn in the colours of its nets.
    pub net_colours: NetColourMode,
    /// Copper areas are filled again after each edit.
    pub refill: bool,
    /// Asks at the start whether a newer release of the program is out.
    pub look_for_releases: bool,
    /// The assistant is there. Off, nothing of it shows or runs.
    pub assistant: bool,
    pub assistant_choice: AssistantChoice,
    /// The projects for which the assistant may search for datasheets and fetch them, by their own file. It has a name of
    /// its own in the file, as whoever allowed the web under `web_for` had agreed to less.
    #[serde(rename = "web_search_for")]
    pub web_for: BTreeSet<PathBuf>,
    /// The assistant stops after each stage of its plan, for the user to look at it.
    pub assistant_stops: bool,
    /// All that the assistant is told, says and does is written into a log on this computer.
    pub assistant_log: bool,
    /// How tracks and vias are laid.
    pub routing: RoutingChoices,
    /// How copper areas, rule areas and the board's outline are drawn.
    pub outlines: OutlineChoices,
    /// How new wires and buses bend.
    pub wire_corners: AreaCorners,
    /// How long a stretch breaking a wire takes out. `None` is the whole segment.
    pub wire_gap: Option<Nm>,
    pub recent: Vec<PathBuf>,
    /// What is chosen in the Export window.
    pub export: Choices,
    /// The parts that are starred and those placed lately.
    pub parts: KeptParts,
    /// The columns of the bill of materials, and those saved under a name.
    pub bom: BomSettings,
    /// What has been placed on boards that are built by hand, by the path of the board.
    pub placed: BTreeMap<String, Placed>,
    /// What the opening screen says of the projects opened lately.
    pub glances: BTreeMap<PathBuf, Glance>,
    /// How the lists of parts and nets were left, by the file of the project.
    pub browse: BTreeMap<PathBuf, Kept>,
    /// The names of parts that were turned on or off, by the file of the project.
    pub part_names: BTreeMap<PathBuf, Turned>,
    /// Left, top, width and height of the window.
    pub window: Option<[f32; 4]>,
}

/// What the board shows, saved under a name.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct BoardView {
    pub layer: usize,
    pub seen: Vec<bool>,
    pub others: OtherLayers,
    pub extras: Vec<String>,
    pub strength: [f32; 5],
    pub flipped: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            layout: Layout::default(),
            layouts: BTreeMap::new(),
            by_view: None,
            views: BTreeMap::new(),
            looks: Looks::default(),
            less_motion: false,
            key_set: KeySet::default(),
            keys: BTreeMap::new(),
            unit: Unit::default(),
            grids: Grids::default(),
            symbol_grid: GRID,
            other_layers: OtherLayers::Dim,
            dimmed: 0.26,
            exact_shapes: false,
            seeing: Seeing::default(),
            pointing: Pointing::default(),
            kicad_letters: false,
            symbol_style: SymbolStyle::default(),
            signs: Signs::default(),
            net_colours: NetColourMode::default(),
            refill: true,
            look_for_releases: true,
            assistant: false,
            assistant_choice: AssistantChoice::default(),
            web_for: BTreeSet::new(),
            assistant_stops: true,
            assistant_log: false,
            routing: RoutingChoices::default(),
            outlines: OutlineChoices::default(),
            wire_corners: AreaCorners::Ninety,
            wire_gap: USUAL_GAP,
            recent: vec![],
            export: Choices::default(),
            parts: KeptParts::default(),
            bom: BomSettings::default(),
            placed: BTreeMap::new(),
            glances: BTreeMap::new(),
            browse: BTreeMap::new(),
            part_names: BTreeMap::new(),
            window: None,
        }
    }
}

impl Settings {
    pub(crate) fn read(value: &Value) -> Self {
        let mut s = Self::default();
        if let Some(l) = value.get("layout") {
            s.layout = Layout::read_last(l);
        }
        let layouts = |key: &str, read: fn(&Value) -> Layout| {
            let all = value.get(key).and_then(Value::as_object)?;
            Some(all.iter().map(|(k, l)| (k.clone(), read(l))).collect())
        };
        s.layouts = layouts("layouts", Layout::read).unwrap_or_default();
        s.by_view = layouts("by_view", Layout::read_last);
        if let Some(all) = value.get("views").and_then(Value::as_object) {
            let good = |(k, v): (&String, &Value)| Some((k.clone(), BoardView::deserialize(v).ok()?));
            s.views = all.iter().filter_map(good).collect();
        }
        if let Some(l) = value.get("looks") {
            s.looks = Looks::read(l);
        }
        take(value, "less_motion", &mut s.less_motion);
        take(value, "key_set", &mut s.key_set);
        take(value, "keys", &mut s.keys);
        take(value, "unit", &mut s.unit);
        take(value, "grids", &mut s.grids);
        s.grids = s.grids.checked();
        take(value, "symbol_grid", &mut s.symbol_grid);
        // Another is none of those on offer.
        if !SYMBOL_GRIDS.contains(&s.symbol_grid) {
            s.symbol_grid = GRID;
        }
        take(value, "other_layers", &mut s.other_layers);
        take(value, "dimmed", &mut s.dimmed);
        take(value, "exact_shapes", &mut s.exact_shapes);
        take(value, "seeing", &mut s.seeing);
        s.seeing = s.seeing.checked();
        s.dimmed = if s.dimmed.is_finite() {
            s.dimmed.clamp(0.05, 1.)
        } else {
            0.26
        };
        take(value, "pointing", &mut s.pointing);
        take(value, "kicad_letters", &mut s.kicad_letters);
        take(value, "symbol_style", &mut s.symbol_style);
        take(value, "signs", &mut s.signs);
        take(value, "net_colours", &mut s.net_colours);
        take(value, "refill", &mut s.refill);
        take(value, "look_for_releases", &mut s.look_for_releases);
        take(value, "assistant", &mut s.assistant);
        s.layout.assistant = s.assistant;
        take(value, "assistant_choice", &mut s.assistant_choice);
        take(value, "web_search_for", &mut s.web_for);
        take(value, "assistant_stops", &mut s.assistant_stops);
        take(value, "assistant_log", &mut s.assistant_log);
        take(value, "routing", &mut s.routing);
        take(value, "outlines", &mut s.outlines);
        take(value, "wire_corners", &mut s.wire_corners);
        take(value, "wire_gap", &mut s.wire_gap);
        s.wire_gap = s.wire_gap.filter(|length| *length > 0);
        take(value, "export", &mut s.export);
        take(value, "parts", &mut s.parts);
        if let Some(bom) = value.get("bom") {
            s.bom = BomSettings::read(bom);
        }
        if let Some(all) = value.get("placed").and_then(Value::as_object) {
            let good = |(board, placed): (&String, &Value)| Some((board.clone(), Placed::deserialize(placed).ok()?));
            s.placed = all
                .iter()
                .filter_map(good)
                .filter(|(_, placed)| !placed.is_empty())
                .collect();
        }
        if let Some(all) = value.get("glances").and_then(Value::as_object) {
            let good = |(file, glance): (&String, &Value)| Some((file.into(), Glance::deserialize(glance).ok()?));
            s.glances = all.iter().filter_map(good).collect();
        }
        if let Some(all) = value.get("browse").and_then(Value::as_object) {
            let good = |(file, kept): (&String, &Value)| Some((file.into(), Kept::deserialize(kept).ok()?));
            s.browse = all.iter().filter_map(good).collect();
        }
        take(value, "part_names", &mut s.part_names);
        take(value, "window", &mut s.window);
        if let Some(l) = value.get("recent") {
            take_list(l, &mut s.recent);
            s.recent.truncate(RECENT);
        }
        s
    }

    /// Never fails: a file that cannot be read is set aside, and the reason returned with the
    /// standard settings.
    pub(crate) fn load(path: &Path) -> (Self, Option<String>) {
        let text = match fs::read(path) {
            Ok(t) => t,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return (Self::default(), None),
            Err(e) => return (Self::default(), Some(format!("Couldn't read your settings: {e}"))),
        };
        match serde_json::from_slice::<Value>(&text) {
            Ok(v) if v.is_object() => (Self::read(&v), None),
            _ => {
                let aside = path.with_extension("damaged.json");
                let kept = fs::rename(path, &aside).is_ok();
                let mut note = "Your settings file was damaged and has been reset.".to_owned();
                if kept {
                    note += " The old file was kept as a backup.";
                }
                (Self::default(), Some(note))
            }
        }
    }

    /// Writes beside the old file first, so a crash cannot leave half a file.
    pub(crate) fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            fs::create_dir_all(dir)?;
        }
        let part = path.with_extension("part");
        fs::write(&part, serde_json::to_vec_pretty(self)?)?;
        fs::rename(part, path)
    }

    pub(crate) fn opened(&mut self, path: &Path) {
        self.recent.retain(|p| p != path);
        self.recent.insert(0, path.to_owned());
        self.recent.truncate(RECENT);
        self.glances.entry(path.to_owned()).or_default().opened = Some(SystemTime::now());
        self.glances.retain(|path, _| self.recent.contains(path));
    }
}

/// Where the settings live. `None` when the system gives no home folder, and then nothing is kept.
pub(crate) fn path() -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = var("ECAD_SETTINGS") {
        return Some(p);
    }
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        var("APPDATA")?
    } else {
        var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config")))?
    };
    Some(base.join(NAME).join("settings.json"))
}

/// The folder for copies of boards that are not saved yet.
pub(crate) fn recovery() -> Option<PathBuf> {
    beside_settings("recovery")
}

/// The folder for pictures of the boards opened lately.
pub(crate) fn portraits() -> Option<PathBuf> {
    beside_settings("portraits")
}

/// The folder that the example project is put in.
pub(crate) fn examples() -> Option<PathBuf> {
    beside_settings("examples")
}

/// The folder for conversations with the assistant.
pub(crate) fn conversations() -> Option<PathBuf> {
    beside_settings("conversations")
}

/// The file with the log of the assistant.
pub(crate) fn assistant_log() -> Option<PathBuf> {
    beside_settings("assistant-log.db")
}

/// The folder that an agent has for its work here, with a login of its own.
pub(crate) fn agent() -> Option<PathBuf> {
    beside_settings("agent")
}

/// The folder for datasheets. Those from the user can't be fetched again, so it is no cache.
pub(crate) fn documents() -> Option<PathBuf> {
    beside_settings("documents")
}

/// The folder for reports of faults in the program.
pub(crate) fn faults() -> Option<PathBuf> {
    beside_settings("faults")
}

/// A folder for what this computer keeps for itself. It is beside the settings file if that was chosen.
fn beside_settings(name: &str) -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    if let Some(p) = var("ECAD_SETTINGS") {
        return Some(p.with_extension(name));
    }
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Application Support")
    } else if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_STATE_HOME").or_else(|| Some(var("HOME")?.join(".local/state")))?
    };
    Some(base.join(NAME).join(name))
}

/// A place for what can be made again, in a folder that the system or the user may empty.
pub(crate) fn cache(name: &str) -> Option<PathBuf> {
    let var = |k| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = if cfg!(target_os = "macos") {
        var("HOME")?.join("Library/Caches")
    } else if cfg!(windows) {
        var("LOCALAPPDATA")?
    } else {
        var("XDG_CACHE_HOME").or_else(|| Some(var("HOME")?.join(".cache")))?
    };
    Some(base.join(NAME).join(name))
}

/// Puts the value saved under `key` in `to`, if there is one and it is the right kind.
pub(crate) fn take<T: DeserializeOwned>(v: &Value, key: &str, to: &mut T) {
    if let Some(v) = v.get(key).and_then(|v| T::deserialize(v).ok()) {
        *to = v;
    }
}

/// Adds each entry of a saved list that still means something.
pub(crate) fn take_list<T: DeserializeOwned>(value: &Value, to: &mut Vec<T>) {
    to.extend(
        value
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| T::deserialize(v).ok()),
    );
}

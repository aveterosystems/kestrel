//! KiCad's demo boards, whose parts are thrown off the board and placed again.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command as Process;
use std::sync::Arc;

use ecad_edit::{Command, Item, PartPlace};
use ecad_kicad::{LoadedBoard, load_board, load_settings, write_board};
use ecad_model::*;
use ecad_place::*;
use ecad_rules::Rules;

#[path = "../../../check/tests/boards/mod.rs"]
pub mod boards;

/// Boards of different sizes, the smallest first.
pub const BOARDS: [&str; 12] = [
    "ecc83/ecc83-pp",
    "sonde xilinx/sonde xilinx",
    "interf_u/interf_u",
    "pic_programmer/pic_programmer",
    "complex_hierarchy/complex_hierarchy",
    "stickhub/StickHub",
    "cm5_minima/CM5_MINIMA_3",
    "multichannel/multichannel_mixer",
    "kit-dev-coldfire-xilinx_5213/kit-dev-coldfire-xilinx_5213",
    "video/video",
    "openair-max/One-Air-Max",
    "tiny_tapeout/tinytapeout-demo",
];

/// Where the boards that come out go.
pub fn out() -> PathBuf {
    let home = PathBuf::from(std::env::var("HOME").expect("a home"));
    std::env::var("PLACE_OUT").map_or_else(|_| home.join(".cache/ecad-placement/out"), PathBuf::from)
}

pub struct Demo {
    pub name: String,
    pub path: PathBuf,
    pub loaded: LoadedBoard,
    pub settings: DesignSettings,
}

impl Demo {
    pub fn load(name: &str) -> Self {
        Self::read(boards::corpus().join("kicad/demos").join(format!("{name}.kicad_pcb")))
    }

    pub fn read(path: PathBuf) -> Self {
        let loaded = load_board(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Self {
            name: path.file_stem().unwrap().to_string_lossy().replace(' ', "_"),
            settings: load_settings(&path, &loaded).expect("settings"),
            loaded,
            path,
        }
    }

    pub fn rules(&self, board: &Board) -> Rules {
        Rules::new(board, &self.settings, boards::draw)
    }

    /// The board without tracks, and the numbers of the parts that a placer may move.
    pub fn bare(&self) -> Board {
        let board = &self.loaded.board;
        let tracks = (0..board.tracks.len() as u32).map(Item::Track);
        let vias = (0..board.vias.len() as u32).map(Item::Via);
        let items: Vec<Item> = tracks.chain(vias).collect();
        let unlocked = Command::Lock {
            items: items.clone(),
            locked: false,
        };
        let board = unlocked.on(board).expect("no locks").board;
        Command::Delete { items }.on(&board).expect("no tracks").board
    }

    /// With everything that is not a connector, a mounting hole or among those to stay thrown off the board, all the
    /// same way round.
    pub fn thrown_off(&self, board: &Board, stay: &[u32]) -> Board {
        let stays = |f: &Footprint| {
            let letters: String = f.reference().chars().take_while(|c| c.is_ascii_alphabetic()).collect();
            let is_joined = |pad: &Pad| pad.net != NetId::NONE && !board.is_unconnected(pad.net);
            ["J", "P", "CN", "CON", "USB", "BUS"].contains(&&*letters)
                || f.library.starts_with("Connector") && letters != "JP"
                || f.library.contains("MountingHole")
                || !f.pads.iter().any(is_joined)
        };
        let mut board = board.clone();
        for f in Arc::make_mut(&mut board.footprints) {
            Arc::make_mut(f).locked = false;
        }
        board.groups = Arc::default();
        let moved = |(part, f): &(u32, &Arc<Footprint>)| !stays(f) && !stay.contains(part);
        let places = (0..).zip(board.footprints.iter()).filter(moved);
        let places = places.map(|(part, f)| PartPlace {
            part,
            place: Placement {
                at: Point::mm(
                    -500.0 - f64::from(part % 20) * 60.0,
                    -500.0 - f64::from(part / 20) * 60.0,
                ),
                angle: 0.0,
            },
            side: f.side,
        });
        Command::Place(places.collect()).on(&board).expect("a board").board
    }

    /// Writes a board beside a copy of its project and gives its path.
    pub fn save(&self, board: &Board, what: &str) -> PathBuf {
        let folder = out().join(&self.name).join(what);
        std::fs::create_dir_all(&folder).expect("a folder");
        for ending in ["kicad_pro", "kicad_dru"] {
            let from = self.path.with_extension(ending);
            if from.exists() {
                std::fs::copy(from, folder.join(format!("{}.{ending}", self.name))).expect("a copy");
            }
        }
        // Footprints and models are found from the folder of the project.
        let path = folder.join(format!("{}.kicad_pcb", self.name));
        let tree = write_board(&self.loaded, board).unwrap_or_else(|e| panic!("{e}"));
        ecad_kicad::save(&tree, &path).unwrap_or_else(|e| panic!("{e}"));
        path
    }
}

/// How many faults of some kinds KiCad finds that are about where parts are, by its command line.
pub fn faults(board: &Path) -> Vec<(String, usize)> {
    let kinds = [
        "courtyards_overlap",
        "pth_inside_courtyard",
        "npth_inside_courtyard",
        "shorting_items",
        "clearance",
        "hole_clearance",
        "hole_to_hole",
        "copper_edge_clearance",
        "items_not_allowed",
    ];
    faults_of(board, &kinds)
}

/// How many faults of each of these kinds KiCad finds, by its command line.
pub fn faults_of(board: &Path, kinds: &[&str]) -> Vec<(String, usize)> {
    let report = board.with_extension("json");
    let cli = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let args = [
        "pcb",
        "drc",
        "--format",
        "json",
        "--severity-all",
        "--refill-zones",
        "--output",
    ];
    let done = Process::new(cli)
        .args(args)
        .arg(&report)
        .arg(board)
        .output()
        .expect("kicad-cli");
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let text = std::fs::read_to_string(&report).expect("a report");
    let count = |kind: &str| text.matches(&format!("\"type\": \"{kind}\"")).count();
    kinds.iter().map(|kind| ((*kind).to_owned(), count(kind))).collect()
}

/// A simple rule for capacitors next to a supply pin: each small one goes to a pin of a chip on the same net that is
/// not the ground, one after the other.
pub fn capacitors(board: &Board, is_moved: impl Fn(u32) -> bool) -> Vec<Wish> {
    let chips = || (0..).zip(board.footprints.iter()).filter(|(_, f)| is_chip(f));
    let mut used = std::collections::HashMap::new();
    let mut wishes = Vec::new();
    for (part, f) in (0..)
        .zip(board.footprints.iter())
        .filter(|(part, f)| is_capacitor(f) && is_moved(*part))
    {
        let Some((pad, net)) = supply(board, f) else { continue };
        let mut pins: Vec<PadRef> = Vec::new();
        for (chip, c) in chips() {
            pins.extend(
                (0..)
                    .zip(&c.pads)
                    .filter(|(_, p)| p.net == net)
                    .map(|(pad, _)| PadRef { part: chip, pad }),
            );
        }
        // One pin of each chip before the second of any.
        let mut seen = std::collections::HashMap::new();
        pins.sort_by_key(|pin| {
            let nth = seen.entry(pin.part).or_insert(0);
            *nth += 1;
            (*nth, pin.part)
        });
        let next: &mut usize = used.entry(net).or_insert(0);
        if let Some(&to) = pins.get(*next % pins.len().max(1)) {
            *next += 1;
            let thing = Thing::Pad(PadRef { part, pad });
            wishes.push(Wish {
                need: Need::Near {
                    thing,
                    to,
                    distance: mm(2.0),
                },
                weight: 3.0,
            });
        }
    }
    wishes
}

/// A sheet that a schematic has several times is to look the same each time, without the parts that stay.
pub fn repeated_sheets(board: &Board, is_moved: impl Fn(u32) -> bool) -> Vec<Wish> {
    // By sheet, the parts with their symbols, which are the same in each copy of a sheet.
    let mut sheets: BTreeMap<&str, BTreeMap<&str, u32>> = BTreeMap::new();
    for (part, f) in (0..).zip(board.footprints.iter()).filter(|(part, _)| is_moved(*part)) {
        if let Some((sheet, symbol)) = f.path.as_deref().and_then(|path| path.rsplit_once('/')) {
            sheets.entry(sheet).or_default().insert(symbol, part);
        }
    }
    let mut alike: BTreeMap<Vec<&str>, Vec<Vec<u32>>> = BTreeMap::new();
    for parts in sheets.into_values().filter(|parts| parts.len() > 2) {
        let symbols = parts.keys().copied().collect();
        alike.entry(symbols).or_default().push(parts.into_values().collect());
    }
    let several = alike.into_values().filter(|channels| channels.len() > 1);
    several
        .map(|channels| Wish {
            need: Need::Alike(channels),
            weight: 1.0,
        })
        .collect()
}

fn is_chip(f: &Footprint) -> bool {
    f.reference().starts_with('U') || f.reference().starts_with("IC")
}

fn is_capacitor(f: &Footprint) -> bool {
    f.reference().starts_with('C') && f.reference()[1..].starts_with(|c: char| c.is_ascii_digit()) && f.pads.len() == 2
}

/// The pad of a capacitor from a supply to the ground that is on the supply.
fn supply(board: &Board, f: &Footprint) -> Option<(u32, NetId)> {
    let name = |net: NetId| {
        board
            .nets
            .get(net.0 as usize)
            .map_or("", |n| &*n.name)
            .to_ascii_uppercase()
    };
    let is_ground = |net: NetId| name(net).contains("GND") || name(net).contains("VSS");
    let (a, b) = (f.pads[0].net, f.pads[1].net);
    match (is_ground(a), is_ground(b)) {
        (true, false) => Some((1, b)),
        (false, true) => Some((0, a)),
        _ => None,
    }
}

/// How many of the capacitors at a supply have a pin of a chip on that net within a distance, and how many there are.
pub fn capacitors_near(board: &Board, distance: Nm) -> (usize, usize) {
    let places = |net: NetId| {
        let chips = board.footprints.iter().filter(|f| is_chip(f));
        chips.flat_map(move |f| f.pads.iter().filter(move |p| p.net == net).map(|p| f.place.apply(p.at)))
    };
    let mut found = (0, 0);
    for f in board.footprints.iter().filter(|f| is_capacitor(f)) {
        let Some((pad, net)) = supply(board, f) else { continue };
        let own = f.place.apply(f.pads[pad as usize].at);
        let Some(nearest) = places(net).map(|p| p.distance(own)).min_by(f64::total_cmp) else {
            continue;
        };
        found.0 += usize::from(nearest <= distance as f64);
        found.1 += 1;
    }
    found
}

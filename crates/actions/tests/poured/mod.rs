//! A placed board as the program lays it out alone, and what can be measured of that.
//!
//! - this file: the board without its copper, and the steps that lay it out
//! - `figures`: what came of it

mod figures;

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use ecad_actions::{Draft, Start};
use ecad_edit::{Command, History, Item};
use ecad_model::{Board, CopperUse, LayerKind, NetId, Schematic};
use ecad_sim::{Demand, Load, Loads, Pins, Setup, Supply};
use serde_json::{Value, json};

use crate::common::take;
use crate::kicad_trial::Trial;
pub use figures::Figures;

/// How the supplies are laid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Arm {
    /// As tracks like any other net.
    Tracks,
    /// In areas first.
    Areas,
    /// The same with the last inner layer marked for power.
    PowerLayer,
}

/// A board of the corpus or of a folder, without its copper.
pub struct Bench {
    pub trial: Trial,
    name: String,
    board: Board,
    schematic: Schematic,
    pub setup: Setup,
}

/// What an area over the whole board is for. Other nets lose theirs, as those were drawn for the tracks that were there.
pub fn is_ground(board: &Board, net: NetId) -> bool {
    let name = board.nets[net.0 as usize].name.to_uppercase();
    let short = name.rsplit('/').next().unwrap_or_default();
    short.contains("GND") || short.starts_with("VSS")
}

impl Bench {
    pub fn read(path: &Path) -> Self {
        let trial = Trial::read(path);
        let sheets = ecad_kicad::load_schematic(&path.with_extension("kicad_sch"));
        let schematic = sheets.map_or_else(|_| Schematic::default(), |loaded| loaded.schematic);
        let mut board = bare(&trial.loaded.board);
        let setup = match std::fs::read_to_string(path.with_extension("simulation.json")) {
            Ok(text) => Setup::from_json(&text).unwrap(),
            Err(_) => assumed(&board, &schematic),
        };
        board.loads = setup.loads().text().map(Into::into);
        let folder = path.parent().and_then(Path::parent).and_then(Path::file_name);
        let name = match path.file_stem().unwrap().to_string_lossy() {
            stem if stem == "board" => folder.unwrap().to_string_lossy().into_owned(),
            stem => stem.into_owned(),
        };
        Self {
            trial,
            name,
            board,
            schematic,
            setup,
        }
    }

    pub fn has_inner_layers(&self) -> bool {
        self.board.copper().count() > 2
    }

    /// Lays the whole board out: ground, the supplies in one of three ways, tracks, and what comes after them.
    pub fn route(&self, arm: Arm) -> Figures {
        let mut board = self.board.clone();
        let copper: Vec<_> = board.copper().collect();
        if arm == Arm::PowerLayer {
            let last = copper[copper.len() - 2];
            Arc::make_mut(&mut board.layers)[last.0 as usize].kind = LayerKind::Copper(CopperUse::Power);
        }
        let mut draft = Draft::new(Start {
            board,
            schematic: self.schematic.clone(),
            settings: self.trial.settings.clone(),
            ..Start::default()
        })
        .unwrap();
        let ground = (1..self.board.nets.len() as u32).map(NetId);
        let ground = ground.filter(|net| is_ground(&self.board, *net));
        let pads = |net: &NetId| {
            let pads = self.board.footprints.iter().flat_map(|part| &part.pads);
            pads.filter(|pad| pad.net == *net).count()
        };
        let ground = ground.max_by_key(pads).expect("a ground");
        let ground = self.board.nets[ground.0 as usize].name.to_string();
        let layer = |n: usize| self.board.layers[copper[n].0 as usize].name.to_string();
        let began = Instant::now();
        // A layer that has one already says so.
        let mut step = |name: &str, given: Value| match take(&mut draft, name, given) {
            Ok(done) => println!("  {name}: {} {:?}", done.said, done.left),
            Err(why) => println!("  {name}: {why}"),
        };
        step("add_area", json!({ "net": ground, "layers": [layer(1)] }));
        if arm != Arm::Tracks {
            step("add_supply_areas", json!({}));
        }
        // By its work and not by its time, so that a busy computer comes to the same tracks.
        step("route_nets", json!({ "minutes": 120 }));
        for outer in [0, copper.len() - 1] {
            step("add_area", json!({ "net": ground, "layers": [layer(outer)] }));
        }
        step("add_pad_vias", json!({}));
        step("add_thermal_spokes", json!({}));
        step("stitch", json!({ "net": ground, "pitch_mm": 5 }));
        let seconds = began.elapsed().as_secs_f64();
        Figures::of(self, &self.name, arm, draft.board(), seconds)
    }
}

/// The board without tracks, vias, teardrops and the areas of supplies.
fn bare(board: &Board) -> Board {
    let mut history = History::new(board.clone());
    let zones = (0..).zip(board.zones.iter());
    let zones = zones.filter(|(_, zone)| zone.teardrop || zone.keepout.is_none() && !is_ground(board, zone.net));
    let tracks = (0..board.tracks.len() as u32).map(Item::Track);
    let vias = (0..board.vias.len() as u32).map(Item::Via);
    let items = zones
        .map(|(n, _)| Item::Zone(n))
        .chain(tracks)
        .chain(vias)
        .collect::<Vec<_>>();
    if !items.is_empty() {
        history.apply(&Command::Delete { items }).unwrap();
    }
    history.board().clone()
}

/// An ampere from each supply that the design tells of, shared by the parts it feeds.
fn assumed(board: &Board, schematic: &Schematic) -> Setup {
    let mut setup = Setup::default();
    let circuit = ecad_needs::Circuit::read(board, schematic);
    let (mut sources, mut loads) = (Vec::new(), Vec::new());
    for supply in ecad_needs::find(board, schematic).supplies {
        let net = board.nets[supply.net.0 as usize].name.to_string();
        let pins = |part: usize| Pins {
            part: board.footprints[part].reference().to_owned(),
            net: net.clone(),
            pads: Vec::new(),
        };
        let is_on_it = |part: &usize| board.footprints[*part].pads.iter().any(|pad| pad.net == supply.net);
        let rail = circuit.rails([supply.net]).pop().and_then(|rail| rail.source);
        let maker = [supply.maker, rail].into_iter().flatten().find(is_on_it);
        let (Some(maker), false) = (maker, supply.loads.is_empty()) else {
            continue;
        };
        sources.push(Supply {
            name: net.clone(),
            volts: supply.volts.unwrap_or(5.),
            from: pins(maker),
            ..Supply::default()
        });
        loads.extend(supply.loads.iter().map(|&part| Load {
            name: format!("{} on {net}", board.footprints[part].reference()),
            draws: Demand::Amps(1. / supply.loads.len() as f64),
            from: pins(part),
            ..Load::default()
        }));
    }
    setup.set_loads(Loads {
        sources,
        loads,
        parts: Vec::new(),
    });
    setup
}

//! Copper areas for the supplies of a placed board, drawn before it is routed.
//!
//! - `groups`: the pads of a supply that lie together, at a chip and its capacitors
//! - `layers`: on which layer each of them goes
//! - `which`: the nets that are worth one, and what they carry
//!
//! The outlines are worked out by `ecad_route::supply_areas`.

mod groups;
mod layers;
mod which;

pub use layers::has_power_layer;
pub use which::path_wants_areas;

use std::sync::Arc;

use ecad_connect::antenna_space;
use ecad_edit::{Command, History, New, add_area};
use ecad_fill::cut_out;
use ecad_model::{Board, Corners, LayerId, MM, NetId, Nm, PadJoin, Polygon, Schematic};
use ecad_needs::{Ask, part_with};
use ecad_route::{SupplyArea, SupplyNet, SupplyRoom, World, supply_areas};
use serde_json::json;

use super::areas::{CLEARANCE, over_all};
use crate::{
    Action, Done, Kind, Run,
    names::net_name,
    needs::needs_of,
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "add_supply_areas",
    about: "Works out and adds copper areas for the supplies, by their loads. Do it after the area for ground and before \
            route_nets.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" },
                "description": "Default all that carry 0.25 A or more." },
            "layer": { "type": "string", "description": "Default a power layer, or the side of the parts." },
            "clearance_mm": { "type": "number", "description": "Default 0.2." },
        })
    },
    needs: &[],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "areas for supplies",
    needs_board: true,
    read: |given| {
        Ok(Action::AddSupplyAreas(SupplyOptions {
            nets: given.nets("nets")?,
            layer: given.layers("layer")?.first().copied(),
            clearance: given.length("clearance_mm", CLEARANCE, 0.05..=5.0)?,
        }))
    },
};

/// So much is cut off each corner of an area.
const CUT: Nm = MM / 2;

/// What areas to add for supplies.
#[derive(Clone, Debug, PartialEq)]
pub struct SupplyOptions {
    /// Or all that are worth it.
    pub nets: Vec<NetId>,
    /// Or an inner power layer if there is one, and otherwise the side of the parts.
    pub layer: Option<LayerId>,
    pub clearance: Nm,
}

impl Default for SupplyOptions {
    fn default() -> Self {
        Self {
            nets: Vec::new(),
            layer: None,
            clearance: CLEARANCE,
        }
    }
}

pub(crate) fn run(options: &SupplyOptions, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let nets = which::supplies(board, run.schematic, &options.nets);
    if nets.is_empty() {
        return Err("No supply needs an area. Choose a net, or set what the parts take under Power.".into());
    }
    add(options, &nets, run)
}

/// Areas along the path that the whole current takes, on the side of the parts.
pub(super) fn along_the_path(run: &Run) -> Result<Done, String> {
    let layer = side_of_path(run);
    let options = SupplyOptions {
        layer: Some(layer),
        ..SupplyOptions::default()
    };
    add(
        &options,
        &which::path(run.world.board(), run.schematic, Some(layer)),
        run,
    )
}

/// A small area wherever a chip, its capacitors and what else takes one of these supplies stand together, on their side.
/// What joins the groups across the board then has only them to go to, and not each pad.
pub(super) fn at_the_parts(nets: &[NetId], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let groups = groups::groups(board, nets);
    let options = SupplyOptions {
        layer: Some(layers::side_of_parts(board, &groups)),
        ..SupplyOptions::default()
    };
    let mut done = add(&options, &groups, run)?;
    let count = done
        .commands
        .iter()
        .filter(|command| matches!(command, Command::Add(_)))
        .count();
    done.said = format!("Added {} at chips and their capacitors.", counted(count, "small area"));
    Ok(done)
}

fn side_of_path(run: &Run) -> LayerId {
    let board = run.world.board();
    layers::side_of_parts(board, &which::path(board, run.schematic, None))
}

fn add(options: &SupplyOptions, nets: &[SupplyNet], run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let room = over_all(board).ok_or("No outline. Draw one on Edge.Cuts.")?;
    let keep_off = round_antennas(board, run.schematic);
    let areas = areas(options, run.world, &room, &keep_off, nets);
    let missing = nets.iter().filter(|net| !areas.iter().any(|area| area.net == net.net));
    let missing: Vec<String> = missing.map(|net| net_name(board, net.net)).collect();
    let no_room = match missing.is_empty() {
        true => String::new(),
        false => format!("No room for an area of {}.", listed(missing, 8)),
    };
    if areas.is_empty() {
        return Err(no_room);
    }
    let commands = commands(board, &areas, options.clearance)?;
    let name = |area: &SupplyArea| {
        let layer = &board.layers[area.layer.0 as usize].name;
        format!("{} on {layer}", net_name(board, area.net))
    };
    let added = format!("Added areas of {}. {no_room}", listed(areas.iter().map(name), 8));
    Ok(Done::new(commands, added.trim_end().to_owned()))
}

/// The nets that would get an area, with or without room for it.
pub(super) fn nets(run: &Run) -> Vec<NetId> {
    let board = run.world.board();
    let supplies = which::supplies(board, run.schematic, &[]).into_iter();
    let all = supplies.chain(which::path(board, run.schematic, Some(side_of_path(run))));
    all.map(|supply| supply.net).collect()
}

fn commands(board: &Board, areas: &[SupplyArea], clearance: Nm) -> Result<Vec<Command>, String> {
    let mut history = History::new(board.clone());
    let mut commands = Vec::new();
    let mut add = |history: &mut History, command: Command| {
        history.apply(&command).map_err(|why| why.to_string())?;
        commands.push(command);
        Ok::<(), String>(())
    };
    for area in areas {
        // First, as a new area gives small pads spokes unless they say otherwise.
        if !area.solid.is_empty() {
            let solid = Command::JoinPads(area.solid.clone(), Some(PadJoin::Solid));
            add(&mut history, solid)?;
        }
        for command in add_area(history.board(), drawn(area, clearance)) {
            add(&mut history, command)?;
        }
    }
    Ok(commands)
}

/// On the layer that was asked for. Or else on an inner power layer, but for nets whose parts are all close together,
/// and on the side of the parts what isn't there.
fn areas(
    options: &SupplyOptions,
    world: &World,
    room: &Polygon,
    keep_off: &[Polygon],
    nets: &[SupplyNet],
) -> Vec<SupplyArea> {
    let board = world.board();
    let on = |layer: LayerId, nets: &[SupplyNet]| {
        let room = SupplyRoom {
            layer,
            over_all: room,
            keep_off,
            clearance: options.clearance,
        };
        supply_areas(world, &room, nets).into_iter().flatten()
    };
    if let Some(layer) = options.layer {
        return on(layer, nets).collect();
    }
    let mut areas = Vec::new();
    if let Some(layer) = layers::for_power(board) {
        let (whole, islands) = layers::shared(board, nets);
        areas.extend(whole.map(|net| SupplyArea {
            net,
            layer,
            outline: cut_out(room, keep_off),
            solid: Vec::new(),
        }));
        areas.extend(on(layer, &islands));
    }
    let left = nets.iter().filter(|net| !areas.iter().any(|area| area.net == net.net));
    let left: Vec<SupplyNet> = left.cloned().collect();
    areas.extend(on(layers::side_of_parts(board, nets), &left));
    areas
}

/// The space that the antennas of modules need without copper.
fn round_antennas(board: &Board, schematic: &Schematic) -> Vec<Polygon> {
    let needs = needs_of(board, schematic);
    let spaces = needs.iter().filter_map(|need| match &need.ask {
        Ask::Apart {
            part,
            from: None,
            least,
        } if need.kind == ecad_needs::Kind::Antenna => antenna_space(board, part_with(board, part)?, *least),
        _ => None,
    });
    spaces.collect()
}

fn drawn(area: &SupplyArea, clearance: Nm) -> New {
    let layers = std::iter::once(area.layer).collect();
    let mut new = New::area(layers, area.net, Vec::new(), None);
    if let New::Zone(zone) = &mut new {
        let zone = Arc::make_mut(zone);
        (zone.outline, zone.clearance) = (area.outline.clone(), clearance);
        // It is there for a current, which spokes would choke.
        zone.join = PadJoin::SpokesOnHoles;
        zone.pour.corners = Corners::Chamfer(CUT);
    }
    new
}

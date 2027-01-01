//! Adding a copper area, over the whole board or of a shape of its own, or a rule area that keeps things out.

use std::sync::Arc;

use ecad_edit::{Command, New, add_area};
use ecad_fill::{board_inset, share_on_board};
use ecad_model::{Board, Keepout, LayerId, LayerSet, MM, NetId, Nm, PadJoin, Point, Polygon, Rect};
use ecad_route::World;
use serde_json::json;

use super::outline::edge;
use crate::{
    Action, Done, Kind, Run, given::Given, kept_clear, kept_clear::KeptClear, names::net_name, needs::crowded_antennas,
    reached::Reached, words::listed,
};

/// How far copper keeps from other nets unless something else is asked for.
pub(crate) const CLEARANCE: Nm = MM / 5;
/// How far an area over the whole board stays inside its edge, unless the board asks for more: what makers want where
/// boards are cut apart along a V groove, so that no copper is laid bare. A routed edge may be 0.2 mm off as well.
/// <https://jlcpcb.com/capabilities/pcb-capabilities>
const FROM_EDGE: Nm = 2 * MM / 5;

/// What area to add.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaOptions {
    pub holds: Holds,
    pub layers: Vec<LayerId>,
    /// `None` for the whole board.
    pub corners: Option<Vec<Point>>,
    /// How copper joins pads.
    pub join: PadJoin,
}

/// What an area is there for.
#[derive(Clone, Debug, PartialEq)]
pub enum Holds {
    Copper {
        net: NetId,
        clearance: Nm,
        /// `None` for one above the areas it lies in.
        priority: Option<u32>,
    },
    /// Nothing of these kinds, which makes it a rule area.
    None(Keepout),
}

/// Where a switch is kept in what a rule area forbids.
type Switch = fn(&mut Keepout) -> &mut bool;

/// What a rule area can keep out, by the names the assistant uses.
const FORBIDDEN: [(&str, Switch); 5] = [
    ("tracks", |k| &mut k.tracks),
    ("vias", |k| &mut k.vias),
    ("areas", |k| &mut k.copper),
    ("pads", |k| &mut k.pads),
    ("parts", |k| &mut k.footprints),
];

pub(crate) const KIND: Kind = Kind {
    name: "add_area",
    about: "A copper area over the whole board, or in the shape of corners_mm. It is filled before those it lies in. \
            With forbids in place of net it keeps those out, such as below an antenna.",
    takes: || {
        json!({
            "net": { "type": "string" },
            "layers": { "type": "array", "items": { "type": "string" }, "description": "Such as B.Cu, or all." },
            "corners_mm": { "type": "array", "items": { "type": "array", "items": { "type": "number" } },
                            "description": "[x, y] of each, in order." },
            "forbids": { "type": "array", "items": { "enum": FORBIDDEN.map(|(name, _)| name) } },
            "clearance_mm": { "type": "number", "description": "Default 0.2." },
            "spokes": { "type": "boolean", "description": "true: on all pads, as without corners_mm. false: on none, for the most current. Else on \
                                       holes and small parts." },
            "priority": { "type": "integer", "description": "Leave it out." },
        })
    },
    needs: &["layers"],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "an area",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    let layers = match given.names("layers")?[..] {
        [all] if all.eq_ignore_ascii_case("all") => given.board.copper().collect(),
        _ => given.layers("layers")?,
    };
    let holds = match (given.net("net")?, forbidden(given)?) {
        (Some(net), None) => Holds::Copper {
            net,
            clearance: given.length("clearance_mm", CLEARANCE, 0.05..=5.0)?,
            priority: priority(given)?,
        },
        (None, Some(keepout)) => Holds::None(keepout),
        _ => return Err("add_area needs net for copper, or forbids for a rule area.".into()),
    };
    let corners = given.corners("corners_mm")?;
    if corners.is_none() && matches!(holds, Holds::None(_)) {
        return Err("A rule area needs corners_mm.".into());
    }
    // An area of a shape of its own is there for a current, which spokes would choke.
    let join = match (joining(given)?, corners.is_none()) {
        (Some(join), _) => join,
        (None, true) => PadJoin::Spokes,
        (None, false) => PadJoin::SpokesOnHoles,
    };
    Ok(Action::AddArea(AreaOptions {
        holds,
        layers,
        corners,
        join,
    }))
}

/// How copper is asked to join pads, if anything is said of it.
pub(super) fn joining(given: &Given) -> Result<Option<PadJoin>, String> {
    let is_asked = !given.given["spokes"].is_null();
    let join = match given.is_on("spokes", true)? {
        true => PadJoin::Spokes,
        false => PadJoin::Solid,
    };
    Ok(is_asked.then_some(join))
}

fn forbidden(given: &Given) -> Result<Option<Keepout>, String> {
    let mut keepout = Keepout::default();
    for name in given.names("forbids")? {
        let (_, switch) = FORBIDDEN.iter().find(|(known, _)| *known == name).ok_or_else(|| {
            let all = FORBIDDEN.map(|(name, _)| name);
            format!("forbids takes {}, and not {name}.", all.join(", "))
        })?;
        *switch(&mut keepout) = true;
    }
    Ok((keepout != Keepout::default()).then_some(keepout))
}

fn priority(given: &Given) -> Result<Option<u32>, String> {
    let value = &given.given["priority"];
    if value.is_null() {
        return Ok(None);
    }
    let whole = value.as_u64().filter(|figure| *figure <= 100);
    let whole = whole.ok_or_else(|| format!("priority has to be a whole number from 0 to 100, and is {value}."))?;
    Ok(Some(whole as u32))
}

pub(crate) fn run(options: &AreaOptions, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    if options.layers.is_empty() {
        return Err("Choose a copper layer for the area.".into());
    }
    let outline = outline(options, board)?;
    let layers: LayerSet = options.layers.iter().copied().collect();
    let on = listed(options.layers.iter().map(|layer| name(board, *layer)), 8);
    match options.holds {
        Holds::Copper {
            net,
            clearance,
            priority,
        } => {
            let mut area = New::area(layers, net, Vec::new(), None);
            if let New::Zone(zone) = &mut area {
                let zone = Arc::make_mut(zone);
                zone.outline = outline;
                (zone.clearance, zone.priority) = (clearance, priority.unwrap_or(0));
                zone.join = options.join;
            }
            let commands = match priority {
                Some(_) => vec![Command::Add(vec![area])],
                None => add_area(board, area),
            };
            let mut done = Done::new(commands, format!("Added an area of {} on {on}.", net_name(board, net)));
            let filled = filled(&done.commands, run)?;
            // Any shape can come too close to one, and a list of needs read before that said there was room.
            done.left.extend(crowded_antennas(filled.board(), run.schematic));
            if options.corners.is_some() {
                let drawn = filled.board().zones.len().saturating_sub(1);
                let reached = Reached::of(filled.board(), drawn).ok_or("The area couldn't be added.")?;
                done.said += &format!(" {}", reached.in_words());
                if !reached.has_copper() {
                    done.left
                        .push("No copper fits there. Draw it wider, or where other nets leave room".into());
                }
            }
            Ok(done)
        }
        Holds::None(keepout) => {
            let command = Command::Add(vec![New::area(layers, NetId::NONE, outline.concat(), Some(keepout))]);
            let left = in_the_way(&command, run)?;
            let mut done = Done::new([command], String::new());
            done.said = match &left {
                Some(area) => format!("Added a rule area on {on}. It keeps out {}.", area.keeps_out()),
                None => format!("Added a rule area on {on}."),
            };
            let tracks = left.filter(|area| area.tracks + area.vias > 0);
            done.left.extend(tracks.map(|area| {
                let inside = area.tracks_and_vias();
                format!("In it already: {inside}. Take those nets away with unroute and route them again")
            }));
            Ok(done)
        }
    }
}

/// The corners asked for, or a line just inside the edge of the board, with its cut-outs as holes.
fn outline(options: &AreaOptions, board: &Board) -> Result<Polygon, String> {
    if let Some(corners) = &options.corners {
        return match share_on_board(board, corners) {
            Some(share) if share <= 0. => Err("The area is outside the board.".into()),
            _ => Ok(vec![corners.clone()]),
        };
    }
    let edge = edge(board).ok_or("No outline. Draw one on Edge.Cuts.")?;
    if let Holds::Copper { net, .. } = options.holds
        && let Some(layer) = options
            .layers
            .iter()
            .find(|layer| is_covered(board, net, **layer, edge))
    {
        let (net, layer) = (net_name(board, net), name(board, *layer));
        return Err(format!("{net} has an area on {layer} already."));
    }
    over_all(board).ok_or("The board is too small for an area.".into())
}

/// The outline of an area over the whole board, with the cut-outs as holes. `None` when nothing is left inside the edge.
pub(crate) fn over_all(board: &Board) -> Option<Polygon> {
    let inset = from_edge(board);
    let Rect { min, max } = edge(board)?.grown(-inset);
    // Several boards in one file, or an outline that isn't closed.
    let boxed = || vec![vec![min, Point::new(max.x, min.y), max, Point::new(min.x, max.y)]];
    (min.x < max.x && min.y < max.y).then(|| board_inset(board, inset).unwrap_or_else(boxed))
}

fn from_edge(board: &Board) -> Nm {
    FROM_EDGE.max(board.limits.edge_clearance.unwrap_or(0))
}

/// Whether a net has an area over the whole board on a layer, or one drawn just inside its edge.
fn is_covered(board: &Board, net: NetId, layer: LayerId, edge: Rect) -> bool {
    let its = board
        .zones
        .iter()
        .filter(|zone| zone.keepout.is_none() && zone.net == net);
    let mut on = its.filter(|zone| zone.layers.contains(layer));
    on.any(|zone| {
        let round = Rect::around(zone.outline.iter().flatten().copied()).grown(MM.max(from_edge(board)));
        round.contains(edge.min) && round.contains(edge.max)
    })
}

/// The board once the area is there and filled. It is the last one.
pub(crate) fn filled(commands: &[Command], run: &Run) -> Result<Arc<World>, String> {
    let mut with = run.world.board().clone();
    for command in commands {
        with = command.on(&with).map_err(|why| why.to_string())?.board;
    }
    let filled = run.world.filled(&with, run.watch.stop);
    filled.ok_or_else(|| "Stopped. Nothing was changed.".into())
}

/// The rule area once it is there, with what is in it.
fn in_the_way(command: &Command, run: &Run) -> Result<Option<KeptClear>, String> {
    let with = command.on(run.world.board()).map_err(|why| why.to_string())?.board;
    let drawn = with.zones.len().saturating_sub(1) as u32;
    Ok(kept_clear::of_area(&with, drawn))
}

fn name(board: &Board, layer: LayerId) -> &str {
    &board.layers[layer.0 as usize].name
}

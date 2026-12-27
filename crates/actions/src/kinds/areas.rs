//! Adding a copper area over the whole board, such as a ground plane.

use std::sync::Arc;

use ecad_edit::{Command, Item, New, around, body};
use ecad_model::{Board, LayerId, LayerKind, LayerSet, MM, NetId, Nm, Point, Rect};
use serde_json::json;

use crate::{Action, Done, Kind, Run, given::Given, names::net_name, words::listed};

/// What area to add.
#[derive(Clone, Debug, PartialEq)]
pub struct AreaOptions {
    pub net: NetId,
    pub layers: Vec<LayerId>,
    pub clearance: Nm,
}

pub(crate) const KIND: Kind = Kind {
    name: "add_area",
    about: "Adds a copper area of a net over the whole board, such as a ground plane. It keeps to the outline and to \
            every clearance by itself, and is filled again after each change. Add ground planes before routing: \
            route_nets then joins the net's pads to them with vias and lays fewer tracks.",
    takes: || {
        json!({
            "net": { "type": "string", "description": "Such as GND." },
            "layers": { "type": "array", "items": { "type": "string" }, "description": "Copper layers, such as B.Cu." },
            "clearance_mm": { "type": "number", "description": "To copper of other nets. 0.2 if left out." },
        })
    },
    needs: &["net", "layers"],
    verbs: ("Adding", "Added", "Couldn't add"),
    object: "a copper area",
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    Ok(Action::AddArea(AreaOptions {
        net: given.net("net")?.ok_or("add_area needs net.")?,
        layers: given.layers("layers")?,
        clearance: given.length("clearance_mm", MM / 5, 0.05..=5.0)?,
    }))
}

pub(crate) fn run(options: &AreaOptions, run: &Run) -> Result<Done, String> {
    let board = run.world.board();
    let name = |layer: &LayerId| board.layers[layer.0 as usize].name.to_string();
    let net = net_name(board, options.net);
    if options.layers.is_empty() {
        return Err("Choose a copper layer for the area.".into());
    }
    let has = |layer: &&LayerId| {
        let mut zones = board.zones.iter().filter(|zone| zone.keepout.is_none());
        zones.any(|zone| zone.net == options.net && zone.layers.contains(**layer))
    };
    if let Some(layer) = options.layers.iter().find(has) {
        return Err(format!("{net} has an area on {} already.", name(layer)));
    }
    let edge = outline(board).ok_or("No outline. Draw one on Edge.Cuts.")?;
    let layers: LayerSet = options.layers.iter().copied().collect();
    let mut area = New::area(layers, options.net, corners(edge), None);
    if let New::Zone(zone) = &mut area {
        Arc::make_mut(zone).clearance = options.clearance;
    }
    let on = listed(options.layers.iter().map(name), 8);
    Ok(Done::new(
        [Command::Add(vec![area])],
        format!("Added an area of {net} on {on}."),
    ))
}

/// The box round the board's outline.
fn outline(board: &Board) -> Option<Rect> {
    let is_edge = |layer: LayerId| board.layers[layer.0 as usize].kind == LayerKind::Edge;
    let shapes = board.shapes.iter().zip(0..).filter(|(shape, _)| is_edge(shape.layer));
    let edge = around(shapes.map(|(_, n)| body(board, Item::Shape(n))));
    (!edge.is_empty()).then_some(edge)
}

fn corners(edge: Rect) -> Vec<Point> {
    let (min, max) = (edge.min, edge.max);
    let at = |x, y| Point { x, y };
    vec![min, at(max.x, min.y), max, at(min.x, max.y)]
}

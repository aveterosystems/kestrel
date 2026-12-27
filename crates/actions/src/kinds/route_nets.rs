//! Laying tracks and vias for whole nets.

use std::collections::BTreeMap;

use ecad_connect::ItemId;
use ecad_model::Board;
use ecad_route::{Many, ManyOptions, Watch, route_nets};
use serde_json::json;

use crate::{
    Action, Done, Kind, Run,
    given::Given,
    kinds::spokes,
    names::{net_name, of_nets},
    watch::routed_so_far,
    words::{counted, listed},
};

pub(crate) const KIND: Kind = Kind {
    name: "route_nets",
    about: "Routes nets with tracks and vias, keeping every design rule. Tracks already there stay. Give the nets to \
            route, or none to route everything that is open. It takes a second for a small board and a minute for a \
            large one. The answer names each connection it found no way for; make room for those by moving parts or \
            unrouting what is in the way, then route again. Differential pairs are routed as two single nets.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" }, "description": "Net names. Leave out for all." },
            "layers": { "type": "array", "items": { "type": "string" },
                "description": "Copper layers to use, such as F.Cu. Leave out for all." },
        })
    },
    needs: &[],
    verbs: ("Routing", "Routed", "Couldn't route"),
    object: "nets",
    needs_board: true,
    read,
};

fn read(given: &Given) -> Result<Action, String> {
    Ok(Action::RouteNets(ManyOptions {
        nets: given.nets("nets")?,
        layers: given.layers("layers")?,
        ..ManyOptions::default()
    }))
}

pub(crate) fn run(options: &ManyOptions, run: &Run) -> Result<Done, String> {
    const STOPPED: &str = "Stopped. Nothing was routed.";
    let followed = run.watch;
    let watch = Watch {
        stop: followed.stop,
        progress: Some(&|progress| followed.tell(routed_so_far(progress))),
    };
    let mut many = route_nets(run.world, options, watch).ok_or(STOPPED)?;
    let mut said = said(&many, &of_nets(run.world.board(), &options.nets), run.length);
    // The new tracks may have taken the place of spokes.
    if let Some(command) = many.command() {
        let spokes = spokes::after(&command, run).ok_or(STOPPED)?;
        if !spokes.is_empty() {
            said = format!("{said} Added {}.", counted(spokes.len(), "thermal spoke"));
        }
        many.laid.tracks.extend(spokes);
    }
    Ok(Done {
        commands: many.command().into_iter().collect(),
        said,
        left: left(&many, run.world.board()),
        ..Done::default()
    })
}

/// Such as "Routed 41 connections: 812 mm, 23 vias." or "Routed 38 of 41 connections: 790 mm, 21 vias. 3 still open."
fn said(many: &Many, of: &str, length: &dyn Fn(i64) -> String) -> String {
    let done = many.wanted.saturating_sub(many.open.len());
    let (long, vias) = many.size();
    // A tenth of a millimetre is as much as anyone reads of a total.
    let long = long / 100_000 * 100_000;
    let laid = format!("{}, {}", length(long), counted(vias, "via"));
    match (many.wanted, many.open.len()) {
        (0, _) => "Nothing to route.".into(),
        (wanted, 0) => format!("Routed {}{of}: {laid}.", counted(wanted, "connection")),
        (wanted, open) if done > 0 => format!("Routed {done} of {wanted} connections{of}: {laid}. {open} still open."),
        (wanted, _) => format!("No room to route {}{of}.", counted(wanted, "connection")),
    }
}

/// Such as "GND: U3.4 to C12.2", one for each connection still open.
fn left(many: &Many, board: &Board) -> Vec<String> {
    let mut nets: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for open in &many.open {
        let way = format!("{} to {}", pads_of(&open.from, board), pads_of(&open.to, board));
        nets.entry(open.net).or_default().push(way);
    }
    let one = |(net, ways): (_, Vec<String>)| format!("{}: {}", net_name(board, net), ways.join("; "));
    nets.into_iter().map(one).collect()
}

fn pads_of(items: &[ItemId], board: &Board) -> String {
    let pads: Vec<String> = items.iter().filter_map(|item| pad(*item, board)).collect();
    match pads.is_empty() {
        true => "a track".to_owned(),
        false => listed(pads, 2),
    }
}

fn pad(item: ItemId, board: &Board) -> Option<String> {
    let ItemId::Pad { footprint, pad } = item else {
        return None;
    };
    let part = board.footprints.get(footprint)?;
    Some(format!("{}.{}", part.reference(), part.pads.get(pad)?.number))
}

#[cfg(test)]
mod tests {
    use ecad_model::NetId;
    use ecad_route::OpenConnection;

    use super::*;

    fn many(wanted: usize, open: usize, of: &str) -> String {
        let one = OpenConnection {
            net: NetId(1),
            from: Vec::new(),
            to: Vec::new(),
        };
        let many = Many {
            wanted,
            open: vec![one; open],
            ..Many::default()
        };
        said(&many, of, &crate::words::mm)
    }

    #[test]
    fn what_came_of_it_is_said_with_what_is_left() {
        assert_eq!(many(0, 0, ""), "Nothing to route.");
        assert_eq!(many(1, 0, " of GND"), "Routed 1 connection of GND: 0 mm, 0 vias.");
        assert_eq!(many(5, 2, ""), "Routed 3 of 5 connections: 0 mm, 0 vias. 2 still open.");
        assert_eq!(many(2, 2, ""), "No room to route 2 connections.");
    }
}

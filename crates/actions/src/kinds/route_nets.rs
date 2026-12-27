//! Laying tracks and vias for whole nets.

use std::collections::BTreeMap;

use ecad_connect::ItemId;
use ecad_model::Board;
use ecad_route::{Many, ManyOptions, Neck, ShutIn, Watch, route_nets};
use ecad_rules::ItemId as Thing;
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
            large one. The answer says where tracks and vias are narrower than their net asks for, only at pads: \
            judge the current there. It names each connection it found no way for: make room by moving parts or \
            unrouting what is in the way, then route again. A pad that is shut in needs less clearance, or another \
            footprint or place. Differential pairs are routed as two single nets.",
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

/// Writes a length in the unit of whoever reads it.
type Length<'a> = &'a dyn Fn(i64) -> String;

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
    let board = run.world.board();
    let mut left = left(&many, board, run.length);
    let shut = many.open.iter().find_map(|open| open.shut_in.as_ref());
    said += &shut.map_or(String::new(), |shut| format!(" {}.", shut_in(shut, board)));
    // The worst is enough for a glance.
    let mut narrow = narrow(&many, board, run.length).into_iter();
    if let Some(worst) = narrow.next() {
        said += &format!(
            " Narrower at pads: {}.",
            listed(std::iter::once(worst).chain(narrow.clone()), 1)
        );
    }
    if narrow.len() > 0 {
        left.push(format!("Also narrower at pads: {}", listed(narrow, 10)));
    }
    Ok(Done {
        commands: many.command().into_iter().collect(),
        said,
        left,
        ..Done::default()
    })
}

/// Such as "Routed 41 connections: 812 mm, 23 vias." or "Routed 38 of 41 connections: 790 mm, 21 vias. 3 still open."
fn said(many: &Many, of: &str, length: Length) -> String {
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

/// Such as "VM 0.2 mm for 1.9 mm at U2.12 (usually 1 mm)", the narrowest for its net first.
fn narrow(many: &Many, board: &Board, length: Length) -> Vec<String> {
    let mut necks: Vec<&Neck> = many.necks.iter().collect();
    necks.sort_by(|a, b| {
        let part = |neck: &Neck| neck.width as f64 / neck.usual as f64;
        part(a).total_cmp(&part(b)).then(b.length.cmp(&a.length))
    });
    let one = |neck: &Neck| {
        let what = match neck.length {
            Some(long) => format!("{} for {}", length(neck.width), length(long / 10_000 * 10_000)),
            None => format!("via of {}", length(neck.width)),
        };
        let usual = length(neck.usual);
        format!(
            "{} {what} at {} (usually {usual})",
            net_name(board, neck.net),
            thing(neck.pad, board)
        )
    };
    necks.into_iter().map(one).collect()
}

/// Such as "GND: U3.4 to C12.2", one for each connection still open, and why where there is no way at all.
fn left(many: &Many, board: &Board, length: Length) -> Vec<String> {
    let mut nets: BTreeMap<_, Vec<String>> = BTreeMap::new();
    for open in &many.open {
        let why = open.shut_in.as_ref();
        let why = why.map(|shut| format!(" ({}: {})", shut_in(shut, board), no_room(shut, length)));
        let (from, to) = (pads_of(&open.from, board), pads_of(&open.to, board));
        let way = format!("{from} to {to}{}", why.unwrap_or_default());
        nets.entry(open.net).or_default().push(way);
    }
    let one = |(net, ways): (_, Vec<String>)| format!("{}: {}", net_name(board, net), ways.join("; "));
    nets.into_iter().map(one).collect()
}

/// Such as "U2.12 is shut in by U2.11, U2.13".
fn shut_in(shut: &ShutIn, board: &Board) -> String {
    let mut by: Vec<String> = shut.by.iter().map(|&item| thing(item, board)).collect();
    by.dedup();
    format!("{} is shut in by {}", thing(shut.pad, board), listed(by, 3))
}

/// Such as "no room for a 0.2 mm track with 0.4 mm clearance, or a 0.6 mm via".
fn no_room(shut: &ShutIn, length: Length) -> String {
    // The edge asks for none of its own unless the board says so.
    let clearance = match shut.clearance {
        0 => String::new(),
        clearance => format!(" with {} clearance", length(clearance)),
    };
    let (track, via) = (length(shut.width), length(shut.via));
    format!("no room for a {track} track{clearance}, or a {via} via")
}

/// A pad by its name, anything else by what it is.
fn thing(item: Thing, board: &Board) -> String {
    match item {
        Thing::Pad(footprint, pad) => {
            let part = board.footprints.get(footprint as usize);
            let name = part.and_then(|part| Some((part, part.pads.get(pad as usize)?)));
            name.map_or("a pad".into(), |(part, pad)| {
                format!("{}.{}", part.reference(), pad.number)
            })
        }
        Thing::Track(_) => "a track".into(),
        Thing::Via(_) => "a via".into(),
        Thing::Zone(_) | Thing::FootprintZone(..) => "a rule area".into(),
        _ => "the board edge or a drawing".into(),
    }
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
    Some(thing(Thing::Pad(footprint as u32, pad as u32), board))
}

#[cfg(test)]
mod tests {
    use ecad_model::{Footprint, Net, NetId, Pad, Property};
    use ecad_route::OpenConnection;

    use super::*;

    fn many(wanted: usize, open: usize, of: &str) -> String {
        let one = OpenConnection {
            net: NetId(1),
            from: Vec::new(),
            to: Vec::new(),
            shut_in: None,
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

    /// A part U1 with two pins, and a net of each.
    fn board() -> Board {
        let reference = Property {
            name: "Reference".into(),
            value: "U1".into(),
            text: None,
        };
        let pad = |number: &str| Pad {
            number: number.into(),
            ..Pad::default()
        };
        let part = Footprint {
            properties: vec![reference],
            pads: vec![pad("1"), pad("2")],
            ..Footprint::default()
        };
        let net = |name: &str| Net {
            name: name.into(),
            class: 0,
        };
        Board {
            footprints: vec![part.into()].into(),
            nets: vec![net(""), net("VM"), net("GND")].into(),
            ..Board::default()
        }
    }

    #[test]
    fn where_it_is_narrow_is_said_with_the_worst_first() {
        let neck = |net, width, usual, length| Neck {
            net: NetId(net),
            pad: Thing::Pad(0, net - 1),
            width,
            usual,
            length,
        };
        let many = Many {
            necks: vec![
                neck(2, 600_000, 800_000, None),
                neck(1, 200_000, 1_000_000, Some(1_934_567)),
            ],
            ..Many::default()
        };
        assert_eq!(
            narrow(&many, &board(), &crate::words::mm),
            [
                "VM 0.2 mm for 1.93 mm at U1.1 (usually 1 mm)",
                "GND via of 0.6 mm at U1.2 (usually 0.8 mm)"
            ]
        );
    }

    #[test]
    fn a_pad_that_is_shut_in_is_said_with_what_is_round_it() {
        let ends = |pad| vec![ItemId::Pad { footprint: 0, pad }];
        let open = OpenConnection {
            net: NetId(1),
            from: ends(1),
            to: ends(0),
            shut_in: Some(ShutIn {
                pad: Thing::Pad(0, 0),
                by: vec![Thing::Pad(0, 1), Thing::Track(3), Thing::Track(4)],
                width: 200_000,
                clearance: 400_000,
                via: 600_000,
            }),
        };
        let many = Many {
            open: vec![open],
            ..Many::default()
        };
        assert_eq!(
            left(&many, &board(), &crate::words::mm),
            [
                "VM: U1.2 to U1.1 (U1.1 is shut in by U1.2, a track: no room for a 0.2 mm track with 0.4 mm clearance, \
              or a 0.6 mm via)"
            ]
        );
    }
}

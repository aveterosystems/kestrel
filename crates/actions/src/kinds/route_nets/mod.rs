//! Laying tracks and vias for whole nets. The pairs among them go first, together, in `pairs`.

mod pairs;

use std::collections::BTreeMap;

use ecad_connect::ItemId;
use ecad_model::Board;
use ecad_route::{FewVias, Many, ManyOptions, Neck, ShutIn, Watch, route_nets};
use ecad_rules::ItemId as Thing;
use serde_json::json;

use self::pairs::LaidPairs;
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
            route, or none for all that are open. Where one via is too few for the current of a wide track it \
            lays more. The answer names each neck (a track or via at a pad narrower than its net asks for), and \
            those too long for their heat or places with too few vias: move parts there. It names each connection \
            with no way, and what shuts a pad in: move parts, unroute what is in the way or lower the clearance, \
            then route again. A pair, such as D+ and D-, runs side by side if its class has pair_ohm or a pair gap.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" } },
            "layers": { "type": "array", "items": { "type": "string" },
                "description": "Default all." },
            "pairs": { "type": "boolean", "description": "False lays pairs as single nets." },
        })
    },
    needs: &[],
    verbs: ("Routing", "Routed", "Couldn't route"),
    object: "nets",
    needs_board: true,
    read,
};

/// Which nets are routed, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct RouteOptions {
    pub many: ManyOptions,
    /// Whether the halves of differential pairs are laid side by side.
    pub pairs: bool,
}

/// Writes a length in the unit of whoever reads it.
type Length<'a> = &'a dyn Fn(i64) -> String;

fn read(given: &Given) -> Result<Action, String> {
    Ok(Action::RouteNets(RouteOptions {
        many: ManyOptions {
            nets: given.nets("nets")?,
            layers: given.layers("layers")?,
            ..ManyOptions::default()
        },
        pairs: given.is_on("pairs", true)?,
    }))
}

pub(crate) fn run(options: &RouteOptions, run: &Run) -> Result<Done, String> {
    const STOPPED: &str = "Stopped. Nothing was routed.";
    let followed = run.watch;
    let watch = Watch {
        stop: followed.stop,
        progress: Some(&|progress| followed.tell(routed_so_far(progress))),
    };
    let (mut many, pairs) = route(options, run, watch).ok_or(STOPPED)?;
    let mut said = said(&many, &of_nets(run.world.board(), &options.many.nets), run.length);
    // The new tracks may have taken the place of spokes.
    let mut starved = Vec::new();
    if many.command().is_some() {
        let mended = spokes::after(&many.laid, run).ok_or(STOPPED)?;
        (many.laid.tracks, many.laid.vias) = mended.since(run.world.board());
        many.measure(&mended.world);
        if mended.mended > 0 {
            said += &format!(" Kept the thermal spokes of {}.", counted(mended.mended, "pad"));
        }
        starved = spokes::names_of(&mended);
    }
    let (as_pairs, apart) = pairs.said(many.command().as_ref(), run);
    as_pairs
        .iter()
        .take(MOST_PAIRS)
        .for_each(|pair| said += &format!(" {pair}"));
    let board = run.world.board();
    let mut left = left(&many, board, run.length);
    left.extend(
        starved
            .iter()
            .map(|pad| format!("{pad}: no room for its thermal spokes")),
    );
    let shut = many.open.iter().find_map(|open| open.shut_in.as_ref());
    said += &shut.map_or(String::new(), |shut| format!(" {}.", shut_in(shut, board)));
    let (too_long, others): (Vec<&Neck>, Vec<&Neck>) = many.necks.iter().partition(|neck| neck.is_too_long());
    let one = |neck: &&Neck| narrow(neck, board, run.length);
    if !too_long.is_empty() {
        said += &format!(" {} too long for the heat.", counted(too_long.len(), "neck"));
        let each = too_long.iter().map(one);
        left.extend(each.map(|neck| format!("Too long for the heat: {neck}")));
    }
    if !many.few_vias.is_empty() {
        let places = counted(many.few_vias.len(), "place");
        said += &format!(" Too few vias for the current at {places}.");
        left.extend(many.few_vias.iter().map(|few| few_vias(few, board)));
    }
    // The worst is enough for a glance.
    let mut narrow = others.iter().map(one);
    if let Some(worst) = narrow.next() {
        said += &format!(
            " Narrower at pads: {}.",
            listed(std::iter::once(worst).chain(narrow.clone()), 1)
        );
    }
    left.extend(apart);
    left.extend(as_pairs.into_iter().skip(MOST_PAIRS));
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

/// More pairs than this are listed below what is said.
const MOST_PAIRS: usize = 2;

/// The pairs first and then the other nets round them. Where that leaves more open than single nets do, it is those.
fn route(options: &RouteOptions, run: &Run, watch: Watch) -> Option<(Many, LaidPairs)> {
    let mut pairs = pairs::lay(run.world, options, watch);
    let mut many = route_nets(&pairs.world, &options.many, watch)?;
    if pairs.connections > 0 && !many.open.is_empty() {
        let single = route_nets(run.world, &options.many, watch)?;
        if single.open.len() < many.open.len() {
            pairs.give_up(many.open.len() - single.open.len());
            return Some((single, pairs));
        }
    }
    many.wanted += pairs.connections;
    many.laid.tracks.extend(pairs.laid.tracks.iter().cloned());
    many.laid.vias.extend(pairs.laid.vias.iter().cloned());
    Some((many, pairs))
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

/// Such as "VM 0.2 mm for 1.9 mm at U2.12 (usually 1 mm, at most 2.4 mm long)".
fn narrow(neck: &Neck, board: &Board, length: Length) -> String {
    let short = |long: i64| length(long / 10_000 * 10_000);
    let (net, pad) = (net_name(board, neck.net), thing(neck.pad, board));
    let (width, usual) = (length(neck.width), length(neck.usual));
    match neck.length {
        Some(long) => {
            let (long, most) = (short(long), short(neck.longest));
            format!("{net} {width} for {long} at {pad} (usually {usual}, at most {most} long)")
        }
        None => format!("{net} via of {width} at {pad} (usually {usual})"),
    }
}

/// Such as "Too few vias for the current: GND 1 of 2 at C3.1, no room for more".
fn few_vias(few: &FewVias, board: &Board) -> String {
    let (net, pad) = (net_name(board, few.net), thing(few.pad, board));
    let FewVias { has, needs, .. } = few;
    format!("Too few vias for the current: {net} {has} of {needs} at {pad}, no room for more")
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

    #[test]
    fn too_few_vias_are_said_with_how_many_are_needed() {
        let few = FewVias {
            net: NetId(2),
            pad: Thing::Pad(0, 1),
            at: Default::default(),
            has: 1,
            needs: 2,
        };
        assert_eq!(
            few_vias(&few, &board()),
            "Too few vias for the current: GND 1 of 2 at U1.2, no room for more"
        );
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
    fn where_it_is_narrow_is_said_with_how_long_it_may_be() {
        let said = |net, width, usual, length| {
            let neck = Neck {
                net: NetId(net),
                pad: Thing::Pad(0, net - 1),
                at: Default::default(),
                layer: Default::default(),
                width,
                usual,
                length,
                longest: 2_400_000,
            };
            narrow(&neck, &board(), &crate::words::mm)
        };
        assert_eq!(
            said(1, 200_000, 1_000_000, Some(1_934_567)),
            "VM 0.2 mm for 1.93 mm at U1.1 (usually 1 mm, at most 2.4 mm long)"
        );
        assert_eq!(
            said(2, 600_000, 800_000, None),
            "GND via of 0.6 mm at U1.2 (usually 0.8 mm)"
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

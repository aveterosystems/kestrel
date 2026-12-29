//! Laying tracks and vias for whole nets.
//!
//! - `areas_first`: areas for the supplies before that, if asked for
//! - `passing`: the nets that pass their protection before they go on
//! - `pairs`: the pairs among them, which go first, together
//! - `telling`: what is said of them, and the places to look at

mod areas_first;
mod pairs;
mod passing;
mod telling;

use std::{
    ops::RangeInclusive,
    time::{Duration, Instant},
};

use ecad_model::NetId;
use ecad_route::{Many, ManyOptions, Watch, route_nets};
use serde_json::json;

use self::pairs::LaidPairs;
use super::supply_areas::has_power_layer;
use crate::{Action, Done, Kind, Run, given::Given, kinds::spokes, watch::routed_so_far, words::counted};

/// How many minutes routing may take unless something else is asked for. Boards of the usual kinds need less.
pub const USUAL_ROUTE_MINUTES: f64 = 5.0;
/// The bounds of that.
pub const ROUTE_MINUTES: RangeInclusive<f64> = 0.5..=120.0;

pub(crate) const KIND: Kind = Kind {
    name: "route_nets",
    about: "Routes nets with tracks and vias, keeping every design rule. Tracks already there stay. Give nets, or \
            none for all that are open. The answer names necks too long for their heat, places with too few vias, and \
            connections with no way and what shuts them in: move parts, unroute what is in the way or lower the \
            clearance, then route again. A pair, such as D+ and D-, runs side by side if its class has pair_ohm or a \
            pair gap.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" } },
            "layers": { "type": "array", "items": { "type": "string" },
                "description": "Default all." },
            "pairs": { "type": "boolean", "description": "False lays pairs as single nets." },
            "supply_areas": { "type": "boolean", "description": "add_supply_areas first. Default with a power layer and no nets." },
            "minutes": { "type": "number", "description": "Then the best so far counts. Default 5." },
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
    /// Whether the supplies get copper areas first, unless that leaves more open or a supply that tracks join. Only when all nets are routed.
    pub supply_areas: bool,
}

/// Tracks that were laid, and the net of each connection they leave open.
struct Tracks {
    done: Done,
    open: Vec<NetId>,
}

/// Writes a length in the unit of whoever reads it.
type Length<'a> = &'a dyn Fn(i64) -> String;

fn read(given: &Given) -> Result<Action, String> {
    let minutes = given.number("minutes", USUAL_ROUTE_MINUTES, ROUTE_MINUTES)?;
    Ok(Action::RouteNets(RouteOptions {
        many: ManyOptions {
            nets: given.nets("nets")?,
            layers: given.layers("layers")?,
            time: Some(Duration::from_secs_f64(minutes * 60.0)),
            ..ManyOptions::default()
        },
        pairs: given.is_on("pairs", true)?,
        supply_areas: given.is_on("supply_areas", has_power_layer(given.board))?,
    }))
}

pub(crate) fn run(options: &RouteOptions, run: &Run) -> Result<Done, String> {
    match options.supply_areas && options.many.nets.is_empty() {
        true => areas_first::run(options, run),
        false => Ok(tracks(options, run)?.done),
    }
}

fn tracks(options: &RouteOptions, run: &Run) -> Result<Tracks, String> {
    const STOPPED: &str = "Stopped. Nothing was routed.";
    let followed = run.watch;
    let watch = Watch {
        stop: followed.stop,
        progress: Some(&|progress| followed.tell(routed_so_far(progress))),
    };
    let (mut many, pairs) = route(options, run, watch).ok_or(STOPPED)?;
    let mut said = telling::routed(&many, &options.many, run);
    // The new tracks may have taken the place of spokes.
    let mut starved = Vec::new();
    if many.command().is_some() {
        let mended = spokes::after(&many.laid, run).ok_or(STOPPED)?;
        (many.laid.tracks, many.laid.vias) = mended.since(run.world.board());
        many.measure(&mended.world);
        if mended.mended > 0 {
            said += &format!(" Kept the thermal spokes of {}.", counted(mended.mended, "pad"));
        }
        starved = spokes::lacking(&mended);
    }
    let (as_pairs, apart) = pairs.said(many.command().as_ref(), run);
    as_pairs
        .iter()
        .take(MOST_PAIRS)
        .for_each(|pair| said += &format!(" {pair}"));
    let mut told = telling::of(&many, starved, run);
    told.left.extend(apart.iter().map(|place| place.text.clone()));
    told.places.extend(apart);
    told.left.extend(as_pairs.into_iter().skip(MOST_PAIRS));
    let done = Done {
        commands: many.command().into_iter().collect(),
        said: said + &told.said,
        left: told.left,
        places: told.places,
        ..Done::default()
    };
    let open = many.open.iter().map(|open| open.net).collect();
    Ok(Tracks { done, open })
}

/// More pairs than this are listed below what is said.
const MOST_PAIRS: usize = 2;

/// The pairs first and then the other nets round them. Where that leaves more open than single nets do, it is those.
/// All of it shares the one time limit.
fn route(options: &RouteOptions, run: &Run, watch: Watch) -> Option<(Many, LaidPairs)> {
    let began = Instant::now();
    let passing = passing::passing(run.world.board(), run.schematic);
    let in_time = || ManyOptions {
        passing: passing.clone(),
        time: options.many.time.map(|time| time.saturating_sub(began.elapsed())),
        ..options.many.clone()
    };
    let mut pairs = pairs::lay(run.world, options, watch);
    let mut many = route_nets(&pairs.world, &in_time(), watch)?;
    if pairs.connections > 0 && !many.open.is_empty() {
        let single = route_nets(run.world, &in_time(), watch)?;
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

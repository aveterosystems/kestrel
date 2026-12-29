//! Laying tracks and vias for whole nets.
//!
//! - `passing`: the nets that pass their protection before they go on
//! - `pairs`: the pairs among them, which go first, together
//! - `telling`: what is said of them, and the places to look at

mod pairs;
mod passing;
mod telling;

use std::{
    ops::RangeInclusive,
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_route::{Many, ManyOptions, Watch, World, route_nets};
use serde_json::json;

use self::pairs::LaidPairs;
use crate::{
    Action, Done, Kind, Run,
    given::Given,
    kinds::{smooth::smooth, spokes},
    watch::routed_so_far,
    words::counted,
};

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
    // The new tracks may have taken the place of spokes.
    let (mut kept, mut starved) = (0, Vec::new());
    if many.command().is_some() {
        let mended = spokes::after(&many.laid, run).ok_or(STOPPED)?;
        (many.laid.tracks, many.laid.vias) = mended.since(run.world.board());
        (kept, starved) = (mended.mended, spokes::lacking(&mended));
        let smoothed = smooth_new(&mended.world, run).ok_or(STOPPED)?;
        let tracks = smoothed.board().tracks.iter();
        many.laid.tracks = tracks.skip(run.world.board().tracks.len()).cloned().collect();
        many.measure(&smoothed);
    }
    let mut said = telling::routed(&many, &options.many, run);
    if kept > 0 {
        said += &format!(" Kept the thermal spokes of {}.", counted(kept, "pad"));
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
    Ok(Done {
        commands: many.command().into_iter().collect(),
        said: said + &told.said,
        left: told.left,
        places: told.places,
        ..Done::default()
    })
}

/// The board with its new tracks smoothed, which come after those that were there and stay.
fn smooth_new(world: &Arc<World>, run: &Run) -> Option<Arc<World>> {
    let old = run.world.board().tracks.len() as u32;
    let new: Vec<u32> = (old..world.board().tracks.len() as u32).collect();
    Some(smooth(world, &new, &(0..old).collect(), run.watch)?.world)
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

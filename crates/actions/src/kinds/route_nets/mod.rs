//! Laying tracks and vias for whole nets.
//!
//! - `areas_first`: areas for the supplies before that, if asked for
//! - `groups`: nets that run side by side from one part to another
//! - `known_pairs`: classes for pairs whose names say what they carry
//! - `matching`: bends for lines of a bus that are too short for its clock
//! - `passing`: the nets that pass their protection before they go on
//! - `pairs`: the pairs among them, which go first, together
//! - `proving`: what the simulation says of the supplies then
//! - `telling`: what is said of them, and the places to look at
//! - `walled_in`: pairs that leave no way to a pad between them
//! - `wide_supplies`: wider tracks for the supplies

mod areas_first;
mod groups;
pub(super) mod in_series;
pub(super) mod known_pairs;
mod matching;
mod pairs;
mod passing;
mod proving;
mod telling;
mod walled_in;
mod wide_supplies;

use std::{
    ops::RangeInclusive,
    sync::Arc,
    time::{Duration, Instant},
};

use ecad_check::ground;
use ecad_model::{Board, MM, NetId, Nm};
use ecad_nets::is_ground;
use ecad_route::{Laid, Many, ManyOptions, Viewer, Watch, World, neck_to_pads, route_nets};
use serde_json::json;

pub(super) use self::wide_supplies::carrying;
use self::{matching::Matched, pairs::LaidPairs, proving::Proven};
use super::supply_areas::has_power_layer;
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
/// How wide the tracks of supplies are unless something else is asked for: in 35 µm copper that is 1.4 A for 10 °C on
/// the outside, by IPC-2221.
pub const USUAL_SUPPLY_WIDTH: Nm = MM / 2;
/// The bounds of that. 0 is for the width of their class.
pub const SUPPLY_WIDTH: RangeInclusive<Nm> = 0..=5 * MM;

pub(crate) const KIND: Kind = Kind {
    name: "route_nets",
    about: "Routes nets by the design rules. Old tracks stay. Default: all open nets. \
            Names necks, too few vias, cuts in the ground and what shuts in open \
            connections: move or unroute that, then route again. Pairs go side by side if their class has pair_ohm \
            or a pair gap, or by names such as USB.",
    takes: || {
        json!({
            "nets": { "type": "array", "items": { "type": "string" } },
            "layers": { "type": "array", "items": { "type": "string" },
                "description": "Default all." },
            "pairs": { "type": "boolean", "description": "False: as single nets." },
            "supply_areas": { "type": "boolean", "description": "add_supply_areas first. Default with a power layer." },
            "path_areas": { "type": "boolean", "description": "Areas for the main supply. Default true." },
            "supply_mm": { "type": "number", "description": "Supply tracks. Default 0.5, or more for the loads set; 0: the class's." },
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
    /// Whether the supplies get copper areas first, unless that leaves more open or a supply that tracks join. Only when
    /// all nets are routed.
    pub supply_areas: bool,
    /// Whether the way that the whole current takes gets areas, under the same conditions.
    pub path_areas: bool,
    /// How wide the tracks of supplies and ground in the default net class are where there is room. 0 for the width of
    /// the class.
    pub supply_width: Nm,
}

/// What is to be routed.
struct Jobs<'a> {
    options: &'a RouteOptions,
    /// The pairs that have a class for as long as they are laid as such.
    known: &'a [[NetId; 2]],
}

/// Tracks that were laid, the net of each connection they leave open, and the known pairs that run side by side.
struct Tracks {
    done: Done,
    open: Vec<NetId>,
    as_pairs: Vec<[NetId; 2]>,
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
        path_areas: given.is_on("path_areas", true)?,
        supply_width: given.length("supply_mm", USUAL_SUPPLY_WIDTH, 0.0..=5.0)?,
    }))
}

pub(crate) fn run(options: &RouteOptions, run: &Run) -> Result<Done, String> {
    let mut to_class = known_pairs::to_route(options, run);
    let known: Vec<[NetId; 2]> = to_class.iter().map(|(nets, _)| *nets).collect();
    let (_, _, world) = known_pairs::classed(&to_class, run);
    let wide = wide_supplies::with_width(options.supply_width, &Run { world: &world, ..*run });
    let has_areas = options.supply_areas || options.path_areas;
    let jobs = Jobs { options, known: &known };
    let with_classes = &Run { world: &wide, ..*run };
    let Tracks { mut done, as_pairs, .. } = match has_areas && options.many.nets.is_empty() {
        true => areas_first::run(&jobs, with_classes)?,
        false => tracks(&jobs, run.world.board().zones.len(), with_classes)?,
    };
    to_class.retain(|(nets, _)| as_pairs.contains(nets));
    let (classes, new_classes, _) = known_pairs::classed(&to_class, run);
    done.commands.splice(..0, classes);
    done.said.extend(new_classes.iter().flat_map(|said| [" ", said]));
    Ok(done)
}

/// Areas after the first `old_zones` are new too.
fn tracks(jobs: &Jobs, old_zones: usize, run: &Run) -> Result<Tracks, String> {
    const STOPPED: &str = "Stopped. Nothing was routed.";
    let followed = run.watch;
    let watch = Watch {
        stop: followed.stop,
        progress: Some(&|progress| followed.tell(routed_so_far(progress))),
        viewer: None,
    };
    let (mut many, pairs) = route(jobs, run, watch).ok_or(STOPPED)?;
    let (as_pairs, single): (Vec<_>, Vec<_>) = jobs.known.iter().partition(|nets| pairs.has(**nets));
    let world = known_pairs::without_class(run.world, &single);
    let run = &Run { world: &world, ..*run };
    // The new tracks may have taken the place of spokes.
    let (mut kept, mut starved, mut ground, mut matched) = (0, Vec::new(), Vec::new(), Matched::default());
    let (mut proven, mut joins) = (Proven::default(), Vec::new());
    if many.command().is_some() {
        followed.show(pairs::with(run.world.board(), &many.laid));
        followed.tell("tidying tracks".to_owned());
        let mended = spokes::after(&many.laid, old_zones, run).ok_or(STOPPED)?;
        (many.laid.tracks, many.laid.vias) = mended.since(run.world.board());
        (kept, starved) = (mended.mended, spokes::lacking(&mended));
        joins = mended.joins();
        let smoothed = smooth_new(&mended.world, run).ok_or(STOPPED)?;
        let smoothed = at_pin_widths(smoothed, run).ok_or(STOPPED)?;
        let tracks = smoothed.board().tracks.iter();
        many.laid.tracks = tracks.skip(run.world.board().tracks.len()).cloned().collect();
        many.measure(&smoothed);
        ground = of_ground(smoothed.board());
        proven = proving::prove(smoothed.board(), run);
        let is_new = |net: NetId| many.laid.tracks.iter().any(|track| track.net == net);
        matched = matching::bend(smoothed, &is_new, run);
    }
    let mut said = telling::routed(&many, &jobs.options.many, run);
    if kept > 0 {
        said += &format!(" Kept the thermal spokes of {}.", counted(kept, "pad"));
    }
    let (says, apart) = pairs.said(many.command().as_ref(), run);
    says.iter()
        .take(MOST_PAIRS)
        .for_each(|pair| said += &format!(" {pair}"));
    let mut told = telling::of(&many, starved, run);
    told.left.extend(apart.iter().map(|place| place.text.clone()));
    told.places.extend(apart);
    told.left.extend(says.into_iter().skip(MOST_PAIRS));
    told.left.extend(matched.left);
    matched.said.iter().for_each(|group| said += &format!(" {group}"));
    told.left.extend(ground);
    proven.said.iter().for_each(|found| said += &format!(" {found}"));
    told.left.extend(proven.places.iter().map(|place| place.text.clone()));
    told.places.extend(proven.places);
    let done = Done {
        commands: many
            .command()
            .into_iter()
            .chain(joins)
            .chain(matched.commands)
            .collect(),
        said: said + &told.said,
        left: told.left,
        places: told.places,
        ..Done::default()
    };
    let open = many.open.iter().map(|open| open.net).collect();
    Ok(Tracks { done, open, as_pairs })
}

/// The board with its new tracks smoothed, which come after those that were there and stay.
fn smooth_new(world: &Arc<World>, run: &Run) -> Option<Arc<World>> {
    let old = run.world.board().tracks.len() as u32;
    let new: Vec<u32> = (old..world.board().tracks.len() as u32).collect();
    Some(smooth(world, &new, &(0..old).collect(), run.watch)?.world)
}

/// The same with its new tracks as wide as the pins that they come to where they are wider.
fn at_pin_widths(world: Arc<World>, run: &Run) -> Option<Arc<World>> {
    match neck_to_pads(world.rules(), run.world.board().tracks.len()) {
        Some(board) => world.filled(&board, run.watch.stop),
        None => Some(world),
    }
}

/// How whole the ground is with the new tracks, as nobody asks for it by themselves. Nothing without a ground net.
fn of_ground(board: &Board) -> Vec<String> {
    match board.nets.iter().any(|net| is_ground(&net.name)) {
        true => ground::lines(board),
        false => Vec::new(),
    }
}

/// How often the tracks are shown while they are laid.
const OFTEN: Duration = Duration::from_secs(1);

/// More pairs than this are listed below what is said.
const MOST_PAIRS: usize = 2;

/// Another go with less than this share of the time would only be a poor one, and take long all the same.
const ANOTHER_GO: u32 = 4;

/// Whether enough is left of the time for another go.
fn is_enough(left: Option<Duration>, all: Option<Duration>) -> bool {
    left.zip(all).is_none_or(|(left, all)| left >= all / ANOTHER_GO)
}

/// The pairs first and then the other nets round them. Where that leaves more open than single nets do, it is those.
/// All of it shares the one time limit.
fn route(jobs: &Jobs, run: &Run, watch: Watch) -> Option<(Many, LaidPairs)> {
    let options = jobs.options;
    let began = Instant::now();
    let passing = passing::passing(run.world.board(), run.schematic);
    let trunks = wide_supplies::trunks(run);
    let groups = groups::groups(run);
    let in_time = || ManyOptions {
        passing: passing.clone(),
        trunks: trunks.clone(),
        groups: groups.clone(),
        time: options.many.time.map(|time| time.saturating_sub(began.elapsed())),
        ..options.many.clone()
    };
    let followed = run.watch;
    let nets = |world: &Arc<World>| {
        let show = |laid: Laid| followed.show(pairs::with(world.board(), &laid));
        let viewer = Viewer::new(OFTEN, &show);
        let watch = Watch {
            viewer: followed.board.is_some().then_some(&viewer),
            ..watch
        };
        route_nets(world, &in_time(), watch)
    };
    let mut pairs = pairs::lay(run.world, options, watch, &|board| followed.show(board));
    let single: Vec<_> = jobs.known.iter().copied().filter(|nets| !pairs.has(*nets)).collect();
    let mut many = nets(&known_pairs::without_class(&pairs.world, &single))?;
    let has_time = is_enough(in_time().time, options.many.time);
    if pairs.connections > 0 && !many.open.is_empty() && has_time {
        let single = nets(&known_pairs::without_class(run.world, jobs.known))?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_go_needs_a_quarter_of_the_time() {
        let enough = |left, all| is_enough(Some(Duration::from_secs(left)), Some(Duration::from_secs(all)));
        assert!(enough(75, 300) && !enough(74, 300));
        assert!(is_enough(None, None), "without a limit there is always time");
    }
}

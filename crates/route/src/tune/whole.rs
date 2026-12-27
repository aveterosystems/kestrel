//! Bends with nobody at the pointer, until a net is as long as it should be: on its longest straight tracks first, on
//! whichever side there is room, and in as many places as it takes.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Board, NetId, Nm, Point, TrackShape};

use super::{Measure, Target, Tune, TuneOptions, Tuned};
use crate::many::Watch;
use crate::world::World;

/// Bends that were found for a net, and how long it is with them.
#[derive(Clone)]
pub struct Lengthened {
    /// Each is for the board after the one before.
    pub commands: Vec<Command>,
    pub length: Nm,
    /// The board with them.
    pub world: Arc<World>,
}

/// How long a net is on a board, by whatever is to be matched.
pub type LengthOf<'a> = &'a dyn Fn(&Board, NetId) -> Nm;

/// So many places for bends are looked for on one net at most.
const MOST_PLACES: usize = 20;
/// The parts of a straight track that bends may start and end at.
const SPANS: [(f64, f64); 3] = [(0.05, 0.95), (0.05, 0.5), (0.5, 0.95)];
/// How high bends may be, on either side. They are made lower where there is no room.
const HEIGHTS: [f64; 4] = [1_000_000.0, -1_000_000.0, 2_500_000.0, -2_500_000.0];
/// Tracks shorter than this have no room for a bend.
const SHORTEST: f64 = 1_000_000.0;
/// How near a track a place on it has to be.
const REACH: Nm = 100_000;
/// Less than this is not worth a bend.
const LEAST_GAIN: Nm = 1_000;

/// Makes `net` longer until it is within `target`, or as near it as there is room for. With [`Tuned::Pair`] both halves
/// get the same bends, and with [`Tuned::Skew`] only this one does.
pub fn lengthen(world: &Arc<World>, net: NetId, what: Tuned, target: Target, of: LengthOf, watch: Watch) -> Lengthened {
    let mut found = Lengthened {
        commands: Vec::new(),
        length: of(world.board(), net),
        world: world.clone(),
    };
    let is_short = |length: Nm| (length as f64) < target.least.unwrap_or(target.aim);
    while is_short(found.length) && found.commands.len() < MOST_PLACES && !watch.is_stopped() {
        let Some((command, next, length)) = best_bends(&found.world, net, what, target, of, found.length, watch) else {
            break;
        };
        found.commands.push(command);
        found.length = length;
        found.world = next;
    }
    found
}

/// The first bends that reach the target, or else those that add most.
fn best_bends(
    world: &Arc<World>,
    net: NetId,
    what: Tuned,
    target: Target,
    of: LengthOf,
    before: Nm,
    watch: Watch,
) -> Option<(Command, Arc<World>, Nm)> {
    let options = TuneOptions {
        reach: REACH,
        target: Some(target),
        ..TuneOptions::of(what)
    };
    let measure = |net| Measure {
        length: of(world.board(), net),
        delay: 0.0,
    };
    let missing = |board: &Board, nets: &[NetId]| {
        let joined = Connectivity::new(board);
        nets.iter().map(|net| joined.missing_on(*net)).sum::<usize>()
    };
    let mut best: Option<(Command, Arc<World>, Nm)> = None;
    for (a, b) in straight(world.board(), net) {
        for (from, to) in SPANS {
            if watch.is_stopped() {
                return best;
            }
            let along = |part: f64| {
                let (dx, dy) = ((b.x - a.x) as f64 * part, (b.y - a.y) as f64 * part);
                a + Point::new(dx as Nm, dy as Nm)
            };
            let Ok(mut tune) = Tune::start(world.clone(), along(from), options, &measure) else {
                continue;
            };
            let length = a.distance(b);
            let across = ((a.y - b.y) as f64 / length, (b.x - a.x) as f64 / length);
            for height in HEIGHTS {
                let aside = Point::new((across.0 * height) as Nm, (across.1 * height) as Nm);
                tune.move_to(along(to) + aside);
                let Some((command, board)) = tune.command().and_then(|command| {
                    let board = command.on(world.board()).ok()?.board;
                    Some((command, board))
                }) else {
                    continue;
                };
                // Bends on a branch add nothing to a length from one part to another.
                let now = of(&board, net);
                let most = target.most.unwrap_or(f64::INFINITY);
                let least = best.as_ref().map_or(before + LEAST_GAIN, |best| best.2 + 1);
                if now < least || now as f64 > most {
                    continue;
                }
                // Something else may meet the track where it would bend away.
                if missing(&board, &tune.nets()) > missing(world.board(), &tune.nets()) {
                    continue;
                }
                let is_there = now as f64 >= target.least.unwrap_or(target.aim);
                let next = Arc::new(World::new(Arc::new(world.rules().after(&board))));
                best = Some((command, next, now));
                if is_there {
                    return best;
                }
            }
        }
    }
    best
}

/// The straight tracks of a net with room for bends, the longest first.
fn straight(board: &Board, net: NetId) -> Vec<(Point, Point)> {
    let of = board.tracks.iter().filter(|track| track.net == net && !track.locked);
    let lines = of.filter_map(|track| match track.shape {
        TrackShape::Line { start, end } => Some((start, end)),
        TrackShape::Arc(_) => None,
    });
    let mut lines: Vec<(Point, Point)> = lines.filter(|(a, b)| a.distance(*b) >= SHORTEST).collect();
    lines.sort_by(|a, b| b.0.distance(b.1).total_cmp(&a.0.distance(a.1)));
    lines
}

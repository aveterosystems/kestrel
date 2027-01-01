//! Differential pairs, which are laid before the other nets, as they are the least able to go round things.

use std::sync::Arc;

use ecad_connect::Connectivity;
use ecad_edit::Command;
use ecad_model::{Board, NetId};
use ecad_route::{Laid, Stretch, Watch, World, route_pair};
use ecad_rules::ItemId;

use super::{Length, RouteOptions, telling::thing, walled_in};
use crate::{
    Place, Run,
    names::net_name,
    pairs::{Halves, impedance},
    words::counted,
};

/// Without some pairs the others may go another way, and wall in something else. But not for long.
const ROUNDS: usize = 3;

/// The pairs that were laid, and the board with them.
pub(super) struct LaidPairs {
    pub world: Arc<World>,
    pub laid: Laid,
    /// How many connections that made.
    pub connections: usize,
    pub all: Vec<LaidPair>,
    /// How many more connections they would have left open than single nets, if they were given up for that.
    given_up: Option<usize>,
    /// Those that are single nets, as they would wall in a pad.
    pub walling: Vec<([NetId; 2], ItemId)>,
}

pub(super) struct LaidPair {
    /// The positive one first.
    nets: [NetId; 2],
    stretches: Vec<Stretch>,
    /// Parts it leads to with no way for the two together.
    apart: Vec<[u32; 2]>,
}

/// Lays the pairs among the nets that are to be routed. Only those whose class gives a pair its own width and gap are,
/// as names such as V+ and V− alone don't make one. Those that wall in a pad are left as single nets.
pub(super) fn lay(world: &Arc<World>, options: &RouteOptions, watch: Watch, show: &dyn Fn(Board)) -> LaidPairs {
    let mut found = lay_but(&[], world, options, watch, show);
    for _ in 0..ROUNDS {
        let walling = walled_in::walling(world, &found, &options.many, watch);
        if walling.is_empty() {
            break;
        }
        let mut all = std::mem::take(&mut found.walling);
        all.extend(walling);
        found = lay_but(&all, world, options, watch, show);
        found.walling = all;
    }
    found
}

fn lay_but(
    without: &[([NetId; 2], ItemId)],
    world: &Arc<World>,
    options: &RouteOptions,
    watch: Watch,
    show: &dyn Fn(Board),
) -> LaidPairs {
    let mut found = LaidPairs {
        world: world.clone(),
        laid: Laid::default(),
        connections: 0,
        all: Vec::new(),
        given_up: None,
        walling: Vec::new(),
    };
    if !options.pairs {
        return found;
    }
    let chosen = chosen(world, &options.many.nets).into_iter();
    for nets in chosen.filter(|nets| without.iter().all(|(other, _)| other != nets)) {
        let whole = route_pair(&found.world, nets, &options.many.layers, watch);
        if !whole.stretches.is_empty() {
            let board = with(found.world.board(), &whole.laid);
            let missing = |board: &Board| {
                let joined = Connectivity::new(board);
                nets.map(|net| joined.missing_on(net)).into_iter().sum::<usize>()
            };
            found.connections += missing(found.world.board()).saturating_sub(missing(&board));
            show(board.clone());
            found.world = Arc::new(World::new(Arc::new(found.world.rules().after(&board))));
            found.laid.tracks.extend(whole.laid.tracks);
            found.laid.vias.extend(whole.laid.vias);
        }
        if !(whole.stretches.is_empty() && whole.apart.is_empty()) {
            found.all.push(LaidPair {
                nets,
                stretches: whole.stretches,
                apart: whole.apart,
            });
        }
    }
    found
}

/// The pairs with both halves among these nets, or all if there are none.
fn chosen(world: &World, among: &[NetId]) -> Vec<[NetId; 2]> {
    let rules = world.rules();
    let is_wanted = |net: &NetId| among.is_empty() || among.contains(net);
    let nets = (0..world.board().nets.len() as u32).map(NetId);
    let positive = nets.filter_map(|net| {
        let pair = rules.pair(net).filter(|pair| pair.is_positive)?;
        Some([net, pair.other])
    });
    positive
        .filter(|nets| nets.iter().all(|net| is_wanted(net) && rules.is_side_by_side(*net)))
        .collect()
}

/// The board with these tracks and vias as well.
pub(super) fn with(board: &Board, laid: &Laid) -> Board {
    let tracks = board.tracks.iter().chain(&laid.tracks).cloned().collect();
    let vias = board.vias.iter().chain(&laid.vias).cloned().collect();
    Board {
        tracks: Arc::new(tracks),
        vias: Arc::new(vias),
        ..board.clone()
    }
}

impl LaidPairs {
    /// Those that run side by side anywhere.
    pub fn side_by_side(&self) -> impl Iterator<Item = [NetId; 2]> + '_ {
        let laid = self.all.iter().filter(|pair| !pair.stretches.is_empty());
        laid.filter(|_| self.given_up.is_none()).map(|pair| pair.nets)
    }

    pub fn has(&self, nets: [NetId; 2]) -> bool {
        self.side_by_side().any(|pair| pair == nets)
    }

    /// Leaves the pairs as single nets, as that leaves `more` fewer connections open.
    pub fn give_up(&mut self, more: usize) {
        self.given_up = Some(more);
    }

    /// A sentence for each pair, with what it is like once everything is laid and the areas are filled. The places are
    /// where the two couldn't be kept together.
    pub fn said(&self, command: Option<&Command>, run: &Run) -> (Vec<String>, Vec<Place>) {
        let board = run.world.board();
        let single = self.walling.iter().map(|(nets, pad)| {
            let (names, pad) = (names(board, *nets), thing(*pad, board));
            format!("{names} are laid as single nets: as a pair they wall in {pad}.")
        });
        if self.all.is_empty() {
            return (single.collect(), Vec::new());
        }
        if let Some(more) = self.given_up {
            let one = |pair: &LaidPair| {
                let more = counted(more, "connection");
                format!(
                    "{} are laid as single nets: as a pair they leave {more} more open.",
                    pair.name(board)
                )
            };
            return (self.all.iter().map(one).chain(single).collect(), Vec::new());
        }
        let laid = command.and_then(|command| Some(command.on(board).ok()?.board));
        let filled = laid.and_then(|laid| run.world.filled(&laid, run.watch.stop));
        let board = filled.as_ref().map_or(board, |world| world.board());
        let joined = Connectivity::new(board);
        let laid = self.all.iter().filter(|pair| !pair.stretches.is_empty());
        let said = laid.map(|pair| pair.said(board, &joined, run.length));
        (
            said.chain(single).collect(),
            self.all.iter().flat_map(|pair| pair.left(board)).collect(),
        )
    }
}

fn names(board: &Board, nets: [NetId; 2]) -> String {
    let [one, other] = nets.map(|net| net_name(board, net));
    format!("{one} and {other}")
}

impl LaidPair {
    fn name(&self, board: &Board) -> String {
        names(board, self.nets)
    }

    /// Such as "USB_DP and USB_DN are a pair of 0.2 mm with a 0.15 mm gap: 21.4 mm from J1 to U3, 0.03 mm apart in length,
    /// 90 Ω (86 to 97)."
    fn said(&self, board: &Board, joined: &Connectivity, length: Length) -> String {
        let mut said = format!("{} are laid as a pair", self.name(board));
        if let Some(widest) = self.stretches.iter().max_by_key(|stretch| stretch.width) {
            let narrowest = self.stretches.iter().map(|stretch| stretch.width).min();
            let from = narrowest.filter(|narrow| *narrow < widest.width);
            let from = from.map_or(String::new(), |narrow| format!("{} to ", length(narrow)));
            said += &format!(" of {from}{} with a {} gap", length(widest.width), length(widest.gap));
        }
        let vias: usize = self.stretches.iter().map(|stretch| stretch.vias).sum();
        if vias > 0 {
            said += &format!(" and {}", counted(vias, "via"));
        }
        if let Some(halves) = Halves::of(board, joined, self.nets) {
            said += &format!(": {}", halves.said(board, length));
        }
        match impedance(board, self.nets) {
            Ok(found) => said += &format!(", {}", found.said()),
            Err(why) => said += &format!(". {}", why.trim_end_matches('.')),
        }
        said + "."
    }

    fn left(&self, board: &Board) -> Vec<Place> {
        let name = |part: u32| board.footprints.get(part as usize).map_or("", |part| part.reference());
        let one = |[a, b]: &[u32; 2]| {
            let at = board
                .footprints
                .get(*a as usize)
                .map_or(Default::default(), |part| part.place.at);
            let (a, b, pair) = (name(*a), name(*b), self.name(board));
            let text = format!("{pair} aren't laid as a pair from {a} to {b}: no way for both together");
            Place::new(text, at, None)
        };
        self.apart.iter().map(one).collect()
    }
}

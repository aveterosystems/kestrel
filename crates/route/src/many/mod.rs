//! Routes several nets together: the ones that are chosen, or all that are open.
//!
//! All nets are laid on a grid as if others were hardly there, and then again and again while places that several of
//! them want get dearer, until none meets another. What still does is taken out, joined again round everything else,
//! and made shorter. Where that leaves something open, several goes with other prices follow at once. The best is laid
//! and measured exactly.
//!
//! - `grid`, `way`: places on the board, and ways over them
//! - `brushes`, `neck`: how wide the tracks of each net are, how long they may be narrow at a pad, and its vias
//! - `chain`: how long the necks of a net are along the copper, over pads and branches
//! - `walls`, `paint`: what stays where it is
//! - `spacing`, `reach`, `traffic`: how far nets keep apart, and which are where now
//! - `pours`: the filled areas, which nets are joined to like to a track
//! - `kept`: the areas of other nets, which tracks keep out of
//! - `whole`: the layers that tracks keep off, so that currents can come back beneath what they feed
//! - `ground`: all of these together
//! - `islands`: ground that tracks may cut apart, routed like other nets
//! - `task`, `pieces`: what has to be joined, and what is by now
//! - `seek`, `look`, `lanes`, `prices`: the cheapest way between two pieces
//! - `guide`: about how much of a way is still to go, which leads the search round what is in the way
//! - `join`: all pieces of one net
//! - `passing`: nets that pass a part before they go on
//! - `rounds`, `settle`: all nets together, and what comes after
//! - `gather`: tracks that go the same way laid side by side
//! - `batches`: several nets looked for at the same time
//! - `tries`, `known`: goes with different prices, and what they start from
//! - `leaving`: how tracks go straight out of their pads
//! - `lay`: tracks and vias, measured exactly
//! - `narrow`: where these are narrower than usual, made as wide as there is room for
//! - `necks`, `web`: what is still narrower once all is laid, measured along the copper
//! - `shut`: pads that nothing can lead to, and why
//! - `barrels`: more vias where one is too few for the current
//! - `now`: the board once something is laid
//! - `showing`: the tracks so far, for whoever watches
//! - `passes`: all of it, and again for what the new tracks cut off from its area

mod barrels;
mod batches;
mod brushes;
mod chain;
mod gather;
mod grid;
mod ground;
mod guide;
mod islands;
mod join;
mod kept;
mod known;
mod lanes;
mod lay;
mod leaving;
mod look;
mod narrow;
mod neck;
mod necks;
mod now;
mod paint;
mod passes;
mod passing;
mod pieces;
mod pours;
mod prices;
mod reach;
mod rounds;
mod seek;
mod settle;
mod showing;
mod shut;
mod spacing;
mod task;
#[cfg(test)]
mod tests;
mod traffic;
mod tries;
mod trunks;
mod walls;
mod way;
mod web;
mod whole;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ecad_connect::{Connectivity, ItemId};
use ecad_edit::{Command, Laying, New};
use ecad_model::{LayerId, NetId, Nm};

use crate::route::Laid;
use crate::world::World;
pub use barrels::FewVias;
pub(crate) use lay::world_with;
pub use necks::Neck;
pub use passing::Passing;
pub use showing::Viewer;
pub use shut::ShutIn;

/// Which nets are routed, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct ManyOptions {
    /// The nets, or none for every net with connections to make.
    pub nets: Vec<NetId>,
    /// The layers that tracks may be laid on, or none for all copper layers.
    pub layers: Vec<LayerId>,
    /// What nets pass before they go on, one for each net at most. Where there is no way like that, they are joined as
    /// any other.
    pub passing: Vec<Passing>,
    /// Supplies that many parts take. With a ground inside the board they run broad on the side with fewer pads.
    pub trunks: Vec<NetId>,
    /// How many goes with different prices there may be. All but the first are for when that leaves something open.
    pub tries: usize,
    /// How long it may take, or none for as long as it needs. Then the best so far counts, once the round that it is in
    /// is done. Without it the same board gives the same tracks on every computer.
    pub time: Option<Duration>,
}

impl Default for ManyOptions {
    fn default() -> Self {
        Self {
            nets: Vec::new(),
            layers: Vec::new(),
            passing: Vec::new(),
            trunks: Vec::new(),
            tries: 12,
            time: None,
        }
    }
}

/// How far the work has come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// So many nets still get in the way of others.
    Meeting(usize),
    /// None does any more, and the tracks are made shorter.
    Shortening,
    /// The tracks are measured against the rules, and the areas are filled round them.
    Checking,
}

/// For stopping it and following it from another thread.
#[derive(Clone, Copy, Default)]
pub struct Watch<'a> {
    pub stop: Option<&'a AtomicBool>,
    pub progress: Option<&'a (dyn Fn(Progress) + Sync)>,
    /// Is shown the tracks as they stand now and then.
    pub viewer: Option<&'a Viewer<'a>>,
}

impl Watch<'_> {
    pub(crate) fn is_stopped(&self) -> bool {
        self.stop.is_some_and(|stop| stop.load(Ordering::Relaxed))
    }

    fn tell(&self, progress: Progress) {
        if let Some(tell) = self.progress {
            tell(progress);
        }
    }
}

/// A connection that could not be made.
#[derive(Clone, Debug, PartialEq)]
pub struct OpenConnection {
    pub net: NetId,
    /// The two pieces of copper that it is between. What is new is in them by where it comes once it is laid.
    pub from: Vec<ItemId>,
    pub to: Vec<ItemId>,
    /// Why it has no way at all. `None` when it may have one once something else makes room.
    pub shut_in: Option<ShutIn>,
}

/// New tracks and vias. Nothing of it is on the board yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Many {
    pub laid: Laid,
    /// How many connections were to be made.
    pub wanted: usize,
    pub open: Vec<OpenConnection>,
    /// Where it is narrower than the nets ask for, those that are too long for their heat first.
    pub necks: Vec<Neck>,
    /// Where there was no room for as many vias as the current of the tracks needs.
    pub few_vias: Vec<FewVias>,
    /// Whether the time was up before everything was joined.
    pub is_out_of_time: bool,
    /// How many places were looked at, which says how much work it was whatever the machine.
    pub work: u64,
}

impl Many {
    /// Lays it all, as one step. `None` when there is nothing to lay.
    pub fn command(&self) -> Option<Command> {
        if self.laid == Laid::default() {
            return None;
        }
        let tracks = self.laid.tracks.iter().cloned().map(New::Track);
        let vias = self.laid.vias.iter().cloned().map(New::Via);
        Some(Command::Route {
            what: Laying::Nets,
            remove: Vec::new(),
            add: tracks.chain(vias).collect(),
        })
    }

    /// Measures the necks anew, on a board where all of it is laid last and the areas are filled round it.
    pub fn measure(&mut self, world: &World) {
        self.necks = necks::necks(world, &Connectivity::new(world.board()), &self.laid);
    }

    /// How long the new tracks are, and how many vias there are.
    pub fn size(&self) -> (Nm, usize) {
        lay::measure(&self.laid)
    }
}

/// Finds tracks and vias for the open connections of nets. `None` when it was stopped before anything was found.
pub fn route_nets(world: &Arc<World>, options: &ManyOptions, watch: Watch) -> Option<Many> {
    passes::route(world, options, &watch)
}

/// What a short go at some nets gives. The least is the best.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Rough {
    /// How many connections it leaves open.
    pub open: usize,
    /// The length of its tracks, with vias, turns and cuts in the ground each as so much more of it.
    pub cost: Nm,
}

/// Tells which of several layouts of a board is the easiest to route. Nothing is laid. `None` when it was stopped.
pub fn rough_route(world: &World, options: &ManyOptions, watch: Watch) -> Option<Rough> {
    passes::rough(world, options, &watch)
}

impl ManyOptions {
    fn allows(&self, layer: LayerId) -> bool {
        self.layers.is_empty() || self.layers.contains(&layer)
    }
}

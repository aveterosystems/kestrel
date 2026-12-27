//! What our router makes of a placed board.

use std::collections::BTreeSet;
use std::fmt;
use std::sync::Arc;
use std::time::Instant;

use ecad_connect::Connectivity;
use ecad_edit::History;
use ecad_model::{Board, NetId, to_mm};
use ecad_route::{ManyOptions, Watch, World, route_nets};
use ecad_rules::ItemId;

use crate::demos::Demo;

pub struct Routed {
    /// The nets with nothing left open, and those there were to route.
    nets: (usize, usize),
    /// Connections that are left open.
    open: usize,
    length: f64,
    vias: usize,
    seconds: f64,
}

impl Routed {
    /// With the board that comes of it.
    pub fn of(demo: &Demo, board: &Board) -> (Self, Board) {
        let mut board = filled(demo, board);
        let wanted = open_nets(&board);
        let mut options = ManyOptions::default();
        if let Some(tries) = std::env::var("ROUTE_TRIES").ok().and_then(|tries| tries.parse().ok()) {
            options.tries = tries;
        }
        let started = Instant::now();
        let world = Arc::new(World::new(Arc::new(demo.rules(&board))));
        let many = route_nets(&world, &options, Watch::default()).expect("nobody stops it");
        let seconds = started.elapsed().as_secs_f64();
        if let Some(command) = many.command() {
            let mut history = History::new(board);
            history.apply(&command).expect("tracks that fit");
            board = filled(demo, history.board());
        }
        let left = open_nets(&board);
        let (length, vias) = many.size();
        let routed = Self {
            nets: (wanted.difference(&left).count(), wanted.len()),
            open: Connectivity::new(&board).missing(),
            length: to_mm(length),
            vias,
            seconds,
        };
        (routed, board)
    }
}

impl fmt::Display for Routed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            nets,
            open,
            length,
            vias,
            seconds,
        } = self;
        write!(f, "{}\t{}\t{open}\t{length:.0}\t{vias}\t{seconds:.0}", nets.0, nets.1)
    }
}

fn open_nets(board: &Board) -> BTreeSet<NetId> {
    let nets = (1..board.nets.len() as u32).map(NetId);
    Connectivity::new(board).nets_to_route(nets).into_iter().collect()
}

fn filled(demo: &Demo, board: &Board) -> Board {
    let filled = ecad_fill::fill(demo.rules(board), &Default::default()).expect("nobody stops it");
    let mut board = board.clone();
    for (n, zone) in Arc::make_mut(&mut board.zones).iter_mut().enumerate() {
        Arc::make_mut(zone).fills = filled.fills(ItemId::Zone(n as u32));
    }
    board
}

//! Wider tracks for the supplies and the ground while nets are routed, down to the width of their class where there is no
//! room.

use std::{collections::BTreeMap, sync::Arc};

use ecad_model::{Board, NeckDown, NetClass, NetId, Nm};
use ecad_needs::Circuit;
use ecad_nets::is_ground;
use ecad_route::{USUAL_WIDTH, World, current};

use super::SUPPLY_WIDTH;
use crate::{
    Run,
    loads::{amps_on, loads_of},
    words::mm,
};

/// A supply with this many pads or more goes to parts all over the board.
const MANY_PADS: usize = 8;

/// The supplies that many parts take.
pub(super) fn trunks(run: &Run) -> Vec<NetId> {
    let board = run.world.board();
    let pads = |net: NetId| {
        let all = board.footprints.iter().flat_map(|part| &part.pads);
        all.filter(|pad| pad.net == net).count()
    };
    let supplies = ecad_needs::find(board, run.schematic).supplies.into_iter();
    let nets = supplies.map(|supply| supply.net);
    nets.filter(|&net| !is_ground(&board.nets[net.0 as usize].name) && pads(net) >= MANY_PADS)
        .collect()
}

/// The supplies and all that carries their current, without the grounds.
pub(super) fn carrying(run: &Run) -> Vec<NetId> {
    let board = run.world.board();
    let supplies = ecad_needs::find(board, run.schematic).supplies;
    let path = Circuit::read(board, run.schematic).power_path(supplies.iter().map(|supply| supply.net));
    path.into_iter().collect()
}

/// The board as it is to be routed. Nets that were put in a class keep its width, as somebody chose that. A supply whose
/// loads take more than a track that wide may carry gets one that may.
pub(super) fn with_width(width: Nm, run: &Run) -> Arc<World> {
    let board = run.world.board();
    let grounds = (1..).map(NetId).zip(board.nets.iter().skip(1));
    let grounds = grounds
        .filter(|(_, net)| is_ground(&net.name))
        .map(|(id, _)| (id, width));
    let (loads, outside) = (loads_of(board), board.copper().next());
    let for_loads = |net: NetId| {
        let amps = amps_on(&loads, &board.nets[net.0 as usize].name);
        let copper = outside.map_or(0, |layer| current::copper_of(board, layer));
        width.max(current::width_for(amps, copper, true).min(*SUPPLY_WIDTH.end()))
    };
    let supplies = carrying(run).into_iter().map(|net| (net, for_loads(net)));
    let mut widths: BTreeMap<Nm, Vec<NetId>> = BTreeMap::new();
    if width > 0 {
        supplies
            .chain(grounds)
            .for_each(|(net, width)| widths.entry(width).or_default().push(net));
    }
    let wider = widths.iter().fold(None, |done: Option<Board>, (&width, nets)| {
        widened(done.as_ref().unwrap_or(board), nets, width).or(done)
    });
    match wider {
        Some(board) => Arc::new(World::new(Arc::new(run.world.rules().after(&board)))),
        None => run.world.clone(),
    }
}

/// The nets of the default class in one of their own, which leaves all but the width to that.
fn widened(board: &Board, nets: &[NetId], width: Nm) -> Option<Board> {
    let limit = board.limits.track_width.unwrap_or(0);
    let usual = board.classes.first()?.track_width.unwrap_or(USUAL_WIDTH).max(limit);
    let least = Some(usual).filter(|&own| own < width)?;
    let mut board = board.clone();
    let wide = NetClass {
        name: format!("Wide supplies {} mm", mm(width)).into(),
        track_width: Some(width),
        ..NetClass::default()
    };
    let class = board.classes.len() as u32;
    Arc::make_mut(&mut board.classes).push(wide);
    for net in nets {
        let Some(net) = Arc::make_mut(&mut board.nets).get_mut(net.0 as usize) else {
            continue;
        };
        if net.class != 0 {
            continue;
        }
        net.class = class;
        let routing = Arc::make_mut(&mut board.net_routing)
            .entry(net.name.clone())
            .or_default();
        routing.neck.get_or_insert(NeckDown {
            width: least,
            longest: Nm::MAX,
        });
    }
    Some(board)
}

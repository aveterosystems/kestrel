//! Pairs that nobody has given a width and a gap, though their names say what they carry, such as USB_D_P and USB_D_N.
//! They get a net class with the impedance of their link, so that they are laid side by side. The class is there to see
//! and to change afterwards.

use std::sync::Arc;

use ecad_edit::Command;
use ecad_model::{Board, Net, NetClass, NetId, Nm};
use ecad_route::World;
use ecad_rules::usual_class;
use ecad_sim::signals::{Kind, Signal, Speeds};

use super::RouteOptions;
use super::in_series::{Coupled, coupled};
use crate::{
    Run,
    kinds::net_class::{self, ClassChange},
    names::net_name,
    widths::sized,
    words::listed,
};

/// Wider halves than this don't fit between the pins of chips and connectors. That is what boards ask for whose ground
/// is far away, and there the pair is as wide as its class says and close together all the same.
const WIDEST: Nm = 400_000;

/// The pairs that are to be routed and have no class yet, with the impedance of each. The positive net is the first.
pub(super) fn to_route(options: &RouteOptions, run: &Run) -> Vec<([NetId; 2], f64)> {
    match options.pairs {
        true => found(run.world, &options.many.nets),
        false => Vec::new(),
    }
}

/// The board with the pairs that couldn't be laid as such in the default class again. Half of one takes the place of a
/// wide track for nothing.
pub(super) fn without_class(world: &Arc<World>, pairs: &[[NetId; 2]]) -> Arc<World> {
    if pairs.is_empty() {
        return world.clone();
    }
    let mut board = world.board().clone();
    let is_one = |n: usize| pairs.iter().flatten().any(|net| net.0 as usize == n);
    let nets = board.nets.iter().enumerate().map(|(n, net)| match is_one(n) {
        true => Net {
            class: 0,
            ..net.clone()
        },
        false => net.clone(),
    });
    board.nets = Arc::new(nets.collect());
    Arc::new(World::new(Arc::new(world.rules().after(&board))))
}

/// The classes for some pairs, what is said of them, and the board with them.
pub(super) fn classed(pairs: &[([NetId; 2], f64)], run: &Run) -> (Vec<Command>, Option<String>, Arc<World>) {
    let (mut commands, mut names, mut world) = (Vec::new(), Vec::new(), run.world.clone());
    for &(nets, ohms) in pairs {
        let board = world.board();
        let change = ClassChange {
            nets: nets.map(|net| board.nets[net.0 as usize].name.clone()).to_vec(),
            ..class_for(board, ohms)
        };
        let Ok(done) = net_class::run(&change, &Run { world: &world, ..*run }) else {
            continue;
        };
        let after = done
            .commands
            .iter()
            .try_fold(board.clone(), |board, command| Some(command.on(&board).ok()?.board));
        let Some(after) = after else { continue };
        let [one, other] = nets.map(|net| net_name(board, net));
        names.push(format!("{one} and {other} in {}", change.class));
        world = Arc::new(World::new(Arc::new(world.rules().after(&after))));
        commands.extend(done.commands);
    }
    let said = (!names.is_empty()).then(|| format!("New net classes for pairs: {}.", listed(names, 4)));
    (commands, said, world)
}

/// All pairs of a board that are laid side by side: those whose class says so, and those known by their names.
pub(in crate::kinds) fn all_pairs(world: &World) -> Vec<[NetId; 2]> {
    let rules = world.rules();
    let nets = (0..world.board().nets.len() as u32).map(NetId);
    let classed = nets.filter_map(|net| {
        let pair = rules.pair(net).filter(|pair| pair.is_positive)?;
        rules.is_side_by_side(net).then_some([net, pair.other])
    });
    let named = found(world, &[]).into_iter().map(|(nets, _)| nets);
    classed.chain(named).collect()
}

/// The positive net first, and the impedance between the two.
fn found(world: &World, among: &[NetId]) -> Vec<([NetId; 2], f64)> {
    let (rules, board) = (world.rules(), world.board());
    let halves = |c: Coupled| [vec![c.before[0], c.after[0]], vec![c.before[1], c.after[1]]];
    let joined: Vec<Vec<NetId>> = coupled(world).into_iter().flat_map(halves).collect();
    let speeds = Speeds::new(board, &joined);
    let is_free = |net: &NetId| {
        let is_wanted = among.is_empty() || among.contains(net);
        is_wanted && board.nets[net.0 as usize].class == 0 && !rules.is_side_by_side(*net)
    };
    let all = (0..board.nets.len() as u32).map(NetId);
    let pairs = all.filter_map(|net| {
        let other = rules.pair(net).filter(|pair| pair.is_positive)?.other;
        let nets = [net, other];
        let speed = speeds.of(
            Signal {
                net,
                partner: Some(other),
            },
            &Default::default(),
        );
        match speed.kind {
            Kind::Link(link) if speed.told.is_some() && nets.iter().all(is_free) => Some((nets, link.pair_ohms()?)),
            _ => None,
        }
    });
    pairs.collect()
}

/// A class with the width and gap for an impedance where the board allows that, or else with those of the default one.
fn class_for(board: &Board, ohms: f64) -> ClassChange {
    let usual = board.net_settings.class("Default").map(|class| class.values.clone());
    let usual = usual.unwrap_or_default();
    let fits = board.copper().next().is_some_and(|top| {
        sized(board, top, ohms, true, usual.clearance).is_ok_and(|found| found.line.width <= WIDEST)
    });
    let or_else = NetClass {
        pair_width: usual.pair_width.or(usual_class().pair_width),
        pair_gap: usual.pair_gap.or(usual_class().pair_gap),
        ..NetClass::default()
    };
    ClassChange {
        class: if fits {
            format!("Pairs {ohms} Ω").into()
        } else {
            "Fast pairs".into()
        },
        nets: Vec::new(),
        values: if fits { NetClass::default() } else { or_else },
        track_ohms: None,
        pair_ohms: fits.then_some(ohms),
    }
}

//! Joining the parts of a net: by a wire where that is short, and by its name everywhere else.

use super::canvas::{Canvas, steps};
use super::costs::{BEND, BRANCH, REACH, UPRIGHT};
use super::flood::{Arrival, Flood};
use super::scene::{FlagShape, Scene};
use super::sketch::{Part, Raised, Route, Sketch};
use crate::squares::{Area, Cell, Way};

/// What a flag costs that lies on something else, as there was no room.
pub(super) const FORCED: i32 = 8 * REACH;

/// How a part of a net goes on.
enum Next {
    Wire(Route),
    Flag(Route, Raised),
}

/// The furthest a wire goes before names are easier to read.
pub(super) fn furthest(scene: &Scene, net: usize) -> i32 {
    let flag = scene.nets[net].flag_cost;
    if scene.is_supply(net) { flag + BEND } else { 2 * flag }
}

/// Joins what is on the paper of a net.
pub(super) fn join(sketch: &mut Sketch, scene: &Scene, flood: &mut Flood, net: usize) {
    if scene.is_supply(net) {
        while let Some(part) = sketch.parts(scene, net).into_iter().rev().find(|part| !part.is_named) {
            match next(sketch, scene, flood, net, &part, None) {
                Some(next) => take(sketch, scene, next),
                None => raise_anyway(sketch, scene, net, &part),
            }
        }
        return;
    }
    let mut apart: Vec<Cell> = Vec::new();
    let is_broken = loop {
        let parts = sketch.parts(scene, net);
        // What has its name on the sheet already doesn't need any more wires.
        let is_done = |part: &Part| part.is_standing && part.is_named;
        let is_apart = |part: &&Part| is_done(part) || apart.iter().any(|cell| part.cells.contains(cell));
        if parts.len() < 2 || parts.iter().all(|part| part.is_named) {
            break parts.len() > 1;
        }
        let Some(part) = parts.iter().rev().find(|part| !is_apart(part)) else {
            break true;
        };
        let others = parts.iter().filter(|other| other.cells[0] != part.cells[0]);
        let goal = Area::around(others.flat_map(|part| part.cells.iter().copied()));
        match next(sketch, scene, flood, net, part, Some(goal)) {
            Some(next) => take(sketch, scene, next),
            None => apart.push(part.cells[0]),
        }
    };
    if is_broken || scene.nets[net].is_named && sketch.is_complete(scene, net) {
        // A name beside a wire that joins everything costs nothing, but one that stands for a wire does.
        let cost = if is_broken { scene.nets[net].flag_cost } else { 0 };
        name_all(sketch, scene, flood, net, cost);
    }
}

fn take(sketch: &mut Sketch, scene: &Scene, next: Next) {
    match next {
        Next::Wire(route) => sketch.draw(route),
        Next::Flag(route, flag) => {
            if route.path.len() > 1 {
                sketch.draw(route);
            }
            sketch.raise(scene, flag);
        }
    }
}

/// Puts the name of a net on each of its parts: on a wire that is there, or on one of its own.
fn name_all(sketch: &mut Sketch, scene: &Scene, flood: &mut Flood, net: usize, cost: i32) {
    while let Some(part) = sketch.parts(scene, net).into_iter().find(|part| !part.is_named) {
        let next = on_a_wire(sketch, scene, net, &part, cost)
            .or_else(|| next(sketch, scene, flood, net, &part, None).filter(|next| matches!(next, Next::Flag(..))));
        match next {
            Some(next) => take(sketch, scene, next),
            None => raise_anyway(sketch, scene, net, &part),
        }
    }
}

/// The last resort: a flag where the part begins, on top of what is there.
fn raise_anyway(sketch: &mut Sketch, scene: &Scene, net: usize, part: &Part) {
    let at = part.cells[0];
    let out = sketch.canvas.pin(at).map_or(Way::Up, |pin| pin.1);
    let flags = &scene.nets[net].flags;
    let flag = Raised {
        net,
        at,
        shape: flags.iter().position(|shape| shape.way == out).unwrap_or(0),
        cost: FORCED,
    };
    sketch.raise(scene, flag);
}

/// The best way for a part to go on: to the other parts of its net, if they are given, or else to a flag or to
/// whatever is there of its net.
fn next(
    sketch: &Sketch,
    scene: &Scene,
    flood: &mut Flood,
    net: usize,
    part: &Part,
    goal: Option<Area>,
) -> Option<Next> {
    let may_flag = goal.is_none();
    let canvas = &sketch.canvas;
    let most = furthest(scene, net) + part.hangs;
    let flags = Flags {
        canvas,
        shapes: &scene.nets[net].flags,
        cost: scene.nets[net].flag_cost + part.hangs,
        supply_label: scene.naming.supply_label,
    };
    let mut best: Option<Found> = None;
    if may_flag {
        for &cell in &part.cells {
            for way in Way::ALL.into_iter().filter(|&way| canvas.may_leave(cell, way)) {
                let cost = if canvas.pin(cell).is_some() { 0 } else { BRANCH };
                let start = Arrival {
                    cell,
                    way,
                    cost,
                    is_end: false,
                };
                flags.keep_better(&start, None, &mut best);
            }
        }
    }
    let limit = if may_flag { REACH } else { most };
    flood.run(canvas, net, &part.cells, limit, goal, |flood, arrival| {
        if best.is_some_and(|best| arrival.cost >= best.cost) {
            return false;
        }
        if arrival.is_end {
            if arrival.cost <= most {
                best = Some(Found {
                    cost: arrival.cost,
                    arrival,
                    flag: None,
                });
            }
        } else if may_flag {
            flags.keep_better(&arrival, Some(flood), &mut best);
        }
        true
    });
    let Found { cost, arrival, flag } = best?;
    let is_start = part.cells.contains(&arrival.cell);
    let path = if is_start {
        vec![arrival.cell]
    } else {
        flood.path(&arrival)
    };
    let Some((at, shape)) = flag else {
        return Some(Next::Wire(Route { net, path, cost }));
    };
    let flag = Raised {
        net,
        at,
        shape,
        cost: cost - arrival.cost,
    };
    let path = straight_on(path, at, arrival.way);
    Some(Next::Flag(
        Route {
            net,
            path,
            cost: arrival.cost,
        },
        flag,
    ))
}

/// Lets a path end somewhere further along its last step.
fn straight_on(mut path: Vec<Cell>, to: Cell, way: Way) -> Vec<Cell> {
    if path.last() != Some(&to) {
        if path.len() > 1 && super::canvas::way_to(path[path.len() - 2], path[path.len() - 1]) == way {
            path.pop();
        }
        path.push(to);
    }
    path
}

/// The best way to go on that is known so far.
#[derive(Clone, Copy)]
struct Found {
    cost: i32,
    /// Where the wire comes to, or where it goes on straight to the flag.
    arrival: Arrival,
    /// The place of a flag, and which of the net it is.
    flag: Option<(Cell, usize)>,
}

/// The flags of a net, for finding places where one fits.
struct Flags<'a> {
    canvas: &'a Canvas,
    shapes: &'a [FlagShape],
    cost: i32,
    /// What a label that stands for the symbol of a supply costs more.
    supply_label: i32,
}

impl Flags<'_> {
    /// The wire comes through a flood, or begins here without one.
    fn keep_better(&self, from: &Arrival, flood: Option<&Flood>, best: &mut Option<Found>) {
        let is_start = flood.is_none();
        if !is_start && self.canvas.count(from.cell) > 0 {
            return;
        }
        for (n, shape) in self.shapes.iter().enumerate() {
            let Some(cost) = self.cost(from, is_start, shape) else {
                continue;
            };
            if best.is_some_and(|best| cost >= best.cost) {
                continue;
            }
            if let Some(at) = self
                .fit(from, shape)
                .filter(|&at| !runs_through(from, flood, at, shape))
            {
                *best = Some(Found {
                    cost,
                    arrival: *from,
                    flag: Some((at, n)),
                });
            }
        }
    }

    /// What it costs in all to end a wire that has come this far in a flag of this shape, if it points a fitting way.
    fn cost(&self, from: &Arrival, is_start: bool, shape: &FlagShape) -> Option<i32> {
        let is_back = shape.way == from.way.back();
        let turn = match shape.run {
            // The text runs back along the wire from its end.
            1.. => is_back.then_some(if shape.way.is_level() { 0 } else { UPRIGHT })?,
            _ if shape.way == from.way => 0,
            _ if is_back || is_start || shape.is_label => return None,
            _ => BEND,
        };
        Some(from.cost + self.cost + turn + if shape.is_label { self.supply_label } else { 0 })
    }

    /// Where a flag of this shape stands at the end of a wire that has come this far, if it has room there.
    fn fit(&self, from: &Arrival, shape: &FlagShape) -> Option<Cell> {
        let at = from.cell.step(from.way, shape.run);
        let is_clear = (1..=shape.run).all(|n| self.is_free(from.cell.step(from.way, n)));
        let is_free = |area: &Area| area.moved(at).cells().all(|cell| self.is_free(cell));
        (is_clear && shape.rooms.iter().all(is_free)).then_some(at)
    }

    fn is_free(&self, cell: Cell) -> bool {
        self.canvas.is_inside(cell) && self.canvas.is_free(cell)
    }
}

/// Whether the wire of a flag would run through the flag itself.
fn runs_through(from: &Arrival, flood: Option<&Flood>, at: Cell, shape: &FlagShape) -> bool {
    let path = flood.map_or_else(|| vec![from.cell], |flood| flood.path(from));
    let path = straight_on(path, at, from.way);
    let mut on_wire = steps(&path).map(|(cell, _)| cell);
    on_wire.any(|cell| {
        shape
            .rooms
            .iter()
            .any(|room| room.moved(at).holds(&Area { min: cell, max: cell }))
    })
}

/// A place for a label on a level wire of a part, at its left end.
fn on_a_wire(sketch: &Sketch, scene: &Scene, net: usize, part: &Part, cost: i32) -> Option<Next> {
    let canvas = &sketch.canvas;
    let (n, shape) = scene.nets[net]
        .flags
        .iter()
        .enumerate()
        .find(|(_, s)| s.way == Way::Right && s.run > 0)?;
    let fits = |at: &Cell| {
        let mut run = (0..shape.run - 1).map(|n| at.step(Way::Right, n));
        let mut rooms = shape.rooms.iter().flat_map(|area| area.moved(*at).cells());
        run.all(|cell| canvas.wire(cell, Way::Right) == Some(net))
            && rooms.all(|cell| canvas.is_inside(cell) && canvas.is_free(cell))
    };
    let at = part.cells.iter().filter(|at| fits(at)).min_by_key(|at| (at.x, at.y))?;
    let route = Route {
        net,
        path: vec![*at],
        cost: 0,
    };
    let flag = Raised {
        net,
        at: *at,
        shape: n,
        cost,
    };
    Some(Next::Flag(route, flag))
}

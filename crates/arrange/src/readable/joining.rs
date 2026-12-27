//! Joining the parts of a net: by a wire where that is short, and by its name everywhere else.

use super::canvas::Canvas;
use super::costs::{BEND, BRANCH, REACH, SUPPLY_LABEL, UPRIGHT};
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
        let is_apart = |part: &&Part| apart.iter().any(|cell| part.cells.contains(cell));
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
    let most = furthest(scene, net);
    let flags = Flags {
        canvas,
        shapes: &scene.nets[net].flags,
        cost: scene.nets[net].flag_cost,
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
                flags.keep_better(&start, true, &mut best);
            }
        }
    }
    let limit = if may_flag { REACH } else { most };
    flood.run(canvas, net, &part.cells, limit, goal, |arrival| {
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
            flags.keep_better(&arrival, false, &mut best);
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
}

impl Flags<'_> {
    fn keep_better(&self, from: &Arrival, is_start: bool, best: &mut Option<Found>) {
        if !is_start && self.canvas.count(from.cell) > 0 {
            return;
        }
        for (n, shape) in self.shapes.iter().enumerate() {
            let Some((at, cost)) = self.fit(from, is_start, shape) else {
                continue;
            };
            if best.is_none_or(|best| cost < best.cost) {
                *best = Some(Found {
                    cost,
                    arrival: *from,
                    flag: Some((at, n)),
                });
            }
        }
    }

    /// Where a flag of this shape stands at the end of a wire that has come this far, and what it costs in all.
    fn fit(&self, from: &Arrival, is_start: bool, shape: &FlagShape) -> Option<(Cell, i32)> {
        let (at, mut cost) = (from.cell.step(from.way, shape.run), from.cost);
        if shape.run > 0 {
            // The text runs back along the wire from its end.
            let is_clear =
                shape.way == from.way.back() && (1..=shape.run).all(|n| self.is_free(from.cell.step(from.way, n)));
            if !is_clear {
                return None;
            }
        } else if shape.way == from.way.back() || (is_start || shape.is_label) && shape.way != from.way {
            return None;
        } else if shape.way != from.way {
            cost += BEND;
        }
        let is_free = |area: &Area| area.moved(at).cells().all(|cell| self.is_free(cell));
        if !shape.rooms.iter().all(is_free) {
            return None;
        }
        cost += self.cost + if shape.is_label { SUPPLY_LABEL } else { 0 };
        cost += if shape.run > 0 && !shape.way.is_level() {
            UPRIGHT
        } else {
            0
        };
        Some((at, cost))
    }

    fn is_free(&self, cell: Cell) -> bool {
        self.canvas.is_inside(cell) && self.canvas.is_free(cell)
    }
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

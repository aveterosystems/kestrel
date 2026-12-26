//! Ways to a goal through no via, one or two.

use std::sync::atomic::Ordering;

use ecad_model::{CopperUse, LayerId, LayerKind, Point};

use crate::room::{Room, nearest};
use crate::route::spot::Spot;
use crate::route::{Next, Route};
use crate::shape::Path;
use crate::tool::{Pen, Tool};

/// How much one search may look at, and how many there may be in all.
const WORK: u64 = 60_000;
const MOST_SEARCHES: usize = 40;

/// What may still be spent.
struct Effort {
    searches: usize,
    /// How much longer than the shortest way a track may be.
    detour: f64,
}

/// Further round than this two vias are better, but still better than nothing.
const DETOUR: f64 = 3.0;

/// Between places nearer to each other than this a detour does not matter.
const SHORT: f64 = 2_000_000.0;

impl Route {
    /// Goes to the first goal that there is a way to. Plain ways to all of them are tried before vias.
    pub(super) fn go_to_any(&mut self, goals: &[Spot]) -> bool {
        let mut effort = Effort {
            searches: MOST_SEARCHES,
            detour: DETOUR,
        };
        let layer = self.pen.layer;
        let others = self.other_layers();
        let mut any = |detour: f64, way: &mut dyn FnMut(&mut Self, &Spot, &mut Effort) -> bool| {
            effort.detour = detour;
            goals
                .iter()
                .any(|goal| self.or_go_back(|route| way(route, goal, &mut effort)))
        };
        let mut straight = |route: &mut Self, goal: &Spot, effort: &mut Effort| {
            goal.layers.contains(layer) && route.straight_to(goal, effort)
        };
        any(DETOUR, &mut straight)
            || others.iter().any(|&other| {
                any(DETOUR, &mut |route, goal, effort| {
                    let needs_no_via = route.layers_of_start().contains(other) && goal.layers.contains(other);
                    needs_no_via && route.by_layer(other, goal, effort)
                })
            })
            || any(DETOUR, &mut |route, goal, effort| {
                !goal.layers.contains(layer) && route.through_via_at(goal, effort)
            })
            || others
                .iter()
                .any(|&other| any(DETOUR, &mut |route, goal, effort| route.by_layer(other, goal, effort)))
            || any(f64::INFINITY, &mut straight)
    }

    /// Layers that tracks are laid on, those of the outside first.
    fn other_layers(&self) -> Vec<LayerId> {
        let board = self.world.board();
        let allowed = self.world.rules().layers_for(self.pen.net);
        let is_for_tracks = |layer: &LayerId| {
            let kind = board.layers.get(layer.0 as usize).map(|l| l.kind);
            *layer != self.pen.layer
                && allowed.contains(*layer)
                && !matches!(kind, Some(LayerKind::Copper(CopperUse::Power)))
        };
        let mut layers: Vec<LayerId> = board.copper().filter(is_for_tracks).collect();
        let outer = [board.copper().next(), board.copper().last()];
        layers.sort_by_key(|&layer| !outer.contains(&Some(layer)));
        layers
    }

    /// Tries something, and takes back what it has laid if it comes to nothing.
    fn or_go_back(&mut self, work: impl FnOnce(&mut Self) -> bool) -> bool {
        let (pen, stages) = (self.pen, self.stages.len());
        if work(self) {
            return true;
        }
        self.stages.truncate(stages);
        (self.next, self.via_room) = (None, None);
        if self.pen != pen {
            self.take_up(pen);
        }
        self.start_trail();
        false
    }

    /// Lays a track to a place and clicks there.
    fn lay_to(&mut self, at: Point, on: Option<Spot>, effort: &mut Effort) -> bool {
        let is_stopped = self.stop.as_ref().is_some_and(|stop| stop.load(Ordering::Relaxed));
        if effort.searches == 0 || is_stopped {
            return false;
        }
        effort.searches -= 1;
        self.arrived = Path::default();
        self.head = self.head_onto(at, on, WORK);
        let shortest = self.options.corners.distance(self.start_of_head(), at);
        let is_near = self.head.path.length() <= effort.detour * shortest.max(SHORT);
        let is_there = self.head.arrives && is_near && (on.is_some() || self.head.has_via);
        if is_there {
            self.fix();
        }
        is_there
    }

    fn straight_to(&mut self, goal: &Spot, effort: &mut Effort) -> bool {
        self.lay_to(goal.at, Some(*goal), effort)
    }

    /// Goes to a via near the goal, from which a plain way leads there on another layer.
    fn through_via_at(&mut self, goal: &Spot, effort: &mut Effort) -> bool {
        let Some(layer) = goal.layers.iter().next() else {
            return false;
        };
        let places = self.places_for_via(goal.at, self.start_of_head(), layer, layer);
        places.into_iter().any(|at| {
            self.or_go_back(|route| {
                route.change_to(layer) && route.lay_to(at, None, effort) && route.straight_to(goal, effort)
            })
        })
    }

    /// Leaves for another layer beside the start, and goes to the goal there.
    fn by_layer(&mut self, layer: LayerId, goal: &Spot, effort: &mut Effort) -> bool {
        let start = self.start_of_head();
        let here = self.pen.layer;
        let is_there = self.layers_of_start().contains(layer);
        if is_there {
            self.go_on_layer(layer);
        }
        let mut leave = || {
            // The nearest place will do, as another a little further on leads to the same.
            let at = *self.places_for_via(start, goal.at, layer, here).first()?;
            Some(self.change_to(layer) && self.lay_to(at, None, effort))
        };
        (is_there || leave().unwrap_or(false))
            && match goal.layers.contains(layer) {
                true => self.straight_to(goal, effort),
                false => self.through_via_at(goal, effort),
            }
    }

    /// Puts a via to that layer at the end of the head.
    fn change_to(&mut self, layer: LayerId) -> bool {
        let through = self.world.board().through_span();
        self.next = through.map(|span| Next { layer, span });
        self.fit_via_to(self.start_of_head());
        self.via_room.is_some()
    }

    /// Places near `end` where a via to `layer` fits, with a plain way between the two on the layer `beside`.
    /// Those on the side of `other` come first.
    fn places_for_via(&mut self, end: Point, other: Point, layer: LayerId, beside: LayerId) -> Vec<Point> {
        if !self.change_to(layer) {
            return Vec::new();
        }
        self.fit_via_to(end);
        self.next = None;
        let (Some(drill), Some(mut via_room)) = (self.drill(), self.via_room.take()) else {
            return Vec::new();
        };
        let there = Pen {
            layer: beside,
            ..self.pen
        };
        let mut track_room = Room::new(self.world.clone(), Tool::Track(there), self.options.corners);
        let mut places = Vec::new();
        for at in around(end, other, drill.size) {
            let Some(at) = nearest(&mut [&mut via_room, &mut track_room], at) else {
                continue;
            };
            let mut ways = self.options.corners.ways(at, end).into_iter().flatten();
            let is_joined = ways.any(|way| way.legs().all(|(a, b)| track_room.is_clear(a, b)));
            if at != end && is_joined && !places.contains(&at) {
                places.push(at);
            }
        }
        places
    }
}

/// Places in two rings round `end`, those towards `other` first.
fn around(end: Point, other: Point, size: i64) -> Vec<Point> {
    let ring = |far: i64| {
        let near = far * 7 / 10;
        let eight = [
            (far, 0),
            (near, near),
            (0, far),
            (-near, near),
            (-far, 0),
            (-near, -near),
            (0, -far),
            (near, -near),
        ];
        eight.map(|(x, y)| end + Point::new(x, y))
    };
    let mut places: Vec<Point> = [size * 3 / 2, size * 3].into_iter().flat_map(ring).collect();
    places.sort_by(|a, b| {
        let whole = |p: &Point| p.distance(other) + 2.0 * p.distance(end);
        whole(a).total_cmp(&whole(b))
    });
    places
}

//! What the rules ask for between the track or via and one thing.

use ecad_model::{LayerSet, NetId, Nm, PadKind, Point, Track, Via, ViaKind};
use ecad_rules::{Answer, Constraint, Item, Reason};

use super::Room;
use crate::clash::ClashKind;
use crate::tool::{Tool, half_up};
use crate::world::{Kind, World};

/// Far from everything on the board, so that only what the rules ask of the things themselves counts.
pub(crate) const NOWHERE: Point = Point {
    x: -1_000_000_000,
    y: -1_000_000_000,
};

/// How far the middle of the track or via has to stay from the copper and from the hole of a thing. Zero
/// when that part of it is not in the way.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Need {
    pub copper: f64,
    pub hole: f64,
}

/// One thing that is asked for.
#[derive(Clone, Copy, Debug)]
pub(super) struct Demand {
    pub kind: ClashKind,
    /// Whether it is about the hole of the thing, and not its copper.
    pub of_hole: bool,
    /// How far what must be kept away reaches from the middle of the track or via.
    pub own: Nm,
    pub wanted: Nm,
    pub reason: Reason,
}

impl Demand {
    /// Touching is never allowed, even where no distance is asked for.
    fn of_middle(&self) -> f64 {
        (self.own + self.wanted.max(1)) as f64
    }
}

/// At most the distances of the ring and of the hole of a via to the copper and to the hole of a thing.
pub(super) type Demands = [Option<Demand>; 4];

/// The track or via as it would be there, to ask the rules about.
enum Laid {
    Track(Track),
    Via(Via),
}

impl Laid {
    fn item(&self) -> Item<'_> {
        match self {
            Self::Track(track) => Item::Track(track),
            Self::Via(via) => Item::Via(via),
        }
    }
}

/// Rings nearer than this count as touching where outlines are made of short straight pieces.
pub(crate) const BESIDE: Nm = 10_000;

impl Room {
    /// How far the middle of the track or via has to stay from the copper and from the hole of a thing, away from
    /// places that the project's own rules look into. Zero when that part of it is not in the way.
    pub fn keeps_from(&mut self, thing: u32) -> (f64, f64) {
        let need = self.need(thing, NOWHERE, NOWHERE, false);
        (need.copper, need.hole)
    }

    /// What to keep from a thing when on the leg from `a` to `b`. It is the same everywhere but in places that
    /// the project's own rules look into.
    pub(super) fn need(&mut self, thing: u32, a: Point, b: Point, is_watched: bool) -> Need {
        if let Some(known) = self.needs[thing as usize].filter(|_| !is_watched) {
            return known;
        }
        // Asking the rules on each layer takes longer than to look at a thing.
        let layers = self.world.thing(thing).layers.0 & self.layers.0;
        self.looked_at += 1 + u64::from(layers.count_ones());
        let mut need = Need::default();
        for demand in self.demands(thing, a, b).iter().flatten() {
            let of = if demand.of_hole {
                &mut need.hole
            } else {
                &mut need.copper
            };
            *of = of.max(demand.of_middle());
        }
        need.copper = need.copper.max(self.beside_ring(thing));
        if !is_watched {
            self.needs[thing as usize] = Some(need);
        }
        need
    }

    /// How far a via stays from another of its own net. No rule asks for it, but rings that just overlap would be
    /// joined by a thin neck.
    fn beside_ring(&self, thing: u32) -> f64 {
        match (&self.tool, self.world.item(thing)) {
            (Tool::Via(drill), Some(other @ Item::Via(via))) if via.net == drill.net => {
                let new = drill.via(via.at);
                let are_drilled = are_both_drilled(Item::Via(&new), other);
                if are_drilled {
                    (self.tool.half() + BESIDE) as f64
                } else {
                    0.0
                }
            }
            _ => 0.0,
        }
    }

    pub(super) fn demands(&self, thing: u32, a: Point, b: Point) -> Demands {
        let laid = match &self.tool {
            Tool::Track(pen) => Laid::Track(pen.leg(a, b)),
            Tool::Via(drill) => Laid::Via(drill.via(a)),
        };
        let Some(item) = self.world.item(thing) else {
            return Demands::default();
        };
        match self.world.thing(thing).kind {
            Kind::Edge => [Some(self.of_edge(laid.item(), item)), None, None, None],
            Kind::Area => [self.of_area(item), None, None, None],
            Kind::Copper => self.of_copper(laid.item(), item, thing),
        }
    }

    fn of_edge(&self, laid: Item, edge: Item) -> Demand {
        let asked = self
            .world
            .rules()
            .ask(Constraint::EdgeClearance, edge, Some(laid), None);
        self.demand(ClashKind::Edge, false, self.tool.half(), &asked)
    }

    fn of_area(&self, area: Item) -> Option<Demand> {
        let Item::Zone(zone, _) = area else { return None };
        let keepout = zone.keepout?;
        let forbids = match self.tool {
            Tool::Track(_) => keepout.tracks,
            Tool::Via(_) => keepout.vias,
        };
        let demand = self.demand(ClashKind::Forbidden, false, self.tool.half(), &Answer::default());
        forbids.then_some(demand)
    }

    fn of_copper(&self, laid: Item, item: Item, thing: u32) -> Demands {
        let (world, half) = (&*self.world, self.tool.half());
        let thing = world.thing(thing);
        let has_hole = matches!(item, Item::Via(_)) || matches!(item, Item::Pad(_, p) if p.drill.is_some());
        let mut demands = Demands::default();
        if let Tool::Via(drill) = self.tool
            && has_hole
            && are_both_drilled(laid, item)
        {
            let asked = world.rules().ask(Constraint::HoleToHole, laid, Some(item), None);
            demands[3] = Some(self.demand(ClashKind::Holes, true, half_up(drill.hole), &asked));
        }
        // Pads without a net are joined to nothing, and an unplated hole is always in the way.
        let is_bare = matches!(item, Item::Pad(_, p) if p.kind == PadKind::Unplated);
        let is_own = thing.net == self.tool.net() || self.mates.contains(&thing.net);
        if is_own && !(is_bare && thing.net == NetId::NONE) {
            let is_cut = thing.is_cut || matches!(self.tool, Tool::Via(drill) if drill.is_cut);
            demands[0] = is_cut.then(|| self.demand(ClashKind::Hole, false, half, &Answer::default()));
            demands[1] = self.of_pad_refusing(laid, item);
            return demands;
        }
        let common = LayerSet(thing.layers.0 & self.layers.0);
        let rings = LayerSet(thing.rings.0 & common.0);
        // The plated wall of a hole is copper too on the layers where it has no ring.
        let walls = LayerSet(if is_bare { 0 } else { common.0 & !rings.0 });
        if let Some(asked) = self.ask(Constraint::Clearance, laid, item, rings) {
            demands[0] = Some(self.demand(ClashKind::Copper, false, half, &asked));
        }
        if let Tool::Via(drill) = self.tool
            && let Some(asked) = self.ask(Constraint::HoleClearance, laid, item, rings)
        {
            demands[1] = Some(self.demand(ClashKind::Hole, false, half_up(drill.hole), &asked));
        }
        if has_hole {
            let hole = self.ask(Constraint::HoleClearance, item, laid, common);
            let wall = self.ask(Constraint::Clearance, laid, item, walls);
            let both = [(ClashKind::Copper, wall), (ClashKind::Hole, hole)].into_iter();
            let both = both.filter_map(|(kind, asked)| Some(self.demand(kind, true, half, &asked?)));
            demands[2] = both.max_by_key(|demand| demand.wanted);
        }
        demands
    }

    /// Keeps the hole of a via out of a pad of its own net where the board does not allow it there.
    fn of_pad_refusing(&self, laid: Item, item: Item) -> Option<Demand> {
        let (Tool::Via(drill), Item::Via(via)) = (self.tool, laid) else {
            return None;
        };
        let asked = Answer {
            reason: Reason::Board,
            ..Answer::default()
        };
        let refused = self.world.rules().refuses_in(via, item);
        refused.then(|| self.demand(ClashKind::InPad, false, half_up(drill.hole), &asked))
    }

    /// The most that is asked for on any of the layers. What holds between any two things counts too.
    pub(super) fn ask(&self, constraint: Constraint, a: Item, b: Item, layers: LayerSet) -> Option<Answer> {
        let rules = self.world.rules();
        let physical = match constraint {
            Constraint::HoleClearance => Constraint::PhysicalHoleClearance,
            _ => Constraint::PhysicalClearance,
        };
        let physical = Some(physical).filter(|&physical| rules.has_custom(physical));
        let answers = layers.iter().flat_map(|layer| {
            let both = [Some(constraint), physical].into_iter().flatten();
            both.map(move |constraint| rules.ask(constraint, a, Some(b), Some(layer)))
        });
        answers.max_by_key(Answer::least)
    }

    fn demand(&self, kind: ClashKind, of_hole: bool, own: Nm, asked: &Answer) -> Demand {
        Demand {
            kind,
            of_hole,
            own,
            wanted: asked.least().max(0),
            reason: asked.reason,
        }
    }

    /// The rule area or rule that forbids it on this leg.
    pub(super) fn ban(&self, a: Point, b: Point) -> Option<Reason> {
        let rules = self.world.rules();
        let answer = match &self.tool {
            Tool::Track(pen) => rules.forbidden(Item::Track(&pen.leg(a, b))),
            Tool::Via(drill) => {
                let via = drill.via(a);
                rules
                    .forbidden(Item::Via(&via))
                    .or_else(|| rules.forbidden(Item::ViaHole(&via)))
            }
        };
        Some(answer?.reason)
    }
}

/// Lasers make the holes of microvias, slots are milled, and vias that share no layer are drilled in different
/// boards before those are pressed together.
///
/// Ported from KiCad's `pcbnew/drc/drc_test_provider_hole_to_hole.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
fn are_both_drilled(laid: Item, other: Item) -> bool {
    let Item::Via(via) = laid else { return false };
    match other {
        Item::Via(v) => {
            let both_burned = v.kind == ViaKind::Micro && via.kind == ViaKind::Micro;
            !both_burned && via.span.0 <= v.span.1 && v.span.0 <= via.span.1
        }
        Item::Pad(_, p) => p.drill.is_some_and(|(w, h)| w == h),
        _ => false,
    }
}

/// What the board has the rules ask of the width of a track on this leg.
pub(super) fn width_asked(world: &World, laid: &Track) -> Answer {
    let layer = Some(laid.layer);
    world
        .rules()
        .ask(Constraint::TrackWidth, Item::Track(laid), None, layer)
}

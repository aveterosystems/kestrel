//! One piece of copper that is laid or moved, and how far two such pieces of different nets keep apart.

use ecad_model::{LayerId, LayerSet, NetId, Nm, Point, Via, ViaKind};
use ecad_rules::shape::{Core, Part};
use ecad_rules::{Constraint, Item, Rules};

use crate::shape::Round;
use crate::tool::{Drill, Pen, Tool, half_up};
use crate::world::World;

/// A straight leg of a track, or a via.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Piece {
    Leg(Pen, Point, Point),
    Via(Drill, Point),
}

/// What decides how far a piece keeps from others, so that the answer of the rules can be kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    Track(NetId, Nm, LayerId),
    Via(NetId, Nm, Nm, LayerSet, bool),
}

impl Piece {
    /// A via that is the same on all of its layers.
    pub fn via(via: &Via) -> Self {
        Self::Via(drill_of(via), via.at)
    }

    pub fn net(&self) -> NetId {
        match self {
            Self::Leg(pen, ..) => pen.net,
            Self::Via(drill, _) => drill.net,
        }
    }

    pub fn tool(&self) -> Tool {
        match *self {
            Self::Leg(pen, ..) => Tool::Track(pen),
            Self::Via(drill, _) => Tool::Via(drill),
        }
    }

    pub fn layers(&self, world: &World) -> LayerSet {
        self.tool().layers(world)
    }

    /// Where it starts and ends. A via starts and ends in one place.
    pub fn ends(&self) -> (Point, Point) {
        match *self {
            Self::Leg(_, a, b) => (a, b),
            Self::Via(_, at) => (at, at),
        }
    }

    /// Its middle line or middle point.
    pub fn core(&self) -> Part {
        let core = match self.ends() {
            (a, b) if a == b => Core::Point(a),
            (a, b) => Core::Line(a, b),
        };
        Part::new(core, 0.0)
    }

    /// The places that a ring round it at `radius` goes round.
    pub fn rounds(&self, radius: f64) -> Vec<Round> {
        let (a, b) = self.ends();
        if a == b {
            vec![(a, radius)]
        } else {
            vec![(a, radius), (b, radius)]
        }
    }

    /// How close its middle comes to that of another, if that is less than `limit`.
    pub fn distance(&self, other: &Self, limit: f64) -> Option<f64> {
        self.core().nearest(&other.core(), limit).map(|near| near.distance)
    }

    pub(super) fn kind(&self) -> Kind {
        match *self {
            Self::Leg(pen, ..) => Kind::Track(pen.net, pen.width, pen.layer),
            Self::Via(v, _) => Kind::Via(v.net, v.size, v.hole, v.on, v.kind == ViaKind::Micro),
        }
    }

    fn half(&self) -> Nm {
        self.tool().half()
    }
}

/// The drill that makes a via like this one.
pub(crate) fn drill_of(via: &Via) -> Drill {
    Drill {
        net: via.net,
        size: via.size,
        hole: via.drill,
        kind: via.kind,
        span: via.span,
        on: (via.span.0.0..=via.span.1.0).map(LayerId).collect(),
        is_cut: false,
        cover: via.cover,
    }
}

/// How far apart the middles of two pieces have to stay, by what the rules ask between their copper and their holes.
/// Of one net, only the holes of two vias keep apart. 0 on no common layer.
pub(super) fn apart(world: &World, a: &Piece, b: &Piece) -> f64 {
    let common = LayerSet(a.layers(world).0 & b.layers(world).0);
    if common.0 == 0 {
        return 0.0;
    }
    let (track_a, track_b) = (laid(a), laid(b));
    let (item_a, item_b) = (track_a.item(), track_b.item());
    let rules = world.rules();
    // Touching is never allowed, even where no distance is asked for.
    let gap = |constraint, x, y| asked(rules, constraint, x, y, common).max(1);
    let mut need = 0;
    if let (Piece::Via(x, _), Piece::Via(y, _)) = (a, b)
        && !(x.kind == ViaKind::Micro && y.kind == ViaKind::Micro)
    {
        let holes = half_up(x.hole) + half_up(y.hole);
        need = holes + gap(Constraint::HoleToHole, item_a, item_b);
    }
    if a.net() == b.net() {
        return need as f64;
    }
    need = need.max(a.half() + b.half() + gap(Constraint::Clearance, item_a, item_b));
    if let Piece::Via(via, _) = a {
        need = need.max(half_up(via.hole) + b.half() + gap(Constraint::HoleClearance, item_a, item_b));
    }
    if let Piece::Via(via, _) = b {
        need = need.max(half_up(via.hole) + a.half() + gap(Constraint::HoleClearance, item_b, item_a));
    }
    need as f64
}

/// The most that a constraint, or the physical one beside it, asks for on any common layer.
fn asked(rules: &Rules, constraint: Constraint, a: Item, b: Item, layers: LayerSet) -> Nm {
    let physical = match constraint {
        Constraint::Clearance => Some(Constraint::PhysicalClearance),
        Constraint::HoleClearance => Some(Constraint::PhysicalHoleClearance),
        _ => None,
    };
    let physical = physical.filter(|&physical| rules.has_custom(physical));
    let both = [Some(constraint), physical].into_iter().flatten();
    let on_layers = |constraint| {
        layers
            .iter()
            .map(move |layer| rules.ask(constraint, a, Some(b), Some(layer)))
    };
    both.flat_map(on_layers).map(|answer| answer.least()).max().unwrap_or(0)
}

/// A piece as a thing that the rules can be asked about.
enum Laid {
    Track(ecad_model::Track),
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

fn laid(piece: &Piece) -> Laid {
    match *piece {
        Piece::Leg(pen, a, b) => Laid::Track(pen.leg(a, b)),
        Piece::Via(drill, at) => Laid::Via(drill.via(at)),
    }
}

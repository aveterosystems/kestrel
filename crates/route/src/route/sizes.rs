//! How wide a track and how large a via have to be, by the rules.

use ecad_model::{LayerId, NetId, Nm, Point, ViaKind};
use ecad_rules::{Answer, Constraint, Item};

use crate::tool::{Drill, Pen};
use crate::world::World;

/// What the rules want when nothing at all is said.
const USUAL_WIDTH: Nm = 200_000;
const USUAL_VIA: Nm = 600_000;
const USUAL_HOLE: Nm = 300_000;

/// What a track may measure somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widths {
    pub least: Nm,
    /// What the rules prefer.
    pub usual: Nm,
    /// `None` when there is no limit.
    pub most: Option<Nm>,
}

impl Widths {
    fn of(answer: &Answer, usual: Nm) -> Self {
        let least = answer.min.unwrap_or(1).max(1);
        let most = answer.max.map(|most| most.max(least));
        let usual = answer.opt.or(answer.min.filter(|&min| min > 1)).unwrap_or(usual);
        Self {
            least,
            usual: usual.clamp(least, most.unwrap_or(Nm::MAX)),
            most,
        }
    }

    /// The nearest that is allowed.
    pub fn nearest(&self, width: Nm) -> Nm {
        width.clamp(self.least, self.most.unwrap_or(Nm::MAX))
    }
}

pub(crate) fn widths(world: &World, net: NetId, layer: LayerId, at: Point) -> Widths {
    let probe = Pen {
        net,
        width: USUAL_WIDTH,
        layer,
    };
    let track = probe.leg(at, at);
    let asked = world
        .rules()
        .ask(Constraint::TrackWidth, Item::Track(&track), None, Some(layer));
    Widths::of(&asked, USUAL_WIDTH)
}

/// What a track asks for itself, whatever it passes.
pub(crate) fn clearance(world: &World, pen: Pen, at: Point) -> Nm {
    let track = pen.leg(at, at);
    let asked = world
        .rules()
        .ask(Constraint::Clearance, Item::Track(&track), None, Some(pen.layer));
    asked.least()
}

/// The via that the rules prefer there, or the nearest they allow to the size and hole that were chosen.
pub(crate) fn drill(
    world: &World,
    net: NetId,
    at: Point,
    kind: ViaKind,
    span: (LayerId, LayerId),
    chosen: Option<(Nm, Nm)>,
) -> Drill {
    let mut drill = Drill {
        net,
        size: USUAL_VIA,
        hole: USUAL_HOLE,
        kind,
        span,
        on: world
            .copper()
            .iter()
            .filter(|l| (span.0..=span.1).contains(l))
            .collect(),
        is_cut: false,
    };
    let via = drill.via(at);
    let ask = |constraint| world.rules().ask(constraint, Item::Via(&via), None, None);
    let sizes = Widths::of(&ask(Constraint::ViaDiameter), USUAL_VIA);
    let holes = Widths::of(&ask(Constraint::HoleSize), USUAL_HOLE);
    drill.size = chosen.map_or(sizes.usual, |(size, _)| sizes.nearest(size));
    drill.hole = chosen.map_or(holes.usual, |(_, hole)| holes.nearest(hole));
    let ring = ask(Constraint::AnnularWidth).least();
    drill.size = drill.size.max(drill.hole + 2 * ring.max(1));
    drill
}

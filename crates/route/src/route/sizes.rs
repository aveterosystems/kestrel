//! How wide a track and how large a via have to be, by the rules.

use ecad_model::{LayerId, NetId, Nm, Point, Track, Via, ViaKind, ViaSpan};
use ecad_rules::{Answer, Constraint, Item, Rules};

use super::Through;
use crate::tool::{Drill, Pen};
use crate::world::World;

/// How wide a track is when no rule says so.
pub const USUAL_WIDTH: Nm = 200_000;
/// The size of a via when no rule says so, and of its hole.
pub const USUAL_VIA: (Nm, Nm) = (600_000, 300_000);

/// What a track may measure somewhere, or a via.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Widths {
    pub least: Nm,
    /// What the rules prefer.
    pub usual: Nm,
    /// `None` when there is no limit.
    pub most: Option<Nm>,
}

impl Widths {
    pub(crate) fn of(answer: &Answer, usual: Nm) -> Self {
        let least = answer.min.unwrap_or(1).max(1);
        let most = answer.max.map(|most| most.max(least));
        let usual = answer.opt.or(answer.min.filter(|&min| min > 1)).unwrap_or(usual);
        Self {
            least,
            usual: usual.clamp(least, most.unwrap_or(Nm::MAX)),
            most,
        }
    }

    /// What the width of a track may be where it lies.
    pub fn of_track(rules: &Rules, track: &Track) -> Self {
        let asked = rules.ask(Constraint::TrackWidth, Item::Track(track), None, Some(track.layer));
        Self::of(&asked, USUAL_WIDTH)
    }

    /// What the diameter and the hole of a via may be where it stands. The ring between them has a least width of its
    /// own, so each holds the other in.
    pub fn of_via(rules: &Rules, via: &Via) -> [Self; 2] {
        let ask = |constraint| rules.ask(constraint, Item::Via(via), None, None);
        let mut size = Self::of(&ask(Constraint::ViaDiameter), USUAL_VIA.0);
        let mut hole = Self::of(&ask(Constraint::HoleSize), USUAL_VIA.1);
        let rings = 2 * ask(Constraint::AnnularWidth).least();
        size.least = size.least.max(via.drill + rings);
        let narrowest = via.sizes().map(|(_, size)| size).min().unwrap_or(via.size);
        hole.most = Some(hole.most.unwrap_or(Nm::MAX).min(narrowest - rings));
        [size, hole]
    }

    /// Whether a width is among those allowed.
    pub fn allow(&self, width: Nm) -> bool {
        width >= self.least && self.most.is_none_or(|most| width <= most)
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
    Widths::of_track(world.rules(), &probe.leg(at, at))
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
        size: USUAL_VIA.0,
        hole: USUAL_VIA.1,
        kind,
        span,
        on: world
            .copper()
            .iter()
            .filter(|l| (span.0..=span.1).contains(l))
            .collect(),
        is_cut: false,
        cover: world.board().via_rules.of(kind).cover,
    };
    let via = drill.via(at);
    let ask = |constraint| world.rules().ask(constraint, Item::Via(&via), None, None);
    let sizes = Widths::of(&ask(Constraint::ViaDiameter), USUAL_VIA.0);
    let holes = Widths::of(&ask(Constraint::HoleSize), USUAL_VIA.1);
    drill.size = chosen.map_or(sizes.usual, |(size, _)| sizes.nearest(size));
    drill.hole = chosen.map_or(holes.usual, |(_, hole)| holes.nearest(hole));
    let ring = ask(Constraint::AnnularWidth).least();
    drill.size = drill.size.max(drill.hole + 2 * ring.max(1));
    drill
}

/// The span of a via from one layer to another. From the stack's own list there is always one that does, as plain
/// vias are in it.
pub(crate) fn span_to(world: &World, from: LayerId, to: LayerId, through: Through) -> Option<ViaSpan> {
    let board = world.board();
    let wants_micro = through == Through::Micro;
    if through == Through::All {
        return board.through_span();
    }
    if board.spans.is_empty() {
        return Some(ViaSpan {
            layers: (to.min(from), to.max(from)),
            is_micro: wants_micro,
        });
    }
    let fits = board.spans.iter().filter(|span| span.joins(to, from));
    let shortest = fits.min_by_key(|span| {
        let length = span.layers.1.0 - span.layers.0.0;
        (wants_micro && !span.is_micro, length, span.is_micro)
    });
    shortest.copied().or(board.through_span())
}

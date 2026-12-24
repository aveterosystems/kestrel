//! The copper that a cut meets on the layers above and below its track.

use ecad_model::LayerId;

use super::copper::{BoardCopper, Span, within};
use super::cut::{Cut, between};
use crate::impedance::section::Strip;
use crate::impedance::stackup::{Copper, Stackup};

/// Behind the edge of nearer copper the field dies out within about this many times the way to the
/// copper behind. A twentieth is left there.
const BEHIND: f64 = 1.0;

/// One layer. What reaches the edge of the view has no end.
pub(super) struct Layer<'a> {
    copper: &'a Copper,
    apart: f64,
    spans: Vec<Span>,
}

/// The layers on one side, the nearest first, up to one that covers all there is to see.
pub(super) fn layers<'a>(
    cut: &Cut,
    stack: &'a Stackup,
    copper: &BoardCopper,
    places: impl Iterator<Item = usize>,
) -> Vec<Layer<'a>> {
    let mut out: Vec<Layer> = Vec::new();
    let Some(own) = stack.place(cut.layer).map(|i| &stack.copper[i]) else {
        return out;
    };
    for other in places.map(|i| &stack.copper[i]) {
        let apart = between(own, other);
        let reach = cut.wide() + cut.care.reach * apart;
        let spans = endless(copper.areas(&cut.ruler, other.id, reach, false, cut.net), reach);
        let whole = is_whole(&spans);
        out.push(Layer {
            copper: other,
            apart,
            spans,
        });
        if whole {
            break;
        }
    }
    out
}

/// How far a plane has to go on beyond the tracks to shelter them, over the way to it.
const SHELTER: f64 = 1.0;

/// The way to the nearest plane that shelters the tracks, so that their field fades fast beside it.
/// Endless if there is none.
pub(super) fn sheltered(cut: &Cut, sides: [&Vec<Layer>; 2]) -> f64 {
    let [left, right] = cut
        .mate
        .map_or([-cut.half, cut.half], |m| [m[0].min(-cut.half), m[1].max(cut.half)]);
    let covers = |l: &&Layer| {
        let more = SHELTER * l.apart;
        l.spans.iter().any(|s| s[0] <= left - more && s[1] >= right + more)
    };
    let ways = sides
        .iter()
        .filter_map(|side| side.iter().find(covers))
        .map(|l| l.apart);
    ways.fold(f64::INFINITY, f64::min)
}

/// What the layers on one side do for the return.
pub(super) struct Side {
    pub returns: Vec<Strip>,
    /// The nearest layer that covers the whole width.
    pub plane: Option<LayerId>,
    pub partly: bool,
}

impl Side {
    /// Leaves out what does too little. `near` is the way to a plane.
    pub fn new(cut: &Cut, layers: Vec<Layer>, near: f64) -> Self {
        let mut out = Self {
            returns: vec![],
            plane: None,
            partly: false,
        };
        // Copper so far, each with the way to it.
        let mut nearer: Vec<(Span, f64)> = Vec::new();
        for Layer { copper, apart, spans } in layers {
            let reach = cut.wide() + cut.care.reach * near.min(apart);
            let spans = cut.simplified(endless(within(spans, reach), reach), apart, near);
            out.partly |= spans.iter().any(|s| is_over(cut, s));
            if spans.iter().any(|s| s[0] <= -cut.half && s[1] >= cut.half) {
                out.plane = out.plane.or(Some(copper.id));
            }
            let behind = |(s, way): &(Span, f64)| {
                let edge = BEHIND * (apart - way);
                [s[0] + edge, s[1] - edge]
            };
            let hidden: Vec<Span> = nearer.iter().map(behind).filter(|s| s[0] < s[1]).collect();
            // Behind nearer copper there might as well be copper, and nothing there is worth solving.
            let filled = within([spans.clone(), hidden.clone()].concat(), f64::INFINITY);
            let mut seen = cut.simplified(filled, apart, near);
            seen.retain(|s| !hidden.iter().any(|h| h[0] <= s[0] && h[1] >= s[1]));
            nearer.extend(spans.into_iter().map(|s| (s, apart)));
            out.returns
                .extend(seen.iter().map(|s| cut.strip(copper.id, *s, apart, near)));
            if is_whole(&seen) {
                break;
            }
        }
        out
    }
}

fn is_over(cut: &Cut, span: &Span) -> bool {
    span[0] < cut.half && span[1] > -cut.half
}

fn is_whole(spans: &[Span]) -> bool {
    matches!(spans, [[from, to]] if from.is_infinite() && to.is_infinite())
}

/// What is cut off by the edge of the view is taken to go on for ever.
pub(super) fn endless(mut spans: Vec<Span>, reach: f64) -> Vec<Span> {
    for span in &mut spans {
        if span[0] <= -reach {
            span[0] = f64::NEG_INFINITY;
        }
        if span[1] >= reach {
            span[1] = f64::INFINITY;
        }
    }
    spans
}

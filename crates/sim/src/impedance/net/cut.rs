//! From what a cut across a track meets to a cross-section that can be solved.

use ecad_model::{LayerId, NetId, Nm, Point, Track};

use super::Return;
use super::copper::{BoardCopper, Ruler, Span, within};
use crate::impedance::section::{Section, Strip};
use crate::impedance::stackup::{Copper, Stackup};

// Against twice the reach, a sixth of the detail and a seventh of the rounding, on three pairs of a
// demo board, these three move a pair by up to 0.6 % over a whole plane and 6 % at the edge of a hole.

/// How far to look to each side, in distances to the copper looked at. What lies there is taken to
/// go on for ever.
const REACH: f64 = 8.0;
/// Openings and slivers smaller than this share of their distance change nothing worth having.
const DETAIL: f64 = 0.2;
/// How finely places are told apart: in nanometres, and as a share of the distance.
const ROUND: (f64, f64) = (250.0, 0.005);

pub(super) struct Cut {
    ruler: Ruler,
    layer: LayerId,
    net: NetId,
    /// Half the width, rounded down, so that sections of one track are alike.
    half: Nm,
    width: Nm,
}

/// What a cut meets.
pub(super) struct Meeting {
    /// The track first and then its partner. `None` where there is nothing to solve.
    pub section: Option<Section>,
    pub has_partner: bool,
    pub path: Return,
    pub planes: [Option<LayerId>; 2],
}

/// Copper on the layers to one side.
struct Side {
    returns: Vec<Strip>,
    /// The nearest layer that covers the whole width.
    plane: Option<LayerId>,
    partly: bool,
}

impl Cut {
    pub fn new(track: &Track, at: Point, along: Point) -> Self {
        let (x, y) = (along.x as f64, along.y as f64);
        let length = x.hypot(y);
        Self {
            ruler: Ruler {
                at,
                along: [x / length, y / length],
            },
            layer: track.layer,
            net: track.net,
            half: track.width / 2,
            width: track.width,
        }
    }

    pub fn meeting(&self, stack: &Stackup, copper: &BoardCopper, partner: Option<NetId>) -> Meeting {
        let nothing = |path: Return| Meeting {
            section: None,
            has_partner: false,
            path,
            planes: [None; 2],
        };
        let Some(place) = stack.place(self.layer) else {
            return nothing(Return::Missing);
        };
        let own = copper.areas(&self.ruler, self.layer, self.half as f64, true, self.net);
        if own.iter().any(|s| s[0] < 0.0 && s[1] > 0.0) {
            return nothing(Return::Inside);
        }
        let above = self.side(stack, copper, (0..place).rev());
        let below = self.side(stack, copper, place + 1..stack.copper.len());
        let (grounds, signals, has_partner) = self.level(stack, place, copper, partner);
        let path = match (&above, &below) {
            (a, b) if a.plane.is_some() || b.plane.is_some() => Return::Whole,
            (a, b) if a.partly || b.partly => Return::Partial,
            _ if !grounds.is_empty() => Return::Beside,
            _ => Return::Missing,
        };
        let planes = [above.plane, below.plane];
        let returns: Vec<Strip> = [above.returns, below.returns, grounds].concat();
        if returns.is_empty() {
            return nothing(Return::Missing);
        }
        let own = Strip {
            layer: self.layer,
            left: -self.half,
            right: self.width - self.half,
        };
        Meeting {
            section: Some(Section {
                tracks: [vec![own], signals].concat(),
                returns,
                masked: true,
            }),
            has_partner,
            path,
            planes,
        }
    }

    /// Goes from layer to layer until one covers all there is to see.
    fn side(&self, stack: &Stackup, copper: &BoardCopper, layers: impl Iterator<Item = usize>) -> Side {
        let half = self.half as f64;
        let mut out = Side {
            returns: vec![],
            plane: None,
            partly: false,
        };
        let Some(own) = stack.place(self.layer).map(|i| &stack.copper[i]) else {
            return out;
        };
        for other in layers.map(|i| &stack.copper[i]) {
            let apart = between(own, other);
            let reach = half + REACH * apart;
            let spans = copper.areas(&self.ruler, other.id, reach, false, self.net);
            let spans = self.simplified(spans, apart);
            let over = |s: &Span| s[0] < half && s[1] > -half;
            out.partly |= spans.iter().any(over);
            if out.plane.is_none() && spans.iter().any(|s| s[0] <= -half && s[1] >= half) {
                out.plane = Some(other.id);
            }
            if matches!(spans.as_slice(), [[from, to]] if *from <= -reach && *to >= reach) {
                out.returns.push(Strip::plane(other.id));
                break;
            }
            out.returns
                .extend(spans.iter().map(|s| self.strip(other.id, *s, reach)));
        }
        out
    }

    /// Return copper beside the track, then its partner and the nearest signals on each side.
    fn level(
        &self,
        stack: &Stackup,
        place: usize,
        copper: &BoardCopper,
        partner: Option<NetId>,
    ) -> (Vec<Strip>, Vec<Strip>, bool) {
        let half = self.half as f64;
        let own = &stack.copper[place];
        let others = stack
            .beside(self.layer)
            .into_iter()
            .flatten()
            .filter_map(|l| stack.place(l));
        let apart = others
            .map(|i| between(own, &stack.copper[i]))
            .fold(f64::INFINITY, f64::min);
        let apart = if apart.is_finite() { apart } else { 1e6 };
        let reach = half + REACH * apart;
        let (tracks, mut signals) = copper.beside(&self.ruler, self.layer, reach, self.net);
        let areas = copper.areas(&self.ruler, self.layer, reach, false, self.net);
        let spans = within([tracks, areas].concat(), reach);
        let (left, right): (Vec<Span>, Vec<Span>) = spans.into_iter().partition(|s| s[1] < 0.0);
        let grounds: Vec<Span> = [self.simplified(left, apart), self.simplified(right, apart)].concat();

        let off = |s: &Span| s[0].max(-s[1]) - half;
        let clear = |s: &Span| off(s) > 0.0 && grounds.iter().all(|g| g[1] < s[0] || g[0] > s[1]);
        signals.retain(|(_, s)| clear(s));
        signals.sort_by(|a, b| off(&a.1).total_cmp(&off(&b.1)));
        let nearest = |keep: &dyn Fn(&(NetId, Span)) -> bool| signals.iter().position(keep);
        let mate = nearest(&|s| Some(s.0) == partner);
        let sides = [nearest(&|s| s.1[1] < 0.0), nearest(&|s| s.1[0] > 0.0)];
        let mut chosen: Vec<usize> = mate.into_iter().collect();
        for i in sides.into_iter().flatten() {
            let meets = |&c: &usize| signals[c].1[0] <= signals[i].1[1] && signals[i].1[0] <= signals[c].1[1];
            if !chosen.iter().any(meets) {
                chosen.push(i);
            }
        }
        let strip = |s: Span| self.strip(self.layer, s, f64::INFINITY);
        (
            grounds.into_iter().map(|s| self.strip(self.layer, s, reach)).collect(),
            chosen.into_iter().map(|i| strip(signals[i].1)).collect(),
            mate.is_some(),
        )
    }

    /// Without the openings and slivers that are small for their distance.
    fn simplified(&self, spans: Vec<Span>, apart: f64) -> Vec<Span> {
        let far = |from: f64, to: f64| (from.max(-to) - self.half as f64).max(0.0).hypot(apart);
        let mut out: Vec<Span> = Vec::new();
        for span in spans {
            match out.last_mut() {
                Some(last) if span[0] - last[1] < DETAIL * far(last[1], span[0]) => last[1] = span[1],
                _ => out.push(span),
            }
        }
        out.retain(|s| s[1] - s[0] >= DETAIL * far(s[0], s[1]));
        out
    }

    /// Rounded, so that cuts that hardly differ are solved once. An end at the edge of what was
    /// looked at goes on for ever.
    fn strip(&self, layer: LayerId, span: Span, reach: f64) -> Strip {
        let whole = Strip::plane(layer);
        let round = |u: f64| {
            let step = (ROUND.1 * (u.abs() - self.half as f64)).max(ROUND.0);
            // Steps grow by doubling, so that places do not drift between them.
            let step = ROUND.0 * (step / ROUND.0).log2().floor().exp2();
            ((u / step).round() * step) as Nm
        };
        Strip {
            layer,
            left: if span[0] <= -reach { whole.left } else { round(span[0]) },
            right: if span[1] >= reach { whole.right } else { round(span[1]) },
        }
    }
}

/// Insulation between two copper layers, in nanometres.
fn between(a: &Copper, b: &Copper) -> f64 {
    (a.bottom() - b.top()).max(b.bottom() - a.top()) * 1e9
}

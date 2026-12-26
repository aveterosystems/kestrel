//! The body of a part, as its footprint draws it, and which pads its chip sits on.

use ecad_model::{Board, Footprint, LayerKind, Pad, PadKind, Point, Rect, Side};

use super::package::{Stands, stands};
use crate::copper::Outlines;
use crate::outline::largest;
use crate::setup::PartHeat;
use crate::stack::Stack;

/// What an unknown package on the surface is taken as: as low as the thin ones of MO-153 and MS-026.
const USUAL: Stands = Stands { height: 1.0, off: 0.1 };

pub(super) struct Body {
    /// Where it is on the board.
    pub outline: Outlines,
    /// Its box in the footprint's own directions, in nanometres.
    bounds: Rect,
    pub side: Side,
    /// Metres.
    pub height: f64,
    /// Metres from the seating plane to the underside. `None` when nothing is known of it.
    pub off: Option<f64>,
}

impl Body {
    /// `None` when the footprint draws no body, or when nobody knows how high a part with pins through the board is.
    pub(super) fn of(board: &Board, fp: &Footprint, part: &PartHeat) -> Option<Self> {
        let on = |kind: LayerKind| {
            let shapes = fp.shapes.iter();
            largest(shapes.filter(|s| board.layers.get(s.layer.0 as usize).is_some_and(|l| l.kind == kind)))
        };
        // shortcut: the courtyard is up to half a millimetre wider than the body, until names give the size
        let local = on(LayerKind::Fab).or_else(|| on(LayerKind::Courtyard))?;
        let bounds = Rect::around(local.iter().copied());
        let [wide, long] = [bounds.max.x - bounds.min.x, bounds.max.y - bounds.min.y].map(|v| v as f64 * 1e-6);
        let surface = fp.pads.iter().any(|p| p.kind == PadKind::Smd);
        let usual = Stands {
            height: USUAL.height.min(wide).min(long),
            ..USUAL
        };
        let known = stands(&fp.library).or(surface.then_some(usual));
        Some(Self {
            outline: vec![local.into_iter().map(|p| fp.place.apply(p)).collect()],
            bounds,
            side: fp.side,
            height: part.height_mm.or(known.map(|k| k.height))? * 1e-3,
            off: part.stand_off_mm.or(known.map(|k| k.off)).map(|v| v * 1e-3),
        })
    }

    /// Square metres of its top.
    pub(super) fn top_m2(&self) -> f64 {
        crate::copper::area(&self.outline)
    }

    /// Square metres of its four sides.
    pub(super) fn sides_m2(&self) -> f64 {
        let [wide, long] = self.sides();
        2.0 * (wide + long) * self.height
    }

    fn sides(&self) -> [f64; 2] {
        let b = &self.bounds;
        [b.max.x - b.min.x, b.max.y - b.min.y].map(|v| v as f64 * 1e-9)
    }

    /// Metres of the body's sides that belong to the leads that are not `joined` to its metal.
    pub(super) fn lead_sides(&self, pads: &[&Pad], joined: impl Fn(&Pad) -> bool) -> f64 {
        let [wide, long] = self.sides();
        let (min, max) = (self.bounds.min, self.bounds.max);
        // Which side a pad is at, or `None` for one under the middle.
        let side = |at: Point| {
            let off = |v: i64, a: i64, b: i64| (2 * v - a - b) as f64 / (b - a).max(1) as f64;
            let (x, y) = (off(at.x, min.x, max.x), off(at.y, min.y, max.y));
            let far = if x.abs() > y.abs() { x } else { y };
            (far.abs() > 0.5).then_some((x.abs() > y.abs(), far > 0.0))
        };
        let at: Vec<_> = pads.iter().map(|p| side(p.at)).collect();
        let own = |(&p, &s): (&&Pad, &Option<(bool, bool)>)| {
            let (across, _) = s.filter(|_| !joined(p))?;
            let beside = at.iter().filter(|&&o| o == s).count();
            Some(if across { long } else { wide } / beside as f64)
        };
        pads.iter().zip(&at).filter_map(own).sum()
    }
}

/// The pads of a part that are on copper.
pub(super) fn pads<'a>(fp: &'a Footprint, stack: &Stack) -> Vec<&'a Pad> {
    let on = |p: &&Pad| p.kind != PadKind::Unplated && stack.copper.iter().any(|c| p.layers.contains(c.id));
    fp.pads.iter().filter(on).collect()
}

/// Whether a pad is one piece with the metal the chip sits on: a tab and what shares its number, or either end of a
/// part with two.
pub(super) fn metal(pads: &[&Pad]) -> impl Fn(&Pad) -> bool + use<> {
    let area = |p: &Pad| p.size.0 as f64 * p.size.1 as f64;
    let largest = pads.iter().max_by(|a, b| area(a).total_cmp(&area(b)));
    let number = largest.map(|p| p.number.clone()).unwrap_or_default();
    let others = pads.iter().filter(|p| p.number != number);
    let second = others.clone().map(|p| area(p)).fold(0.0, f64::max);
    let tab = largest.is_some_and(|p| area(p) >= 2.0 * second);
    let two = others
        .clone()
        .all(|p| others.clone().next().is_some_and(|o| o.number == p.number));
    move |p| two && !tab || tab && p.number == number
}

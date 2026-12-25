//! Holes, drilled and milled.

use bytemuck::{Pod, Zeroable};
use ecad_model::*;

use crate::{
    board::layers::copper_mask,
    mesh::{Local, local},
    three::stack::PLATING,
};

/// A drilled or milled hole, as an instance: a round-ended slot, or a circle when both ends are one place.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, Pod, Zeroable)]
pub struct Hole {
    pub a: Local,
    pub b: Local,
    /// Half its width in nanometres, without plating.
    pub r: f32,
    /// How thick the copper on its wall is, in nanometres. None makes it bare.
    pub plating: f32,
    /// The copper layers it goes through.
    pub span: u32,
    /// Its net, and 1 << 31 for a via.
    pub net: u32,
}

/// Marks the hole of a via.
pub const VIA: u32 = 1 << 31;

impl Hole {
    /// A hole of a part, or nothing for a pad without one.
    fn of_pad(part: &Footprint, pad: &Pad, span: u32, origin: Point) -> Option<Self> {
        let (w, h) = pad.drill.filter(|d| d.0 > 0 && d.1 > 0)?;
        let at = part.place.apply(pad.at);
        let half = (w - h).abs() / 2;
        let along = if w > h {
            Point::new(half, 0)
        } else {
            Point::new(0, half)
        };
        let along = along.rotated(pad.angle);
        let bare = pad.kind == PadKind::Unplated;
        Some(Self {
            a: local(at - along, origin),
            b: local(at + along, origin),
            r: w.min(h) as f32 / 2.0,
            plating: if bare { 0.0 } else { (PLATING * MM as f64) as f32 },
            span,
            net: pad.net.0,
        })
    }

    fn of_via(via: &Via, copper: &[LayerId], origin: Point) -> Self {
        let find = |l: LayerId| copper.iter().position(|c| *c == l);
        let from = find(via.span.0).unwrap_or(0);
        let to = find(via.span.1).unwrap_or(copper.len().saturating_sub(1));
        let bit = |i: usize| 1u32.checked_shl(i as u32).unwrap_or(0);
        let at = local(via.at, origin);
        Self {
            a: at,
            b: at,
            r: via.drill as f32 / 2.0,
            plating: (PLATING * MM as f64) as f32,
            span: (from.min(to)..=from.max(to)).fold(0, |all, i| all | bit(i)),
            net: via.net.0 | VIA,
        }
    }
}

/// The holes that machining makes over another one, and the copper layers on which that one still has a wall.
fn milled(board: &Board, hole: &Hole, machining: &Option<Box<Machining>>, copper: &[LayerId]) -> (Vec<Hole>, u32) {
    let mut wider: Vec<Hole> = vec![];
    let mut left = hole.span;
    let widths = copper.iter().map(|&layer| board.milled(machining.as_deref(), layer));
    // shortcut: a cone is cut out of each copper layer alone, give the drill shader a second width to slope
    // it in between when somebody wants to look into one.
    for (i, width) in widths.enumerate() {
        let Some(width) = width else { continue };
        left &= !(1 << i);
        let r = width as f32 / 2.0;
        match wider.iter_mut().find(|h| h.r == r) {
            Some(same) => same.span |= 1 << i,
            None => wider.push(Hole {
                r,
                plating: 0.0,
                span: 1 << i,
                net: NetId::NONE.0,
                ..*hole
            }),
        }
    }
    (wider, left)
}

/// Holes of parts and those that are drilled out again, then vias, and how many are the first kind.
pub(super) fn holes(board: &Board, origin: Point) -> (Vec<Hole>, u32) {
    let copper: Vec<LayerId> = board.copper().take(32).collect();
    let all = copper_mask(board, copper.iter().copied().collect());
    let pads = board.footprints.iter().flat_map(|f| f.pads.iter().map(move |p| (f, p)));
    let (mut out, mut vias) = (vec![], vec![]);
    for (f, p) in pads {
        if let Some(hole) = Hole::of_pad(f, p, all, origin) {
            let (wider, span) = milled(board, &hole, &p.machining, &copper);
            out.push(Hole { span, ..hole });
            out.extend(wider);
        }
    }
    for v in board.vias.iter().filter(|v| v.drill > 0) {
        let hole = Hole::of_via(v, &copper, origin);
        let (wider, span) = milled(board, &hole, &v.machining, &copper);
        vias.push(Hole { span, ..hole });
        out.extend(wider);
    }
    let open = out.len() as u32;
    out.append(&mut vias);
    (out, open)
}

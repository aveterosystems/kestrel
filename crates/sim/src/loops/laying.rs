//! The copper around a loop, taken from a board and laid on a grid.

use std::collections::BTreeSet;

use ecad_model::{Board, LayerId, NetId, Nm, Point, Rect, Side, TrackShape};
use i_overlay::core::fill_rule::FillRule;
use rayon::prelude::*;

use super::network::{Barrel, End, Seat, Sheet};
use super::{Loop, Passed};
use crate::copper::{self, Outlines};
use crate::holes::{Hole, holes};
use crate::stack::Stack;

/// How far the plate that stands for a part is above the copper, in metres.
pub(super) const ABOVE: f64 = 0.2e-3;

/// The copper of a board around a loop.
pub(super) struct Laid {
    pub sheets: Vec<Sheet>,
    /// The net and the layer of each sheet.
    pub on: Vec<(NetId, LayerId)>,
    pub barrels: Vec<Barrel>,
    /// How deep each level lies, in metres: parts on top, the layers of copper, and parts below.
    pub depths: Vec<f64>,
}

/// The box around the pads of some parts.
pub(super) fn around<'a>(board: &Board, parts: impl IntoIterator<Item = &'a Passed>) -> Rect {
    let all = parts.into_iter().flat_map(|passed| {
        let used = passed.enters.iter().chain(&passed.leaves);
        used.flat_map(|&pad| outline(board, passed.part, pad))
    });
    Rect::around(all.flatten())
}

impl Laid {
    pub(super) fn new(board: &Board, stack: &Stack, area: Rect) -> Self {
        // Copper counts as nothing thick: the field is in the laminate between the faces of two layers.
        let mut depths = vec![-ABOVE, 0.0];
        let mut depth = 0.0;
        for gap in &stack.gaps {
            depth += gap;
            depths.push(depth);
        }
        depths.push(depth + ABOVE);
        let nets = near(board, area);
        let pairs: Vec<(NetId, usize)> = nets
            .iter()
            .flat_map(|&n| (0..stack.copper.len()).map(move |l| (n, l)))
            .collect();
        let outlines = pairs
            .par_iter()
            .map(|&(net, layer)| copper::on_layer(board, stack.copper[layer].id, Some(net)));
        let outlines: Vec<Outlines> = outlines.collect();
        let mut laid = Self {
            sheets: vec![],
            on: vec![],
            barrels: vec![],
            depths,
        };
        for ((net, layer), outlines) in pairs.into_iter().zip(outlines).filter(|(_, o)| !o.is_empty()) {
            laid.on.push((net, stack.copper[layer].id));
            laid.sheets.push(Sheet {
                level: layer + 1,
                outlines,
            });
        }
        for hole in holes(board, stack, |net| nets.contains(&net)) {
            if area.contains(hole.at) {
                laid.take_hole(stack, &hole);
            }
        }
        laid
    }

    /// The barrel of a hole, through each layer that has copper of its net.
    fn take_hole(&mut self, stack: &Stack, hole: &Hole) {
        let ids = &stack.copper[hole.layers.clone()];
        let sheets: Vec<usize> = ids
            .iter()
            .filter_map(|layer| self.sheet_of(hole.net, layer.id))
            .collect();
        self.barrels.push(Barrel {
            at: hole.middle(),
            radius: hole.drill / 2.0 * 1e-9,
            sheets,
        });
    }

    fn sheet_of(&self, net: NetId, layer: LayerId) -> Option<usize> {
        self.on.iter().position(|on| *on == (net, layer))
    }

    /// The sheets of the board with a plate for each part, and where those sit. The current is driven where it leaves
    /// the last switch.
    pub(super) fn with_parts(&self, board: &Board, asked: &Loop, capacitors: &[usize]) -> (Vec<Sheet>, Vec<Seat>) {
        let mut sheets = self.sheets.clone();
        let mut seats = vec![];
        let capacitors = capacitors.iter().filter_map(|&c| asked.capacitors.get(c));
        for (number, passed) in asked.switches.iter().chain(capacitors).enumerate() {
            let part = &board.footprints[passed.part];
            let is_below = part.side == Side::Bottom;
            let used = passed.enters.iter().chain(&passed.leaves);
            let points = used
                .flat_map(|&pad| outline(board, passed.part, pad))
                .flatten()
                .collect();
            let plate = sheets.len();
            sheets.push(Sheet {
                level: if is_below { self.depths.len() - 1 } else { 0 },
                outlines: vec![hull(points)],
            });
            let layer = if is_below {
                board.copper().last()
            } else {
                board.copper().next()
            };
            let is_last = number + 1 == asked.switches.len();
            let leaves = if is_last { End::Driven } else { End::Leaves };
            for (pads, end) in [(&passed.enters, End::Enters), (&passed.leaves, leaves)] {
                let rings: Vec<_> = pads.iter().flat_map(|&pad| outline(board, passed.part, pad)).collect();
                let net = pads.first().map(|&pad| part.pads[pad].net);
                let below = net.zip(layer).and_then(|(net, layer)| self.sheet_of(net, layer));
                seats.extend(below.map(|below| Seat {
                    sheets: [plate, below],
                    pad: copper::join(&rings, FillRule::NonZero),
                    part: number,
                    end,
                }));
            }
        }
        (sheets, seats)
    }
}

/// The outline of a pad where it is on the board.
fn outline(board: &Board, part: usize, pad: usize) -> Outlines {
    let mut out = vec![];
    if let Some(footprint) = board.footprints.get(part)
        && let Some(pad) = footprint.pads.get(pad)
    {
        copper::pad(footprint, pad, &mut out);
    }
    out
}

/// The nets with copper near an area.
fn near(board: &Board, area: Rect) -> BTreeSet<NetId> {
    let meets = |points: &[Point], by: Nm| Rect::around(points.iter().copied()).grown(by).intersects(&area);
    let mut nets = BTreeSet::new();
    for track in board.tracks.iter() {
        let ends = match &track.shape {
            TrackShape::Line { start, end } => vec![*start, *end],
            TrackShape::Arc(arc) => vec![arc.start, arc.mid, arc.end],
        };
        if meets(&ends, track.width) {
            nets.insert(track.net);
        }
    }
    nets.extend(board.vias.iter().filter(|v| meets(&[v.at], v.size)).map(|v| v.net));
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    for zone in zones.filter(|z| z.keepout.is_none()) {
        if zone.fills.iter().any(|fill| meets(&fill.outline, 0)) {
            nets.insert(zone.net);
        }
    }
    for part in board.footprints.iter() {
        let pads = part.pads.iter();
        let near = pads.filter(|pad| meets(&[copper::pad_centre(part, pad)], pad.size.0.max(pad.size.1)));
        nets.extend(near.map(|pad| pad.net));
    }
    let copper: Vec<LayerId> = board.copper().collect();
    nets.extend(board.shapes.iter().filter(|s| copper.contains(&s.layer)).map(|s| s.net));
    nets
}

/// The outline of a string pulled tight around some points.
pub fn hull(mut points: Vec<Point>) -> Vec<Point> {
    points.sort_unstable_by_key(|p| (p.x, p.y));
    points.dedup();
    let turn = |a: Point, b: Point, c: Point| {
        (b.x - a.x) as i128 * (c.y - a.y) as i128 - (b.y - a.y) as i128 * (c.x - a.x) as i128
    };
    let half = |points: &mut dyn Iterator<Item = Point>| {
        let mut side: Vec<Point> = vec![];
        for p in points {
            while side.len() > 1 && turn(side[side.len() - 2], side[side.len() - 1], p) <= 0 {
                side.pop();
            }
            side.push(p);
        }
        side.pop();
        side
    };
    let mut ring = half(&mut points.iter().copied());
    ring.extend(half(&mut points.iter().rev().copied()));
    ring
}

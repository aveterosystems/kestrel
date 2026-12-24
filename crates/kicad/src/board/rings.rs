//! Which copper layers a via or pad keeps its ring on.
//!
//! Ported from `FlashLayer` in KiCad's `pcbnew/pcb_track.cpp` and `pcbnew/pad.cpp`, and from
//! `CN_VISITOR` in `pcbnew/connectivity/connectivity_algo.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;

use ecad_model::{LayerId, LayerSet, MM, NetId, Nm, PadKind, Point, TrackShape};

use super::items::Items;
use super::layers::LayerTable;
use crate::Node;
use crate::notes::Notes;
use crate::values::CURVE_TOLERANCE;

/// What the file says about the rings of a via or pad.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Rings {
    remove_unused: bool,
    keep_ends: bool,
    ends_only: bool,
    /// Layers where a zone joins it, as the file says.
    zones: LayerSet,
}

impl Rings {
    /// The words of vias and pads that say where unused rings go.
    pub fn read<'a>(&mut self, word: Node<'a>, layers: &LayerTable, notes: &mut Notes<'a>) {
        match word.word() {
            b"remove_unused_layers" => self.remove_unused = word.is_on(),
            b"keep_end_layers" => self.keep_ends = word.is_on(),
            b"start_end_only" => self.ends_only = word.is_on(),
            b"zone_layer_connections" => self.zones = layers.all_in(word),
            _ => notes.unknown(word),
        }
    }

    /// Of the copper layers `on`, those that keep their ring whatever touches it.
    fn sure(&self, on: LayerSet, (first, last): (LayerId, LayerId)) -> LayerSet {
        if !self.remove_unused || self.ends_only {
            return on;
        }
        let ends = if self.keep_ends { 1 << first.0 | 1 << last.0 } else { 0 };
        LayerSet(on.0 & (ends | self.zones.0))
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Owner {
    Track,
    Via(usize),
    /// The footprint and the pad.
    Pad(usize, usize),
}

/// What KiCad looks at to tell whether two things on copper touch.
#[derive(Clone, Copy)]
struct Part {
    owner: Owner,
    at: Point,
    net: NetId,
    /// Half as wide as the copper, and the layers where there certainly is some.
    ring: (Nm, LayerSet),
    /// Half as wide as the hole, and the layers where the ring is in question. Only the hole counts there.
    hole: (Nm, LayerSet),
}

impl Part {
    fn touches(&self, other: &Part, distance: f64) -> bool {
        [self.ring, self.hole].into_iter().any(|(a, on)| {
            [other.ring, other.hole]
                .into_iter()
                .any(|(b, layers)| on.0 & layers.0 != 0 && distance < (a + b) as f64)
        })
    }

    fn may_lose_rings(&self) -> bool {
        self.hole.1 != LayerSet::default()
    }

    /// Whether `other` is no reason to keep the rings of this one, however close it is.
    fn is_no_help_from(&self, other: &Part) -> bool {
        match (other.owner, self.owner) {
            // Two pads that may both lose their rings do not keep each other's.
            (Owner::Pad(a, _), Owner::Pad(b, _)) => a == b || other.may_lose_rings(),
            (a, b) => a == b,
        }
    }
}

/// A via or pad that may lose its ring on some layers.
struct Loose {
    part: Part,
    /// Layers where something of its net touches it.
    joined: LayerSet,
}

impl Items<'_> {
    /// Takes away the rings KiCad would not draw: those that nothing but a hole passes through.
    pub fn settle_rings(&mut self, layers: &LayerTable) {
        let mut parts = self.via_parts();
        parts.extend(self.pad_parts(layers));
        // shortcut: pads count as round, measure their real outline if a ring is ever found wrong.
        let mut loose: Vec<Loose> = parts
            .iter()
            .filter(|part| part.may_lose_rings())
            .map(|part| Loose {
                part: *part,
                joined: LayerSet::default(),
            })
            .collect();
        if loose.is_empty() {
            return;
        }
        self.find_joined(&mut loose, &parts);
        for Loose { part, joined } in loose {
            let gone = part.hole.1.0 & !joined.0;
            match part.owner {
                Owner::Via(n) => self.vias[n].0.pads.0 &= !gone,
                Owner::Pad(n, pad) => self.footprints[n].0.pads[pad].layers.0 &= !gone,
                Owner::Track => {}
            }
        }
    }

    /// Also takes the rings between the ends away from vias that have them only there.
    fn via_parts(&mut self) -> Vec<Part> {
        let vias = self.vias.iter_mut().enumerate();
        vias.map(|(n, (via, rings))| {
            if rings.ends_only {
                via.pads.0 &= 1 << via.span.0.0 | 1 << via.span.1.0;
            }
            let sure = rings.sure(via.pads, via.span);
            Part {
                owner: Owner::Via(n),
                at: via.at,
                net: via.net,
                ring: (via.size / 2, sure),
                hole: (via.drill / 2, LayerSet(via.pads.0 & !sure.0)),
            }
        })
        .collect()
    }

    /// Does the same for pads.
    fn pad_parts(&mut self, layers: &LayerTable) -> Vec<Part> {
        let (copper, ends) = (layers.copper(), layers.outer_copper());
        let mut parts = Vec::new();
        for (n, (footprint, rings)) in self.footprints.iter_mut().enumerate() {
            for (p, (pad, rings)) in footprint.pads.iter_mut().zip(rings).enumerate() {
                let through = pad.kind == PadKind::Through;
                if through && rings.ends_only {
                    pad.layers.0 &= 1 << ends.0.0 | 1 << ends.1.0 | !copper.0;
                }
                let rings = if through { *rings } else { Rings::default() };
                let on = LayerSet(pad.layers.0 & copper.0);
                let sure = rings.sure(on, ends);
                parts.push(Part {
                    owner: Owner::Pad(n, p),
                    at: footprint.place.apply(pad.at),
                    net: pad.net,
                    ring: (pad.size.0.min(pad.size.1) / 2, sure),
                    hole: (
                        pad.drill.map_or(0, |(width, height)| width.min(height) / 2),
                        LayerSet(on.0 & !sure.0),
                    ),
                });
            }
        }
        parts
    }

    /// Finds the layers of the tracks, vias and pads of the same net that touch each loose ring.
    fn find_joined(&self, loose: &mut [Loose], parts: &[Part]) {
        let widest_ring = loose.iter().map(|l| l.part.ring.0.max(l.part.hole.0)).max();
        let widest_track = self.tracks.iter().map(|t| t.width / 2).max();
        let reach = widest_ring.unwrap_or(0) + widest_track.unwrap_or(0).max(MM / 2);
        let grid = Grid::new(reach, loose.iter().map(|l| l.part.at));
        let mut touch = |start: Point, end: Point, part: &Part| {
            grid.near_line(start, end, |n| {
                let near = &mut loose[n];
                if near.part.net == part.net
                    && !near.part.is_no_help_from(part)
                    && near.part.touches(part, distance_to_line(near.part.at, start, end))
                {
                    near.joined.0 |= part.ring.1.0 | part.hole.1.0;
                }
            });
        };
        for track in &self.tracks {
            let part = |at| Part {
                owner: Owner::Track,
                at,
                net: track.net,
                ring: (track.width / 2, LayerSet(1 << track.layer.0)),
                hole: (0, LayerSet::default()),
            };
            match track.shape {
                TrackShape::Line { start, end } => touch(start, end, &part(start)),
                TrackShape::Arc(arc) => {
                    let points = arc.flatten(CURVE_TOLERANCE);
                    points.windows(2).for_each(|w| touch(w[0], w[1], &part(w[0])));
                }
            }
        }
        for part in parts {
            touch(part.at, part.at, part);
        }
    }
}

/// Points by the square they are in, to find those near a line.
struct Grid {
    square: Nm,
    points: HashMap<(i64, i64), Vec<usize>>,
}

impl Grid {
    fn new(square: Nm, points: impl Iterator<Item = Point>) -> Self {
        let mut grid = Self {
            square,
            points: HashMap::new(),
        };
        for (n, at) in points.enumerate() {
            grid.points.entry(grid.square_of(at)).or_default().push(n);
        }
        grid
    }

    fn square_of(&self, p: Point) -> (i64, i64) {
        (p.x.div_euclid(self.square), p.y.div_euclid(self.square))
    }

    /// Calls `found` with every point no further than a square from the line, and with some that are.
    fn near_line(&self, a: Point, b: Point, mut found: impl FnMut(usize)) {
        // Steps of a square with a look at the squares around each cannot miss a point in reach.
        let steps = (a.distance(b) / self.square as f64).ceil().max(1.0) as i64;
        let mut last = None;
        for step in 0..=steps {
            let at = Point::new(a.x + (b.x - a.x) * step / steps, a.y + (b.y - a.y) * step / steps);
            let (x, y) = self.square_of(at);
            if last.replace((x, y)) == Some((x, y)) {
                continue;
            }
            for near in (-1..=1).flat_map(|dx| (-1..=1).map(move |dy| (x + dx, y + dy))) {
                self.points.get(&near).into_iter().flatten().for_each(|&n| found(n));
            }
        }
    }
}

fn distance_to_line(p: Point, a: Point, b: Point) -> f64 {
    let (d, v) = (b - a, p - a);
    let (dx, dy, vx, vy) = (d.x as f64, d.y as f64, v.x as f64, v.y as f64);
    let along = if d == Point::ZERO {
        0.0
    } else {
        ((vx * dx + vy * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0)
    };
    (vx - along * dx).hypot(vy - along * dy)
}

//! A cross-section as straight edges: the faces of copper, and the faces where insulation changes.

use std::f64::consts::PI;

use super::RESISTIVITY;
use super::place::{Bar, HAIR, Room, Spot, room};
use super::section::Section;
use super::stackup::{Copper, Medium, Stackup};
use crate::Problem;

#[derive(Clone, Copy, Debug)]
pub(super) enum Face {
    Copper {
        /// Which track it belongs to. `None` is the return.
        track: Option<usize>,
        outside: Medium,
        /// Ten-point roughness Rz, in metres.
        roughness: f64,
        /// The copper's own angle at each end, where the edge ends in a corner.
        corners: [Option<f64>; 2],
    },
    Insulation {
        left: Medium,
        right: Medium,
    },
}

/// A straight edge. Its left side is the outside of the copper.
#[derive(Clone, Copy, Debug)]
pub(super) struct Edge {
    pub from: Spot,
    pub to: Spot,
    pub face: Face,
}

/// A corner of copper. Fields change fastest around it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub at: Spot,
    /// The smallest length worth looking at here.
    pub detail: f64,
}

#[derive(Clone, Debug, Default)]
pub(super) struct Shape {
    pub edges: Vec<Edge>,
    pub corners: Vec<Corner>,
    /// Resistance of each track to steady current, in ohms per metre.
    pub direct: Vec<f64>,
    /// Pieces of floating copper, solved as tracks after those of `direct`.
    pub floating: usize,
    /// From the tracks to the nearest return, in metres.
    pub apart: f64,
    /// The widest track, in metres.
    pub width: f64,
    /// The highest dielectric constant between the planes.
    pub permittivity: f64,
}

impl Shape {
    /// Tracks and pieces of floating copper, each solved at a voltage of its own.
    pub fn conductors(&self) -> usize {
        self.direct.len() + self.floating
    }
}

pub(super) fn shape(stack: &Stackup, section: &Section) -> Result<Shape, Problem> {
    let room = room(stack, section)?;
    let slabs = stack.slabs.iter().filter(|s| room.is_open((s.bottom + s.top) / 2.0));
    let count = section.tracks.len();
    let tracks = || room.bars.iter().filter(|b| b.track.is_some_and(|t| t < count));
    let mut out = Shape {
        direct: tracks()
            .map(|b| RESISTIVITY / ((b.right - b.left - b.shrink) * b.copper.thickness()))
            .collect(),
        floating: room.floating,
        apart: room.apart,
        width: tracks().map(|b| b.right - b.left).fold(0.0, f64::max),
        permittivity: slabs.map(|s| s.medium.permittivity).fold(1.0, f64::max),
        ..Shape::default()
    };
    room.planes(&mut out);
    room.insulation(&mut out);
    room.mask(&mut out);
    room.bars.iter().for_each(|b| room.bar(b, &mut out));
    Ok(out)
}

impl Room<'_> {
    fn planes(&self, out: &mut Shape) {
        let [left, right] = self.sides();
        let mut plane = |y: f64, from: f64, to: f64| {
            let near = |c: &&Copper| (c.top() - y).abs().min((c.bottom() - y).abs()) < HAIR;
            let face = |c: &Copper| c.roughness[usize::from((c.base - y).abs() >= HAIR)];
            let (from, to) = ([from, y], [to, y]);
            out.edges.push(Edge {
                from,
                to,
                face: Face::Copper {
                    track: None,
                    outside: self.beside(from, to)[0],
                    roughness: self.stack.copper.iter().find(near).map_or(0.0, face),
                    corners: [None; 2],
                },
            });
        };
        if let Some(y) = self.bottom {
            plane(y, left, right);
        }
        if let Some(y) = self.top {
            plane(y, right, left);
        }
    }

    fn boundary(&self, from: Spot, to: Spot, out: &mut Shape) {
        let [left, right] = self.beside(from, to);
        if left != right && from != to {
            let face = Face::Insulation { left, right };
            out.edges.push(Edge { from, to, face });
        }
    }

    /// Level faces between sheets, wherever no copper covers them.
    fn insulation(&self, out: &mut Shape) {
        let slabs = &self.stack.slabs;
        let mut levels: Vec<f64> = slabs.iter().flat_map(|s| [s.bottom, s.top]).collect();
        levels.sort_by(f64::total_cmp);
        levels.dedup_by(|a, b| (*a - *b).abs() < HAIR);
        for y in levels.into_iter().filter(|&y| self.is_open(y)) {
            let mut covers: Vec<&Bar> = self.bars.iter().filter(|b| (b.copper.base - y).abs() < HAIR).collect();
            covers.sort_by(|a, b| a.left.total_cmp(&b.left));
            let [mut from, right] = self.sides();
            for bar in covers {
                if bar.left > from {
                    self.boundary([from, y], [bar.left, y], out);
                }
                from = bar.right;
            }
            if right > from {
                self.boundary([from, y], [right, y], out);
            }
        }
    }

    /// The outer face of the solder mask, which steps up over copper.
    fn mask(&self, out: &mut Shape) {
        for up in [true, false] {
            let boxes = self.coat_boxes(up);
            let Some((flat, raised)) = boxes.split_first() else {
                continue;
            };
            let y = |b: &[f64; 4]| if up { b[3] } else { b[2] };
            let mut at = [flat[0], y(flat)];
            for b in raised {
                for next in [[b[0], y(flat)], [b[0], y(b)], [b[1], y(b)], [b[1], y(flat)]] {
                    self.boundary(at, next, out);
                    at = next;
                }
            }
            self.boundary(at, [flat[1], y(flat)], out);
        }
    }

    /// The four faces of a strip, clockwise, and its corners.
    fn bar(&self, bar: &Bar, out: &mut Shape) {
        let (base, tip) = (bar.copper.base, bar.copper.tip);
        let mut ring = [
            [bar.left, base],
            [bar.left + bar.shrink, tip],
            [bar.right - bar.shrink, tip],
            [bar.right, base],
        ];
        let foot = bar.copper.thickness().atan2(bar.shrink);
        let mut angles = [foot, PI - foot, PI - foot, foot];
        if tip < base {
            ring.reverse();
            angles.reverse();
        }
        for i in 0..4 {
            let next = (i + 1) % 4;
            let outside = self.beside(ring[i], ring[next])[0];
            // shortcut: the sides of a track take the roughness of its etched face, as the oxide treatment after
            // etching covers both; take their own figure once makers publish one.
            let on_base = ring[i][1] == base && ring[next][1] == base;
            out.edges.push(Edge {
                from: ring[i],
                to: ring[next],
                face: Face::Copper {
                    track: bar.track,
                    outside,
                    roughness: bar.copper.roughness[usize::from(!on_base)],
                    corners: [Some(angles[i]), Some(angles[next])],
                },
            });
        }
        let away = |at: Spot| {
            let tracks = self.bars.iter().filter(|b| b.track.is_some());
            let far = |b: &Bar| {
                let across = (b.left - at[0]).max(at[0] - b.right).max(0.0);
                across.hypot((b.copper.base - at[1]).abs().min((b.copper.tip - at[1]).abs()))
            };
            tracks.map(far).fold(f64::INFINITY, f64::min)
        };
        out.corners.extend(ring.map(|at| Corner {
            at,
            // What lies away from the tracks matters less, so it is looked at less closely.
            detail: bar.copper.thickness() * super::panels::CORNER + away(at) / 10.0,
        }));
    }
}

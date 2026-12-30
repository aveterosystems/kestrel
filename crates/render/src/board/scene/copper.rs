//! Pads, vias and zones as solids, with their holes.

use std::f64::consts::PI;

use ecad_model::*;

use super::collect::{Collected, Poly, drawn};
use crate::{
    board::layers::{copper_mask, exists, is_copper},
    flat::{
        palette::{Palette, THROUGH, VIAS},
        prims::{Class, Ink, Prim},
    },
    geometry::{self, Solid},
};

/// How wide the darker rim of a via is, in nanometres.
const VIA_RIM: f64 = 0.035e6;

/// Pads with a hole that are narrower than this look like vias.
const SMALL: Nm = 7 * MM / 10;

/// Whether a pad with a hole is there for its hole and not for a pin.
pub(crate) fn is_small(pad: &Pad) -> bool {
    pad.drill.is_some() && pad.size.0.min(pad.size.1) < SMALL
}

impl Collected {
    pub(super) fn pad(&mut self, pad: &Pad, place: &Placement, board: &Board) {
        let mask = copper_mask(board, pad.layers);
        let bare = pad.kind == PadKind::Unplated && pad.drill.is_some_and(|d| d.0 >= pad.size.0 && d.1 >= pad.size.1);
        if mask != 0 && !bare {
            let through = pad.drill.is_some() || mask.count_ones() > 1;
            let own = pad.layers.iter().find(|&l| is_copper(board, l) && !through);
            // The holes under a chip are vias in all but name.
            let rings = if is_small(pad) { VIAS } else { THROUGH };
            let layer = own.map_or(rings, |l| l.0 as usize);
            self.net = pad.net;
            for (layers, pad) in pad.looks(pad.layers) {
                let mask = copper_mask(board, layers);
                if mask != 0 && is_small(&pad) && matches!(pad.shape, PadShape::Circle) {
                    self.rim(geometry::pad_centre(&pad, place), pad.size.0, mask);
                }
                if mask != 0 {
                    // One on a single layer is dimmed with that, and once is enough.
                    let mask = if own.is_some() { u32::MAX } else { mask };
                    self.solids(&geometry::pad(&pad, place, (0, 0)), Class::Pad, layer, mask);
                }
            }
            self.net = NetId::NONE;
        }
        for l in pad.layers.iter() {
            let pad = pad.on(l);
            if let Some(grow) = margin(&pad, l, board) {
                let solids = geometry::pad(&pad, place, grow);
                self.solids(&solids, drawn(board, l), l.0 as usize, u32::MAX);
            }
        }
        if let Some(hole) = geometry::pad_hole(pad, place) {
            self.pad_hole(&hole, bare, is_small(pad));
        }
        self.back_drills(
            place.apply(pad.at),
            pad.machining.as_deref(),
            Class::Pad,
            THROUGH,
            u32::MAX,
        );
    }

    /// A darker line just inside the edge of a via that is this wide.
    fn rim(&mut self, at: Point, size: Nm, mask: u32) {
        let radius = size as f64 / 2.0;
        let r = (VIA_RIM / 2.0).min(radius / 4.0);
        let line = Solid::Arc {
            c: at,
            radius: radius - r,
            mid: 0.0,
            half: PI,
            r,
            back: false,
        };
        if let Some(prim) = Prim::new(&line, Class::Via, VIAS, self.origin) {
            self.mark(Ink {
                prim: Prim { mask, ..prim },
                colour: Palette::ViaRim as u32,
                ..Default::default()
            });
        }
    }

    /// A ring as wide as each back drill, half in the colour of the layer it starts at and half in that of the last
    /// layer it takes, as KiCad draws it.
    fn back_drills(&mut self, at: Point, machining: Option<&Machining>, class: Class, layer: usize, mask: u32) {
        let drills = machining.into_iter().flat_map(|m| m.back_drills.iter().flatten());
        for drill in drills.collect::<Vec<_>>() {
            let radius = drill.width as f64 / 2.0;
            for (on, up) in [(drill.span.0, -1.0), (drill.span.1, 1.0)] {
                let arc = Solid::Arc {
                    c: at,
                    radius,
                    mid: up * PI / 2.0,
                    half: PI / 2.0,
                    r: radius / 8.0,
                    back: false,
                };
                if let Some(prim) = Prim::new(&arc, class, layer, self.origin) {
                    self.mark(Ink {
                        prim: Prim { mask, ..prim },
                        colour: on.0 as u32,
                        ..Default::default()
                    });
                }
            }
        }
    }

    /// `bare` holes have no copper round them, so they get an outline. Those of `small` pads look like those of vias.
    fn pad_hole(&mut self, hole: &Solid, bare: bool, small: bool) {
        let Some(prim) = Prim::new(hole, Class::Pad, THROUGH, self.origin) else {
            return;
        };
        let hole = if small { Palette::ViaHole } else { Palette::Hole };
        let ink = Ink {
            prim,
            colour: hole as u32,
            ..Default::default()
        };
        self.mark(ink);
        if bare {
            self.mark(Ink {
                colour: Palette::Faint as u32,
                line: 1.0,
                ..ink
            });
        }
    }

    pub(super) fn via(&mut self, v: &Via, board: &Board) {
        let mask = copper_mask(board, v.pads);
        let r = v.size as f64 / 2.0;
        self.net = v.net;
        for (layers, size) in v.sizes() {
            let mask = copper_mask(board, LayerSet(layers.0 & v.pads.0));
            if mask != 0 {
                self.solids(&[Solid::disc(v.at, size as f64 / 2.0)], Class::Via, VIAS, mask);
            }
        }
        self.net = NetId::NONE;
        for l in (0..board.layers.len().min(128) as u8).map(LayerId) {
            let layer = &board.layers[l.0 as usize];
            if layer.kind == LayerKind::Mask && board.is_bare(v, layer.side) {
                let size = v.size_on(l) + 2 * board.limits.mask_margin;
                self.solids(
                    &[Solid::disc(v.at, size.max(0) as f64 / 2.0)],
                    Class::Graphic,
                    l.0 as usize,
                    u32::MAX,
                );
            }
        }
        let hole = v.drill as f64 / 2.0;
        let mut ink = |solid: Solid, colour| {
            let prim = Prim::new(&solid, Class::Via, VIAS, self.origin).map(|p| Prim { mask, ..p });
            if let Some(prim) = prim {
                self.mark(Ink {
                    prim,
                    colour,
                    ..Default::default()
                });
            }
        };
        let whole = (board.copper().next(), board.copper().last());
        if (Some(v.span.0), Some(v.span.1)) != whole {
            // The upper half of the ring takes the colour of its first layer, the lower half that of its last.
            let (mid, wide) = ((r + hole) / 2.0, (r - hole) / 2.0 * 0.6);
            for (layer, up) in [(v.span.0, -1.0), (v.span.1, 1.0)] {
                let arc = Solid::Arc {
                    c: v.at,
                    radius: mid,
                    mid: up * PI / 2.0,
                    half: PI / 2.0 - 0.35,
                    r: wide / 2.0,
                    back: false,
                };
                ink(arc, layer.0 as u32);
            }
        }
        if hole > 0.0 {
            ink(Solid::disc(v.at, hole), Palette::ViaHole as u32);
        }
        self.rim(v.at, v.size, mask);
        self.back_drills(v.at, v.machining.as_deref(), Class::Via, VIAS, mask);
    }

    /// `own` is its place among the zones of the board itself, whose fills can be lit.
    pub(super) fn zone(&mut self, z: &Zone, own: Option<u32>, board: &Board) {
        for (i, f) in (0..).zip(&z.fills).filter(|(_, f)| exists(board, f.layer)) {
            let class = if z.teardrop {
                // It is part of its track, not an area.
                Class::Track
            } else if is_copper(board, f.layer) {
                Class::Area
            } else {
                drawn(board, f.layer)
            };
            self.polys.push(Poly {
                rings: self.local(std::slice::from_ref(&f.outline)),
                cut: vec![],
                class,
                layer: f.layer.0 as usize,
                fill: own.map(|zone| (z.net, (zone, i))),
                mask: u32::MAX,
                owner: self.owner,
                net: z.net,
            });
        }
        if !z.teardrop {
            self.zone_edge(z);
        }
    }

    /// The border of a zone, with hatching inside when it keeps things out.
    fn zone_edge(&mut self, z: &Zone) {
        let pitch = MM / 2;
        let hatch = if z.keepout.is_some() {
            geometry::hatch_lines(&z.outline, &[1], pitch)
        } else {
            vec![]
        };
        for l in z.layers.iter() {
            let line = |(a, b), size| {
                let solid = Solid::Line { a, b, r: 0.0 };
                let prim = Prim::new(&solid, Class::Outline, l.0 as usize, self.origin);
                prim.map(|p| Prim { e: size, ..p })
            };
            let border = z.outline.iter().flat_map(|r| geometry::edges(r));
            let border = border.map(|s| line(s, 0.0));
            let lines: Vec<_> = border
                .chain(hatch.iter().map(|&s| line(s, pitch as f32 / 2.0)))
                .collect();
            lines.into_iter().for_each(|p| self.prim(p));
        }
    }
}

/// How much larger than its copper a pad is on another layer. `None` on copper itself.
fn margin(pad: &Pad, l: LayerId, board: &Board) -> Option<(Nm, Nm)> {
    Some(match board.layers.get(l.0 as usize)?.kind {
        LayerKind::Copper(_) => return None,
        LayerKind::Mask => {
            let m = pad.mask_margin.unwrap_or(board.limits.mask_margin);
            (m, m)
        }
        LayerKind::Paste => {
            let m = pad.paste_margin.unwrap_or(board.limits.paste_margin);
            let ratio = pad.paste_ratio.unwrap_or(board.limits.paste_ratio);
            let side = |s: Nm| m + (s as f64 * ratio).round() as Nm;
            (side(pad.size.0), side(pad.size.1))
        }
        _ => (0, 0),
    })
}

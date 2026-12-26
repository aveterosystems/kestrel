//! Tracks, straight and curved.

use ecad_model::{Arc3, Fill, LayerId, LineStyle, NetId, Nm, Point, Shape, ShapeKind, Track, TrackShape};

use super::items::Items;
use super::reader::Reader;
use crate::Node;
use crate::values::{first_length, point};

impl<'a> Reader<'a> {
    pub fn track(&self, node: Node<'a>, items: &mut Items<'a>) {
        let notes = &mut items.notes;
        let (mut start, mut mid, mut end) = (None, None, None);
        let (mut width, mut net, mut locked) = (0, NetId::NONE, false);
        let (mut layer, mut mask, mut mask_margin) = (None, None, None);
        for word in node.args() {
            match word.word() {
                b"start" => start = point(word),
                b"mid" => mid = point(word),
                b"end" => end = point(word),
                b"width" => width = first_length(word).unwrap_or(0),
                b"layer" => layer = self.layers.of_item(Some(word), node, notes),
                b"layers" => (layer, mask) = self.layers.drawn_and_mask(word),
                b"net" => net = self.nets.find(word, notes),
                b"locked" => locked = word.is_on(),
                b"solder_mask_margin" => mask_margin = first_length(word),
                _ => notes.unknown(word),
            }
        }
        let (Some(start), Some(end)) = (start, end) else {
            notes.problem("a track without both ends", node);
            return;
        };
        let arc = mid.and_then(|mid| arc_as_kicad_draws_it(Arc3 { start, mid, end }));
        let shape = arc.map_or(TrackShape::Line { start, end }, TrackShape::Arc);
        let Some(layer) = layer.filter(|&l| self.layers.is_copper(l)) else {
            notes.problem("a track that isn't on a copper layer", node);
            return;
        };
        let track = Track {
            shape,
            width,
            layer,
            net,
            locked,
            src: Some(node.id()),
        };
        items.tracks.push(track);
        if let Some(mask) = mask {
            let margin = mask_margin.unwrap_or(self.mask_margin);
            items.shapes.push(mask_opening(&track, mask, margin));
        }
    }
}

/// The line that takes the mask off a track.
fn mask_opening(track: &Track, mask: LayerId, margin: Nm) -> Shape {
    Shape {
        kind: match track.shape {
            TrackShape::Line { start, end } => ShapeKind::Line { start, end },
            TrackShape::Arc(arc) => ShapeKind::Arc(arc),
        },
        width: (track.width + 2 * margin).max(0),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: mask,
        net: NetId::NONE,
        src: track.src,
    }
}

/// The arc KiCad makes of three points. `None` for a straight one.
///
/// When the middle lies past one of the ends, KiCad still takes the short way between the ends.
/// Ported from `PCB_ARC::GetAngle` in KiCad's `pcbnew/pcb_track.cpp`.
/// Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.
fn arc_as_kicad_draws_it(arc: Arc3) -> Option<Arc3> {
    let sweep = arc.sweep()?;
    let turn = std::f64::consts::TAU;
    let to_mid = (arc.mid.y as f64 - sweep.cy).atan2(arc.mid.x as f64 - sweep.cx) - sweep.from;
    let shortest = |angle: f64| angle - (angle / turn).round() * turn;
    let by = shortest(to_mid) + shortest(sweep.by - to_mid);
    if (by - sweep.by).abs() < 1.0 {
        return Some(arc);
    }
    let (sin, cos) = (sweep.from + by / 2.0).sin_cos();
    let mid = Point::new(
        (sweep.cx + sweep.radius * cos).round() as Nm,
        (sweep.cy + sweep.radius * sin).round() as Nm,
    );
    Some(Arc3 { mid, ..arc })
}

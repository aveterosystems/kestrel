//! The pads and vias that can have teardrops, their copper on each layer, the tracks that run out of them and the
//! teardrops they have.

use std::collections::HashMap;

use ecad_edit::Anchor;
use ecad_model::{Board, LayerId, LayerSet, NetId, Nm, Pad, PadKind, PadShape, Placement, Point, Teardrop, TrackShape};

use super::outline::{circle, contains, encloses, pad_ring};
use super::shape::{Entry, Target};

/// A pad or via of a net.
#[derive(Clone, Debug)]
pub(crate) struct Spot {
    pub anchor: Anchor,
    pub net: NetId,
    /// The copper layers it has copper on.
    pub layers: LayerSet,
    pub teardrop: Teardrop,
    pub kind: Kind,
    /// Where it is, which for a pad is where its hole is, as KiCad takes it.
    pub centre: Point,
    widths: Vec<(LayerSet, Nm)>,
    pad: Option<(Pad, Placement)>,
}

/// What a spot is, as the board setup chooses what gets teardrops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Via,
    ThroughPad,
    SurfacePad,
}

/// Every via and pad of a net that has copper.
pub(crate) fn spots(board: &Board) -> Vec<Spot> {
    let copper: LayerSet = board.copper().collect();
    let vias = board.vias.iter().enumerate().filter(|(_, v)| v.net != NetId::NONE);
    let mut all: Vec<Spot> = vias
        .map(|(n, v)| Spot {
            anchor: Anchor::Via(n as u32),
            net: v.net,
            layers: v.pads,
            teardrop: v.teardrop,
            kind: Kind::Via,
            centre: v.at,
            widths: v.sizes().collect(),
            pad: None,
        })
        .collect();
    for (f, part) in board.footprints.iter().enumerate() {
        for (p, pad) in part.pads.iter().enumerate() {
            let layers = LayerSet(pad.layers.0 & copper.0);
            if pad.net == NetId::NONE || pad.kind == PadKind::Unplated || layers.0 == 0 {
                continue;
            }
            let kind = if pad.kind == PadKind::Through {
                Kind::ThroughPad
            } else {
                Kind::SurfacePad
            };
            all.push(Spot {
                anchor: Anchor::Pad(f as u32, p as u32),
                net: pad.net,
                layers,
                teardrop: pad.teardrop,
                kind,
                centre: part.place.apply(pad.at),
                widths: Vec::new(),
                pad: Some((pad.clone(), part.place)),
            });
        }
    }
    all
}

impl Spot {
    /// Whether KiCad takes it as round on a layer: every via, and pads that are circles.
    pub fn is_round(&self, layer: LayerId) -> bool {
        let Some((pad, _)) = &self.pad else { return true };
        let pad = pad.on(layer);
        match pad.shape {
            PadShape::Circle => true,
            PadShape::Oval => pad.size.0 == pad.size.1,
            _ => false,
        }
    }

    /// Its width on a layer, or the shorter side of a pad.
    pub fn width(&self, layer: LayerId) -> Nm {
        match &self.pad {
            Some((pad, _)) => {
                let size = pad.on(layer).size;
                size.0.min(size.1)
            }
            None => self.widths.iter().find(|(l, _)| l.contains(layer)).map_or(0, |w| w.1),
        }
    }

    /// Its copper on a layer as a convex ring, as KiCad makes the teardrop from. `None` for a pad of its own shape.
    pub fn ring(&self, layer: LayerId) -> Option<Vec<Point>> {
        if self.is_round(layer) {
            return Some(circle(self.centre, self.width(layer) as f64 / 2.0));
        }
        let (pad, place) = self.pad.as_ref()?;
        pad_ring(&pad.on(layer), place)
    }
}

/// A track that runs out of a spot on one layer, by its place in the board's list.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Meeting {
    pub layer: LayerId,
    pub entry: Entry,
}

/// The straight tracks of a spot's net with one end in its copper and the other outside.
pub(crate) fn meetings(board: &Board, by_net: &HashMap<NetId, Vec<usize>>, spot: &Spot) -> Vec<(usize, Meeting)> {
    let mut found = Vec::new();
    for &n in by_net.get(&spot.net).into_iter().flatten() {
        let track = &board.tracks[n];
        let TrackShape::Line { start, end } = track.shape else {
            continue;
        };
        if !spot.layers.contains(track.layer) {
            continue;
        }
        let Some(ring) = spot.ring(track.layer) else { continue };
        let entry = match (contains(&ring, start), contains(&ring, end)) {
            (true, false) => (start, end),
            (false, true) => (end, start),
            _ => continue,
        };
        found.push((
            n,
            Meeting {
                layer: track.layer,
                entry: Entry {
                    inside: entry.0,
                    outside: entry.1,
                    width: track.width,
                },
            },
        ));
    }
    found
}

/// The straight tracks of each net, by their place in the board's list.
pub(crate) fn tracks_by_net(board: &Board) -> HashMap<NetId, Vec<usize>> {
    let mut by_net: HashMap<NetId, Vec<usize>> = HashMap::new();
    for (n, track) in board.tracks.iter().enumerate() {
        by_net.entry(track.net).or_default().push(n);
    }
    by_net
}

/// The spot as the shape of a teardrop needs it on one layer.
pub(crate) fn target<'a>(spot: &Spot, layer: LayerId, ring: &'a [Point]) -> Target<'a> {
    Target {
        ring,
        centre: spot.centre,
        round: spot.is_round(layer),
        width: spot.width(layer),
        reach: ring.iter().map(|p| p.distance(spot.centre)).fold(0.0, f64::max),
    }
}

/// Whether KiCad makes a teardrop for this track at all, by `TEARDROP_MANAGER::UpdateTeardrops`.
pub(crate) fn is_wanted(board: &Board, spot: &Spot, meeting: &Meeting, t: &Teardrop) -> bool {
    let width = spot.width(meeting.layer) as f64;
    let track = meeting.entry.width;
    let too_wide = (t.max_width > 0 && track >= t.max_width)
        || track as f64 >= width * t.width_ratio
        || track as f64 >= width * t.filter_ratio;
    !too_wide && (t.in_areas || !in_same_area(board, spot, meeting))
}

/// The teardrops that are on the copper of a spot, by their place in the board's list.
pub(crate) fn teardrops_of(board: &Board, spot: &Spot) -> Vec<u32> {
    let rings: Vec<(LayerId, Vec<Point>)> = spot
        .layers
        .iter()
        .filter_map(|layer| Some((layer, spot.ring(layer)?)))
        .collect();
    let is_on = |zone: &ecad_model::Zone| {
        rings.iter().any(|(layer, ring)| {
            zone.layers.contains(*layer) && zone.outline.iter().flatten().any(|&p| contains(ring, p))
        })
    };
    let zones = board.zones.iter().enumerate();
    zones
        .filter(|(_, z)| z.teardrop && z.net == spot.net && is_on(z))
        .map(|(n, _)| n as u32)
        .collect()
}

/// shortcut: one piece of an area of the net that holds both the spot and the far end of the track stands for
/// KiCad's test that one island joins both; upgrade if a teardrop goes missing beside an area.
fn in_same_area(board: &Board, spot: &Spot, meeting: &Meeting) -> bool {
    let areas = board
        .zones
        .iter()
        .filter(|z| !z.teardrop && z.keepout.is_none() && z.net == spot.net && z.layers.contains(meeting.layer));
    let pieces = areas.flat_map(|z| z.fills.iter().filter(|f| f.layer == meeting.layer));
    pieces
        .into_iter()
        .any(|f| encloses(&f.outline, spot.centre) && encloses(&f.outline, meeting.entry.outside))
}

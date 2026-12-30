//! Finds what can be named on a board, and where there is room for it.

use std::{cmp::Reverse, collections::HashMap};

use ecad_model::*;
use rayon::prelude::*;

use super::{Labels, PadName, PartName, TrackName, ViaName, letters::letters};
use crate::{
    board::{
        Item,
        index::Index,
        items::{bounds, pad_solids, solids},
        scene::{Owner, is_small},
    },
    geometry,
    mesh::local,
};

/// Words that are needed, each once. Those of the nets come first, in their own order.
struct Names {
    all: Vec<String>,
    place: HashMap<String, u32>,
}

impl Names {
    fn place(&mut self, name: &str) -> u32 {
        *self.place.entry(name.to_owned()).or_insert_with(|| {
            self.all.push(name.to_owned());
            self.all.len() as u32 - 1
        })
    }
}

impl Labels {
    pub(crate) fn build(board: &Board, index: &Index, origin: Point) -> Self {
        let mut names = Names {
            all: net_names(board),
            place: HashMap::new(),
        };
        let (mut parts, mut pads) = (vec![], vec![]);
        for (i, f) in (0..).zip(board.footprints.iter()) {
            parts.extend(part_name(i, f, board, origin, &mut names));
            pads.extend(pad_names(i, f, board, index, origin, &mut names));
        }
        let vias = via_names(board, origin, &mut names);
        let colon = names.place(" : ");
        parts.sort_by_key(|p| Reverse(p.pads));
        pads.sort_by(|a, b| b.size[0].min(b.size[1]).total_cmp(&a.size[0].min(a.size[1])));

        let letters_in = |n: &String| n.chars().filter(|c| !c.is_whitespace()).collect::<Vec<_>>();
        let (set, picture, size) = letters(names.all.iter().flat_map(letters_in).collect());
        Self {
            picture,
            size,
            words: names.all.iter().map(|n| set.set(n)).collect(),
            tracks: track_names(board, index, origin),
            pads,
            vias,
            parts,
            colon,
            origin,
        }
    }
}

/// The name of each net that is on something here. The rest need no letters.
fn net_names(board: &Board) -> Vec<String> {
    let mut used = vec![false; board.nets.len()];
    let pads = board.footprints.iter().flat_map(|f| &f.pads).map(|p| p.net);
    let vias = board.vias.iter().map(|v| v.net);
    for net in board.tracks.iter().map(|t| t.net).chain(pads).chain(vias) {
        if let Some(used) = used.get_mut(net.0 as usize) {
            *used = true;
        }
    }
    let name = |(n, used): (&Net, bool)| if used { short(&n.name) } else { String::new() };
    board.nets.iter().zip(used).map(name).collect()
}

/// KiCad writes a slash inside a name as `{slash}`, and starts a name with its sheet.
pub(super) fn short(name: &str) -> String {
    let name = name.trim_start_matches('/').rsplit('/').next().unwrap_or(name);
    let name = name.replace("{slash}", "/");
    if name.starts_with("unconnected-(") {
        "NC".into()
    } else {
        name
    }
}

fn part_name(i: u32, f: &Footprint, board: &Board, origin: Point, names: &mut Names) -> Option<PartName> {
    let area = part_area(f, board);
    if area.is_empty() || f.pads.is_empty() || f.reference().is_empty() {
        return None;
    }
    let field = f.properties.iter().find(|p| &*p.name == "Reference");
    let printed = field.and_then(|p| p.text.as_ref()).filter(|t| t.visible);
    Some(PartName {
        of: Owner::of(Item::Footprint(i)),
        uuid: f.uuid.clone(),
        min: local(area.min, origin),
        max: local(area.max, origin),
        side: f.side,
        word: names.place(f.reference()),
        pads: f.pads.len(),
        printed: printed.map(|t| (t.layer, t.style.size.1 as f32)),
    })
}

/// The box around a part's pads and its body.
fn part_area(f: &Footprint, board: &Board) -> Rect {
    let mut out = vec![];
    f.pads.iter().for_each(|p| out.extend(pad_solids(p, &f.place)));
    let fab = |l: LayerId| board.layers.get(l.0 as usize).is_some_and(|l| l.kind == LayerKind::Fab);
    f.shapes
        .iter()
        .filter(|s| fab(s.layer))
        .for_each(|s| geometry::shape(s, &f.place, &mut out));
    bounds(&out)
}

fn pad_names(i: u32, f: &Footprint, board: &Board, index: &Index, origin: Point, names: &mut Names) -> Vec<PadName> {
    let mut out = vec![];
    let boxes: Vec<Rect> = (0..f.pads.len())
        .into_par_iter()
        .map(|k| bounds(&solids(board, Item::Pad(i, k as u32))))
        .collect();
    let area = |r: Rect| (r.max.x - r.min.x) as f64 * (r.max.y - r.min.y) as f64;
    let mut same: HashMap<&str, Vec<usize>> = HashMap::new();
    for (k, p) in f.pads.iter().enumerate() {
        same.entry(&p.number).or_default().push(k);
    }
    for (k, p) in f.pads.iter().enumerate() {
        let r = boxes[k];
        if p.kind == PadKind::Unplated || p.number.is_empty() || r.is_empty() || is_small(p) {
            continue;
        }
        let same = &same[&*p.number];
        // The number goes in the hole, which need not be in the middle, and may belong to
        // another pad of the same number under this one.
        let middle = geometry::pad_centre(p, &f.place);
        let drilled = |k: usize| {
            let hole = geometry::pad_hole(&f.pads[k], &f.place)?.bounds();
            (!hole.is_empty()).then_some(hole)
        };
        let hole = drilled(k).or_else(|| {
            let under = same.iter().filter_map(|&o| drilled(o));
            // A hole that is small beside the pad leaves room to write on the copper.
            under
                .filter(|h| h.contains(middle) && area(*h) > 0.05 * area(r))
                .max_by(|a, b| area(*a).total_cmp(&area(*b)))
        });
        let centre = hole.map_or(middle, |b| {
            Point::new(b.min.x.midpoint(b.max.x), b.min.y.midpoint(b.max.y))
        });
        // Holes under a chip share its large pad's number, so one label does for the pile.
        let hidden = same.iter().any(|&o| {
            let shared = f.pads[o].layers.0 & p.layers.0 != 0;
            o != k && shared && boxes[o].contains(centre) && (area(boxes[o]), k) > (area(r), o)
        });
        if !hidden {
            out.push(PadName {
                of: Owner::of(Item::Footprint(i)),
                at: local(centre, origin),
                size: [(r.max.x - r.min.x) as f32, (r.max.y - r.min.y) as f32],
                has_vias: hole.is_none() && has_vias(&r, f, i, index),
                hole: hole.map_or(0.0, |h| (h.max.x - h.min.x).min(h.max.y - h.min.y) as f32),
                layers: p.layers,
                number: names.place(&p.number),
                net: p.net.0,
            });
        }
    }
    out
}

/// Whether a pad has vias in it, or holes of its own part that look like them.
fn has_vias(pad: &Rect, f: &Footprint, part: u32, index: &Index) -> bool {
    index.near(pad).any(|e| match e.item {
        Item::Via(_) => true,
        Item::Pad(of, k) => of == part && is_small(&f.pads[k as usize]),
        _ => false,
    })
}

/// Largest first.
fn via_names(board: &Board, origin: Point, names: &mut Names) -> Vec<ViaName> {
    let number = |l: LayerId| board.copper().position(|c| c == l).map_or(0, |i| i + 1);
    let name = |(i, v): (u32, &Via)| ViaName {
        of: Owner::of(Item::Via(i)),
        at: local(v.at, origin),
        radius: v.size as f32 / 2.0,
        layers: v.pads,
        span: names.place(&format!("{}-{}", number(v.span.0), number(v.span.1))),
        net: v.net.0,
    };
    let mut out: Vec<ViaName> = (0..).zip(board.vias.iter()).map(name).collect();
    out.sort_by(|a, b| b.radius.total_cmp(&a.radius));
    out
}

/// By layer, widest first.
fn track_names(board: &Board, index: &Index, origin: Point) -> Vec<Vec<TrackName>> {
    let name = |(i, t): (usize, &Track)| {
        let TrackShape::Line { start, end } = t.shape else {
            // A bend is too short to hold a name.
            return None;
        };
        let known = t.net != NetId::NONE && (t.net.0 as usize) < board.nets.len();
        (known && start.distance(end) > 2.0 * t.width as f64).then(|| {
            let name = TrackName {
                of: Owner::of(Item::Track(i as u32)),
                a: local(start, origin),
                b: local(end, origin),
                width: t.width as f32,
                net: t.net.0,
                free: free(board, index, t, start, end),
            };
            (t.layer.0 as usize, name)
        })
    };
    let named: Vec<_> = board.tracks.par_iter().enumerate().filter_map(name).collect();
    let mut out: Vec<Vec<TrackName>> = board.layers.iter().map(|_| vec![]).collect();
    for (layer, t) in named {
        if let Some(l) = out.get_mut(layer) {
            l.push(t);
        }
    }
    out.iter_mut()
        .for_each(|l| l.sort_by(|a, b| b.width.total_cmp(&a.width)));
    out
}

/// The stretches of a track that no pad or via lies over.
fn free(board: &Board, index: &Index, t: &Track, a: Point, b: Point) -> Vec<(f32, f32)> {
    let len = a.distance(b);
    let r = t.width as f64 * 0.4;
    let area = Rect::around([a, b]).grown(t.width / 2);
    let covered = |e: &crate::board::index::Entry| {
        let c = Point::new(
            e.bounds.min.x.midpoint(e.bounds.max.x),
            e.bounds.min.y.midpoint(e.bounds.max.y),
        );
        // Only the part of it that comes within reach of the letters counts.
        let size = match e.item {
            Item::Via(i) => board.vias[i as usize].size_on(t.layer) as f64 / 2.0,
            _ => c.distance(e.bounds.max),
        };
        let near = size + r - geometry::line_distance(c, a, b);
        let mid = geometry::along(c, a, b);
        let reach = c.distance(e.bounds.max) / len;
        (near > 0.0).then_some((mid - reach, mid + reach))
    };
    let mut taken: Vec<(f64, f64)> = index
        .near(&area)
        .filter(|e| matches!(e.item, Item::Pad(..) | Item::Via(_)) && e.layers.contains(t.layer))
        .filter_map(covered)
        .collect();
    taken.sort_by(|p, q| p.0.total_cmp(&q.0));
    let mut out = vec![];
    let mut from = 0.0;
    for (lo, hi) in taken.into_iter().chain([(1.0, 1.0)]) {
        if lo > from {
            out.push((from as f32, lo as f32));
        }
        from = from.max(hi);
    }
    out
}

//! Pads, vias, tracks and zones against the Gerber file of each copper layer.

use std::collections::{HashMap, HashSet};
use std::path::Path;

use ecad_kicad::LoadedBoard;
use ecad_model::*;

use crate::common::files;
use crate::gerber::Gerber;
use crate::outlines::{Dot, Line, area, find, half, line, pad_dots, reach, shape_lines};
use crate::{compare, differ};

#[test]
#[ignore = "needs the corpus and KiCad"]
fn copper_is_where_kicad_plots_it() {
    // KiCad refuses the first. The model has one size for all layers of a pad or via, which the next
    // four need. KiCad gives new nets to copper that touches a pad of another net, as in the last two.
    let known = [
        "c4_motherboard",
        "issue24758",
        "padstacks_complex",
        "stonehenge",
        "8851_HW-U1-VCU118",
        "issue25670",
    ];
    compare(&["gerbers", "-o", "{}"], &known, compare_copper);
}

/// What stands in the way of calling a board and its Gerber files the same.
fn compare_copper(loaded: &LoadedBoard, folder: &Path) -> Vec<String> {
    let board = &loaded.board;
    let last = board.copper().count();
    let mut wrong = Vec::new();
    for id in board.copper() {
        let name = &board.layers[id.0 as usize].name;
        let ending = match id.0 as usize + 1 {
            1 => "gtl".into(),
            n if n == last => "gbl".into(),
            n => format!("g{}", n - 1),
        };
        let file = files(&[folder.to_owned()], |f| f.ends_with(&format!(".{ending}")));
        let Some(file) = file.first() else {
            wrong.push(format!("no Gerber file for {name}"));
            continue;
        };
        let layer = CopperLayer {
            board,
            id,
            plotted: Gerber::read(file),
        };
        let mut say = |what: String| wrong.push(format!("{name}: {what}"));
        layer.compare_pads(&mut say);
        layer.compare_vias(&mut say);
        layer.compare_tracks(&mut say);
        layer.compare_zones(&mut say);
    }
    wrong
}

/// The place of a pad, how far it reaches each way, and its net.
type PadCopper = (Point, [f64; 16], String);

/// Pads by reference and number.
type PlottedPads = HashMap<(String, String), Vec<PadCopper>>;

/// One copper layer of a board, and what KiCad plotted for it.
struct CopperLayer<'a> {
    board: &'a Board,
    id: LayerId,
    plotted: Gerber,
}

impl CopperLayer<'_> {
    fn net(&self, net: NetId) -> String {
        self.board.nets[net.0 as usize].name.to_string()
    }

    fn compare_pads(&self, say: &mut impl FnMut(String)) {
        let mut theirs = self.plotted_pads();
        let mut pads = 0;
        for f in self.board.footprints.iter() {
            for pad in f.pads.iter().filter(|p| p.layers.contains(self.id)) {
                self.take_pad(f, pad, &mut theirs, say);
                pads += 1;
            }
        }
        // An area with no place may be a drawing in a footprint.
        // A pad of several pieces may be written as one area and its anchor.
        let anchors = self.custom_pads();
        theirs
            .values_mut()
            .for_each(|v| v.retain(|(at, ..)| *at != Point::ZERO && !anchors.contains(at)));
        let left: usize = theirs.values().map(Vec::len).sum();
        if left > 0 {
            let some: Vec<_> = theirs
                .iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, _)| k)
                .take(3)
                .collect();
            say(format!("{left} pads too few of {pads}, such as {some:?}"));
        }
    }

    fn plotted_pads(&self) -> PlottedPads {
        let mut pads = PlottedPads::new();
        for f in &self.plotted.flashes {
            let Some(pad) = &f.pad else { continue };
            let moved: Vec<Dot> = f.dots.iter().map(|(p, r)| (*p + f.at.0, *r)).collect();
            let one = (f.at.0, reach(&moved), f.net.clone());
            pads.entry(pad.clone()).or_default().push(one);
        }
        for (r, _) in &self.plotted.regions {
            let Some(pad) = &r.pad else { continue };
            let one = (Point::ZERO, reach(&r.dots), r.net.clone());
            pads.entry(pad.clone()).or_default().push(one);
        }
        pads
    }

    /// Takes a pad out of what was plotted, or says that it is not there.
    fn take_pad(&self, footprint: &Footprint, pad: &Pad, theirs: &mut PlottedPads, say: &mut impl FnMut(String)) {
        let at = footprint.place.apply(pad.at);
        let dots: Vec<Dot> = pad_dots(pad).into_iter().map(|(p, r)| (p + at, r)).collect();
        let mine = reach(&dots);
        // On inner layers only the footprint is named.
        let inner = self.board.layers[self.id.0 as usize].side == Side::Inner;
        let number = if inner { String::new() } else { pad.number.to_string() };
        let key = (footprint.reference().to_owned(), number);
        let same = theirs.get_mut(&key).and_then(|list| {
            let close = |(_, r, n): &PadCopper| {
                (*n == self.net(pad.net) || n.is_empty()) && mine.iter().zip(r).all(|(a, b)| (a - b).abs() < 5500.0)
            };
            let n = list.iter().position(close)?;
            Some(list.swap_remove(n))
        });
        if same.is_none() {
            let left = theirs.get(&key).map(|l| {
                l.iter()
                    .map(|(p, r, n)| (*p, r[0], r[4], n.clone()))
                    .collect::<Vec<_>>()
            });
            say(format!(
                "pad {key:?} at {at:?} {:?} {} {} on {} is not there: {left:?}",
                pad.shape,
                mine[0],
                mine[4],
                self.net(pad.net)
            ));
        }
    }

    /// Where the pads of several pieces are.
    fn custom_pads(&self) -> HashSet<Point> {
        let footprints = self.board.footprints.iter();
        let custom = |p: &&Pad| matches!(p.shape, PadShape::Custom { .. });
        footprints
            .flat_map(|f| f.pads.iter().filter(custom).map(|p| f.place.apply(p.at)))
            .collect()
    }

    /// Vias are the flashes that belong to no pad.
    fn compare_vias(&self, say: &mut impl FnMut(String)) {
        let key = |at: Point, d: f64, net: String| (at, d.round() as i64, net);
        let vias = self.board.vias.iter();
        let mut mine: Vec<_> = vias
            .filter(|v| v.pads.contains(self.id) && v.size > 0)
            .map(|v| key(v.at, v.size as f64, self.net(v.net)))
            .collect();
        let flashes = self.plotted.flashes.iter();
        let mut theirs: Vec<_> = flashes
            .filter(|f| f.pad.is_none())
            .map(|f| key(f.at.0, f.dots[0].1 * 2.0, f.net.clone()))
            .collect();
        differ(&mut mine, &mut theirs, "vias", say);
    }

    /// Tracks are the drawn lines with a net. The line may run either way.
    fn compare_tracks(&self, say: &mut impl FnMut(String)) {
        let mut mine = self.track_lines();
        let mut theirs = self.plotted.lines_of_no_pad();
        mine.sort();
        theirs.sort();
        let extra: Vec<_> = mine.iter().filter(|m| !find(m, &theirs)).collect();
        // Lines without a net may be text.
        let missing: Vec<_> = theirs
            .iter()
            .filter(|t| !t.0.is_empty() && t.1 > 0 && !find(t, &mine))
            .collect();
        if !extra.is_empty() || !missing.is_empty() {
            say(format!(
                "{} of {} tracks are not in KiCad's file ({:?}), and {} are missing ({:?})",
                extra.len(),
                mine.len(),
                extra.first(),
                missing.len(),
                missing.first()
            ));
        }
    }

    /// The tracks of the layer, and the lines of the shapes that have a net.
    fn track_lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        for t in self.board.tracks.iter().filter(|t| t.layer == self.id) {
            let (a, b, middle) = match t.shape {
                // KiCad draws a track without length as a round filled in with short lines.
                TrackShape::Line { start, end } if start == end => continue,
                TrackShape::Line { start, end } => (start, end, None),
                TrackShape::Arc(a) => (a.start, a.end, half(&a)),
            };
            lines.push(line(a, b, middle, t.width, self.net(t.net)));
        }
        let shapes = self.board.shapes.iter();
        let drawn = |s: &&Shape| s.fill == Fill::None || !matches!(s.kind, ShapeKind::Polygon(_));
        for s in shapes
            .filter(|s| s.layer == self.id && s.net != NetId::NONE)
            .filter(drawn)
        {
            let sides = shape_lines(&s.kind).into_iter();
            lines.extend(sides.map(|(a, b, middle)| line(a, b, middle, s.width, self.net(s.net))));
        }
        lines
    }

    /// Zones are compared by how much copper each net gets from them.
    fn compare_zones(&self, say: &mut impl FnMut(String)) {
        for (net, (mine, theirs)) in self.areas_by_net() {
            // Copper without a net may be text or a picture as well.
            let over = if net.is_empty() {
                mine - theirs
            } else {
                (mine - theirs).abs()
            };
            if over > 0.001 + theirs * 1e-4 {
                say(format!("{mine:.4} mm² of zone for {net}, not {theirs:.4}"));
            }
        }
    }

    /// The filled area of each net, here and in KiCad's file.
    fn areas_by_net(&self) -> HashMap<String, (f64, f64)> {
        let mut areas: HashMap<String, (f64, f64)> = HashMap::new();
        let in_footprints = self.board.footprints.iter().flat_map(|f| &f.zones);
        for z in self.board.zones.iter().chain(in_footprints) {
            for fill in z.fills.iter().filter(|f| f.layer == self.id) {
                // KiCad takes the net off an area that joins nothing.
                let net = if fill.island { String::new() } else { self.net(z.net) };
                areas.entry(net).or_default().0 += area(&fill.outline);
            }
        }
        let shapes = self.board.shapes.iter();
        for s in shapes.filter(|s| s.layer == self.id && s.fill == Fill::Solid) {
            areas.entry(self.net(s.net)).or_default().0 += match &s.kind {
                ShapeKind::Polygon(p) => area(&p[0]),
                ShapeKind::Rect { a, b, .. } => area(&[*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)]),
                _ => 0.0,
            };
        }
        for (r, a) in self.plotted.regions.iter().filter(|r| r.0.pad.is_none()) {
            areas.entry(r.net.clone()).or_default().1 += a;
        }
        areas
    }
}

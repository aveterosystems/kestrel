//! The board's copper, and what a straight cut meets of it.

use std::collections::{HashMap, HashSet};

use ecad_model::{Board, LayerId, NetId, Point, Rect, TrackShape};

/// Tracks further from parallel than this, as a cosine, cross the cut rather than run beside it.
const PARALLEL: f64 = 0.866;

/// From one place on a cut to another, in nanometres from the track's middle.
pub(super) type Span = [f64; 2];

/// Whether a net's tracks can be looked at as lines. They cannot if its filled areas hold more
/// copper than they do, as those of a power net do. Such tracks only join areas and pads.
pub fn is_line(board: &Board, net: NetId) -> bool {
    let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
    let ours = zones.filter(|z| z.net == net && z.keepout.is_none() && !z.teardrop);
    // An area that was never filled still says what the net is for.
    let sizes = ours.map(|z| match z.fills.as_slice() {
        [] => z.outline.iter().map(|o| area(o)).sum(),
        fills => fills.iter().map(|f| area(&f.outline)).sum::<f64>(),
    });
    let tracks = board.tracks.iter().filter(|t| t.net == net);
    let lengths = tracks.map(|t| match &t.shape {
        TrackShape::Line { start, end } => start.distance(*end) * t.width as f64,
        TrackShape::Arc(arc) => arc.length() * t.width as f64,
    });
    sizes.sum::<f64>() <= lengths.sum()
}

fn area(outline: &[Point]) -> f64 {
    let ends = outline.iter().zip(outline.iter().cycle().skip(1));
    let twice: f64 = ends
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum();
    twice.abs() / 2.0
}

/// A closed outline of a copper area.
struct Ring {
    net: NetId,
    /// Only widens the end of a track of its own net.
    teardrop: bool,
    bounds: Rect,
    points: Vec<Point>,
}

struct Stroke {
    net: NetId,
    ends: [Point; 2],
    width: f64,
}

pub(super) struct BoardCopper {
    areas: HashMap<LayerId, Vec<Ring>>,
    strokes: HashMap<LayerId, Vec<Stroke>>,
    /// Nets with a filled area. Their tracks carry return current too.
    grounds: HashSet<NetId>,
}

/// Tracks beside a cut's own.
pub(super) struct Beside {
    /// Those that carry return current, joined.
    pub grounds: Vec<Span>,
    pub signals: Vec<(NetId, Span)>,
}

/// A line across the board. Both directions have a length of one.
#[derive(Clone, Copy)]
pub(super) struct Ruler {
    pub at: Point,
    pub along: [f64; 2],
}

impl Ruler {
    /// How far a point is along the track, and across it.
    fn place(&self, p: Point) -> [f64; 2] {
        let (x, y) = ((p.x - self.at.x) as f64, (p.y - self.at.y) as f64);
        let [dx, dy] = self.along;
        [x * dx + y * dy, x * dy - y * dx]
    }

    /// Where a line between two points crosses the cut. A point on the cut counts as past it.
    fn crossing(&self, a: Point, b: Point) -> Option<f64> {
        let ([s0, u0], [s1, u1]) = (self.place(a), self.place(b));
        ((s0 < 0.0) != (s1 < 0.0)).then(|| u0 - s0 * (u1 - u0) / (s1 - s0))
    }

    fn bounds(&self, reach: f64) -> Rect {
        let (x, y) = ((self.along[1] * reach) as i64, (self.along[0] * reach) as i64);
        Rect::around([self.at + Point::new(x, -y), self.at + Point::new(-x, y)])
    }
}

impl BoardCopper {
    pub fn new(board: &Board) -> Self {
        let mut areas: HashMap<LayerId, Vec<Ring>> = HashMap::new();
        let mut grounds = HashSet::new();
        let mut add = |layer: LayerId, net: NetId, teardrop: bool, points: Vec<Point>| {
            let bounds = Rect::around(points.iter().copied());
            areas.entry(layer).or_default().push(Ring {
                net,
                teardrop,
                bounds,
                points,
            });
        };
        let zones = board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones));
        for zone in zones.filter(|z| z.keepout.is_none()) {
            for fill in &zone.fills {
                add(fill.layer, zone.net, zone.teardrop, fill.outline.clone());
            }
            if !zone.teardrop && !zone.fills.is_empty() {
                grounds.insert(zone.net);
            }
        }
        let drawn = board.copper().collect::<HashSet<_>>();
        for shape in board.shapes.iter().filter(|s| drawn.contains(&s.layer)) {
            let mut rings = Vec::new();
            crate::copper::shape(shape, &mut rings);
            rings
                .into_iter()
                .for_each(|ring| add(shape.layer, shape.net, false, ring));
        }
        let mut strokes: HashMap<LayerId, Vec<Stroke>> = HashMap::new();
        for track in board.tracks.iter() {
            let points = match &track.shape {
                TrackShape::Line { start, end } => vec![*start, *end],
                TrackShape::Arc(arc) => arc.flatten(5000),
            };
            let on_layer = strokes.entry(track.layer).or_default();
            on_layer.extend(points.windows(2).map(|w| Stroke {
                net: track.net,
                ends: [w[0], w[1]],
                width: track.width as f64,
            }));
        }
        Self {
            areas,
            strokes,
            grounds,
        }
    }

    /// Areas on a layer that a cut meets within its reach, of one net or of all others. Those that
    /// overlap are joined.
    pub fn areas(&self, ruler: &Ruler, layer: LayerId, reach: f64, own: bool, net: NetId) -> Vec<Span> {
        let near = ruler.bounds(reach);
        let mut out = Vec::new();
        let rings = self.areas.get(&layer).into_iter().flatten();
        let wanted = |r: &&Ring| if own { r.net == net } else { r.net != net && !r.teardrop };
        for ring in rings.filter(wanted).filter(|r| r.bounds.intersects(&near)) {
            let ends = ring.points.iter().zip(ring.points.iter().cycle().skip(1));
            let mut cuts: Vec<f64> = ends.filter_map(|(&a, &b)| ruler.crossing(a, b)).collect();
            cuts.sort_by(f64::total_cmp);
            out.extend(cuts.as_chunks::<2>().0);
        }
        within(out, reach)
    }

    /// Tracks of other nets that run beside a cut's own.
    pub fn beside(&self, ruler: &Ruler, layer: LayerId, reach: f64, net: NetId) -> Beside {
        let near = ruler.bounds(reach);
        let (mut grounds, mut signals) = (Vec::new(), Vec::new());
        for stroke in self.strokes.get(&layer).into_iter().flatten().filter(|s| s.net != net) {
            let [a, b] = stroke.ends;
            if !Rect::around([a, b]).grown(stroke.width as i64).intersects(&near) {
                continue;
            }
            let Some(middle) = ruler.crossing(a, b) else { continue };
            let ([s0, u0], [s1, u1]) = (ruler.place(a), ruler.place(b));
            let cosine = (s1 - s0).abs() / (s1 - s0).hypot(u1 - u0);
            if cosine < PARALLEL || middle.abs() > reach {
                continue;
            }
            let half = stroke.width / 2.0 / cosine;
            let span = [middle - half, middle + half];
            if self.grounds.contains(&stroke.net) {
                grounds.push(span);
            } else {
                signals.push((stroke.net, span));
            }
        }
        Beside {
            grounds: within(grounds, reach),
            signals,
        }
    }
}

/// Spans in order, joined where they overlap, and only as far as the reach.
pub(super) fn within(mut spans: Vec<Span>, reach: f64) -> Vec<Span> {
    spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Vec<Span> = Vec::new();
    for [from, to] in spans {
        let (from, to) = (from.max(-reach), to.min(reach));
        match out.last_mut() {
            _ if to <= from => {}
            Some(last) if last[1] >= from => last[1] = last[1].max(to),
            _ => out.push([from, to]),
        }
    }
    out
}

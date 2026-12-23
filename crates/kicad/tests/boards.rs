//! Boards in the model against what KiCad makes of the same files.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

mod common;

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::{LoadedBoard, load_board};
use ecad_model::*;

/// A round dot, or with no radius a corner. Shapes are compared by the outline round their dots.
type Dot = (Point, f64);

/// How far dots reach in 16 directions.
fn reach(dots: &[Dot]) -> [f64; 16] {
    std::array::from_fn(|n| {
        let (s, c) = (n as f64 * std::f64::consts::TAU / 16.0).sin_cos();
        let far = dots.iter().map(|(p, r)| p.x as f64 * c + p.y as f64 * s + r);
        far.fold(f64::MIN, f64::max)
    })
}

#[derive(Default, Clone)]
struct Drawn {
    net: String,
    /// Reference and pad number.
    pad: Option<(String, String)>,
    /// Its two ends and its middle.
    at: (Point, Point, Point),
    dots: Vec<Dot>,
}

/// What a Gerber file from KiCad draws, with y pointing down again.
#[derive(Default)]
struct Gerber {
    flashes: Vec<Drawn>,
    lines: Vec<Drawn>,
    /// Pads, or areas by net.
    regions: Vec<(Drawn, f64)>,
}

fn area(p: &[Point]) -> f64 {
    let twice: i128 = (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.x as i128 * b.y as i128 - b.x as i128 * a.y as i128
        })
        .sum();
    twice.unsigned_abs() as f64 / 2e12
}

impl Gerber {
    fn lines_of_no_pad(&self) -> Vec<Line> {
        let lines = self.lines.iter().filter(|l| l.pad.is_none());
        lines
            .map(|l| {
                let width = (l.dots[0].1 * 2.0).round() as i64;
                line(l.at.0, l.at.1, Some(l.at.2), width, l.net.clone())
            })
            .collect()
    }

    fn read(path: &Path) -> Self {
        let text = std::fs::read_to_string(path).unwrap();
        let mut out = Self::default();
        let mut macros: HashMap<String, Vec<String>> = HashMap::new();
        let mut open: Option<String> = None;
        let mut apertures: HashMap<String, Vec<Dot>> = HashMap::new();
        let (mut net, mut pad, mut tool, mut at) = (String::new(), None, String::new(), Point::ZERO);
        let mut region: Option<Vec<Point>> = None;
        let mut clockwise = false;
        for line in text.lines() {
            if let Some(name) = &open {
                // A part of a macro may run over several lines and ends with a star.
                let parts = macros.get_mut(name).unwrap();
                parts.last_mut().unwrap().push_str(line.trim_end_matches(['%', '*']));
                if line.ends_with('*') {
                    parts.push(String::new());
                } else if line.ends_with('%') {
                    open = None;
                }
                continue;
            }
            let body = line.trim_matches('%').trim_end_matches('*');
            if let Some(name) = body.strip_prefix("AM") {
                macros.insert(name.into(), vec![String::new()]);
                open = Some(name.into());
            } else if let Some(def) = body.strip_prefix("ADD") {
                let split = def.find(|c: char| !c.is_ascii_digit()).unwrap();
                let (kind, values) = def[split..].split_once(',').unwrap_or((&def[split..], ""));
                let values: Vec<f64> = values.split('X').filter_map(|v| v.parse().ok()).collect();
                apertures.insert(format!("D{}", &def[..split]), aperture(kind, &values, &macros));
            } else if let Some(name) = body.strip_prefix("TO.N,") {
                net = unescape(name).replace("N/C", "");
            } else if let Some(name) = body.strip_prefix("TO.P,") {
                let mut parts = name.split(',').map(unescape);
                pad = Some((parts.next().unwrap(), parts.next().unwrap_or_default()));
            } else if let Some(name) = body.strip_prefix("TO.C,") {
                // On inner layers only the footprint is named.
                pad = Some((unescape(name), String::new()));
            } else if body.starts_with("TD") {
                if body == "TD" || body == "TD.N" {
                    net.clear();
                }
                if matches!(body, "TD" | "TD.P" | "TD.C") {
                    pad = None;
                }
            } else if matches!(body, "G02" | "G03") {
                clockwise = body == "G02";
            } else if body == "G36" {
                region = Some(Vec::new());
            } else if body == "G37" {
                let points = region.take().unwrap();
                let dots = points.iter().map(|&p| (p, 0.0)).collect();
                let drawn = Drawn {
                    net: net.clone(),
                    pad: pad.clone(),
                    dots,
                    ..Default::default()
                };
                out.regions.push((drawn, area(&points)));
            } else if body.starts_with('D') {
                tool = body.into();
            } else if let Some(op) = body.rfind('D').filter(|_| body.starts_with(['X', 'Y', 'G'])) {
                let value = |axis: char| {
                    let from = body.find(axis)? + 1;
                    let rest = &body[from..];
                    let end = rest
                        .find(|c: char| !c.is_ascii_digit() && c != '-')
                        .unwrap_or(rest.len());
                    rest[..end].parse::<i64>().ok()
                };
                let to = Point::new(value('X').unwrap_or(at.x), value('Y').map_or(at.y, |y| -y));
                let mut middle = Point::new((at.x + to.x) / 2, (at.y + to.y) / 2);
                if let (Some(i), Some(j)) = (value('I'), value('J')) {
                    let centre = at + Point::new(i, -j);
                    let from = ((at - centre).y as f64).atan2((at - centre).x as f64);
                    let by = ((to - centre).y as f64).atan2((to - centre).x as f64) - from;
                    let tau = std::f64::consts::TAU;
                    let by = match clockwise {
                        true => by.rem_euclid(tau),
                        false => by.rem_euclid(tau) - tau,
                    };
                    let r = at.distance(centre);
                    let (s, c) = (from + by / 2.0).sin_cos();
                    middle = centre + Point::new((c * r).round() as i64, (s * r).round() as i64);
                    if let Some(points) = &mut region {
                        let arc = Arc3 {
                            start: at,
                            mid: middle,
                            end: to,
                        };
                        points.extend(arc.flatten(1000));
                    }
                }
                let drawn = |at: (Point, Point, Point), dots: &[Dot]| Drawn {
                    net: net.clone(),
                    pad: pad.clone(),
                    at,
                    dots: dots.to_vec(),
                };
                match (&body[op..], &mut region) {
                    ("D01" | "D02", Some(points)) => points.push(to),
                    ("D01", None) => out.lines.push(drawn((at, to, middle), &apertures[&tool])),
                    ("D03", _) => out.flashes.push(drawn((to, to, to), &apertures[&tool])),
                    _ => {}
                }
                at = to;
            }
        }
        out
    }
}

/// Undoes the `\uXXXX` that Gerber attributes use.
fn unescape(text: &str) -> String {
    let mut parts = text.split("\\u");
    let mut out = parts.next().unwrap().to_owned();
    for p in parts {
        out.push(char::from_u32(u32::from_str_radix(&p[..4], 16).unwrap()).unwrap());
        out.push_str(&p[4..]);
    }
    out
}

/// Its outline as dots round the origin, with y pointing down.
fn aperture(kind: &str, v: &[f64], macros: &HashMap<String, Vec<String>>) -> Vec<Dot> {
    let dot = |x: f64, y: f64, d: f64| (Point::mm(x, -y), d / 2.0 * 1e6);
    match kind {
        "C" => vec![dot(0.0, 0.0, v[0])],
        "R" => vec![
            dot(v[0] / 2.0, v[1] / 2.0, 0.0),
            dot(-v[0] / 2.0, v[1] / 2.0, 0.0),
            dot(v[0] / 2.0, -v[1] / 2.0, 0.0),
            dot(-v[0] / 2.0, -v[1] / 2.0, 0.0),
        ],
        "O" => {
            let d = v[0].min(v[1]);
            let (x, y) = ((v[0] - d) / 2.0, (v[1] - d) / 2.0);
            vec![dot(x, y, d), dot(-x, -y, d)]
        }
        _ => {
            let mut dots = Vec::new();
            for line in &macros[kind] {
                let value = |t: &str| -> f64 {
                    let one = |t: &str| {
                        t.strip_prefix('$')
                            .map_or_else(|| t.parse().unwrap(), |n| v[n.parse::<usize>().unwrap() - 1])
                    };
                    t.split('+').map(one).sum()
                };
                if line.is_empty() || line.starts_with("0 ") {
                    continue;
                }
                let n: Vec<f64> = line.split(',').map(value).collect();
                let turn = |(p, r): Dot, by: f64| (p.rotated(by), r);
                match n[0] as i64 {
                    1 => dots.push(turn(dot(n[3], n[4], n[2]), n.get(5).copied().unwrap_or(0.0))),
                    4 => {
                        let by = n[n.len() - 1];
                        dots.extend(
                            n[3..n.len() - 1]
                                .chunks_exact(2)
                                .map(|p| turn(dot(p[0], p[1], 0.0), by)),
                        );
                    }
                    20 => dots.extend([dot(n[3], n[4], 0.0), dot(n[5], n[6], 0.0)].map(|d| turn(d, n[7]))),
                    21 => {
                        let (x, y) = (n[2] / 2.0, n[3] / 2.0);
                        let c = [(x, y), (-x, y), (x, -y), (-x, -y)];
                        dots.extend(c.map(|(x, y)| turn(dot(n[4] + x, n[5] + y, 0.0), n[6])));
                    }
                    other => panic!("aperture part {other}"),
                }
            }
            dots
        }
    }
}

/// The outline of a drawn shape as dots.
fn shape_dots(s: &Shape) -> Vec<Dot> {
    let r = s.width as f64 / 2.0;
    let points = match &s.kind {
        ShapeKind::Line { start, end } => vec![*start, *end],
        ShapeKind::Arc(a) => a.flatten(1000),
        ShapeKind::Circle { centre, radius } => return vec![(*centre, *radius as f64 + r)],
        ShapeKind::Rect { a, b, .. } => vec![*a, *b, Point::new(a.x, b.y), Point::new(b.x, a.y)],
        ShapeKind::Polygon(p) => p[0].clone(),
        ShapeKind::Bezier(p) => p.to_vec(),
    };
    points.into_iter().map(|p| (p, r)).collect()
}

/// The copper of a pad as dots, relative to its hole and turned as on the board.
fn pad_dots(pad: &Pad) -> Vec<Dot> {
    let (w, h) = (pad.size.0 as f64 / 2.0, pad.size.1 as f64 / 2.0);
    let short = w.min(h) * 2.0;
    let corners = |x: f64, y: f64, r: f64| {
        [(-x, -y), (x, -y), (x, y), (-x, y)]
            .map(|(x, y)| (Point::new(x.round() as i64, y.round() as i64), r))
            .to_vec()
    };
    let dots = match &pad.shape {
        PadShape::Circle => vec![(Point::ZERO, w)],
        PadShape::Rect => corners(w, h, 0.0),
        PadShape::Oval => corners(w - short / 2.0, h - short / 2.0, short / 2.0),
        PadShape::RoundRect { ratio } => corners(w - short * ratio, h - short * ratio, short * ratio),
        PadShape::Trapezoid { delta } => {
            let (dx, dy) = (delta.x as f64 / 2.0, delta.y as f64 / 2.0);
            [
                (-w - dy, h + dx),
                (-w + dy, -h - dx),
                (w - dy, -h + dx),
                (w + dy, h - dx),
            ]
            .map(|(x, y)| (Point::new(x.round() as i64, y.round() as i64), 0.0))
            .to_vec()
        }
        PadShape::Chamfered {
            ratio,
            round,
            corners: cut,
        } => {
            let mut dots = Vec::new();
            for (n, (x, y)) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
                .into_iter()
                .enumerate()
            {
                let at = |dx: f64, dy: f64| Point::new((x * (w - dx)).round() as i64, (y * (h - dy)).round() as i64);
                if cut[n] {
                    dots.extend([(at(short * ratio, 0.0), 0.0), (at(0.0, short * ratio), 0.0)]);
                } else {
                    let r = short * round;
                    dots.push((at(r, r), r));
                }
            }
            dots
        }
        PadShape::Custom { rect, parts } => {
            let mut dots = if *rect {
                corners(w, h, 0.0)
            } else {
                vec![(Point::ZERO, w)]
            };
            dots.extend(parts.iter().flat_map(shape_dots));
            dots
        }
    };
    dots.into_iter()
        .map(|(p, r)| ((p + pad.offset).rotated(pad.angle), r))
        .collect()
}

/// Net, width, both ends and the middle. Sorted lists of these are searched by [`find`].
type Line = (String, i64, Point, Point, Point);

fn line(a: Point, b: Point, middle: Option<Point>, width: i64, net: String) -> Line {
    let straight = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
    (net, width, a.min(b), a.max(b), middle.unwrap_or(straight))
}

fn half(a: &Arc3) -> Option<Point> {
    let s = a.sweep()?;
    let (y, x) = (s.from + s.by / 2.0).sin_cos();
    Some(Point::new((s.cx + s.radius * x) as i64, (s.cy + s.radius * y) as i64))
}

/// Whether a line is in a sorted list, whichever way round.
fn find(one: &Line, list: &[Line]) -> bool {
    // KiCad works the ends of an arc out again, which moves them a little.
    const NEAR: i64 = 200;
    let near = |a: Point, b: Point, by: i64| (a - b).x.abs() < by && (a - b).y.abs() < by;
    let before = |x: i64| list.partition_point(|o| (&o.0, o.1, o.2.x) < (&one.0, one.1, x));
    // The two ends of an upright arc may change places.
    let ends = |o: &Line| {
        (near(o.2, one.2, NEAR) && near(o.3, one.3, NEAR)) || (near(o.2, one.3, NEAR) && near(o.3, one.2, NEAR))
    };
    list[before(one.2.x - NEAR)..before(one.2.x + NEAR)]
        .iter()
        .any(|o| ends(o) && near(o.4, one.4, 2000))
}

/// The lines and arcs of an outline. Rounded corners and curves are left out.
fn shape_lines(kind: &ShapeKind) -> Vec<(Point, Point, Option<Point>)> {
    let round = |p: &[Point]| (0..p.len()).map(|n| (p[n], p[(n + 1) % p.len()], None)).collect();
    match kind {
        ShapeKind::Line { start, end } => vec![(*start, *end, None)],
        ShapeKind::Arc(a) => vec![(a.start, a.end, half(a))],
        ShapeKind::Rect { a, b, radius: 0 } => round(&[*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)]),
        ShapeKind::Polygon(p) => round(&p[0]),
        ShapeKind::Circle { centre, radius } => {
            let at = |x, y| *centre + Point::new(x * radius, y * radius);
            vec![
                (at(-1, 0), at(1, 0), Some(at(0, 1))),
                (at(-1, 0), at(1, 0), Some(at(0, -1))),
            ]
        }
        ShapeKind::Rect { .. } | ShapeKind::Bezier(_) => Vec::new(),
    }
}

/// What stands in the way of calling a board and its Gerber files the same.
fn compare_copper(loaded: &LoadedBoard, folder: &Path) -> Vec<String> {
    let board = &loaded.board;
    let mut wrong = Vec::new();
    for id in board.copper() {
        let n = id.0 as usize + 1;
        let last = board.copper().count();
        let ending = match n {
            1 => "gtl".into(),
            n if n == last => "gbl".into(),
            n => format!("g{}", n - 1),
        };
        let file = files(&[folder.to_owned()], |f| f.ends_with(&format!(".{ending}")));
        let Some(file) = file.first() else {
            wrong.push(format!("no Gerber file for {}", board.layers[id.0 as usize].name));
            continue;
        };
        let g = Gerber::read(file);
        let name = &board.layers[id.0 as usize].name;
        let net = |n: NetId| board.nets[n.0 as usize].name.to_string();
        let inner = board.layers[id.0 as usize].side == Side::Inner;
        let mut say = |what: String| wrong.push(format!("{name}: {what}"));

        // Pads, by reference and number.
        let mut theirs: HashMap<(String, String), Vec<(Point, [f64; 16], String)>> = HashMap::new();
        for f in g.flashes.iter().filter(|f| f.pad.is_some()) {
            let moved: Vec<Dot> = f.dots.iter().map(|(p, r)| (*p + f.at.0, *r)).collect();
            theirs
                .entry(f.pad.clone().unwrap())
                .or_default()
                .push((f.at.0, reach(&moved), f.net.clone()));
        }
        for (r, _) in g.regions.iter().filter(|r| r.0.pad.is_some()) {
            theirs
                .entry(r.pad.clone().unwrap())
                .or_default()
                .push((Point::ZERO, reach(&r.dots), r.net.clone()));
        }
        let mut pads = 0;
        for f in board.footprints.iter() {
            for pad in f.pads.iter().filter(|p| p.layers.contains(id)) {
                let at = f.place.apply(pad.at);
                let dots: Vec<Dot> = pad_dots(pad).into_iter().map(|(p, r)| (p + at, r)).collect();
                let mine = reach(&dots);
                let number = if inner { String::new() } else { pad.number.to_string() };
                let key = (f.reference().to_owned(), number);
                let same = theirs.get_mut(&key).and_then(|list| {
                    let close = |(_, r, n): &(Point, [f64; 16], String)| {
                        (*n == net(pad.net) || n.is_empty()) && mine.iter().zip(r).all(|(a, b)| (a - b).abs() < 5500.0)
                    };
                    let n = list.iter().position(close)?;
                    Some(list.swap_remove(n))
                });
                pads += 1;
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
                        net(pad.net)
                    ));
                }
            }
        }
        // An area with no place may be a drawing in a footprint.
        // A pad of several pieces may be written as one area and its anchor.
        let anchors: HashSet<Point> = board
            .footprints
            .iter()
            .flat_map(|f| {
                f.pads
                    .iter()
                    .filter(|p| matches!(p.shape, PadShape::Custom { .. }))
                    .map(|p| f.place.apply(p.at))
            })
            .collect();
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

        // Vias are the flashes that belong to no pad.
        let key = |at: Point, d: f64, net: String| (at, d.round() as i64, net);
        let mut mine: Vec<_> = board
            .vias
            .iter()
            .filter(|v| v.pads.contains(id) && v.size > 0)
            .map(|v| key(v.at, v.size as f64, net(v.net)))
            .collect();
        let mut theirs: Vec<_> = g
            .flashes
            .iter()
            .filter(|f| f.pad.is_none())
            .map(|f| key(f.at.0, f.dots[0].1 * 2.0, f.net.clone()))
            .collect();
        differ(&mut mine, &mut theirs, "vias", &mut say);

        // Tracks are the drawn lines with a net. The line may run either way.
        // KiCad draws a track without length as a round filled in with short lines.
        let mut mine = Vec::new();
        for t in board.tracks.iter().filter(|t| t.layer == id) {
            let (a, b, middle) = match t.shape {
                TrackShape::Line { start, end } if start == end => continue,
                TrackShape::Line { start, end } => (start, end, None),
                TrackShape::Arc(a) => (a.start, a.end, half(&a)),
            };
            mine.push(line(a, b, middle, t.width, net(t.net)));
        }
        let drawn = |s: &&Shape| s.fill == Fill::None || !matches!(s.kind, ShapeKind::Polygon(_));
        for s in board
            .shapes
            .iter()
            .filter(|s| s.layer == id && s.net != NetId::NONE)
            .filter(drawn)
        {
            let lines = shape_lines(&s.kind).into_iter();
            mine.extend(lines.map(|(a, b, middle)| line(a, b, middle, s.width, net(s.net))));
        }
        let mut theirs = g.lines_of_no_pad();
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

        // Zones are compared by how much copper each net gets from them.
        let mut areas: HashMap<String, (f64, f64)> = HashMap::new();
        for z in board.zones.iter().chain(board.footprints.iter().flat_map(|f| &f.zones)) {
            for fill in z.fills.iter().filter(|f| f.layer == id) {
                // KiCad takes the net off an area that joins nothing.
                let net = if fill.island { String::new() } else { net(z.net) };
                areas.entry(net).or_default().0 += area(&fill.outline);
            }
        }
        for s in board.shapes.iter().filter(|s| s.layer == id && s.fill == Fill::Solid) {
            areas.entry(net(s.net)).or_default().0 += match &s.kind {
                ShapeKind::Polygon(p) => area(&p[0]),
                ShapeKind::Rect { a, b, .. } => area(&[*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)]),
                _ => 0.0,
            };
        }
        for (r, a) in g.regions.iter().filter(|r| r.0.pad.is_none()) {
            areas.entry(r.net.clone()).or_default().1 += a;
        }
        for (net, (mine, theirs)) in areas {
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
    wrong
}

fn differ<T: Ord + std::fmt::Debug>(mine: &mut Vec<T>, theirs: &mut Vec<T>, what: &str, say: &mut impl FnMut(String)) {
    mine.sort();
    theirs.sort();
    // KiCad joins or drops what lies exactly on top of something else.
    mine.dedup();
    theirs.dedup();
    let extra: Vec<_> = mine.iter().filter(|m| theirs.binary_search(m).is_err()).collect();
    let missing: Vec<_> = theirs.iter().filter(|t| mine.binary_search(t).is_err()).collect();
    if !extra.is_empty() || !missing.is_empty() {
        say(format!(
            "{} of {} {what} are not in KiCad's file ({:?}), and {} are missing ({:?})",
            extra.len(),
            mine.len(),
            extra.first(),
            missing.len(),
            missing.first()
        ));
    }
}

/// Compares every board in the corpus with what KiCad exports from it. `export` holds what follows
/// `kicad-cli pcb export`, and `{}` in it is a folder to write to. Boards in `known` may differ.
fn compare(export: &[&str], known: &[&str], check: impl Fn(&LoadedBoard, &Path) -> Vec<String> + Sync) {
    let c = corpus();
    let only = std::env::var("ONLY").unwrap_or_default();
    let all = files(&[c.join("demos"), c.join("qa/data/pcbnew")], |n| {
        n.ends_with(".kicad_pcb") && n.contains(&only)
    });
    let (checked, off) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    each(&all, |path| {
        let Ok(loaded) = load_board(path) else { return };
        let (folder, copy) = copy_of(path);
        let out = folder.0.join("out");
        std::fs::create_dir(&out).unwrap();
        let mut args = vec!["pcb".to_owned(), "export".into()];
        args.extend(export.iter().map(|a| a.replace("{}", out.to_str().unwrap())));
        args.push(copy.to_str().unwrap().into());
        let args: Vec<&str> = args.iter().map(String::as_str).collect();
        let wrong = if kicad(&args) {
            checked.fetch_add(1, Relaxed);
            check(&loaded, &out)
        } else {
            vec!["KiCad cannot read it".into()]
        };
        if !wrong.is_empty() {
            off.lock().unwrap().push((shown(path), wrong));
        }
    });
    let off = off.into_inner().unwrap();
    println!("{} boards compared, {} differ", checked.into_inner(), off.len());
    for (path, wrong) in &off {
        println!("{path}: {}", wrong.len());
        for w in wrong.iter().take(6) {
            println!("    {}", w.chars().take(420).collect::<String>());
        }
    }
    let new = off.iter().filter(|(path, _)| !known.iter().any(|k| path.contains(k)));
    assert_eq!(new.count(), 0, "boards differ from KiCad");
}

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

/// The name KiCad gives a layer in a file name.
fn in_file_name(layer: &Layer) -> String {
    let name = layer.title.as_deref().unwrap_or(&layer.name);
    let name = match name {
        "Dwgs.User" => "User_Drawings",
        "Cmts.User" => "User_Comments",
        "Eco1.User" => "User_Eco1",
        "Eco2.User" => "User_Eco2",
        other => other,
    };
    name.replace("Adhes", "Adhesive")
        .replace("SilkS", "Silkscreen")
        .replace("CrtYd", "Courtyard")
        .replace(['.', ' ', '/'], "_")
}

/// The file for a layer, such as `a-F_Fab.gbr`.
fn layer_file(folder: &Path, layer: &Layer) -> Option<PathBuf> {
    // Old boards that name a layer after itself keep that name.
    let names = [in_file_name(layer), layer.name.replace('.', "_")];
    let is = |f: &str| names.iter().any(|n| f.starts_with(&format!("a-{n}.")));
    files(&[folder.to_owned()], is).pop()
}

fn compare_drawings(loaded: &LoadedBoard, folder: &Path, checked: &AtomicUsize) -> Vec<String> {
    let board = &loaded.board;
    let mut wrong = Vec::new();
    for (n, layer) in board.layers.iter().enumerate() {
        let shapes = board.shapes.iter().map(|s| (None, s));
        let inside = board
            .footprints
            .iter()
            .flat_map(|f| f.shapes.iter().map(move |s| (Some(f.place), s)));
        let on: Vec<_> = shapes.chain(inside).filter(|(_, s)| s.layer.0 as usize == n).collect();
        if on.is_empty() || matches!(layer.kind, LayerKind::Copper(_)) {
            continue;
        }
        // KiCad joins all openings in the mask when it has a smallest width.
        if layer.kind == LayerKind::Mask && board.limits.mask_min_width > 0 {
            continue;
        }
        // Not every board has every layer switched on for plotting.
        let Some(file) = layer_file(folder, layer) else {
            continue;
        };
        checked.fetch_add(on.len(), Relaxed);
        let g = Gerber::read(&file);
        let mut theirs: Vec<Line> = g.lines_of_no_pad();
        // Drawings name their footprint, as pads do.
        theirs.extend(g.lines.iter().filter(|l| l.pad.is_some()).map(|l| {
            let width = (l.dots[0].1 * 2.0).round() as i64;
            line(l.at.0, l.at.1, Some(l.at.2), width, String::new())
        }));
        theirs.iter_mut().for_each(|l| l.0.clear());
        theirs.sort();
        let areas: Vec<_> = g.regions.iter().map(|(r, a)| (reach(&r.dots), a)).collect();
        for (place, s) in on {
            let put = |p: Point| place.map_or(p, |place| place.apply(p));
            let mut lines = shape_lines(&s.kind);
            if s.fill != Fill::None
                && let ShapeKind::Polygon(p) = &s.kind
            {
                let mine: Vec<Dot> = p[0].iter().map(|p| (put(*p), 0.0)).collect();
                let mine = (reach(&mine), area(&p[0]));
                if mine.1 < 1e-4 {
                    continue;
                }
                let same = |(r, a): &([f64; 16], &f64)| {
                    (mine.1 - **a).abs() < 1e-4 + mine.1 * 1e-2
                        && r.iter().zip(mine.0).all(|(a, b)| (a - b).abs() < 6000.0)
                };
                if s.fill == Fill::Solid && !areas.iter().any(same) {
                    wrong.push(format!("{}: area at {:?} {}", layer.name, put(p[0][0]), mine.1));
                }
            }
            // KiCad joins the sides of a filled outline anew, so only its area is compared. The lines of
            // a dimension stop at its text.
            let whole = matches!(s.kind, ShapeKind::Circle { .. } | ShapeKind::Polygon(_));
            let measure = |src| loaded.tree.node(src).is_some_and(|n| n.head() == b"dimension");
            if (whole && s.fill != Fill::None)
                || s.src.is_some_and(measure)
                || s.width == 0
                || s.style != LineStyle::Solid
            {
                lines.clear();
            }
            for (a, b, middle) in lines {
                let one = match (&s.kind, middle) {
                    // KiCad always starts circles at their left and right.
                    (ShapeKind::Circle { centre, .. }, Some(m)) => {
                        let by = put(*centre) - *centre;
                        line(a + by, b + by, Some(m + by), s.width, String::new())
                    }
                    _ => line(put(a), put(b), middle.map(put), s.width, String::new()),
                };
                if a.distance(b) > 100.0 && !find(&one, &theirs) {
                    wrong.push(format!("{}: {one:?} of {:?}", layer.name, s.kind));
                }
            }
        }
    }
    wrong
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn drawings_are_where_kicad_plots_them() {
    let checked = AtomicUsize::new(0);
    // KiCad refuses the first. The second has an outline with a curved side, which the model holds as
    // short lines. The third takes the mask openings out of the silkscreen when it is plotted.
    let known = ["c4_motherboard", "api_kitchen_sink", "issue22475"];
    compare(&["gerbers", "-o", "{}"], &known, |b, f| {
        compare_drawings(b, f, &checked)
    });
    println!("{checked:?} shapes");
}

/// The lines of a CSV file without its first, cut into fields.
fn rows(path: &Path) -> Vec<Vec<String>> {
    let text = std::fs::read_to_string(path).unwrap();
    let mut rows = vec![vec![String::new()]];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' => quoted = !quoted,
            ',' if !quoted => rows.last_mut().unwrap().push(String::new()),
            '\n' if !quoted => rows.push(vec![String::new()]),
            c => rows.last_mut().unwrap().last_mut().unwrap().push(c),
        }
    }
    rows.retain(|r| r.len() > 1);
    rows.remove(0);
    rows
}

fn nm(mm: &str) -> i64 {
    (mm.parse::<f64>().unwrap() * 1e6).round() as i64
}

fn compare_places(loaded: &LoadedBoard, folder: &Path) -> Vec<String> {
    let mut mine: Vec<_> = loaded
        .board
        .footprints
        .iter()
        .filter(|f| !f.flags.not_in_positions)
        .map(|f| {
            let turned = (f.place.angle * 1e3).round() as i64;
            let side = if f.side == Side::Bottom { "bottom" } else { "top" };
            let name = f.library.split_once(':').map_or(&*f.library, |(_, n)| n);
            let plain = |s: &str| s.replace(['"', '\n'], "");
            (
                plain(f.reference()),
                plain(f.value()),
                name.to_owned(),
                f.place.at,
                turned.rem_euclid(360_000),
                side,
            )
        })
        .collect();
    let theirs = rows(&folder.join("a.csv"));
    let mut theirs: Vec<_> = theirs
        .iter()
        .map(|r| {
            let turned = (r[5].parse::<f64>().unwrap() * 1e3).round() as i64;
            let side = if r[6] == "bottom" { "bottom" } else { "top" };
            (
                r[0].clone(),
                r[1].clone(),
                r[2].clone(),
                Point::new(nm(&r[3]), -nm(&r[4])),
                turned.rem_euclid(360_000),
                side,
            )
        })
        .collect();
    let mut wrong = Vec::new();
    differ(&mut mine, &mut theirs, "footprints", &mut |w| wrong.push(w));
    wrong
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn footprints_are_where_kicad_says() {
    let export = [
        "pos", "--format", "csv", "--units", "mm", "--side", "both", "-o", "{}/a.csv",
    ];
    compare(&export, &["c4_motherboard"], compare_places);
}

fn compare_holes(loaded: &LoadedBoard, folder: &Path) -> Vec<String> {
    type Hole = (bool, Nm, Point, Point);
    let (board, mut wrong) = (&loaded.board, Vec::new());
    let mut mine: Vec<Hole> = Vec::new();
    for v in board.vias.iter() {
        mine.push((true, v.drill, v.at, v.at));
    }
    for f in board.footprints.iter() {
        for p in f.pads.iter() {
            let Some((w, h)) = p.drill else { continue };
            let half = Point::new((w - h).max(0) / 2, (h - w).max(0) / 2).rotated(p.angle);
            let at = f.place.apply(p.at);
            let (a, b) = (at + half, at - half);
            mine.push((p.kind != PadKind::Unplated, w.min(h), a.min(b), a.max(b)));
        }
    }
    let mut theirs: Vec<Hole> = Vec::new();
    for file in files(&[folder.to_owned()], |n| n.ends_with(".drl")) {
        let plated = !shown(&file).contains("NPTH");
        let (mut sizes, mut size) = (HashMap::new(), 0);
        for line in std::fs::read_to_string(&file).unwrap().lines() {
            let place = |t: &str| {
                let (x, y) = t[1..].split_once('Y').unwrap();
                Point::new(nm(x), -nm(y))
            };
            if let Some((tool, d)) = line.split_once('C').filter(|_| line.starts_with('T')) {
                sizes.insert(tool.to_owned(), nm(d));
            } else if line.starts_with('T') {
                size = sizes.get(line).copied().unwrap_or(0);
            } else if let Some((a, b)) = line.split_once("G85") {
                let (a, b) = (place(a), place(b));
                theirs.push((plated, size, a.min(b), a.max(b)));
            } else if line.starts_with('X') {
                theirs.push((plated, size, place(line), place(line)));
            }
        }
    }
    // The files give hundredths of a millimetre for sizes and thousandths for places.
    let near = |a: &Hole, b: &Hole| {
        a.0 == b.0
            && (a.1 - b.1).abs() < 1000
            && [a.2 - b.2, a.3 - b.3]
                .iter()
                .all(|d| d.x.abs() < 1100 && d.y.abs() < 1100)
    };
    // KiCad also lists plated pads that have no hole.
    theirs.retain(|h| h.1 > 0);
    mine.retain(|h| h.1 > 1000);
    let mut left = theirs.clone();
    left.sort_by_key(|h| h.2);
    for m in &mine {
        let from = left.partition_point(|h| h.2.x < m.2.x - 1100);
        match left[from..]
            .iter()
            .take_while(|h| h.2.x <= m.2.x + 1100)
            .position(|t| near(m, t))
        {
            Some(n) => {
                left.remove(from + n);
            }
            None => wrong.push(format!("hole {m:?} is not in KiCad's file")),
        }
    }
    if let Some(one) = left.first() {
        wrong.push(format!(
            "{} of {} holes are missing, such as {one:?}",
            left.len(),
            theirs.len()
        ));
    }
    wrong
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn holes_are_where_kicad_drills_them() {
    let export = ["drill", "--excellon-separate-th", "-o", "{}/"];
    // The model has no place for a second hole drilled from the back.
    compare(&export, &["c4_motherboard", "backdrill"], compare_holes);
}

/// Texts with the ends of their strokes, from a drawing KiCad exported.
fn svg_texts(path: &Path) -> Vec<(String, Vec<Point>)> {
    let svg = std::fs::read_to_string(path).unwrap();
    let mut texts = Vec::new();
    for group in svg.split("<g class=\"stroked-text\"><desc>").skip(1) {
        let (text, rest) = group.split_once("</desc>").unwrap();
        let strokes = rest.split_once("</g>").map_or(rest, |(s, _)| s);
        let mut points = Vec::new();
        for path in strokes.split("d=\"").skip(1) {
            let path = path.split('"').next().unwrap();
            for p in path.split(['M', 'L', '\n']) {
                if let Some((x, y)) = p.trim().split_once(' ') {
                    points.push(Point::new(nm(x), nm(y)));
                }
            }
        }
        let text = text
            .replace("&lt;", "<")
            .replace("&gt;", ">")
            .replace("&quot;", "\"")
            .replace("&amp;", "&");
        texts.push((text, points));
    }
    texts
}

/// How far strokes are from where a text of this place, size and alignment has them, in letters.
/// Letters do not fill their boxes, so half a letter is nothing.
fn off_by(strokes: &[Point], at: Point, angle: f64, style: &TextStyle) -> f64 {
    let turned = strokes.iter().map(|p| {
        let p = (*p - at).rotated(-angle);
        Point::new(if style.mirrored { -p.x } else { p.x }, p.y)
    });
    let r = Rect::around(turned);
    let (w, h) = (style.size.0 as f64, style.size.1 as f64);
    let across = match style.h {
        HAlign::Left => r.min.x,
        HAlign::Centre => (r.min.x + r.max.x) / 2,
        HAlign::Right => r.max.x,
    };
    let down = match style.v {
        VAlign::Top => r.min.y,
        VAlign::Middle => (r.min.y + r.max.y) / 2,
        VAlign::Bottom => r.max.y,
    };
    (across as f64 / w).abs().max((down as f64 / h).abs())
}

fn compare_texts(loaded: &LoadedBoard, folder: &Path, checked: &AtomicUsize, worst: &AtomicUsize) -> Vec<String> {
    // KiCad works the text of a dimension out again, always with a full stop and one space.
    let plain = |s: &str| s.replace(',', ".").replace("  ", " ");
    let (board, mut wrong) = (&loaded.board, Vec::new());
    for (n, layer) in board.layers.iter().enumerate() {
        let of_board = board.texts.iter().map(|t| (None, t));
        let of_footprints = board.footprints.iter().flat_map(|f| {
            let own = f.properties.iter().filter_map(|p| p.text.as_ref());
            own.chain(&f.texts).map(move |t| (Some(f), t))
        });
        let on = of_board.chain(of_footprints);
        let on: Vec<_> = on
            .filter(|(_, t)| t.layer.0 as usize == n && t.visible && !t.knockout && t.style.face.is_none())
            .collect();
        let svg = files(&[folder.to_owned()], |f| {
            f == format!("a-{}.svg", in_file_name(layer)) || f == format!("a-{}.svg", layer.name.replace('.', "_"))
        });
        let Some(svg) = svg.first() else { continue };
        let theirs = svg_texts(svg);
        for (f, t) in on {
            let (mut text, mut at) = (t.text.to_string(), t.at);
            if let Some(f) = f {
                at = f.place.apply(at);
                text = text
                    .replace("${REFERENCE}", f.reference())
                    .replace("${VALUE}", f.value());
            }
            if text.contains("${") || text.contains('\n') || text.trim().is_empty() || text.ends_with(' ') {
                continue;
            }
            checked.fetch_add(1, Relaxed);
            let same = theirs.iter().filter(|(s, _)| plain(s) == plain(&text));
            let same = same.map(|(_, p)| off_by(p, at, t.angle, &t.style));
            match same.min_by(f64::total_cmp) {
                Some(by) if by < 0.7 => {
                    worst.fetch_max((by * 1000.0) as usize, Relaxed);
                }
                _ => {
                    let there: Vec<_> = theirs
                        .iter()
                        .filter(|(s, _)| *s == text)
                        .map(|(_, p)| Rect::around(p.iter().copied()))
                        .take(2)
                        .collect();
                    wrong.push(format!(
                        "{}: {text:?} at {at:?} {} {:?} but {there:?}",
                        layer.name, t.angle, t.style
                    ));
                }
            }
        }
    }
    wrong
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn texts_are_where_kicad_draws_them() {
    let layers = "F.SilkS,B.SilkS,F.Fab,B.Fab,F.Cu,B.Cu,Cmts.User,Dwgs.User,Edge.Cuts,User.1,User.2,F.CrtYd,B.CrtYd,F.Mask,B.Mask";
    let export = [
        "svg",
        "--mode-multi",
        "--page-size-mode",
        "0",
        "--exclude-drawing-sheet",
        "-l",
        layers,
        "-o",
        "{}/",
    ];
    let (checked, worst) = (AtomicUsize::new(0), AtomicUsize::new(0));
    // The second has a text box, whose lines are not broken here.
    compare(&export, &["c4_motherboard", "topology_mismatch"], |b, f| {
        compare_texts(b, f, &checked, &worst)
    });
    println!("{checked:?} texts, off by up to {worst:?} thousandths of a letter");
}

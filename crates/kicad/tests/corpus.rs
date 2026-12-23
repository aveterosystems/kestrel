//! Checks against KiCad's own files and KiCad's own answers.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::{Tree, load_board};
use ecad_model::*;

fn corpus() -> PathBuf {
    let set = std::env::var_os("ECAD_CORPUS").map(PathBuf::from);
    set.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"))
        .join("kicad")
}

fn installed() -> PathBuf {
    "/Applications/KiCad/KiCad.app/Contents/SharedSupport".into()
}

/// Every file under `roots` that `wanted` accepts by its name, in a fixed order.
fn files(roots: &[PathBuf], wanted: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = roots.to_vec();
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display())) {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                folders.push(path);
            } else if wanted(&entry.file_name().to_string_lossy()) {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// Runs `work` on every item with one thread per core.
fn each<T: Sync>(items: &[T], work: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| {
                while let Some(item) = items.get(next.fetch_add(1, Relaxed)) {
                    work(item);
                }
            });
        }
    });
}

fn is_kicad(name: &str) -> bool {
    const ENDINGS: &str = ".kicad_pcb .kicad_sch .kicad_sym .kicad_mod .kicad_dru .kicad_wks lib-table";
    ENDINGS.split(' ').any(|e| name.ends_with(e))
}

fn shown(path: &Path) -> String {
    path.display().to_string()
}

#[test]
#[ignore = "needs the corpus"]
fn every_file_comes_back_byte_for_byte() {
    let c = corpus();
    let all = files(
        &[
            c.join("demos"),
            c.join("qa/data"),
            installed().join("symbols"),
            installed().join("footprints"),
        ],
        is_kicad,
    );
    let odd = Mutex::new(Vec::new());
    each(&all, |path| {
        let bytes = std::fs::read(path).unwrap();
        match Tree::parse(bytes.clone()) {
            Ok(tree) => {
                assert!(tree.to_bytes() == bytes, "{} changed", path.display());
                if !tree.repairs().is_empty() {
                    odd.lock().unwrap().push(format!(
                        "{}: {} repairs, first {}",
                        shown(path),
                        tree.repairs().len(),
                        tree.repairs()[0]
                    ));
                }
            }
            Err(e) => odd.lock().unwrap().push(format!("{}: {e}", shown(path))),
        }
    });
    println!("{} files", all.len());
    for line in odd.into_inner().unwrap() {
        println!("{line}");
    }
}

/// A list without the layout KiCad gave it, as an editor would build it.
fn on_one_line(text: &str) -> String {
    let (mut out, mut quoted, mut slash) = (String::new(), false, false);
    for c in text.chars() {
        if quoted || !c.is_whitespace() {
            out.push(c);
        } else if !out.ends_with(' ') {
            out.push(' ');
        }
        quoted ^= c == '"' && !slash;
        slash = c == '\\' && !slash;
    }
    out
}

#[test]
#[ignore = "needs the corpus"]
fn edited_text_is_laid_out_as_kicad_does() {
    let all = files(&[corpus().join("demos")], |n| {
        n.ends_with(".kicad_pcb") || n.ends_with(".kicad_sch")
    });
    let (checked, off) = (AtomicUsize::new(0), Mutex::new(Vec::new()));
    each(&all, |path| {
        let mut tree = Tree::read(path).unwrap();
        let before = tree.to_bytes().into_owned();
        if tree.version() < 20250101 || !tree.repairs().is_empty() {
            return;
        }
        let text = String::from_utf8(before.clone()).unwrap();
        let items: Vec<_> = tree
            .root()
            .args()
            .filter(|n| n.is_list())
            .map(|n| (n.id(), n.span()))
            .collect();
        for pair in items.windows(2).step_by((items.len() / 100).max(1)) {
            let (ahead, (id, span)) = (pair[0].0, pair[1].clone());
            let flat = on_one_line(&text[span]);
            let mut other = tree.clone();
            tree.replace(id, &flat).unwrap();
            other.remove(id).unwrap();
            other.insert(0, Some(ahead), &flat).unwrap();
            checked.fetch_add(1, Relaxed);
            if *tree.to_bytes() != before || *other.to_bytes() != before {
                off.lock()
                    .unwrap()
                    .push(format!("{}:{}", shown(path), tree.node(id).unwrap().line()));
                return;
            }
        }
    });
    let off = off.into_inner().unwrap();
    println!("{checked:?} lists rewritten, {} files off", off.len());
    off.iter().for_each(|o| println!("{o}"));
}

/// A temporary folder that goes when the test does.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, Relaxed);
        let path = std::env::temp_dir().join(format!("ecad-kicad-{}-{n}-{name}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Runs KiCad's own program. Says whether it was happy.
fn kicad(args: &[&str]) -> bool {
    let program = "/Applications/KiCad/KiCad.app/Contents/MacOS/kicad-cli";
    let done = std::process::Command::new(program).args(args).output().unwrap();
    done.status.success()
}

/// A copy of a board in a folder of its own, with what KiCad reads beside it. The corpus is never written to.
fn copy_of(path: &Path) -> (Folder, PathBuf) {
    let folder = Folder::new("copy");
    let to = folder.0.join("a.x").with_extension(path.extension().unwrap());
    std::fs::copy(path, &to).unwrap();
    let project = path.with_extension("kicad_pro");
    if project.exists() {
        std::fs::copy(project, to.with_extension("kicad_pro")).unwrap();
    }
    (folder, to)
}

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
                    let by = if clockwise {
                        by.rem_euclid(tau)
                    } else {
                        by.rem_euclid(tau) - tau
                    };
                    let r = at.distance(centre);
                    let (s, c) = (from + by / 2.0).sin_cos();
                    middle = centre + Point::new((c * r).round() as i64, (s * r).round() as i64);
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

/// What stands in the way of calling a board and its Gerber files the same.
fn compare_copper(board: &Board, folder: &Path) -> Vec<String> {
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
        type Line = (String, i64, Point, Point, Point);
        let key = |a: Point, b: Point, middle: Option<Point>, w: i64, net: String| -> Line {
            let straight = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
            (net, w, a.min(b), a.max(b), middle.unwrap_or(straight))
        };
        let half = |a: &Arc3| {
            a.sweep().map(|s| {
                let (y, x) = (s.from + s.by / 2.0).sin_cos();
                Point::new((s.cx + s.radius * x) as i64, (s.cy + s.radius * y) as i64)
            })
        };
        // KiCad draws a track without length as a round filled in with short lines.
        let mut mine = Vec::new();
        for t in board.tracks.iter().filter(|t| t.layer == id) {
            let (a, b, middle) = match t.shape {
                TrackShape::Line { start, end } if start == end => continue,
                TrackShape::Line { start, end } => (start, end, None),
                TrackShape::Arc(a) => (a.start, a.end, half(&a)),
            };
            mine.push(key(a, b, middle, t.width, net(t.net)));
        }
        for s in board.shapes.iter().filter(|s| s.layer == id && s.net != NetId::NONE) {
            let mut line = |a, b, middle| mine.push(key(a, b, middle, s.width, net(s.net)));
            match &s.kind {
                ShapeKind::Line { start, end } => line(*start, *end, None),
                ShapeKind::Arc(a) => line(a.start, a.end, half(a)),
                ShapeKind::Rect { a, b, .. } => {
                    let c = [*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y)];
                    (0..4).for_each(|n| line(c[n], c[(n + 1) % 4], None));
                }
                _ => {}
            }
        }
        let theirs = g.lines.iter().filter(|l| l.pad.is_none());
        let mut theirs: Vec<Line> = theirs
            .map(|l| {
                key(
                    l.at.0,
                    l.at.1,
                    Some(l.at.2),
                    (l.dots[0].1 * 2.0).round() as i64,
                    l.net.clone(),
                )
            })
            .collect();
        // KiCad works the ends of an arc out again, which moves them a little.
        const NEAR: i64 = 200;
        let near = |a: Point, b: Point, by: i64| (a - b).x.abs() < by && (a - b).y.abs() < by;
        mine.sort();
        theirs.sort();
        let find = |one: &Line, list: &[Line]| {
            let before = |x: i64| list.partition_point(|o| (&o.0, o.1, o.2.x) < (&one.0, one.1, x));
            // The two ends of an upright arc may change places.
            let ends = |o: &Line| {
                (near(o.2, one.2, NEAR) && near(o.3, one.3, NEAR)) || (near(o.2, one.3, NEAR) && near(o.3, one.2, NEAR))
            };
            list[before(one.2.x - NEAR)..before(one.2.x + NEAR)]
                .iter()
                .any(|o| ends(o) && near(o.4, one.4, 2000))
        };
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

#[test]
#[ignore = "needs the corpus and KiCad"]
fn copper_is_where_kicad_plots_it() {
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
        if !kicad(&[
            "pcb",
            "export",
            "gerbers",
            copy.to_str().unwrap(),
            "-o",
            out.to_str().unwrap(),
        ]) {
            off.lock()
                .unwrap()
                .push((shown(path), vec!["KiCad cannot plot it".into()]));
            return;
        }
        checked.fetch_add(1, Relaxed);
        let wrong = compare_copper(&loaded.board, &out);
        if !wrong.is_empty() {
            off.lock().unwrap().push((shown(path), wrong));
        }
    });
    let off = off.into_inner().unwrap();
    println!("{} boards compared, {} differ", checked.into_inner(), off.len());
    // KiCad refuses the first. The model has one size for all layers of a pad or via, which the next
    // four need. KiCad gives new nets to copper that touches a pad of another net, as in the last two.
    const KNOWN: [&str; 6] = [
        "c4_motherboard",
        "issue24758",
        "padstacks_complex",
        "stonehenge",
        "8851_HW-U1-VCU118",
        "issue25670",
    ];
    for (path, wrong) in &off {
        println!("{path}: {}", wrong.len());
        for w in wrong.iter().take(6) {
            println!("    {}", w.chars().take(420).collect::<String>());
        }
    }
    let new = off.iter().filter(|(path, _)| !KNOWN.iter().any(|k| path.contains(k)));
    assert_eq!(new.count(), 0, "boards differ from KiCad");
}

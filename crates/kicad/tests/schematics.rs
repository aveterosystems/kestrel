//! Schematics in the model against what KiCad makes of the same files.
//!
//! `scripts/corpus.sh` fetches the files. Run with `cargo test --release -- --ignored`.

mod common;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use common::*;
use ecad_kicad::{LoadedSchematic, Node, Tree, load_schematic, load_symbols};
use ecad_model::*;

fn all_sheets() -> Vec<PathBuf> {
    let c = corpus();
    let only = std::env::var("ONLY").unwrap_or_default();
    files(&[c.join("demos"), c.join("qa/data")], |n| {
        n.ends_with(".kicad_sch") && n.contains(&only)
    })
}

#[test]
#[ignore = "needs the corpus"]
fn every_schematic_and_library_is_read() {
    let (bad, notes) = (Mutex::new(Vec::new()), Mutex::new(BTreeMap::new()));
    let count = |path: &Path, found: &[ecad_kicad::Note]| {
        for n in found {
            let mut notes = notes.lock().unwrap();
            let one = notes
                .entry((format!("{:?}", n.kind), n.what.clone()))
                .or_insert((0, 0, shown(path)));
            one.0 += n.count;
            one.1 += 1;
        }
    };
    let sheets = all_sheets();
    each(&sheets, |path| match load_schematic(path) {
        Ok(l) => {
            assert_eq!(l.files.len(), l.schematic.sheets.len());
            count(path, &l.notes);
        }
        Err(e) => bad.lock().unwrap().push(e.to_string()),
    });
    let libraries = files(&[installed().join("symbols"), corpus().join("qa/data")], |n| {
        n.ends_with(".kicad_sym")
    });
    let symbols = AtomicUsize::new(0);
    each(&libraries, |path| match load_symbols(path) {
        Ok(l) => {
            symbols.fetch_add(l.symbols.len(), Relaxed);
            count(path, &l.notes);
        }
        Err(e) => bad.lock().unwrap().push(e.to_string()),
    });
    println!(
        "{} schematics, {} libraries with {symbols:?} symbols",
        sheets.len(),
        libraries.len()
    );
    for b in bad.into_inner().unwrap() {
        println!("{b}");
    }
    for ((kind, what), (n, files, first)) in notes.into_inner().unwrap() {
        println!("{kind}: {what}: {n} in {files} files, first {first}");
    }
}

/// Where a pin of a symbol is on the sheet, by one of two orders of turning and mirroring.
fn put(s: &Symbol, p: Point, turn_first: bool) -> Point {
    let flip = |p: Point| match s.mirror {
        Mirror::None => p,
        Mirror::X => Point::new(p.x, -p.y),
        Mirror::Y => Point::new(-p.x, p.y),
    };
    let p = if turn_first {
        flip(p.rotated(s.place.angle))
    } else {
        flip(p).rotated(s.place.angle)
    };
    p + s.place.at
}

/// The pins of the unit and body that a symbol shows.
fn pins<'a>(sheet: &'a Sheet, s: &Symbol) -> impl Iterator<Item = &'a PinDef> {
    let def = s.def.map(|n| &sheet.library[n]);
    let (unit, body) = (s.unit, s.body);
    let shown = move |u: &&UnitDef| (u.unit == 0 || u.unit == unit) && (u.body == 0 || u.body == body);
    def.into_iter()
        .flat_map(|d| &d.units)
        .filter(shown)
        .flat_map(|u| &u.pins)
}

#[test]
#[ignore = "needs the corpus"]
fn pins_of_turned_and_mirrored_symbols_meet_their_wires() {
    // By turn and mirror: pins, those that meet something with each order, and symbols.
    let found = Mutex::new(BTreeMap::<(i64, String), [usize; 4]>::new());
    each(&all_sheets(), |path| {
        let Ok(l) = load_schematic(path) else { return };
        // The sheets below have their own turn.
        let sheet = &l.schematic.sheets[0];
        let mut ends: HashSet<Point> = sheet.wires.iter().flat_map(|w| [w.start, w.end]).collect();
        ends.extend(sheet.labels.iter().map(|l| l.at));
        ends.extend(sheet.junctions.iter().map(|j| j.at));
        ends.extend(sheet.no_connects.iter());
        ends.extend(sheet.children.iter().flat_map(|c| c.pins.iter().map(|p| p.at)));
        for s in sheet.symbols.iter() {
            let mut one = [0, 0, 0, 1];
            for p in pins(sheet, s) {
                one[0] += 1;
                one[1] += ends.contains(&put(s, p.at, false)) as usize;
                one[2] += ends.contains(&put(s, p.at, true)) as usize;
                assert_eq!(s.apply(p.at), put(s, p.at, true));
            }
            let mut found = found.lock().unwrap();
            let sum = found
                .entry((s.place.angle as i64, format!("{:?}", s.mirror)))
                .or_default();
            (0..4).for_each(|n| sum[n] += one[n]);
        }
    });
    for ((angle, mirror), [all, mirrored_first, turned_first, symbols]) in found.into_inner().unwrap() {
        println!(
            "{angle:3} {mirror:4}: {symbols} symbols, {all} pins, mirrored first {mirrored_first}, turned first {turned_first}"
        );
        assert!(turned_first >= mirrored_first);
        assert!(turned_first * 10 > all * 8, "too few pins meet anything");
    }
}

/// A copy of every file of the corpus that KiCad reads with a schematic, so that the corpus is never written to.
fn copied_sheets() -> (Folder, Vec<PathBuf>) {
    let folder = Folder::new("sheets");
    for part in ["demos", "qa/data"] {
        let from = corpus().join(part);
        let wanted = |n: &str| {
            [".kicad_sch", ".kicad_pro", ".kicad_sym", ".kicad_wks", "-lib-table"]
                .iter()
                .any(|e| n.ends_with(e))
        };
        for path in files(std::slice::from_ref(&from), wanted) {
            let to = folder.0.join(part).join(path.strip_prefix(&from).unwrap());
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            std::fs::copy(path, to).unwrap();
        }
    }
    let only = std::env::var("ONLY").unwrap_or_default();
    let sheets = files(std::slice::from_ref(&folder.0), |n| {
        n.ends_with(".kicad_sch") && n.contains(&only)
    });
    (folder, sheets)
}

/// The numbers of a pin: `[1-3,5]` stands for four pins on one spot.
fn numbers(number: &str) -> Vec<String> {
    let Some(list) = number.strip_prefix('[').and_then(|n| n.strip_suffix(']')) else {
        return vec![number.to_owned()];
    };
    let mut all = Vec::new();
    for part in list.split(',').map(str::trim) {
        let split = |s: &str| {
            let digits = s.trim_end_matches(|c: char| !c.is_ascii_digit()).len();
            let start = s[..digits].trim_end_matches(|c: char| c.is_ascii_digit()).len();
            (s[..start].to_owned(), s[start..].parse::<u32>().ok())
        };
        match part.split_once('-').map(|(a, b)| (split(a), split(b))) {
            Some(((name, Some(from)), (_, Some(to)))) => all.extend((from..=to).map(|n| format!("{name}{n}"))),
            _ => all.push(part.to_owned()),
        }
    }
    all
}

/// What KiCad's netlist says of one part, as far as the model has it.
#[derive(Default)]
struct Listed {
    uuids: BTreeSet<String>,
    values: Vec<String>,
    footprints: Vec<String>,
    sheets: Vec<(String, String)>,
    /// The pins of each unit of the library symbol.
    units: Vec<BTreeSet<String>>,
    /// The pins that touch something, and those that KiCad joins by name instead.
    touching: HashSet<String>,
    hidden_power: HashSet<String>,
}

fn listed(l: &LoadedSchematic) -> BTreeMap<String, Listed> {
    let mut parts = BTreeMap::<String, Listed>::new();
    let all = &l.schematic.instances;
    for i in all.iter() {
        let sheet = &l.schematic.sheets[i.sheet];
        let (mut names, mut up) = (Vec::new(), i);
        while let Some(parent) = up.parent {
            names.push(up.name.to_string() + "/");
            up = &all[parent];
        }
        names.reverse();
        let below = i.path.splitn(3, '/').nth(2).map_or(String::new(), |p| format!("{p}/"));
        let mut spots = HashMap::<Point, usize>::new();
        let mut spot = |p: Point| *spots.entry(p).or_default() += 1;
        sheet.wires.iter().flat_map(|w| [w.start, w.end]).for_each(&mut spot);
        sheet.labels.iter().for_each(|l| spot(l.at));
        sheet.junctions.iter().for_each(|j| spot(j.at));
        sheet.children.iter().flat_map(|c| &c.pins).for_each(|p| spot(p.at));
        sheet.bus_entries.iter().flat_map(|e| [e.0, e.1]).for_each(&mut spot);
        for s in sheet.symbols.iter() {
            pins(sheet, s).for_each(|p| spot(s.apply(p.at)));
        }
        for s in sheet.symbols.iter() {
            let Some(use_) = s.instances.iter().find(|u| u.path == i.path) else {
                continue;
            };
            let Some(def) = s.def.map(|n| &sheet.library[n]) else {
                continue;
            };
            if def.power || !s.on_board || use_.reference.starts_with('#') {
                continue;
            }
            let part = parts.entry(use_.reference.to_string()).or_default();
            part.uuids.insert(s.uuid.to_string());
            for p in &s.properties {
                match &*p.name {
                    "Value" => part.values.push(p.text.text.to_string()),
                    "Footprint" => part.footprints.push(p.text.text.to_string()),
                    _ => {}
                }
            }
            part.sheets.push((format!("/{}", names.concat()), format!("/{below}")));
            let units = def.units.iter().map(|u| u.unit).max().unwrap_or(1).max(1);
            part.units = (1..=units)
                .map(|n| {
                    let shown = def.units.iter().filter(|u| u.unit == 0 || u.unit == n);
                    shown.flat_map(|u| &u.pins).flat_map(|p| numbers(&p.number)).collect()
                })
                .collect();
            let placed = Symbol {
                unit: use_.unit,
                ..s.clone()
            };
            for p in pins(sheet, &placed) {
                if spots.get(&s.apply(p.at)).is_some_and(|n| *n > 1) {
                    part.touching.extend(numbers(&p.number));
                } else if !p.visible && p.kind == PinKind::PowerIn {
                    part.hidden_power.extend(numbers(&p.number));
                }
            }
        }
    }
    parts
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn symbols_are_what_kicad_lists() {
    let (folder, sheets) = copied_sheets();
    let refused = Mutex::new(Vec::new());
    let wrong = Mutex::new(BTreeMap::new());
    let (parts, joined) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&sheets, |path| {
        let to = path.with_extension("net");
        let name = shown(path.strip_prefix(&folder.0).unwrap());
        let Ok(l) = load_schematic(path) else {
            refused.lock().unwrap().push(name);
            return;
        };
        let args = [
            "sch",
            "export",
            "netlist",
            "--format",
            "kicadsexpr",
            "-o",
            to.to_str().unwrap(),
        ];
        // It sometimes fails when many copies start at once.
        let done = (0..3).any(|_| kicad(&[&args[..], &[path.to_str().unwrap()]].concat()) && to.exists());
        if !done {
            refused.lock().unwrap().push(name);
            return;
        }
        let net = Tree::read(&to).unwrap();
        let text = |n: Option<Node>| {
            n.and_then(|n| n.arg(0))
                .map_or(String::new(), |n| n.text().into_owned())
        };
        let words = |n: Option<Node>| {
            n.into_iter()
                .flat_map(|n| n.args().map(|a| a.text().into_owned()).collect::<Vec<_>>())
                .collect::<BTreeSet<_>>()
        };
        let ours = listed(&l);
        let (mut off, mut seen) = (Vec::new(), HashSet::new());
        for c in net.root().get("components").into_iter().flat_map(|c| c.all("comp")) {
            let name = text(c.get("ref"));
            let Some(part) = ours.get(&name) else {
                off.push(format!("{name}: only in KiCad's"));
                continue;
            };
            parts.fetch_add(1, Relaxed);
            let uuids = words(c.get("tstamps"));
            if !uuids.is_subset(&part.uuids) {
                off.push(format!("{name}: made of {uuids:?}, ours {:?}", part.uuids));
            }
            seen.insert(name.clone());
            for (what, all) in [("value", &part.values), ("footprint", &part.footprints)] {
                let theirs = text(c.get(what));
                let unset = |v: &String| v.is_empty() || v == "~" || v.contains("${");
                if !all.contains(&theirs) && !all.iter().any(unset) {
                    off.push(format!("{name}: {what} {theirs:?}, ours {all:?}"));
                }
            }
            let at = c.get("sheetpath").unwrap();
            let at = (text(at.get("names")), text(at.get("tstamps")));
            if !part.sheets.contains(&at) {
                off.push(format!("{name}: on {at:?}, ours {:?}", part.sheets));
            }
            let units: Vec<BTreeSet<String>> = c
                .get("units")
                .unwrap()
                .all("unit")
                .map(|u| {
                    let pins = u.get("pins").into_iter();
                    pins.flat_map(|p| p.all("pin").map(|p| text(p.get("num"))).collect::<Vec<_>>())
                        .collect()
                })
                .collect();
            // Different parts may share a reference that has no number yet.
            if units != part.units && !name.ends_with('?') {
                off.push(format!("{name}: units {units:?}, ours {:?}", part.units));
            }
        }
        off.extend(
            ours.keys()
                .filter(|n| !seen.contains(*n))
                .map(|n| format!("{n}: only ours")),
        );
        for n in net.root().get("nets").into_iter().flat_map(|n| n.all("net")) {
            let nodes: Vec<_> = n
                .all("node")
                .map(|n| (text(n.get("ref")), text(n.get("pin"))))
                .collect();
            for (name, pin) in nodes.iter().filter(|_| nodes.len() > 1) {
                joined.fetch_add(1, Relaxed);
                let Some(part) = ours.get(name) else { continue };
                if !part.touching.contains(pin) && !part.hidden_power.contains(pin) {
                    off.push(format!(
                        "{name}: pin {pin} is on {} but touches nothing",
                        text(n.get("name"))
                    ));
                }
            }
        }
        if !off.is_empty() {
            wrong.lock().unwrap().insert(name, off);
        }
    });
    println!("{parts:?} parts and {joined:?} joined pins compared");
    println!("refused: {:?}", refused.into_inner().unwrap());
    let wrong = wrong.into_inner().unwrap();
    for (name, off) in &wrong {
        println!("{name}: {} differ", off.len());
        off.iter().take(5).for_each(|o| println!("  {o}"));
    }
    // KiCad turns the simulation settings of KiCad 6 into values, which are left as they are here.
    // KiCad 10.0.0 also loses a value when a field differs from it only in case.
    let known = ["legacy_sources.kicad_sch", "issue23952.kicad_sch"];
    let new = wrong.keys().filter(|n| !known.iter().any(|k| n.ends_with(k)));
    assert_eq!(new.collect::<Vec<_>>(), Vec::<&String>::new());
}

/// Every point that a plot has: the corners of its lines and boxes, and the ends and middles of its arcs. Circles
/// come as their centre and radius. In thousandths of a millimetre, as a plot is not exact.
#[derive(Default)]
struct Plotted {
    points: HashSet<(i64, i64)>,
    circles: HashSet<(i64, i64, i64)>,
}

fn coarse(p: Point) -> (i64, i64) {
    ((p.x + 500).div_euclid(1000), (p.y + 500).div_euclid(1000))
}

impl Plotted {
    fn read(svg: &str) -> Self {
        let mut found = Self::default();
        for tag in svg.split('<').skip(1) {
            let get = |name: &str| {
                let (_, rest) = tag.split_once(&format!(" {name}=\""))?;
                Some(nm(rest.split_once('"')?.0))
            };
            if tag.starts_with("rect") {
                let at = Point::new(get("x").unwrap(), get("y").unwrap());
                let size = Point::new(get("width").unwrap(), get("height").unwrap());
                found.points.extend([coarse(at), coarse(at + size)]);
            } else if tag.starts_with("line") {
                for (x, y) in [("x1", "y1"), ("x2", "y2")] {
                    found
                        .points
                        .insert(coarse(Point::new(get(x).unwrap(), get(y).unwrap())));
                }
            } else if tag.starts_with("circle") {
                let (x, y) = coarse(Point::new(get("cx").unwrap(), get("cy").unwrap()));
                found.circles.insert((x, y, (get("r").unwrap() + 500) / 1000));
            } else if let Some((_, path)) = tag.strip_prefix("path").and_then(|p| p.split_once("d=\"")) {
                let path = path.split('"').next().unwrap();
                let numbers: Vec<&str> = path
                    .split(|c: char| c.is_whitespace() || c.is_ascii_alphabetic() || c == ',')
                    .filter(|n| !n.is_empty())
                    .collect();
                if path.contains('A') {
                    let [x, y, r, _, _, large, sweep, ex, ey, ..] = numbers[..] else {
                        panic!("{path}")
                    };
                    let (a, b) = (Point::new(nm(x), nm(y)), Point::new(nm(ex), nm(ey)));
                    let (dx, dy) = ((b.x - a.x) as f64, (b.y - a.y) as f64);
                    let (half, r) = (dx.hypot(dy) / 2.0, nm(r) as f64);
                    let up = (r * r - half * half).max(0.0).sqrt();
                    let high = if large == "1" { r + up } else { r - up } * if sweep == "1" { 1.0 } else { -1.0 };
                    let mid = Point::new(
                        ((a.x + b.x) as f64 / 2.0 + dy / half / 2.0 * high) as i64,
                        ((a.y + b.y) as f64 / 2.0 - dx / half / 2.0 * high) as i64,
                    );
                    found.points.extend([a, b, mid].map(coarse));
                } else {
                    let points = numbers.chunks_exact(2).map(|n| coarse(Point::new(nm(n[0]), nm(n[1]))));
                    found.points.extend(points);
                }
            }
        }
        found
    }

    fn near(&self, p: Point, by: i64) -> bool {
        let (x, y) = coarse(p);
        (-by..=by).any(|dx| (-by..=by).any(|dy| self.points.contains(&(x + dx, y + dy))))
    }

    fn has(&self, kind: &ShapeKind, put: impl Fn(Point) -> Point) -> bool {
        let at = |p: Point| self.near(put(p), 2);
        match kind {
            ShapeKind::Line { start, end } => at(*start) && at(*end),
            // The middle of half a circle suffers most from the rounding of its radius.
            // KiCad finds the ends again from a rounded centre.
            ShapeKind::Arc(a) => self.near(put(a.start), 12) && self.near(put(a.end), 12) && self.near(put(a.mid), 40),
            ShapeKind::Circle { centre, radius } => {
                let (x, y) = coarse(put(*centre));
                let r = radius / 1000;
                let near = |a: i64| a - 2..=a + 2;
                near(x).any(|x| near(y).any(|y| near(r).any(|r| self.circles.contains(&(x, y, r)))))
            }
            ShapeKind::Rect { a, b, .. } => {
                let r = Rect::around([put(*a), put(*b)]);
                self.near(r.min, 2) && self.near(r.max, 2)
            }
            ShapeKind::Polygon(p) => p.iter().flatten().all(|p| at(*p)),
            ShapeKind::Bezier(b) => at(b[0]) && at(b[3]),
        }
    }
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn sheets_look_as_kicad_plots_them() {
    let (folder, sheets) = copied_sheets();
    let wrong = Mutex::new(BTreeMap::new());
    let (texts, shapes) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&sheets, |path| {
        let to = path.with_extension("svgs");
        let Ok(l) = load_schematic(path) else { return };
        let args = [
            "sch",
            "export",
            "svg",
            "-e",
            "-n",
            "--default-font",
            "KiCad Font",
            "-o",
            to.to_str().unwrap(),
        ];
        let svg = to.join(path.with_extension("svg").file_name().unwrap());
        let done = (0..3).any(|_| kicad(&[&args[..], &[path.to_str().unwrap()]].concat()) && svg.exists());
        if !done {
            return;
        }
        let sheet = &l.schematic.sheets[0];
        let theirs = svg_texts(&svg);
        let plot = Plotted::read(&std::fs::read_to_string(&svg).unwrap());
        std::fs::remove_dir_all(&to).unwrap();
        let off = Mutex::new(Vec::new());
        let text = |what: &str, words: &str, t: &SchText, limit: f64| {
            let marked = ["${", "~{", "^{", "_{", "\n"].iter().any(|m| words.contains(m));
            if !t.visible
                || t.style.face.is_some()
                || t.boxed.is_some()
                || marked
                || words.trim() != words
                || words.is_empty()
            {
                return;
            }
            texts.fetch_add(1, Relaxed);
            let words = words.replace("{slash}", "/");
            // Some fields show their name as well.
            let named = format!("{}: {words}", what.rsplit(' ').next().unwrap());
            let same = theirs.iter().filter(|(s, _)| *s == words || *s == named);
            let by = same
                .map(|(_, p)| off_by(p, t.at, t.angle, &t.style))
                .min_by(f64::total_cmp);
            if by.is_none_or(|by| by > limit) {
                off.lock().unwrap().push(format!(
                    "{what} {words:?} at {:?} {} {:?} off by {by:?}",
                    t.at, t.angle, t.style
                ));
            }
        };
        let shape = |what: &str, s: &SchShape, put: &dyn Fn(Point) -> Point| {
            if s.width < 0 && s.fill == SchFill::None || s.style != LineStyle::Solid {
                return;
            }
            shapes.fetch_add(1, Relaxed);
            if !plot.has(&s.kind, put) {
                off.lock().unwrap().push(format!("{what} {:?}", s.kind));
            }
        };
        sheet.shapes.iter().for_each(|s| shape("shape", s, &|p| p));
        sheet.texts.iter().for_each(|t| text("text", &t.text, t, 0.7));
        for l in sheet.labels.iter() {
            let t = SchText {
                text: l.text.clone(),
                at: l.at,
                angle: l.angle,
                style: l.style.clone(),
                visible: true,
                boxed: None,
                src: None,
            };
            // Labels stand off from their wire, and some have a flag round them.
            text("label", &t.text, &t, 2.0);
        }
        for p in sheet.children.iter().flat_map(|c| &c.properties) {
            let words = match &*p.name {
                "Sheetfile" => format!("File: {}", p.text.text),
                _ => p.text.text.to_string(),
            };
            text("sheet", &words, &p.text, 0.7);
        }
        for s in sheet.symbols.iter() {
            let Some(def) = s.def.map(|n| &sheet.library[n]) else {
                continue;
            };
            let name = &s.instances[0].reference;
            let many = def.units.iter().any(|u| u.unit > 1);
            for p in &s.properties {
                let mut words = p.text.text.to_string();
                if &*p.name == "Reference" {
                    words = name.to_string();
                    let letter = char::from_u32('A' as u32 + s.instances[0].unit - 1);
                    let full = format!("{name}{}", letter.unwrap());
                    // KiCad leaves the letter out in a lower sheet that is opened on its own.
                    if many && theirs.iter().any(|(t, _)| *t == full) {
                        words = full;
                    }
                }
                // KiCad rewrites the simulation settings of older versions.
                if p.name.starts_with("Sim.") || &*p.name == "Spice_Model" {
                    continue;
                }
                text(&format!("{name} {}", p.name), &words, &p.text, 0.7);
            }
            let shown =
                |u: &&UnitDef| (u.unit == 0 || u.unit == s.instances[0].unit) && (u.body == 0 || u.body == s.body);
            for u in def.units.iter().filter(shown) {
                for one in &u.shapes {
                    shape(&format!("{name} {} {:?}", s.place.angle, s.mirror), one, &|p| {
                        s.apply(p)
                    });
                }
                for p in u
                    .pins
                    .iter()
                    .filter(|p| p.visible && p.shape == PinShape::Line && p.length > 0)
                {
                    let end = p.at + Point::new(p.length, 0).rotated(p.angle);
                    let line = ShapeKind::Line { start: p.at, end };
                    let line = SchShape {
                        kind: line,
                        width: 0,
                        style: LineStyle::Solid,
                        fill: SchFill::None,
                        colour: None,
                        src: None,
                    };
                    shape(&format!("{name} pin {}", p.number), &line, &|p| s.apply(p));
                }
            }
        }
        let off = off.into_inner().unwrap();
        if !off.is_empty() {
            wrong
                .lock()
                .unwrap()
                .insert(shown(path.strip_prefix(&folder.0).unwrap()), off);
        }
    });
    println!("{texts:?} texts and {shapes:?} shapes compared");
    let wrong = wrong.into_inner().unwrap();
    for (name, off) in &wrong {
        println!("{name}: {} differ", off.len());
        off.iter().take(5).for_each(|o| println!("  {o}"));
    }
    // KiCad turns the simulation settings of KiCad 6 into values, and 10.0.0 loses a value when a field differs
    // from it only in case.
    let known = [
        "legacy_sources.kicad_sch",
        "issue13431.kicad_sch",
        "issue23952.kicad_sch",
    ];
    let new = wrong.keys().filter(|n| !known.iter().any(|k| n.ends_with(k)));
    assert_eq!(new.collect::<Vec<_>>(), Vec::<&String>::new());
}

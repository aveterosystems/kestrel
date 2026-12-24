//! Checks KiCad's own demo and test boards, and compares with what `kicad-cli pcb drc` found.
//!
//! `scripts/corpus.sh` gets the boards. What KiCad found is made once, for each board as
//! `kicad-cli pcb drc --format json --severity-all --all-track-errors --units mm`, and kept in
//! `drc-10.0.0` beside them as `demos+video+video.kicad_pcb.json` and so on.
//!
//! Run it with `cargo test --release -p ecad-check --test drc_kicad -- --ignored --nocapture`.
//! `DRC_BOARD=video` looks at boards with that in their path alone, and lists what differs.
//! `DRC_KIND=clearance` lists that kind alone.

#[path = "../../render/src/text.rs"]
#[allow(dead_code)]
mod text;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Instant;

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_kicad::LoadedBoard;
use ecad_model::{Board, Footprint, LayerKind, Point, Text, TrackShape, to_mm};
use ecad_rules::shape::Strokes;
use ecad_rules::{Item, ItemId, Rules};

fn draw(board: &Board, text: &Text, footprint: Option<&Footprint>) -> Strokes {
    let words = text::resolve(&text.text, text.layer, footprint, board);
    let lines = text::strokes(&words, &text.style);
    let place = |line: &Vec<[f64; 2]>| line.iter().map(|&at| text::place(text, at)).collect();
    Strokes {
        lines: lines.iter().map(place).collect(),
        width: text::pen(&text.style),
    }
}

fn corpus() -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    std::env::var("ECAD_CORPUS").map_or_else(|_| Path::new(&home).join(".cache/ecad-corpus"), PathBuf::from)
}

/// What a finding is about: its kind, and the names of its items in order.
type Key = (String, Vec<String>);

fn key(kind: &str, mut names: Vec<String>) -> Key {
    names.sort();
    names.dedup();
    (kind.to_owned(), names)
}

/// Some files have no uuids. KiCad then makes them up, so the place is the only name left.
fn name_of_place(x: f64, y: f64) -> String {
    format!("{x:.4}, {y:.4}")
}

/// Kinds that are about all of a net.
const NET_KINDS: [Kind; 4] = [Kind::Length, Kind::Skew, Kind::ViaCount, Kind::PairUncoupled];

/// What KiCad found on one board.
struct Report {
    /// With its words for it.
    found: BTreeMap<Key, String>,
    /// Where narrow copper is: between what KiCad names, which is not always what makes the copper.
    necks: Vec<(Point, Key)>,
    /// The kinds it found so many of that it stopped looking.
    cut_short: Vec<String>,
}

fn kicad(report: &Path, board: &str) -> Report {
    let words: HashSet<&str> = board.split('"').collect();
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    let mut found = BTreeMap::new();
    let mut necks = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for one in json["violations"].as_array().unwrap() {
        let items = one["items"].as_array().unwrap();
        let name = |item: &serde_json::Value| match item["uuid"].as_str() {
            Some(uuid) if words.contains(uuid) || !board.contains("(uuid \"") => uuid.to_owned(),
            _ => name_of_place(item["pos"]["x"].as_f64().unwrap(), item["pos"]["y"].as_f64().unwrap()),
        };
        let kind = one["type"].as_str().unwrap();
        let is_named = |item: &&serde_json::Value| {
            let words = item["description"].as_str().unwrap();
            let is_edge = words.ends_with("on Edge.Cuts") || words.ends_with("on Margin");
            !(kind.ends_with("edge_clearance") && is_edge) && words != "PCB"
        };
        let is_opening = |item: &&serde_json::Value| item["description"].as_str().unwrap().ends_with(".Mask");
        // It names one or two tracks of a net, in no fixed order.
        let is_about_nets = NET_KINDS.iter().any(|k| k.key() == kind);
        let net = |item: &serde_json::Value| {
            let words = item["description"].as_str().unwrap();
            words
                .split_once('[')
                .and_then(|(_, rest)| rest.split_once(']'))
                .map(|(net, _)| net.to_owned())
        };
        let opening = items.iter().find(is_opening).filter(|_| kind == "solder_mask_bridge");
        let names = match opening {
            _ if is_about_nets => items.iter().filter_map(net).collect(),
            Some(opening) => vec![name(opening)],
            None => items.iter().filter(is_named).map(name).collect(),
        };
        let mut words = one["description"].as_str().unwrap().to_owned();
        for item in items {
            words += &format!(" | {} {}", item["description"].as_str().unwrap(), item["pos"]);
        }
        if kind == Kind::ConnectionWidth.key() {
            let place = |item: &serde_json::Value| {
                let [x, y] = ["x", "y"].map(|axis| item["pos"][axis].as_f64().unwrap());
                (Point::mm(x, y), key(kind, items.iter().map(name).collect()))
            };
            necks.extend(items.iter().map(place));
        }
        *counts.entry(kind.to_owned()).or_default() += 1;
        found.insert(key(kind, names), words);
    }
    let limit = |kind: &str| if kind == "clearance" { 499 } else { 199 };
    counts.retain(|kind, count| *count >= limit(kind));
    let cut_short = counts.into_keys().collect();
    Report {
        found,
        necks,
        cut_short,
    }
}

fn name_of(loaded: &LoadedBoard, id: ItemId) -> String {
    let item = id.find(&loaded.board).expect("an item of this board");
    let node = item.source().and_then(|src| loaded.tree.node(src));
    let uuid = node.and_then(|n| ["uuid", "tstamp"].iter().find_map(|name| n.get(name)?.arg(0)));
    let at = match item {
        Item::Track(track) => match track.shape {
            TrackShape::Line { start, .. } => start,
            TrackShape::Arc(arc) => arc.start,
        },
        Item::Via(v) => v.at,
        Item::Pad(f, p) => f.place.apply(p.at),
        Item::Footprint(f) => f.place.at,
        Item::Text(t, _) => item.placement().apply(t.at),
        _ => return uuid.map_or_else(|| format!("{id:?}"), |u| u.text().into_owned()),
    };
    let place = || name_of_place(to_mm(at.x), to_mm(at.y));
    uuid.map_or_else(place, |u| u.text().into_owned())
}

/// The items a finding is compared by. Of several edges that are too near, KiCad names whichever it
/// comes to first and we name the nearest, so those are left out.
fn names(loaded: &LoadedBoard, finding: &Finding) -> Vec<String> {
    let is_edge = |id: &ItemId| match id.find(&loaded.board) {
        Some(Item::Shape(s, _)) => {
            let layer = loaded.board.layers.get(s.layer.0 as usize);
            layer.is_some_and(|l| matches!(l.kind, LayerKind::Edge | LayerKind::Margin))
        }
        _ => false,
    };
    if NET_KINDS.contains(&finding.kind) {
        let nets = finding
            .items
            .iter()
            .filter_map(|id| id.find(&loaded.board)?.net(&loaded.board));
        return nets
            .map(|net| loaded.board.nets[net.0 as usize].name.to_string())
            .collect();
    }
    let is_about_edge = matches!(finding.kind, Kind::EdgeClearance | Kind::SilkEdge);
    let named = finding.items.iter().filter(|id| !(is_about_edge && is_edge(id)));
    let mut names: Vec<String> = named.map(|&id| name_of(loaded, id)).collect();
    // KiCad tells about everything that a bare opening is over, and we about every net.
    let is_bare_opening = finding.kind == Kind::MaskBridge && finding.items.len() == 3;
    // Where openings can grow together, KiCad does not say which one silkscreen is over.
    let is_over_all = finding.kind == Kind::SilkOverMask && loaded.board.limits.mask_min_width > 0;
    if is_bare_opening || is_over_all {
        names.truncate(1);
    }
    names
}

#[derive(Default, Clone, Copy)]
struct Row {
    kicad: usize,
    ours: usize,
    both: usize,
    /// Those only we have where KiCad had stopped looking.
    past_limit: usize,
}

#[test]
#[ignore = "needs the KiCad corpus and what kicad-cli found in it"]
fn findings_are_those_of_kicad() {
    let corpus = corpus();
    let only = std::env::var("DRC_BOARD").ok();
    let files = std::fs::read_dir(corpus.join("drc-10.0.0")).expect("the reports of kicad-cli");
    let paths = files.filter_map(|e| Some(e.ok()?.path()));
    let mut reports: Vec<PathBuf> = paths.filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
    reports.sort();
    let mut table: BTreeMap<String, Row> = BTreeMap::new();
    for report in reports {
        let name = report.file_stem().unwrap().to_string_lossy().replace('+', "/");
        if only.as_ref().is_none_or(|only| name.contains(only.as_str())) {
            let board = corpus.join("kicad").join(&name);
            compare(&name, &board, &report, only.is_some(), &mut table);
        }
    }
    println!(
        "{:36}{:>8}{:>8}{:>8}{:>12}{:>12}{:>12}",
        "kind", "KiCad", "ours", "both", "only KiCad", "only ours", "past limit"
    );
    for (kind, row) in table {
        let (theirs, ours) = (row.kicad - row.both, row.ours - row.both - row.past_limit);
        println!(
            "{kind:36}{:>8}{:>8}{:>8}{theirs:>12}{ours:>12}{:>12}",
            row.kicad, row.ours, row.both, row.past_limit
        );
    }
}

fn compare(name: &str, path: &Path, report: &Path, is_told: bool, table: &mut BTreeMap<String, Row>) {
    let loaded = match ecad_kicad::load_board(path) {
        Ok(loaded) => loaded,
        Err(error) => return println!("{name}: {error}"),
    };
    let text = String::from_utf8_lossy(&loaded.tree.to_bytes()).into_owned();
    let theirs = kicad(report, &text);
    let settings = ecad_kicad::load_settings(path, &loaded).expect("settings");
    let rules = Rules::new(&loaded.board, &settings, draw);
    for problem in rules.problems() {
        println!("{name}: line {} of its rules: {}", problem.line, problem.text);
    }
    let start = Instant::now();
    let checked = Checked::new(rules, &Progress::default()).expect("nobody stops it");
    let time = start.elapsed();
    let found = checked.findings().into_iter();
    let named = |f: &Finding| {
        let own = key(f.kind.key(), names(&loaded, f));
        let near = theirs.necks.iter().filter(|(at, _)| at.distance(f.at) < 1e6);
        let nearest = near.min_by(|a, b| a.0.distance(f.at).total_cmp(&b.0.distance(f.at)));
        match nearest.filter(|_| f.kind == Kind::ConnectionWidth && !theirs.found.contains_key(&own)) {
            Some((_, key)) => key.clone(),
            None => own,
        }
    };
    let ours: BTreeMap<Key, Finding> = found.map(|f| (named(&f), f)).collect();
    let kind = std::env::var("DRC_KIND").ok();
    let is_listed = |key: &Key| is_told && kind.as_ref().is_none_or(|k| *k == key.0);
    let mut differ: HashMap<&str, [usize; 2]> = HashMap::new();
    for (key, words) in &theirs.found {
        let row = table.entry(key.0.clone()).or_default();
        row.kicad += 1;
        if ours.contains_key(key) {
            row.both += 1;
            continue;
        }
        differ.entry(&key.0).or_default()[0] += 1;
        if is_listed(key) {
            println!("only KiCad: {} {:?} {words}", key.0, key.1);
        }
    }
    for (key, f) in &ours {
        let row = table.entry(key.0.clone()).or_default();
        row.ours += 1;
        if theirs.found.contains_key(key) {
            continue;
        }
        if theirs.cut_short.contains(&key.0) {
            row.past_limit += 1;
            continue;
        }
        differ.entry(&key.0).or_default()[1] += 1;
        if is_listed(key) {
            let reason = checked.rules().explain(f.reason);
            let numbers = (f.wanted, f.found, &f.note);
            println!(
                "only ours: {} {:?} {:?} at {:?}: {numbers:?} {reason}",
                key.0, key.1, f.items, f.at
            );
        }
    }
    let mut differ: Vec<_> = differ.into_iter().collect();
    differ.sort();
    if !differ.is_empty() || time.as_millis() > 500 {
        println!("{name} ({time:.1?}): {differ:?}");
    }
}

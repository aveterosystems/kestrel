//! Checks KiCad's own demo and test boards, and compares with what `kicad-cli pcb drc` found.
//!
//! `scripts/corpus.sh` gets the boards. What KiCad found is made once, for each board as
//! `kicad-cli pcb drc --format json --severity-all --all-track-errors --units mm`, and kept in
//! `drc-10.0.0` beside them as `demos+video+video.kicad_pcb.json` and so on.
//!
//! Run it with `cargo test --release -p ecad-check --test drc_kicad -- --ignored --nocapture`.
//! `DRC_BOARD=video` looks at boards with that in their path alone, and lists what differs.
//! `DRC_KIND=clearance` lists that kind alone, with what both have.
//!
//! It fails on every difference that `known/boards.rs` gives no reason for, so a finding that we miss cannot
//! go unseen. The kinds of `drc_switched_on` are left to that one, which knows more about them.

mod boards;
#[path = "known/boards.rs"]
mod known;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use boards::names::{Key, Words, key, name_in_report, name_of};
use boards::{corpus, draw};
use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_kicad::LoadedBoard;
use ecad_model::{LayerKind, Point};
use ecad_rules::{Item, ItemId, Rules};

/// Kinds that are about all of a net.
const NET_KINDS: [Kind; 4] = [Kind::Length, Kind::Skew, Kind::ViaCount, Kind::PairUncoupled];

/// Those that `drc_switched_on` compares.
const ELSEWHERE: [Kind; 9] = [
    Kind::DanglingTrack,
    Kind::DanglingVia,
    Kind::LibraryMissing,
    Kind::LibraryMismatch,
    Kind::DisabledLayer,
    Kind::Creepage,
    Kind::MissingTuningProfile,
    Kind::TuningProfileTracks,
    Kind::PostMachinedLayer,
];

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
    let words = Words::of(board);
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(report).unwrap()).unwrap();
    let mut found = BTreeMap::new();
    let mut necks = Vec::new();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let is_elsewhere = |one: &&serde_json::Value| ELSEWHERE.iter().any(|kind| one["type"] == kind.key());
    for one in json["violations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|one| !is_elsewhere(one))
    {
        let items = one["items"].as_array().unwrap();
        let name = |item: &serde_json::Value| name_in_report(item, &words);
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
    only_ours: usize,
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
    let mut unknown = Vec::new();
    for report in reports {
        let name = report.file_stem().unwrap().to_string_lossy().replace('+', "/");
        if only.as_ref().is_none_or(|only| name.contains(only.as_str())) {
            let board = corpus.join("kicad").join(&name);
            for (sign, kind, count) in compare(&name, &board, &report, only.is_some(), &mut table) {
                match known::reason(sign, &kind, &name, count) {
                    Some(reason) => println!("{name}: {sign}{count} {kind}: {reason}"),
                    None => unknown.push(format!("{name}: {sign}{count} {kind}")),
                }
            }
        }
    }
    println!(
        "{:36}{:>8}{:>8}{:>8}{:>12}{:>12}{:>12}",
        "kind", "KiCad", "ours", "both", "only KiCad", "only ours", "past limit"
    );
    for (kind, row) in table {
        let (theirs, ours) = (row.kicad - row.both, row.only_ours);
        println!(
            "{kind:36}{:>8}{:>8}{:>8}{theirs:>12}{ours:>12}{:>12}",
            row.kicad, row.ours, row.both, row.past_limit
        );
    }
    assert!(unknown.is_empty(), "not known why:\n{}", unknown.join("\n"));
}

/// Who alone has something on one board, of what kind and how much.
fn compare(
    name: &str,
    path: &Path,
    report: &Path,
    is_told: bool,
    table: &mut BTreeMap<String, Row>,
) -> Vec<(char, String, usize)> {
    let loaded = ecad_kicad::load_board(path).expect("a board that KiCad can open");
    let text = String::from_utf8_lossy(&loaded.tree.to_bytes()).into_owned();
    let theirs = kicad(report, &text);
    let settings = ecad_kicad::load_settings(path, &loaded).expect("settings");
    let rules = Rules::new(&loaded.board, &settings, draw);
    assert_eq!(rules.problems(), [], "{name}");
    let start = Instant::now();
    let checked = Checked::new(rules, &Progress::default()).expect("nobody stops it");
    println!("{name} ({:.1?})", start.elapsed());
    let ours = ours(&loaded, &checked, &theirs);
    let kind = std::env::var("DRC_KIND").ok();
    let is_listed = |key: &Key| is_told && kind.as_ref().is_none_or(|k| *k == key.0);
    let mut apart: BTreeMap<(char, &str), usize> = BTreeMap::new();
    for (key, words) in &theirs.found {
        let row = table.entry(key.0.clone()).or_default();
        row.kicad += 1;
        let is_both = is_there(&ours, key);
        row.both += usize::from(is_both);
        if !is_both {
            *apart.entry(('-', &key.0)).or_default() += 1;
        }
        if is_listed(key) && (!is_both || kind.is_some()) {
            println!(
                "{}: {} {:?} {words}",
                if is_both { "both" } else { "only KiCad" },
                key.0,
                key.1
            );
        }
    }
    for (key, f) in &ours {
        let row = table.entry(key.0.clone()).or_default();
        row.ours += 1;
        if is_there(&theirs.found, key) {
            continue;
        }
        if theirs.cut_short.contains(&key.0) {
            row.past_limit += 1;
            continue;
        }
        row.only_ours += 1;
        *apart.entry(('+', &key.0)).or_default() += 1;
        if is_listed(key) {
            println!(
                "only ours: {} {:?} {f:?} {}",
                key.0,
                key.1,
                checked.rules().explain(f.reason)
            );
        }
    }
    let apart = apart
        .into_iter()
        .map(|((sign, kind), count)| (sign, kind.to_owned(), count));
    apart.collect()
}

/// What we found, by the names that KiCad would give it.
fn ours(loaded: &LoadedBoard, checked: &Checked, theirs: &Report) -> BTreeMap<Key, Finding> {
    let named = |f: &Finding| {
        let own = key(f.kind.key(), names(loaded, f));
        let near = theirs.necks.iter().filter(|(at, _)| at.distance(f.at) < 1e6);
        let nearest = near.min_by(|a, b| a.0.distance(f.at).total_cmp(&b.0.distance(f.at)));
        match nearest.filter(|_| f.kind == Kind::ConnectionWidth && !theirs.found.contains_key(&own)) {
            Some((_, key)) => key.clone(),
            None => own,
        }
    };
    let found = checked.findings().into_iter().filter(|f| !ELSEWHERE.contains(&f.kind));
    found.map(|f| (named(&f), f)).collect()
}

/// Whether the same is told of the same things. Things that touch are both too close and joined, and
/// which of the two is told differs.
fn is_there<T>(found: &BTreeMap<Key, T>, key: &Key) -> bool {
    let touching = [Kind::Clearance, Kind::Short, Kind::TracksCrossing].map(Kind::key);
    let mut kinds = touching.iter().filter(|_| touching.contains(&&*key.0));
    found.contains_key(key) || kinds.any(|kind| found.contains_key(&(kind.to_string(), key.1.clone())))
}

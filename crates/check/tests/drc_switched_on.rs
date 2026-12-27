//! Checks that projects often ignore, on all of KiCad's own boards, against what KiCad's program finds with
//! them switched on.
//!
//! `cargo test --release -p ecad-check --test drc_switched_on -- --ignored --nocapture`
//!
//! `DRC_BOARD=video` looks at boards with that in their path alone, and lists what differs.
//! `DRC_KIND=creepage` lists that kind alone.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ecad_check::drc::{Checked, Finding, Kind, Progress};
use ecad_kicad::FootprintFiles;
use ecad_model::Severity;
use ecad_rules::Rules;
use serde_json::Value;

mod boards;
#[path = "../../kicad/tests/common/mod.rs"]
mod common;
#[path = "known/boards.rs"]
mod known;
mod truth;
use boards::draw;
use boards::names::{Key, Words, key, name_in_report, name_of, net_of, nets_in_report};
use common::corpus;

/// Those that KiCad is asked for.
const KINDS: [Kind; 9] = [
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

/// KiCad stops looking for a kind here.
const MOST: usize = 199;

/// How many KiCad found, how many we did, how many are the same, and how many only we have where KiCad had
/// stopped looking.
type Row = [usize; 4];

#[test]
#[ignore = "needs KiCad and the corpus"]
fn findings_are_those_of_kicad() {
    let only = std::env::var("DRC_BOARD").ok();
    let kept = corpus().parent().unwrap().join("drc-10.0.0");
    let files = std::fs::read_dir(kept).expect("the reports of kicad-cli");
    let names = files.filter_map(|e| Some(e.ok()?.file_name().to_str()?.strip_suffix(".json")?.replace('+', "/")));
    let names: BTreeSet<String> = names
        .filter(|name| only.as_ref().is_none_or(|only| name.contains(only.as_str())))
        .collect();
    let mut table: BTreeMap<&str, Row> = BTreeMap::new();
    let mut unknown = Vec::new();
    for name in &names {
        for (sign, kind, count) in compare(name, only.is_some(), &mut table) {
            match known::reason(sign, kind, name, count) {
                Some(reason) => println!("{name}: {sign}{count} {kind}: {reason}"),
                None => unknown.push(format!("{name}: {sign}{count} {kind}")),
            }
        }
    }
    println!(
        "{} boards\n{:32}{:>8}{:>8}{:>8}{:>12}",
        names.len(),
        "kind",
        "KiCad",
        "ours",
        "both",
        "past limit"
    );
    for (kind, [theirs, ours, both, past]) in table {
        println!("{kind:32}{theirs:>8}{ours:>8}{both:>8}{past:>12}");
    }
    assert!(unknown.is_empty(), "not known why:\n{}", unknown.join("\n"));
}

/// Who alone has something on one board, of what kind and how much.
fn compare(name: &str, is_told: bool, table: &mut BTreeMap<&'static str, Row>) -> Vec<(char, &'static str, usize)> {
    let path = corpus().join(name);
    let Some(report) = truth::on_board(&path, &KINDS.map(Kind::key)) else {
        println!("{name}: KiCad says nothing");
        return Vec::new();
    };
    let (theirs, ours) = (theirs(&path, &report), ours(&path));
    let mut apart = Vec::new();
    let wanted = std::env::var("DRC_KIND").ok();
    for kind in KINDS
        .iter()
        .filter(|kind| !Kind::NOT_BUILT.contains(kind))
        .map(|k| k.key())
    {
        let of = |found: &BTreeMap<Key, String>| found.keys().filter(|key| key.0 == kind).cloned().collect();
        let (their, our): (BTreeSet<Key>, BTreeSet<Key>) = (of(&theirs), of(&ours));
        let only_theirs: Vec<&Key> = their.difference(&our).collect();
        let only_ours: Vec<&Key> = our.difference(&their).collect();
        let is_cut_short = their.len() >= MOST;
        let row = table.entry(kind).or_default();
        let past = if is_cut_short { only_ours.len() } else { 0 };
        for (sum, one) in row
            .iter_mut()
            .zip([their.len(), our.len(), their.len() - only_theirs.len(), past])
        {
            *sum += one;
        }
        if is_told && wanted.as_ref().is_none_or(|wanted| wanted == kind) {
            only_theirs
                .iter()
                .for_each(|key| println!("only KiCad: {}", theirs[key]));
            only_ours.iter().for_each(|key| println!("only ours: {}", ours[key]));
        }
        apart.push(('-', kind, only_theirs.len()));
        apart.push(('+', kind, only_ours.len() - past));
    }
    apart.retain(|(.., count)| *count > 0);
    apart
}

/// What KiCad found, with its words for it.
fn theirs(path: &Path, report: &Value) -> BTreeMap<Key, String> {
    let text = std::fs::read(path).unwrap();
    let text = String::from_utf8_lossy(&text);
    let words = Words::of(&text);
    let found = report["violations"].as_array().unwrap().iter().map(|one| {
        let items = one["items"].as_array().unwrap();
        let kind = one["type"].as_str().unwrap();
        let mut told = format!("{kind}: {}", one["description"].as_str().unwrap());
        for item in items {
            told += &format!(" | {} {}", item["description"].as_str().unwrap(), item["pos"]);
        }
        let name = |item| match kind {
            // Several items can be equally far, and KiCad 10.0.0 passes by round pads.
            "creepage" => nets_in_report(item),
            _ => name_in_report(item, &words),
        };
        (key(kind, items.iter().map(name).collect()), told)
    });
    found.collect()
}

fn ours(path: &Path) -> BTreeMap<Key, String> {
    let loaded = ecad_kicad::load_board(path).expect("a board that KiCad can open");
    let mut settings = ecad_kicad::load_settings(path, &loaded).expect("settings");
    let severity = |kind: &Kind| {
        if KINDS.contains(kind) {
            Severity::Error
        } else {
            Severity::Ignore
        }
    };
    let board = &loaded.board;
    let wanted = board.footprints.iter().map(|f| &f.library);
    let read = FootprintFiles::default().find(path, &board.layers, wanted, &truth::folders(), &|| false);
    settings.library_footprints = Some(Arc::new(read.expect("not stopped")));
    settings.checks.severities = Kind::ALL
        .iter()
        .map(|kind| (kind.key().into(), severity(kind)))
        .collect();
    let checked = Checked::new(Rules::new(&loaded.board, &settings, draw), &Progress::default()).expect("not stopped");
    let named = |f: Finding| {
        let name = |&id: &_| match f.kind {
            Kind::Creepage => net_of(&loaded, id),
            _ => name_of(&loaded, id),
        };
        let names = f.items.iter().map(name).collect();
        (key(f.kind.key(), names), format!("{f:?}"))
    };
    checked.findings().into_iter().map(named).collect()
}

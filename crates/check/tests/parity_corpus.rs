//! Schematics against their boards in KiCad's own projects, and what KiCad's program says of them.
//!
//! `cargo test --release -p ecad-check --test parity_corpus -- --ignored --nocapture`

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use ecad_check::parity::{Change, Difference, Mark, Match, compare};
use ecad_kicad::{load_board, load_schematic};
use ecad_model::{Board, Point};
use ecad_nets::Nets;
use serde_json::Value;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod truth;
use common::{corpus, files};
use truth::{PARTS, parity};

/// The kind of a finding, KiCad's words for it, and its place on the board.
type Bare = (String, String, Option<Point>);

/// Projects that differ from KiCad 10.0.0, who alone says so (`+` for us), how often, and why. We
/// follow the tip of KiCad's branch 10.0, and the program at hand is the first release of it.
const KNOWN: &[(char, &str, usize, &str)] = &[
    ('-', "jetson-agx-thor-baseboard", 103, SPLIT),
    ('-', "RoyalBlue54L-Feather", 6, SPLIT),
    ('+', "vme-wren", 1311, "KiCad stops after 199 findings of one kind"),
    ('-', "vme-wren", 1, BLANKS),
    ('-', "tinytapeout-demo", 1, BLANKS),
    // Five footprints without a reference are also too many, which says enough. The sixth finding
    // is a field DESCRIPTION, which KiCad takes for the description.
    (
        '-',
        "One-Air-Max",
        6,
        "footprints without a reference are not called copies of one another",
    ),
    (
        '+',
        "issue16915",
        1,
        "KiCad lists two parts called J? on one sheet as one",
    ),
    ('+', "issue20173/Kicad 9", 2, OPENED_ALONE),
    ('-', "issue20173/Kicad 9", 6, OPENED_ALONE),
    (
        '+',
        "issue23719",
        1,
        "10.0.0 takes a net inside a bus for another net than the one outside",
    ),
    (
        '-',
        "issue23719",
        2,
        "10.0.0 tells an empty data sheet from ~, given up after it",
    ),
    ('+', "issue24044", 4, SUMS),
    ('-', "issue24044", 2, SUMS),
];
const SUMS: &str = "the board was saved while KiCad worked out the sums of sheet pins without a page number";
const SPLIT: &str = "10.0.0 loses buses between sheets, and the board has the names we give";
const BLANKS: &str = "only blanks at the ends of the description differ, which KiCad drops by itself";
const OPENED_ALONE: &str = "a sheet of another project, whose parts 10.0.0 takes for ones without a number";

fn theirs(report: &Value) -> Vec<Bare> {
    let nm = |v: &Value| (v.as_f64().unwrap() * 1e6).round() as i64;
    let bare = |v: &Value| {
        let at = v["items"]
            .get(0)
            .map(|i| Point::new(nm(&i["pos"]["x"]), nm(&i["pos"]["y"])));
        let text = |key: &str| v[key].as_str().unwrap().to_owned();
        (text("type"), text("description"), at)
    };
    report["schematic_parity"]
        .as_array()
        .unwrap()
        .iter()
        .map(bare)
        .collect()
}

/// What KiCad says of the same difference, or nothing where it is silent.
fn as_kicad(d: &Difference, board: &Board) -> Option<Bare> {
    let footprint = d.footprint.map(|f| &board.footprints[f]);
    let library = footprint.map_or("", |f| &f.library);
    let mut at = footprint.map(|f| f.place.at);
    let settings = |mark| format!("Footprint attributes don't match symbol: '{mark}' settings differ");
    let text = match &d.change {
        Change::Add => {
            let part = d.part.as_ref()?;
            format!("Missing footprint {} ({})", part.reference, part.value)
        }
        Change::Remove => "Extra footprint".into(),
        Change::RemoveRepeated(_) => "Duplicate footprints".into(),
        // KiCad names the reference where it means the value.
        Change::SetValue(_) => {
            let (reference, own) = (footprint?.reference(), footprint?.value());
            format!("Value ({reference}) doesn't match symbol value ({own})")
        }
        Change::Replace(to) => format!("{library} doesn't match footprint given by symbol ({to})"),
        Change::OddFootprint(filters) => {
            format!(
                "{library} doesn't match symbol's footprint filters ({})",
                filters.join(" ")
            )
        }
        Change::SetMark(Mark::DoNotFit, _) => settings("Do not populate"),
        Change::SetMark(Mark::NotInBom, _) => settings("Exclude from bill of materials"),
        Change::SetField { name, value } => match footprint?.property(name) {
            None if name != "Datasheet" && name != "Description" => {
                format!("Missing symbol field '{name}' in footprint")
            }
            own => format!(
                "Field '{name}' differs (PCB: '{}', Schematic: '{value}')",
                own.unwrap_or("")
            ),
        },
        Change::MoveToNet { pad, net } => {
            let pad = &footprint?.pads[*pad];
            at = Some(footprint?.place.apply(pad.at));
            let own = &board.nets[pad.net.0 as usize].name;
            match net {
                None => "No corresponding pin found in schematic".into(),
                Some(net) if own.is_empty() => format!("Pad missing net given by schematic ({net})"),
                Some(net) => format!("Pad net ({own}) doesn't match net given by schematic ({net})"),
            }
        }
        Change::MissingPad { number, net } if net.starts_with("unconnected-") => {
            format!("No pad found for pin {number} in schematic")
        }
        Change::MissingPad { number, net } => format!("No pad found for pin {number} ({net}) in schematic"),
        // 10.0.0 does not look at the last of these yet.
        Change::Rename(_) | Change::Link(_) | Change::SetMark(Mark::NotInPositions, _) => return None,
    };
    Some((d.change.key()?.into(), text, at))
}

/// Ours in KiCad's words. It stops at the first field of a footprint that differs.
fn ours(found: &[Difference], board: &Board) -> Vec<Bare> {
    let mut fields = HashMap::new();
    let said = found.iter().enumerate().filter(|(i, d)| {
        let is_field = matches!(d.change, Change::SetField { .. });
        !is_field || fields.entry(d.footprint).or_insert(*i) == i
    });
    said.filter_map(|(_, d)| as_kicad(d, board)).collect()
}

fn boards() -> Vec<PathBuf> {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut all = files(&PARTS.map(|p| corpus().join(p)), |n| n.ends_with(".kicad_pcb"));
    all.retain(|p| p.with_extension("kicad_sch").exists() && p.to_string_lossy().contains(&only));
    all
}

fn is_same(a: &Bare, b: &Bare) -> bool {
    let near = |a: Point, b: Point| (a.x - b.x).abs() <= 1000 && (a.y - b.y).abs() <= 1000;
    let same_place = match (a.2, b.2) {
        (Some(a), Some(b)) => near(a, b),
        (a, b) => a == b,
    };
    a.0 == b.0 && a.1 == b.1 && same_place
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn differences_are_those_of_kicad() {
    let mut table: BTreeMap<String, [usize; 3]> = BTreeMap::new();
    let (mut count, mut slowest, mut unknown) = (0, (Duration::ZERO, String::new()), vec![]);
    for path in boards() {
        let name = path.strip_prefix(corpus()).unwrap().display().to_string();
        let Some(report) = parity(&path) else {
            println!("KiCad gave no answer for {name}");
            continue;
        };
        count += 1;
        let board = load_board(&path).unwrap().board;
        let schematic = load_schematic(&path.with_extension("kicad_sch")).unwrap().schematic;
        let nets = Nets::build(&schematic);
        let started = Instant::now();
        let found = compare(&schematic, &nets, &board, Match::References);
        slowest = slowest.max((started.elapsed(), name.clone()));
        let (ours, mut theirs) = (ours(&found, &board), theirs(&report));
        theirs
            .iter()
            .for_each(|f| table.entry(f.0.clone()).or_default()[0] += 1);
        let mut extra = vec![];
        for f in ours {
            let row = table.entry(f.0.clone()).or_default();
            row[1] += 1;
            match theirs.iter().position(|t| is_same(&f, t)) {
                Some(at) => {
                    theirs.swap_remove(at);
                    row[2] += 1;
                }
                None => extra.push(f),
            }
        }
        for (sign, left) in [('+', extra), ('-', theirs)] {
            left.iter()
                .for_each(|f| println!("{sign} {name} {} {} {:?}", f.0, f.1, f.2));
            let is_known = KNOWN
                .iter()
                .any(|k| k.0 == sign && name.contains(k.1) && k.2 == left.len());
            if !left.is_empty() && !is_known {
                unknown.push((sign, name.clone(), left.len()));
            }
        }
    }
    println!("{:34}{:>8}{:>8}{:>8}", "kind", "KiCad", "ours", "same");
    for (kind, [theirs, ours, same]) in &table {
        println!("{kind:34}{theirs:>8}{ours:>8}{same:>8}");
    }
    println!("{count} boards, slowest: {:?} {}", slowest.0, slowest.1);
    println!("differences without a known reason: {unknown:#?}");
    assert!(count > 0 && unknown.is_empty());
}

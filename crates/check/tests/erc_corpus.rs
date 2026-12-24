//! The electrical checks on KiCad's own projects, against what KiCad's program finds in them.
//!
//! `cargo test --release -p ecad-check --test erc_corpus -- --ignored --nocapture`

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ecad_check::erc::{Finding, check, place};
use ecad_kicad::{load_erc_settings, load_libraries, load_schematic};
use ecad_model::{Point, Schematic, Severity};
use ecad_nets::Nets;
use serde_json::Value;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod truth;
use common::{corpus, files};
use truth::{PARTS, folders, report};

/// A finding without its words: its kind, how much it matters, and where its items are.
#[derive(Clone, Debug, PartialEq)]
struct Bare {
    kind: String,
    severity: String,
    at: Vec<Point>,
    text: String,
}

fn severity(of: Severity) -> String {
    let name = match of {
        Severity::Error => "error",
        Severity::Warning => "warning",
        Severity::Excluded => "excluded",
        Severity::Ignore => "ignore",
    };
    name.into()
}

fn ours(schematic: &Schematic, found: &[Finding]) -> Vec<Bare> {
    let bare = |f: &Finding| Bare {
        kind: f.kind.key().into(),
        severity: severity(f.severity),
        at: f.items.iter().filter_map(|&i| place(schematic, i)).collect(),
        text: f.text.clone(),
    };
    found.iter().map(bare).collect()
}

fn theirs(report: &Value) -> Vec<Bare> {
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    // The report has lengths a hundred times too small.
    let nm = |v: &Value| (v.as_f64().unwrap_or(0.0) * 1e8).round() as i64;
    let sheets = list(&report["sheets"]);
    let all = sheets.iter().flat_map(|s| list(&s["violations"]));
    let bare = |v: Value| Bare {
        kind: v["type"].as_str().unwrap().into(),
        severity: match v["excluded"].as_bool() {
            Some(true) => "excluded".into(),
            _ => v["severity"].as_str().unwrap().into(),
        },
        at: list(&v["items"])
            .iter()
            .map(|i| Point::new(nm(&i["pos"]["x"]), nm(&i["pos"]["y"])))
            .collect(),
        text: v["description"].as_str().unwrap().into(),
    };
    all.map(bare).collect()
}

fn same_place(a: Point, b: Point) -> bool {
    (a.x - b.x).abs() <= 10_000 && (a.y - b.y).abs() <= 10_000
}

/// How well two findings of one kind go together.
#[derive(Clone, Copy, PartialEq)]
enum Fit {
    /// The same items.
    All,
    /// One item at least. KiCad lists some in the order they have in its memory.
    One,
    /// Another item, for what is wrong with several and is said of one.
    Kind,
}

type Pair = (Bare, Bare, Fit);

/// The findings of two lists that go together, and what is left of each.
fn matched(ours: &[Bare], theirs: &[Bare]) -> (Vec<Pair>, Vec<Bare>, Vec<Bare>) {
    let all =
        |a: &Bare, b: &Bare| a.at.len() == b.at.len() && a.at.iter().all(|p| b.at.iter().any(|q| same_place(*p, *q)));
    let one = |a: &Bare, b: &Bare| a.at.iter().any(|p| b.at.iter().any(|q| same_place(*p, *q)));
    let (mut ours, mut theirs) = (ours.to_vec(), theirs.to_vec());
    let mut pairs = vec![];
    let any = |_: &Bare, _: &Bare| true;
    let passes: [(Fit, &dyn Fn(&Bare, &Bare) -> bool); 3] = [(Fit::All, &all), (Fit::One, &one), (Fit::Kind, &any)];
    for (fit, fits) in passes {
        let mut left = vec![];
        for a in ours {
            match theirs.iter().position(|b| a.kind == b.kind && fits(&a, b)) {
                Some(i) => pairs.push((a, theirs.swap_remove(i), fit)),
                None => left.push(a),
            }
        }
        ours = left;
    }
    (pairs, ours, theirs)
}

/// Every schematic that is the top of a project, or that no other sheet holds.
fn tops() -> Vec<PathBuf> {
    let roots = PARTS.map(|p| corpus().join(p));
    let all = files(&roots, |n| n.ends_with(".kicad_sch"));
    let mut children = HashSet::new();
    for path in &all {
        let text = String::from_utf8_lossy(&std::fs::read(path).unwrap()).into_owned();
        for key in ["\"Sheetfile\" \"", "\"Sheet file\" \""] {
            for rest in text.split(key).skip(1) {
                let name = rest.split('"').next().unwrap_or("");
                children.extend(path.parent().unwrap().join(name).canonicalize());
            }
        }
    }
    let only = std::env::var("ONLY").unwrap_or_default();
    let is_top = |p: &Path| p.with_extension("kicad_pro").exists() || !children.contains(&p.canonicalize().unwrap());
    all.into_iter()
        .filter(|p| is_top(p) && p.to_string_lossy().contains(&only))
        .collect()
}

#[derive(Default)]
struct Row {
    ours: usize,
    theirs: usize,
    same: usize,
    /// Those of `same` that name another item.
    elsewhere: usize,
    severities: usize,
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn findings_are_those_of_kicad() {
    let mut table: BTreeMap<String, Row> = BTreeMap::new();
    let mut slowest = (Duration::ZERO, String::new());
    let mut unasked = vec![];
    for path in tops() {
        let name = path.strip_prefix(corpus()).unwrap().display().to_string();
        let Some(report) = report("erc-10.0.0", &path, &["sch", "erc"]) else {
            unasked.push(name);
            continue;
        };
        let loaded = load_schematic(&path).unwrap().schematic;
        let settings = load_erc_settings(&path).unwrap();
        let nets = Nets::build(&loaded);
        let libraries = load_libraries(&path, &loaded, &folders());
        let started = Instant::now();
        let found = check(&loaded, &nets, &settings, Some(&libraries));
        slowest = slowest.max((started.elapsed(), name.clone()));
        let (ours, theirs) = (ours(&loaded, &found), theirs(&report));
        for f in &ours {
            table.entry(f.kind.clone()).or_default().ours += 1;
        }
        for f in &theirs {
            table.entry(f.kind.clone()).or_default().theirs += 1;
        }
        let (pairs, extra, missing) = matched(&ours, &theirs);
        for (a, b, fit) in pairs {
            let row = table.entry(a.kind.clone()).or_default();
            row.same += 1;
            row.elsewhere += usize::from(fit == Fit::Kind);
            if fit == Fit::Kind {
                println!("~ {name} {} {} / {}", a.kind, a.text, b.text);
            }
            row.severities += usize::from(a.severity == b.severity);
        }
        for (sign, list) in [("+", &extra), ("-", &missing)] {
            for f in list {
                let at: Vec<_> = f.at.iter().map(|p| (p.x as f64 / 1e6, p.y as f64 / 1e6)).collect();
                println!("{sign} {name} {} {} {at:?}", f.kind, f.text);
            }
        }
    }
    println!(
        "{:28}{:>8}{:>8}{:>8}{:>10}{:>10}",
        "kind", "KiCad", "ours", "same", "severity", "elsewhere"
    );
    for (kind, r) in &table {
        println!(
            "{kind:28}{:>8}{:>8}{:>8}{:>10}{:>10}",
            r.theirs, r.ours, r.same, r.severities, r.elsewhere
        );
    }
    println!("slowest: {:?} {}", slowest.0, slowest.1);
    println!("KiCad gave no answer for {unasked:?}");
}

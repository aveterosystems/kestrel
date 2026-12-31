//! The electrical checks on KiCad's own projects, against what KiCad's program finds in them.
//!
//! `cargo test --release -p ecad-check --test erc_corpus -- --ignored --nocapture`

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ecad_check::erc::{Finding, Kind, check, place};
use ecad_kicad::{load_erc_settings, load_libraries, load_schematic};
use ecad_model::{Point, Schematic, Severity};
use ecad_nets::Nets;
use ecad_spice::Project;
use serde_json::Value;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod known;
mod truth;
use common::{corpus, files};
use truth::{PARTS, electrical, folders};

/// A finding without its words: its kind, how much it matters, and where its items are.
#[derive(Clone, Debug, PartialEq)]
struct Bare {
    kind: String,
    severity: String,
    at: Vec<Point>,
    text: String,
    hidden: bool,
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

/// Whether KiCad 10.0.0 may lose the second of these for the first. It kept one of all on a sheet
/// that are equally far from the corner of the page (`CompareMarkers` in erc_settings.cpp), and one
/// of the two kinds about the footprint of a symbol, which had one name. Both were mended after it.
fn hides(a: &Finding, b: &Finding) -> bool {
    let far = |p: Point| i128::from(p.x).pow(2) + i128::from(p.y).pow(2);
    let as_far = a.at != b.at && far(a.at) == far(b.at);
    let one_name = (a.kind, b.kind) == (Kind::FootprintLinkIssues, Kind::FootprintFilter) && a.items == b.items;
    a.instance == b.instance && (as_far || one_name)
}

fn ours(schematic: &Schematic, found: &[Finding]) -> Vec<Bare> {
    let bare = |f: &Finding| Bare {
        kind: f.kind.key().into(),
        severity: severity(f.severity),
        at: f.items.iter().filter_map(|&i| place(schematic, i)).collect(),
        text: f.text.clone(),
        hidden: found.iter().any(|other| hides(other, f)),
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
        kind: match v["type"].as_str().unwrap() {
            // 10.0.0 gives footprints that fit no filter the name of missing ones.
            "footprint_link_issues" if v["description"].as_str().unwrap().contains("footprint filters") => {
                "footprint_filter".into()
            }
            other => other.into(),
        },
        severity: match v["excluded"].as_bool() {
            Some(true) => "excluded".into(),
            _ => v["severity"].as_str().unwrap().into(),
        },
        at: list(&v["items"])
            .iter()
            .map(|i| Point::new(nm(&i["pos"]["x"]), nm(&i["pos"]["y"])))
            .collect(),
        text: v["description"].as_str().unwrap().into(),
        hidden: false,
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
type Fits<'f> = &'f dyn Fn(&Bare, &Bare) -> bool;

/// The findings of two lists that go together, and what is left of each.
fn matched(ours: &[Bare], theirs: &[Bare]) -> (Vec<Pair>, Vec<Bare>, Vec<Bare>) {
    let all =
        |a: &Bare, b: &Bare| a.at.len() == b.at.len() && a.at.iter().all(|p| b.at.iter().any(|q| same_place(*p, *q)));
    let one = |a: &Bare, b: &Bare| a.at.iter().any(|p| b.at.iter().any(|q| same_place(*p, *q)));
    let (mut ours, mut theirs) = (ours.to_vec(), theirs.to_vec());
    let mut pairs = vec![];
    let any = |_: &Bare, _: &Bare| true;
    let passes: [(Fit, Fits); 3] = [(Fit::All, &all), (Fit::One, &one), (Fit::Kind, &any)];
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
    /// Those of `ours` that KiCad found and lost.
    hidden: usize,
}

/// How our findings go with those of KiCad, over all projects.
#[derive(Default)]
struct Comparison {
    table: BTreeMap<String, Row>,
    /// How many differ, by who alone found them, the kind and the project.
    left: BTreeMap<(char, String, String), usize>,
    slowest: (Duration, String),
    unasked: Vec<String>,
}

impl Comparison {
    fn row(&mut self, of: &Bare) -> &mut Row {
        self.table.entry(of.kind.clone()).or_default()
    }

    fn add(&mut self, name: &str, ours: &[Bare], theirs: &[Bare]) {
        ours.iter().for_each(|f| self.row(f).ours += 1);
        theirs.iter().for_each(|f| self.row(f).theirs += 1);
        let (pairs, extra, missing) = matched(ours, theirs);
        for (a, b, fit) in pairs {
            let row = self.row(&a);
            row.same += 1;
            row.elsewhere += usize::from(fit == Fit::Kind);
            row.severities += usize::from(a.severity == b.severity);
            if fit == Fit::Kind {
                println!("~ {name} {} {} / {}", a.kind, a.text, b.text);
            }
        }
        for (sign, list) in [('+', &extra), ('-', &missing)] {
            for f in list {
                if f.hidden {
                    self.row(f).hidden += 1;
                    continue;
                }
                *self.left.entry((sign, f.kind.clone(), name.into())).or_default() += 1;
                let at: Vec<_> = f.at.iter().map(|p| (p.x as f64 / 1e6, p.y as f64 / 1e6)).collect();
                println!("{sign} {name} {} {} {at:?}", f.kind, f.text);
            }
        }
    }

    /// Prints the table by kind, and fails when something differs that is not known.
    fn finish(&self) {
        println!(
            "{:28}{:>8}{:>8}{:>8}{:>10}{:>10}{:>8}",
            "kind", "KiCad", "ours", "same", "severity", "elsewhere", "hidden"
        );
        for (kind, r) in &self.table {
            println!(
                "{kind:28}{:>8}{:>8}{:>8}{:>10}{:>10}{:>8}",
                r.theirs, r.ours, r.same, r.severities, r.elsewhere, r.hidden
            );
        }
        println!("slowest: {:?} {}", self.slowest.0, self.slowest.1);
        println!("KiCad gave no answer for {:?}", self.unasked);
        let unknown: Vec<_> = self.left.iter().filter(|(k, n)| !known::is_known(k, **n)).collect();
        println!("differences without a known reason: {unknown:#?}");
        assert!(!self.table.is_empty() && unknown.is_empty());
        assert!(self.table.values().all(|r| r.same == r.severities), "severities differ");
    }
}

/// Compares every project, with its own settings, or in the kinds it switches off once they are on.
fn compare(switched_off: bool) {
    let mut comparison = Comparison::default();
    for path in tops() {
        let name = path.strip_prefix(corpus()).unwrap().display().to_string();
        let Some(report) = electrical(&path, switched_off) else {
            comparison.unasked.push(name);
            continue;
        };
        let mut loaded = load_schematic(&path).unwrap().schematic;
        let settings = load_erc_settings(&path).unwrap();
        let own = loaded.check_settings.severities.clone();
        if switched_off {
            Arc::make_mut(&mut loaded.check_settings).severities =
                Kind::ALL.iter().map(|k| (k.key().into(), Severity::Error)).collect();
        }
        let nets = Nets::build(&loaded);
        let libraries = load_libraries(&path, &loaded, &folders());
        let started = Instant::now();
        let project = Project {
            folder: path.parent().unwrap().to_owned(),
            shared_symbols: Some(folders().shared.join("symbols")),
        };
        let found = check(&loaded, &nets, &settings, Some(&libraries), Some(&project));
        comparison.slowest = comparison.slowest.clone().max((started.elapsed(), name.clone()));
        let (mut ours, mut theirs) = (ours(&loaded, &found), theirs(&report));
        if switched_off {
            let is_off = |k: &Kind| *own.get(k.key()).unwrap_or(&k.usual()) == Severity::Ignore;
            let off: Vec<_> = Kind::ALL.iter().filter(|k| is_off(k)).map(|k| k.key()).collect();
            ours.retain(|f| off.contains(&&*f.kind));
            theirs.retain(|f| off.contains(&&*f.kind));
        }
        comparison.add(&name, &ours, &theirs);
    }
    comparison.finish();
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn findings_are_those_of_kicad() {
    compare(false);
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn kinds_that_projects_switch_off_are_those_of_kicad() {
    compare(true);
}

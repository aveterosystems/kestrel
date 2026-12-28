//! How much of what is right on ten boards is found, against labels that were written by hand before the finder ran.
//!
//! `cargo test --release -p ecad-needs --test labels -- --ignored --nocapture` prints the table, and with
//! `SHOW=<part of a board's name>` what was missed and what was wrong on that board.

mod corpus;

use std::collections::{BTreeMap, HashMap};

use corpus::Design;
use ecad_needs::{Ask, Findings, Kind, Need, PinName, find, part_id};

/// One line of a label file, or one thing that was found, written the same way.
#[derive(Debug)]
struct Line {
    kinds: Vec<String>,
    fields: Vec<String>,
    is_optional: bool,
}

#[derive(Debug, Default, Clone, Copy)]
struct Score {
    found: usize,
    missed: usize,
    wrong: usize,
}

fn read(text: &str) -> (String, Vec<Line>) {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let board = lines.next().unwrap().strip_prefix("board ").unwrap().to_owned();
    let line = |line: &str| {
        let is_optional = line.starts_with('?');
        let mut words = line.trim_start_matches('?').split_whitespace();
        let kinds = words.next().unwrap().split('|').map(str::to_owned).collect();
        let fields = words.map(str::to_owned).collect();
        Line {
            kinds,
            fields,
            is_optional,
        }
    };
    (board, lines.map(line).collect())
}

impl Line {
    fn new(kind: &str, fields: Vec<String>) -> Self {
        Self {
            kinds: vec![kind.to_owned()],
            fields,
            is_optional: false,
        }
    }

    /// Whether something found is what this label asks for.
    fn takes(&self, found: &Self) -> bool {
        let fits = |wanted: &str, found: &str| {
            let one = |wanted: &str, found: &str| {
                let same_figure = || Some(wanted.parse::<f64>().ok()? == found.parse::<f64>().ok()?);
                wanted == "*"
                    || wanted == found
                    || found.split_once('.').is_some_and(|(part, _)| part == wanted)
                    || same_figure() == Some(true)
            };
            wanted
                .split('|')
                .any(|wanted| found.split('|').any(|found| one(wanted, found)))
        };
        let all = |found: &[String]| {
            self.fields.len() == found.len() && self.fields.iter().zip(found).all(|(w, f)| fits(w, f))
        };
        let [ref kind] = found.kinds[..] else { return false };
        // Neither the pins of a crystal or a resistor nor the nets of a pair have an order that anybody agrees on.
        let turned = || match &found.fields[..] {
            [part, one, other] if kind == "crystal" || kind == "sense" => {
                all(&[part.clone(), other.clone(), one.clone()])
            }
            [one, other] if kind == "pair" => all(&[other.clone(), one.clone()]),
            _ => false,
        };
        self.kinds.contains(kind) && (all(&found.fields) || turned())
    }
}

/// What was found, as lines like those of the labels.
fn lines(design: &Design, findings: &Findings) -> Vec<Line> {
    let parts = &design.board.footprints;
    let names: HashMap<_, _> = parts
        .iter()
        .rev()
        .map(|f| (part_id(f), f.reference().to_owned()))
        .collect();
    let pin = |pin: &PinName| format!("{}.{}", names[&pin.part], pin.number);
    let net = |net: ecad_model::NetId| design.board.nets[net.0 as usize].name.to_string();
    let place = |part: Option<usize>| part.map_or(String::new(), |p| parts[p].reference().to_owned());
    let mut out: Vec<Line> = findings
        .supplies
        .iter()
        .map(|s| {
            let volts = s.volts.map_or(String::new(), |v| v.to_string());
            Line::new("supply", vec![net(s.net), volts, place(s.maker)])
        })
        .collect();
    out.extend(
        findings
            .pairs
            .iter()
            .map(|p| Line::new("pair", vec![net(p.0), net(p.1)])),
    );
    out.extend(findings.hot.iter().map(|h| Line::new("hot", vec![place(Some(h.part))])));
    // Those with two pins come as two needs.
    let mut twins: BTreeMap<(&str, String), Vec<String>> = BTreeMap::new();
    for Need { kind, ask, .. } in &findings.needs {
        let line = match (kind, ask) {
            (Kind::Crystal | Kind::Sense, Ask::Near { what, to, .. }) => {
                let kind = if *kind == Kind::Crystal { "crystal" } else { "sense" };
                twins
                    .entry((kind, names[what.part()].clone()))
                    .or_default()
                    .push(pin(to));
                continue;
            }
            (_, Ask::Near { what, to, .. }) => {
                let part = names[what.part()].clone();
                let word = match kind {
                    Kind::Decoupling => "decoupling",
                    Kind::Bulk => "bulk",
                    Kind::Input => "input",
                    Kind::Output => "output",
                    Kind::Bootstrap => "bootstrap",
                    Kind::Flying => "flying",
                    Kind::Feedback => "feedback",
                    Kind::Setting => "setting",
                    Kind::Reset => "reset",
                    Kind::Inductor => "inductor",
                    Kind::CrystalCapacitor => "load",
                    Kind::CrystalResistor => "crystal-resistor",
                    Kind::Series => "series",
                    Kind::Matching => "matching",
                    Kind::Snubber => "snubber",
                    Kind::Pull => "pull",
                    Kind::Group => "group",
                    // The order of its lines is what is labelled.
                    Kind::Protection => continue,
                    other => panic!("{other:?}"),
                };
                let fields = match kind {
                    Kind::Pull => vec![part],
                    Kind::Group => vec![part, names[&to.part].clone()],
                    _ => vec![part, pin(to)],
                };
                Line::new(word, fields)
            }
            (_, Ask::Loop { pads }) => {
                // The label names the part that switches, and the loop has its diode as well.
                let passed: Vec<&str> = pads[1..].iter().map(|pin| &*names[&pin.part]).collect();
                Line::new("loop", vec![names[&pads[0].part].clone(), passed.join("|")])
            }
            (Kind::Protection, Ask::Order { pads }) => {
                let mut fields: Vec<String> = pads.iter().map(pin).collect();
                fields.resize(3, String::new());
                Line::new("esd", fields)
            }
            (Kind::Antenna, Ask::Edge { part } | Ask::Apart { part, .. }) => {
                Line::new("antenna", vec![names[part].clone()])
            }
            (_, Ask::Edge { part }) => Line::new("edge", vec![names[part].clone()]),
            _ => continue,
        };
        out.push(line);
    }
    out.extend(twins.into_iter().map(|((kind, part), pins)| {
        let fields = std::iter::once(part).chain(pins).collect();
        Line::new(kind, fields)
    }));
    out
}

/// The finders were improved on these until few mistakes were left.
#[test]
#[ignore = "needs scripts/corpus.sh"]
fn boards_the_finders_were_tuned_on() {
    let all = score(&[
        ("royalblue54L_feather", include_str!("labels/royalblue54L_feather.txt")),
        ("stickhub", include_str!("labels/stickhub.txt")),
        ("cm5_minima", include_str!("labels/cm5_minima.txt")),
        ("openair-max", include_str!("labels/openair-max.txt")),
        ("pic_programmer", include_str!("labels/pic_programmer.txt")),
        ("tiny_tapeout", include_str!("labels/tiny_tapeout.txt")),
        ("kit-dev-coldfire", include_str!("labels/kit-dev-coldfire.txt")),
    ]);
    assert!(all.found >= 569 && all.wrong <= 25, "{all:?}");
}

/// The first run found 46, missed 10 and had 4 wrong. Since then only the voltage of a 78L05 was mended for them.
#[test]
#[ignore = "needs scripts/corpus.sh"]
fn boards_the_finders_had_not_seen() {
    score(&[
        ("interf_u", include_str!("labels/interf_u.txt")),
        ("complex_hierarchy", include_str!("labels/complex_hierarchy.txt")),
        ("sonde_xilinx", include_str!("labels/sonde_xilinx.txt")),
    ]);
}

/// Prints the tables and gives the sum.
fn score(boards: &[(&str, &str)]) -> Score {
    let show = std::env::var("SHOW").ok();
    let mut total: BTreeMap<String, Score> = BTreeMap::new();
    for (name, text) in boards {
        let (path, labels) = read(text);
        let design = Design::open(&path);
        let found = lines(&design, &find(&design.board, &design.schematic));
        let is_shown = show.as_ref().is_some_and(|s| name.contains(&**s));
        let mut own = Score::default();
        for label in labels.iter().filter(|l| !l.is_optional) {
            let is_found = found.iter().any(|f| label.takes(f));
            let score = total.entry(label.kinds[0].clone()).or_default();
            for score in [score, &mut own] {
                score.found += usize::from(is_found);
                score.missed += usize::from(!is_found);
            }
            if is_shown && !is_found {
                println!("missed {} {}", label.kinds.join("|"), label.fields.join(" "));
            }
        }
        for found in found.iter().filter(|f| !labels.iter().any(|l| l.takes(f))) {
            total.entry(found.kinds[0].clone()).or_default().wrong += 1;
            own.wrong += 1;
            if is_shown {
                println!("wrong  {} {}", found.kinds[0], found.fields.join(" "));
            }
        }
        println!(
            "{name:22} found {:3}  missed {:3}  wrong {:3}",
            own.found, own.missed, own.wrong
        );
    }
    println!();
    let mut all = Score::default();
    for (kind, score) in &total {
        println!(
            "{kind:22} found {:3}  missed {:3}  wrong {:3}",
            score.found, score.missed, score.wrong
        );
        all.found += score.found;
        all.missed += score.missed;
        all.wrong += score.wrong;
    }
    println!(
        "{:22} found {:3}  missed {:3}  wrong {:3}",
        "all", all.found, all.missed, all.wrong
    );
    all
}

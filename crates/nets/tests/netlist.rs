//! The nets of KiCad's own projects, against the netlists KiCad's program writes of them.
//!
//! `cargo test --release -p ecad-nets -- --ignored --nocapture`

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use ecad_kicad::{Tree, load_schematic};
use ecad_model::Schematic;
use ecad_nets::{Item, Nets, Page, pins, stacked};

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
use common::{Folder, corpus, each, files, kicad};

/// The pads on every net that has any, as KiCad lists them.
type Netlist = BTreeMap<String, BTreeSet<(String, String)>>;

fn ours(s: &Schematic, nets: &Nets) -> Netlist {
    let mut all = Netlist::new();
    for net in nets.all() {
        for &(instance, item) in nets.items(net) {
            let Item::Pin(symbol, pin) = item else { continue };
            let page = Page::new(s, instance as usize).unwrap();
            let symbol = &page.sheet().symbols[symbol as usize];
            let reference = page.reference(symbol);
            if reference.starts_with('#') || !symbol.on_board {
                continue;
            }
            let pin = pins(page.sheet(), symbol, page.unit(symbol)).nth(pin as usize).unwrap();
            let pads = stacked(&pin.number).unwrap_or_else(|| vec![pin.number.to_string()]);
            let name = nets.name(net).to_owned();
            all.entry(name)
                .or_default()
                .extend(pads.into_iter().map(|p| (reference.to_owned(), p)));
        }
    }
    all
}

fn theirs(path: &Path) -> Option<Netlist> {
    let tree = Tree::read(path).ok()?;
    let mut all = Netlist::new();
    for net in tree.root().get("nets")?.children() {
        let Some(name) = net.get("name") else { continue };
        let text = |n: ecad_kicad::Node| n.arg(0).map(|a| a.text().into_owned()).unwrap_or_default();
        let pads = all.entry(text(name)).or_default();
        for node in net.all("node") {
            pads.insert((text(node.get("ref")?), text(node.get("pin")?)));
        }
    }
    Some(all)
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let path = entry.unwrap().path();
        let to = to.join(path.file_name().unwrap());
        let wanted = path
            .extension()
            .is_some_and(|e| ["kicad_sch", "kicad_pro", "kicad_sym"].iter().any(|w| e == *w));
        if path.is_dir() {
            copy(&path, &to);
        } else if wanted {
            std::fs::copy(&path, &to).unwrap();
        }
    }
}

static KICAD: Mutex<()> = Mutex::new(());

/// Every schematic that is the top of a project.
fn tops() -> Vec<PathBuf> {
    let roots = [corpus().join("demos"), corpus().join("qa/data")];
    let mut all = files(&roots, |n| n.ends_with(".kicad_sch"));
    all.retain(|p| p.with_extension("kicad_pro").exists());
    if let Ok(only) = std::env::var("ONLY") {
        all.retain(|p| p.to_string_lossy().contains(&only));
    }
    all
}

const LOST: &str =
    "KiCad 10.0.0 loses buses such as I2C_{SYS} between sheets, and the project's own board has our names";
const FIXED: &str = "a fault KiCad has put right since 10.0.0";
const LOCAL: &str = "the model has no power symbols that only count on their own sheet";
const SUMS: &str = "expressions in @{} are not worked out";
const UNNUMBERED: &str = "KiCad 10.0.0 does not name nets after parts without a number";

/// Projects that differ from KiCad, and why.
const KNOWN: &[(&str, &str)] = &[
    ("jetson-agx-thor-baseboard", LOST),
    ("RoyalBlue54L-Feather", LOST),
    ("issue19951", FIXED),
    ("issue21798", FIXED),
    ("issue23719", FIXED),
    ("BusAndVectors", FIXED),
    ("issue25406", FIXED),
    ("bugtest", "the model has no other functions of a pin"),
    ("issue22938", LOCAL),
    ("issue25943", LOCAL),
    ("jumpers", "the model has no pins joined inside a part"),
    ("issue23962", SUMS),
    ("issue24044", SUMS),
    ("issue23403", "KiCad lists nothing of a project with several top sheets"),
    ("issue25112", UNNUMBERED),
    ("ampli_ht", UNNUMBERED),
    ("complex_hierarchy_shared/complex_hierarchy", UNNUMBERED),
    ("issue16915", UNNUMBERED),
    ("test_multiunit_reannotate_4", UNNUMBERED),
];

#[test]
#[ignore = "needs the corpus and KiCad"]
fn nets_are_those_of_kicad() {
    let report = Mutex::new(vec![]);
    let tops = tops();
    each(&tops, |path| {
        let name = path.strip_prefix(corpus()).unwrap().display().to_string();
        let folder = Folder::new("nets");
        copy(path.parent().unwrap(), &folder.0);
        let top = folder.0.join(path.file_name().unwrap());
        // `KICAD_NETS` names a folder to keep KiCad's answers in for the next time.
        let kept = std::env::var_os("KICAD_NETS").map(PathBuf::from);
        let out = kept
            .unwrap_or_else(|| folder.0.clone())
            .join(name.replace('/', "~") + ".net");
        if !out.exists() {
            // One at a time: KiCad fails now and then when many start at once.
            let _one = KICAD.lock().unwrap();
            kicad(&[
                "sch",
                "export",
                "netlist",
                "--format",
                "kicadsexpr",
                "-o",
                out.to_str().unwrap(),
                top.to_str().unwrap(),
            ]);
        }
        let theirs = theirs(&out);
        let loaded = load_schematic(&top);
        let line = match (theirs, loaded) {
            (None, l) => (
                0,
                0,
                0,
                format!(
                    "\n    KiCad gives no netlist, and we {}",
                    if l.is_ok() { "read it" } else { "do not either" }
                ),
            ),
            (_, Err(e)) => (1, 0, 0, format!("not read: {e:?}")),
            (Some(theirs), Ok(l)) => {
                let ours = ours(&l.schematic, &Nets::build(&l.schematic));
                let sets = |n: &Netlist| n.values().filter(|p| !p.is_empty()).cloned().collect::<BTreeSet<_>>();
                let (a, b) = (sets(&ours), sets(&theirs));
                let split = a.symmetric_difference(&b).count();
                let names = theirs.iter().filter(|(n, p)| ours.get(*n) != Some(p)).count();
                let mut say = String::new();
                for (n, p) in theirs.iter().filter(|(n, p)| ours.get(*n) != Some(p)).take(4) {
                    let near = ours.iter().find(|(_, o)| o.intersection(p).next().is_some());
                    say += &format!("\n    theirs {n} {p:?}\n    ours   {near:?}")
                        .chars()
                        .take(500)
                        .collect::<String>();
                }
                for (n, p) in ours
                    .iter()
                    .filter(|(n, p)| !p.is_empty() && !theirs.contains_key(*n))
                    .take(4)
                {
                    say += &format!("\n    only ours {n} {p:?}")
                        .chars()
                        .take(500)
                        .collect::<String>();
                }
                (theirs.len(), split, names, say)
            }
        };
        report.lock().unwrap().push((name, line));
    });
    let mut report = report.into_inner().unwrap();
    report.sort();
    let mut totals = (0, 0, 0, 0);
    let mut unknown = vec![];
    for (name, (nets, split, names, say)) in &report {
        totals = (
            totals.0 + 1,
            totals.1 + nets,
            totals.2 + (*split > 0) as usize,
            totals.3 + (*names > 0) as usize,
        );
        if *split > 0 || *names > 0 || *nets == 0 {
            println!("{name}: {nets} nets, {split} joined otherwise, {names} not the same{say}");
        }
        if *split > 0 || *names > 0 {
            let why = KNOWN.iter().find(|k| name.contains(k.0));
            println!("    because: {}", why.map_or("NOT KNOWN", |k| k.1));
            unknown.extend(why.is_none().then_some(name));
        }
    }
    println!(
        "{} projects, {} nets, {} with pins joined otherwise, {} with any difference",
        totals.0, totals.1, totals.2, totals.3
    );
    assert!(
        totals.0 > 0 && unknown.is_empty(),
        "differs for no known reason: {unknown:?}"
    );
}

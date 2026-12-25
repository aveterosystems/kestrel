//! KiCad's own projects, spoiled at random and from nothing, against their schematics.
//!
//! `cargo test --release -p ecad-update --test corpus -- --ignored --nocapture --test-threads 1`, with `ONLY=video`
//! for one project and `SEED=7` for other damage.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use ecad_check::parity::{Change, Difference};
use ecad_edit::{Command, History, Item, PadUpdate, PartUpdate, Setting, Update};
use ecad_kicad::{Node, Tree};
use ecad_model::*;
use serde_json::Value;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
#[path = "../../edit/tests/common/compare.rs"]
#[allow(dead_code)]
mod compare;
mod project;
#[path = "../../check/tests/truth/mod.rs"]
mod truth;
use common::{Folder, corpus, files};
use project::Project;

fn boards() -> Vec<PathBuf> {
    let only = std::env::var("ONLY").unwrap_or_default();
    let mut all = files(&truth::PARTS.map(|p| corpus().join(p)), |n| n.ends_with(".kicad_pcb"));
    all.retain(|p| p.with_extension("kicad_sch").exists() && p.to_string_lossy().contains(&only));
    all
}

fn name(path: &Path) -> String {
    path.strip_prefix(corpus()).unwrap().display().to_string()
}

/// The project in a folder of its own, without what is only for looking at.
fn copied(board: &Path) -> (Folder, Project) {
    let folder = Folder::new("update");
    let from = board.parent().unwrap();
    let wanted = [".kicad_", "-lib-table"];
    for path in files(&[from.to_owned()], |n| wanted.iter().any(|w| n.contains(w))) {
        let to = folder.0.join(path.strip_prefix(from).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(path, to).unwrap();
    }
    let project = Project::open(&folder.0.join(board.file_name().unwrap()), truth::folders());
    (folder, project)
}

/// Numbers that look random and are the same every time.
struct Random(u64);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) as usize % end.max(1)
    }
}

/// Spoils some parts, each in one way, but for those that differ already. Gives the uuids of those parts.
fn spoil(project: &mut Project, h: &mut History, random: &mut Random) -> HashSet<Arc<str>> {
    let names: Vec<Arc<str>> = h.board().footprints.iter().map(|f| f.library.clone()).collect();
    let footprints = project.footprints(h.board(), &names);
    let odd: HashSet<_> = project
        .differences(h.board())
        .into_iter()
        .filter_map(|d| d.footprint)
        .collect();
    let others: Vec<_> = footprints
        .by_name
        .iter()
        .filter_map(|(n, f)| Some((n.clone(), f.clone().ok()?)))
        .collect();
    let mut touched = HashSet::new();
    let mut gone = vec![];
    for n in 0..h.board().footprints.len() {
        let part = h.board().footprints[n].clone();
        if part.locked || odd.contains(&n) || random.below(4) != 0 {
            continue;
        }
        let nets = h.board().nets.len();
        let items = vec![Item::Footprint(n as u32)];
        let set = |to| Command::Set {
            items: items.clone(),
            to,
        };
        let change = |change| {
            Command::Update(Arc::new(Update {
                parts: vec![(n as u32, change)],
                ..Default::default()
            }))
        };
        // What cannot be found in a library cannot come back.
        let is_found = footprints.by_name.get(&part.library).is_some_and(|f| f.is_ok());
        let command = match random.below(6) {
            0 if is_found => {
                gone.extend(items);
                touched.insert(part.uuid.clone());
                continue;
            }
            1 => set(Setting::Value("spoiled".into())),
            2 => set(Setting::Reference(format!("X{n}").into())),
            3 if !part.pads.is_empty() => change(PartUpdate {
                pads: vec![PadUpdate {
                    pad: random.below(part.pads.len()),
                    net: NetId(random.below(nets) as u32),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            4 if is_found => change(PartUpdate {
                footprint: Some(others[random.below(others.len())].clone()),
                ..Default::default()
            }),
            _ => change(PartUpdate {
                do_not_fit: Some(!part.flags.do_not_fit),
                fields: vec![("Spoiled".into(), "yes".into())],
                ..Default::default()
            }),
        };
        h.apply(&command).unwrap();
        touched.insert(part.uuid.clone());
    }
    h.apply(&Command::Delete { items: gone }).unwrap();
    touched
}

/// Everything on the first level of a file, but for the parts with these names and what goes by its net.
fn rest(text: &[u8], touched: &HashSet<Arc<str>>) -> Vec<Vec<u8>> {
    let tree = Tree::parse(text.to_vec()).unwrap();
    let is_rest = |n: &Node| match n.head() {
        b"footprint" | b"module" => {
            let uuid = n.get("uuid").or(n.get("tstamp")).and_then(|u| u.arg(0));
            uuid.is_none_or(|u| !touched.contains(&*u.text()))
        }
        // Old files count their nets, and the groups name what is in them.
        head => !matches!(
            head,
            b"net" | b"net_class" | b"segment" | b"arc" | b"via" | b"zone" | b"group"
        ),
    };
    tree.root().args().filter(is_rest).map(|n| n.raw().to_vec()).collect()
}

/// What stays different, in words that do not depend on where a part is in the list.
fn left(all: &[Difference], board: &Board) -> Vec<String> {
    let word = |d: &Difference| {
        let pad = match &d.change {
            Change::MoveToNet { pad, .. } => d.footprint.map(|f| board.footprints[f].pads[*pad].number.clone()),
            _ => None,
        };
        format!("{} {pad:?} {}", d.reference, d.text)
    };
    let mut words: Vec<_> = all.iter().map(word).collect();
    words.sort();
    words
}

/// What KiCad says that differs, but not where, as new parts are elsewhere.
fn kicad_says(path: &Path) -> HashMap<String, usize> {
    try_kicad(path).unwrap_or_else(|| panic!("KiCad cannot read {}", path.display()))
}

/// The same, or `None` for a board that KiCad does not read.
fn try_kicad(path: &Path) -> Option<HashMap<String, usize>> {
    let report: Value = truth::parity_of_copy(path)?;
    let mut found = HashMap::new();
    for f in report["schematic_parity"].as_array().unwrap() {
        *found.entry(format!("{} {}", f["type"], f["description"])).or_default() += 1;
    }
    Some(found)
}

/// The findings that are more than before, or not there before.
fn new_findings(now: &HashMap<String, usize>, before: &HashMap<String, usize>) -> Vec<String> {
    let more = now.iter().filter(|(what, n)| before.get(*what).is_none_or(|b| b < n));
    more.map(|(what, n)| format!("{n} x {what}")).collect()
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn random_damage_is_put_right() {
    let seed = std::env::var("SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let with_kicad = std::env::var_os("NO_KICAD").is_none();
    let mut wrong = vec![];
    for path in boards() {
        let (_folder, mut project) = copied(&path);
        if project.board.board.footprints.is_empty() {
            continue;
        }
        let name = name(&path);
        // As the schematic has it from the start, so that only the damage is left to find.
        let mut h = History::new(project.board.board.clone());
        let at_first = project.update(&mut h);
        project.save(&h.board().clone());
        let (first, _) = project.proposals(&project.board.board.clone());
        let first: Vec<_> = first.into_iter().map(|p| p.difference).collect();
        let first = left(&first, &project.board.board);
        let start = std::fs::read(&project.path).unwrap();
        let before = if with_kicad {
            kicad_says(&project.path)
        } else {
            HashMap::new()
        };

        let mut h = History::new(project.board.board.clone());
        let mut touched = spoil(&mut project, &mut h, &mut Random(seed * 0x9E37_79B9 + 1));
        project.save(&h.board().clone());
        let spoiled = project.board.board.clone();
        let mut h = History::new(spoiled.clone());
        let started = Instant::now();
        let count = project.update(&mut h);
        let took = started.elapsed();
        let updated = h.board().clone();
        assert_eq!(h.undo().is_some(), count > 0);
        compare::assert_same(h.board(), &spoiled);
        let live = left(&project.differences(&updated), &updated);
        project.save(&updated);
        let read = project.board.board.clone();
        if let Some(at) = compare::difference_but_names(&read, &updated) {
            wrong.push(format!("{name}: saving changed it: {}", &at[..at.len().min(30000)]));
        }
        let last = left(&project.differences(&read), &read);
        // Parts put right for the first time, as the ones with an obstacle were, count as touched as well.
        touched.extend(
            read.footprints
                .iter()
                .filter(|f| f.uuid.is_empty())
                .map(|f| f.uuid.clone()),
        );
        let now: HashSet<_> = rest(&std::fs::read(&project.path).unwrap(), &HashSet::new())
            .into_iter()
            .collect();
        let lost = rest(&start, &touched).iter().filter(|t| !now.contains(*t)).count();
        let after = if with_kicad {
            kicad_says(&project.path)
        } else {
            HashMap::new()
        };
        let new = new_findings(&after, &before);
        println!(
            "{name}: {at_first} at first, {} cannot; {} parts spoiled, {count} changes in {took:.0?}",
            first.len(),
            touched.len()
        );
        let more: Vec<_> = last.iter().filter(|d| !first.contains(d)).collect();
        if !more.is_empty() || live != last || lost > 0 || !new.is_empty() {
            wrong.push(format!(
                "{name}: left {more:#?}, {lost} others changed, before saving {} and after {}, KiCad {new:#?}",
                live.len(),
                last.len()
            ));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// A part with the numbers and nets of its pads.
type Joined = (Arc<Footprint>, Vec<(Arc<str>, Arc<str>)>);

/// The parts by their symbols, with the nets of pads that have a number.
fn joins(board: &Board) -> HashMap<Arc<str>, Joined> {
    let nets = |f: &Footprint| {
        let pads = f.pads.iter().filter(|p| !p.number.is_empty());
        let mut all: Vec<_> = pads
            .map(|p| (p.number.clone(), board.nets[p.net.0 as usize].name.clone()))
            .collect();
        all.sort();
        all
    };
    let linked = board
        .footprints
        .iter()
        .filter_map(|f| Some((f.path.clone()?, (f.clone(), nets(f)))));
    linked.collect()
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn an_empty_board_gets_everything() {
    let with_kicad = std::env::var_os("NO_KICAD").is_none();
    let mut wrong = vec![];
    let mut all_same = [0; 2];
    for path in boards() {
        let (_folder, mut project) = copied(&path);
        let name = name(&path);
        let finished = project.board.board.clone();
        let known = with_kicad
            .then(|| try_kicad(&project.path))
            .flatten()
            .unwrap_or_default();
        std::fs::write(&project.path, "(kicad_pcb (version 20260206) (generator \"pcbnew\"))\n").unwrap();
        project = Project::open(&project.path, truth::folders());
        let empty = project.board.board.clone();
        let mut h = History::new(empty.clone());
        let started = Instant::now();
        let count = project.update(&mut h);
        let took = started.elapsed();
        let updated = h.board().clone();
        // Nothing was done where no library was found.
        assert_eq!(h.undo().is_some(), count > 0);
        compare::assert_same(h.board(), &empty);
        project.save(&updated);
        let read = project.board.board.clone();
        if let Some(at) = compare::difference_but_names(&read, &updated) {
            wrong.push(format!("{name}: saving changed it: {}", &at[..at.len().min(30000)]));
        }
        let (still, _) = project.proposals(&read);
        for p in still.iter().filter(|p| p.obstacle.is_none()) {
            wrong.push(format!("{name}: {} {} {}", p.kind.title(), p.subject, p.note));
        }
        let bodies: Vec<_> = (0..read.footprints.len())
            .map(|n| ecad_edit::body(&read, Item::Footprint(n as u32)))
            .collect();
        for (n, a) in bodies.iter().enumerate() {
            let apart = |b: &Rect| a.max.x < b.min.x || b.max.x < a.min.x || a.max.y < b.min.y || b.max.y < a.min.y;
            if !bodies[n + 1..].iter().all(apart) {
                wrong.push(format!(
                    "{name}: {} lies on another part",
                    read.footprints[n].reference()
                ));
            }
        }
        // The finished board, where it is as the schematic says itself.
        let odd: HashSet<_> = project
            .differences(&finished)
            .into_iter()
            .filter_map(|d| d.footprint)
            .collect();
        let odd: HashSet<_> = odd
            .into_iter()
            .filter_map(|f| finished.footprints[f].path.clone())
            .collect();
        let (made, theirs) = (joins(&read), joins(&finished));
        let mut same = 0;
        for (path, (part, nets)) in theirs.iter().filter(|(path, _)| !odd.contains(*path)) {
            let Some((own, own_nets)) = made.get(path) else {
                continue;
            };
            let is_same = own.reference() == part.reference() && own.value() == part.value();
            if is_same && own_nets == nets {
                same += 1;
            } else if is_same && own.pads.len() != part.pads.len() {
                println!("  {name}: {} has other pads in its library", own.reference());
            } else {
                wrong.push(format!("{name}: {} {own_nets:?} but {nets:?}", own.reference()));
            }
        }
        all_same = [all_same[0] + same, all_same[1] + read.footprints.len()];
        println!(
            "{name}: {count} parts in {took:.0?}, {} cannot, {same} of {} as on the finished board",
            still.iter().filter(|p| p.obstacle.is_some()).count(),
            theirs.len(),
        );
        if with_kicad && count > 0 {
            let refused: Vec<_> = still.iter().map(|p| p.difference.reference.to_string()).collect();
            let mut found = kicad_says(&project.path);
            // Each of ours that cannot be put right is one of KiCad's as well, and some it finds on the finished board.
            found.retain(|what, count| {
                let is_refused = refused.iter().any(|r| what.contains(&format!(" {r} ")));
                let is_new = known.get(what).is_none_or(|known| *known < *count);
                // KiCad 10.0.0 takes a net inside a bus for another than the one outside, given up after it.
                let is_old = name.contains("issue23719") && what.contains("P5V_IF_Rtn")
                    // It does not work out sums in names, mended after it.
                    || name.contains("issue24044") && what.contains("net_conflict");
                is_new && !is_old && !is_refused && !what.contains("filters") && !what.contains("No pad found")
            });
            if !found.is_empty() {
                wrong.push(format!("{name}: KiCad {found:#?}"));
            }
        }
    }
    println!(
        "{} of {} new parts are as on a finished board",
        all_same[0], all_same[1]
    );
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

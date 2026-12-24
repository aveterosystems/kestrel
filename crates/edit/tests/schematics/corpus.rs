//! KiCad's own projects, changed in ways that are made up but the same every time.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_edit::schematic::{Corners, *};
use ecad_kicad::{LoadedSchematic, load_schematic, write_schematic};
use ecad_model::*;
use ecad_nets::Item;

use super::common::*;
use super::made_up::{Dice, all_items, command};
use super::netlists::*;
use super::saved::{differences, saved};
use super::small::at;

/// Every schematic that is the top of a project and that KiCad 10.0 can read.
pub fn projects() -> Vec<PathBuf> {
    let roots = [corpus().join("demos"), corpus().join("qa/data")];
    let mut all = files(&roots, |n| n.ends_with(".kicad_sch"));
    all.retain(|p| p.with_extension("kicad_pro").exists());
    if let Ok(only) = std::env::var("ONLY") {
        all.retain(|p| p.to_string_lossy().contains(&only));
    }
    all
}

pub fn open(path: &Path) -> Option<LoadedSchematic> {
    let loaded = load_schematic(path).ok()?;
    let is_newer = |f: &ecad_kicad::SheetFile| f.tree.version() > ecad_kicad::SCHEMATIC_VERSION;
    (!loaded.files.iter().any(is_newer)).then_some(loaded)
}

fn report(wrong: Mutex<BTreeMap<String, Vec<String>>>) {
    let wrong = wrong.into_inner().unwrap();
    for (name, off) in &wrong {
        println!("{name}: {}", off.len());
        off.iter()
            .take(4)
            .for_each(|o| println!("  {}", o.chars().take(3500).collect::<String>()));
    }
    assert_eq!(wrong.keys().collect::<Vec<_>>(), Vec::<&String>::new());
}

/// Changes a schematic many times over. Commands that cannot be carried out are left out.
fn changed(path: &Path, loaded: &LoadedSchematic, times: usize) -> (History, usize) {
    let mut dice = Dice::of(path);
    let mut history = History::new(loaded.schematic.clone());
    let mut done = 0;
    for _ in 0..times {
        let command = command(&mut dice, history.schematic());
        let before = history.schematic().clone();
        if let Ok(outcome) = history.apply(&command) {
            done += usize::from(!outcome.change.is_empty());
            check_change(&before, history.schematic(), &outcome.change);
        }
    }
    (history, done)
}

/// Every item that a change does not name is as it was, where the change says it is.
fn check_change(before: &Schematic, after: &Schematic, change: &Change) {
    let named: BTreeSet<&SheetItem> = change.changed.iter().chain(&change.added).collect();
    for &sheet in change.touched.iter().filter(|&&n| (n as usize) < before.sheets.len()) {
        let mut seen = BTreeSet::new();
        for item in all_items(before, sheet) {
            match change.follow(item) {
                None => assert!(change.removed.contains(&item)),
                Some(now) => {
                    assert!(seen.insert(now));
                    if !named.contains(&now) {
                        let (was, is) = (&before.sheets[sheet as usize], &after.sheets[sheet as usize]);
                        assert_eq!(shown_item(was, item.item), shown_item(is, now.item));
                    }
                }
            }
        }
        let new = all_items(after, sheet).into_iter().filter(|i| !seen.contains(i));
        assert_eq!(new.filter(|i| !change.added.contains(i)).count(), 0);
    }
}

fn shown_item(s: &Sheet, item: Item) -> String {
    match item {
        Item::Symbol(n) => format!("{:?}", s.symbols[n as usize]),
        Item::Wire(n) => format!("{:?}", s.wires[n as usize]),
        Item::Label(n) => format!("{:?}", s.labels[n as usize]),
        Item::Junction(n) => format!("{:?}", s.junctions[n as usize]),
        Item::Shape(n) => format!("{:?}", s.shapes[n as usize]),
        _ => String::new(),
    }
}

#[test]
#[ignore = "needs the corpus"]
fn changed_projects_are_saved_and_undone() {
    let wrong = Mutex::new(BTreeMap::new());
    let steps = AtomicUsize::new(0);
    each(&projects(), |path| {
        let Some(loaded) = open(path) else { return };
        let (mut history, done) = changed(path, &loaded, 60);
        steps.fetch_add(done, Relaxed);
        let mut off = Vec::new();
        match saved(path, &loaded, history.schematic()) {
            Ok((_folder, top)) => match load_schematic(&top) {
                Ok(read) => off.extend(differences(history.schematic(), &read.schematic)),
                Err(e) => off.push(e.to_string()),
            },
            Err(e) => off.push(e),
        }
        let last = history.schematic().clone();
        while history.undo().is_some() {}
        match write_schematic(&loaded, history.schematic()) {
            Ok(files) if files.is_empty() => {}
            other => off.push(format!("not undone: {:?}", other.map(|f| f.len()))),
        }
        while history.redo().is_some() {}
        off.extend(differences(&last, history.schematic()));
        if !off.is_empty() {
            wrong.lock().unwrap().insert(shown(path), off);
        }
    });
    println!("{steps:?} steps");
    report(wrong);
}

/// Where KiCad 10.0.0 and we may differ after these very changes, in how many nets at most, and why.
/// The number keeps a new fault from hiding behind a known one.
/// What KiCad does with wires that join two names is shown small in `crates/nets/tests/small/by_name.rs`.
const KNOWN: &[(&str, usize, &str)] = &[
    // Taking out a dot on another net makes KiCad join them again.
    (
        "issue18119",
        1,
        "KiCad loses a supply that comes through a bus from a child sheet, by how many dots the sheet has",
    ),
    ("issue23962", 6, "expressions in @{} are not worked out"),
    ("netlists/complex_hierarchy/", 2, SHORTED),
    ("demos/video/", 2, SHORTED_BUS),
    ("netlists/video/", 3, SHORTED_BUS),
    ("kit-dev-coldfire-xilinx_5213", 3, SHORTED),
    (
        "One-Air-Max",
        2,
        "KiCad leaves out one pin in some saves of the same schematic, and not in others",
    ),
];
const SHORTED: &str = "a wire joined two supplies on a net that goes through the pin of a sheet, and KiCad 10.0.0 leaves out the other sheets of one";
const SHORTED_BUS: &str =
    "a wire joined a net of a bus to another net, and KiCad 10.0.0 leaves out the other sheets of one";

/// Compares the nets KiCad finds in projects after some changes with those there should be.
fn compare_with_kicad(change: impl Fn(&Path, &LoadedSchematic) -> (Schematic, Joined) + Sync) {
    let wrong = Mutex::new(BTreeMap::new());
    let compared = AtomicUsize::new(0);
    each(&projects(), |path| {
        let Some(loaded) = open(path) else { return };
        let (edited, expected) = change(path, &loaded);
        let theirs = |s: &Schematic| -> Result<Joined, String> {
            let (folder, top) = saved(path, &loaded, s)?;
            // `KEEP` names a folder for the edited projects, to look at what went wrong.
            if let Some(keep) = std::env::var_os("KEEP") {
                let to = Path::new(&keep).join(top.file_stem().unwrap());
                let copy = std::process::Command::new("cp")
                    .arg("-R")
                    .arg(&folder.0)
                    .arg(to)
                    .status();
                assert!(copy.unwrap().success());
            }
            theirs(&top)
                .map(|t| joined(&t))
                .ok_or("KiCad does not open it".to_owned())
        };
        let found = theirs(&edited);
        // Where KiCad and we differ already, a change shows nothing.
        let differs_before = || theirs(&loaded.schematic).as_ref() != Ok(&joined(&ours(&loaded.schematic)));
        let off = match found {
            Ok(theirs) if theirs == expected => vec![],
            _ if differs_before() => return println!("{} differs before", shown(path)),
            Err(e) => vec![e],
            Ok(theirs) => {
                let mine = expected.difference(&theirs).map(|n| format!("only ours {n:?}"));
                mine.chain(theirs.difference(&expected).map(|n| format!("only theirs {n:?}")))
                    .collect()
            }
        };
        compared.fetch_add(1, Relaxed);
        let known = KNOWN.iter().find(|k| shown(path).contains(k.0) && off.len() <= k.1);
        if let (false, Some((_, _, why))) = (off.is_empty(), known) {
            println!("{}: {} nets differ, as {why}", shown(path), off.len());
        } else if !off.is_empty() {
            wrong.lock().unwrap().insert(shown(path), off);
        }
    });
    println!("{compared:?} projects compared");
    report(wrong);
}

#[test]
#[ignore = "needs the corpus and KiCad"]
fn changed_projects_have_the_nets_kicad_finds() {
    compare_with_kicad(|path, loaded| {
        let edited = plain_to_kicad(changed(path, loaded, 25).0.schematic());
        let nets = joined(&ours(&edited));
        (edited, nets)
    });
}

/// Many drags one after another, each of which should change no net, and then tidying.
#[test]
#[ignore = "needs the corpus and KiCad"]
fn dragged_projects_have_the_nets_they_had_for_kicad() {
    compare_with_kicad(|path, loaded| {
        let mut dice = Dice::of(path);
        let mut s = loaded.schematic.clone();
        for _ in 0..30 {
            if let Some(items) = some_items(&mut dice, &s)
                && let Some(drag) = drag_to_free_place(&mut dice, &s, items)
            {
                s = drag.on(&s).unwrap().schematic;
            }
        }
        for sheet in 0..s.sheets.len() as u32 {
            s = Command::Tidy { sheet }.on(&s).unwrap().schematic;
        }
        (broken_at_labels(&s), joined(&ours(&loaded.schematic)))
    });
}

fn some_items(dice: &mut Dice, s: &Schematic) -> Option<Vec<SheetItem>> {
    let sheet = s.instances[dice.below(s.instances.len())].sheet as u32;
    let all = all_items(s, sheet);
    let count = 1 + dice.below(3);
    (!all.is_empty()).then(|| (0..count).map(|_| dice.pick(&all)).collect())
}

/// A drag that ends where nothing else is. What is dropped on something is joined to it, as it should be.
fn drag_to_free_place(dice: &mut Dice, s: &Schematic, items: Vec<SheetItem>) -> Option<Command> {
    let by = at(dice.below(13) as Nm - 6, dice.below(13) as Nm - 6);
    let bare = Command::Move {
        items: with_entries(s, &items),
        by,
        wires: Wires::Leave,
    };
    let bare = bare.on(s).unwrap();
    let wires = Wires::Follow(Corners::Right);
    let after = bare.schematic;
    let is_taken = lands_on_others(s, &after, &items) || dot_lands_on_wire(s, &items, by);
    let is_free = !is_taken && clashes(&after) <= clashes(s);
    is_free.then_some(Command::Move { items, by, wires })
}

/// Drags and tidying, each on what the last one left, so that sheets get crowded.
#[test]
#[ignore = "needs the corpus"]
fn dragging_tidying_and_numbering_change_no_nets() {
    let wrong = Mutex::new(BTreeMap::new());
    let (tried, landed) = (AtomicUsize::new(0), AtomicUsize::new(0));
    each(&projects(), |path| {
        let Some(loaded) = open(path) else { return };
        let mut s = loaded.schematic.clone();
        let nets = nets_by_uuid(&s);
        let mut dice = Dice::of(path);
        let mut off = Vec::new();
        let mut check = |s: &mut Schematic, command: Command| {
            let after = command.on(s).unwrap();
            tried.fetch_add(1, Relaxed);
            if nets_by_uuid(&after.schematic) != nets || clashes(&after.schematic) > clashes(s) {
                off.push(format!("{command:?}{}", what_changed(s, &after)));
            } else {
                *s = after.schematic;
            }
        };
        let again = Numbering {
            again: true,
            ..Numbering::default()
        };
        check(&mut s, Command::Number(again));
        for _ in 0..60 {
            let Some(items) = some_items(&mut dice, &s) else {
                continue;
            };
            match drag_to_free_place(&mut dice, &s, items) {
                Some(drag) => check(&mut s, drag),
                None => drop(landed.fetch_add(1, Relaxed)),
            }
        }
        for sheet in 0..s.sheets.len() as u32 {
            check(&mut s, Command::Tidy { sheet });
        }
        if !off.is_empty() {
            wrong.lock().unwrap().insert(shown(path), off);
        }
    });
    println!("{tried:?} tried, {landed:?} left out as they land on something");
    report(wrong);
}

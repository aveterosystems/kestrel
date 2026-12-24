//! How long the largest projects take.

use std::cmp::Reverse;
use std::time::Instant;

use ecad_edit::schematic::*;
use ecad_kicad::{LoadedSchematic, write_schematic};
use ecad_nets::{Item, Nets, net_changes};

use super::common::shown;
use super::corpus::{open, projects};
use super::made_up::all_items;
use super::small::at;

/// The best of ten, since other work on the machine only makes it longer.
fn time(name: &str, work: impl Fn()) {
    let once = |_| {
        let start = Instant::now();
        work();
        start.elapsed()
    };
    let best = (0..10).map(once).min().unwrap();
    println!("  {name}: {:.2} ms", best.as_secs_f64() * 1e3);
}

/// What this program holds in memory, in megabytes.
fn memory() -> f64 {
    let id = std::process::id().to_string();
    let told = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &id])
        .output()
        .unwrap();
    String::from_utf8_lossy(&told.stdout).trim().parse::<f64>().unwrap() / 1024.0
}

#[test]
#[ignore = "needs the corpus, and a machine that does little else"]
fn times_of_large_projects() {
    let mut all: Vec<_> = projects().into_iter().filter_map(|p| Some((open(&p)?, p))).collect();
    let size = |l: &LoadedSchematic| -> usize {
        let used = l.schematic.instances.iter().map(|i| &l.schematic.sheets[i.sheet]);
        used.map(|s| s.symbols.len() + s.wires.len()).sum()
    };
    all.sort_by_key(|(l, _)| Reverse(size(l)));
    for (loaded, path) in all.iter().take(3) {
        println!("{}: {} symbols and wires", shown(path), size(loaded));
        measure(loaded);
    }
}

fn measure(loaded: &LoadedSchematic) {
    let mut history = History::new(loaded.schematic.clone());
    let s = history.schematic().clone();
    let largest = |n: &usize| s.sheets[*n].wires.len() + s.sheets[*n].symbols.len();
    let sheet = (0..s.sheets.len()).max_by_key(largest).unwrap() as u32;
    let all = all_items(&s, sheet);
    println!("  {} items on the largest sheet", all.len());
    let one = vec![SheetItem {
        sheet,
        item: Item::Symbol(0),
    }];
    let on_it = &s.sheets[sheet as usize];
    let pins = |n: &usize| {
        let units = on_it.symbols[*n].def.map(|def| &on_it.library[def].units);
        units.map_or(0, |units| units.iter().map(|unit| unit.pins.len()).sum::<usize>())
    };
    let most_pins = (0..on_it.symbols.len()).max_by_key(pins).unwrap();
    let chip = vec![SheetItem {
        sheet,
        item: Item::Symbol(most_pins as u32),
    }];
    let half: Vec<_> = all.iter().step_by(2).copied().collect();
    let drag = |items: &Vec<SheetItem>, x| Command::Move {
        items: items.clone(),
        by: at(x, 1),
        wires: Wires::Follow(Corners::Right),
    };
    let again = Numbering {
        again: true,
        ..Numbering::default()
    };
    let commands = [
        ("drag one symbol", drag(&one, 1)),
        ("drag the part with the most pins", drag(&chip, 1)),
        ("drag it far", drag(&chip, 60)),
        ("drag every other thing", drag(&half, 1)),
        ("drag the whole sheet", drag(&all, 1)),
        ("tidy the sheet", Command::Tidy { sheet }),
        ("number everything again", Command::Number(again)),
    ];
    for (name, command) in &commands {
        time(name, || drop(command.on(&s).unwrap()));
    }
    let moved = commands[0].1.on(&s).unwrap().schematic;
    let (old, new) = (Nets::build(&s), Nets::build(&moved));
    time("nets of the project", || drop(Nets::build(&s)));
    time("which nets changed", || drop(net_changes((&s, &old), (&moved, &new))));
    time("write what changed", || drop(write_schematic(loaded, &moved).unwrap()));

    let before = memory();
    for n in 0..200 {
        history.apply(&drag(&one, if n % 2 == 0 { 1 } else { -1 })).unwrap();
    }
    println!("  200 steps to undo: {:.0} MB", memory() - before);
}

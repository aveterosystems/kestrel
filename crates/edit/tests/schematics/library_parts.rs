//! Parts from KiCad's own libraries, placed and then saved again by KiCad.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_kicad::{Node, Tree, load_schematic, load_symbols, save, write_schematic};
use ecad_model::*;

use super::common::*;
use super::made_up::Dice;
use super::small::at;

const EMPTY: &str = "(kicad_sch (version 20260306) (generator \"eeschema\") (generator_version \"10.0\")
    (uuid \"11111111-2222-3333-4444-555555555555\") (paper \"A0\") (lib_symbols)
    (sheet_instances (path \"/\" (page \"1\"))) (embedded_fonts no))";

/// One part from every library, with all its units and the other body of those that have one.
fn placed(folder: &Path) -> Vec<New> {
    let mut dice = Dice::of(folder);
    let mut new = Vec::new();
    for path in files(&[installed().join("symbols")], |n| n.ends_with(".kicad_sym")) {
        let library = load_symbols(&path).unwrap();
        let def = library.with_text(dice.below(library.symbols.len())).unwrap();
        let def = Arc::new(def);
        let units: BTreeSet<u32> = def.units.iter().map(|u| u.unit.max(1)).collect();
        let bodies = def.units.iter().map(|u| u.body).max().unwrap_or(1);
        for unit in units {
            let place = at((new.len() % 20) as Nm * 40 + 20, (new.len() / 20) as Nm * 50 + 40);
            let body = if unit % 2 == 0 { bodies.max(1) } else { 1 };
            new.push(New::Symbol(Box::new(NewSymbol {
                unit,
                body,
                ..NewSymbol::new(def.clone(), place)
            })));
        }
    }
    new
}

/// The text of a list with one space between words.
fn words(node: Node) -> String {
    match node.is_list() {
        false => String::from_utf8_lossy(node.raw()).into_owned(),
        true => {
            let head = String::from_utf8_lossy(node.head()).into_owned();
            node.args().fold(head, |all, one| format!("{all} {}", words(one))) + ")"
        }
    }
}

/// The text of a symbol, with its pins in the order of their numbers, since KiCad has them in none.
fn symbol(node: Node) -> String {
    let (pins, rest): (Vec<Node>, Vec<Node>) = node.args().partition(|n| n.head() == b"pin");
    let mut pins: Vec<String> = pins.iter().map(|pin| words(pin.arg(0).unwrap())).collect();
    pins.sort();
    rest.into_iter().map(words).chain(pins).collect::<Vec<_>>().join(" ")
}

fn parts(path: &Path) -> BTreeMap<String, String> {
    let tree = Tree::read(path).unwrap();
    let root = tree.root();
    let drawings = root
        .get("lib_symbols")
        .unwrap()
        .all("symbol")
        .map(|n| (words(n.arg(0).unwrap()), words(n)));
    let symbols = root.all("symbol").map(|n| (words(n.get("uuid").unwrap()), symbol(n)));
    drawings.chain(symbols).collect()
}

#[test]
#[ignore = "needs KiCad and its libraries"]
fn placed_parts_are_written_as_kicad_writes_them() {
    let folder = Folder::new("parts");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, EMPTY).unwrap();
    std::fs::write(top.with_extension("kicad_pro"), "{}").unwrap();
    let loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let new = placed(Path::new("parts"));
    println!("{} symbols", new.len());
    history.apply(&Command::Add { sheet: 0, new }).unwrap();
    for file in write_schematic(&loaded, history.schematic()).unwrap() {
        save(&file.tree, &file.path).unwrap();
    }
    let ours = parts(&top);
    assert!(kicad(&["sch", "upgrade", "--force", top.to_str().unwrap()]));
    let theirs = parts(&top);
    let mut wrong = 0;
    for (name, text) in &ours {
        if text.contains("Sim.Enable") {
            // KiCad reads this old field of one library symbol as a flag, whoever wrote it.
            continue;
        }
        let other = theirs.get(name).map_or("", |t| t);
        if text != other {
            wrong += 1;
            let same = text.bytes().zip(other.bytes()).take_while(|(a, b)| a == b).count();
            let from = same.saturating_sub(80);
            let part = |t: &str| String::from_utf8_lossy(&t.as_bytes()[from.min(t.len())..]).into_owned();
            println!("{name}\n  ours   {}\n  theirs {}", part(text), part(other));
        }
    }
    assert_eq!((wrong, ours.len()), (0, theirs.len()));
}

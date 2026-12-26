//! Moving a corner or an end of a wire by itself.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::{Item, touches};

use super::common::*;
use super::corpus::{open, projects};
use super::made_up::Dice;
use super::moving::two_parts;
use super::netlists::{clashes, nets_by_uuid, places, what_changed};
use super::small::*;

fn corner(from: (Nm, Nm), by: (Nm, Nm)) -> Command {
    Command::MoveCorner {
        wire: on(Item::Wire(0)),
        at: at(from.0, from.1),
        by: at(by.0, by.1),
    }
}

#[test]
fn a_corner_moves_and_the_ends_beyond_it_stay() {
    let mut h = two_parts().wires(&[[2, 0, 2, 8], [2, 8, 12, 8], [12, 8, 12, 0]]).open();
    let before = joined(h.schematic());
    h.apply(&corner((2, 8), (3, 1))).unwrap();
    assert_eq!(wires(&h), [[2, 0, 5, 9], [5, 9, 12, 8], [12, 0, 12, 8]]);
    assert_eq!(joined(h.schematic()), before);
    h.undo();
    assert_eq!(wires(&h), [[2, 0, 2, 8], [2, 8, 12, 8], [12, 0, 12, 8]]);
    assert_eq!(joined(h.schematic()), before);
}

#[test]
fn a_corner_that_is_pulled_straight_is_gone() {
    let mut h = two_parts().wires(&[[2, 0, 6, 3], [6, 3, 12, 0]]).open();
    let before = joined(h.schematic());
    h.apply(&corner((6, 3), (0, -3))).unwrap();
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
    assert_eq!(joined(h.schematic()), before);
}

#[test]
fn a_label_on_the_way_stays_on_its_wire() {
    let mut h = two_parts()
        .wires(&[[2, 0, 2, 8], [2, 8, 11, 8]])
        .label("A", 5, 8)
        .open();
    let is_on_the_wire = |h: &History| {
        let sheet = &h.schematic().sheets[0];
        let label = sheet.labels[0].at;
        sheet.wires.iter().any(|w| touches(w.start, w.end, label, 1))
    };
    h.apply(&corner((2, 8), (0, 2))).unwrap();
    assert!(is_on_the_wire(&h));
    // It is at a place rounded to a nanometre now, a little off its slanted wire.
    h.apply(&corner((2, 10), (1, 3))).unwrap();
    assert!(is_on_the_wire(&h));
}

#[test]
fn a_wire_bends_at_a_pin_it_passes() {
    let pin = def("Device:U", &[("1", 0, 0)]);
    let mut h = two_parts().part(pin, "U1", 7, 0).wires(&[[2, 0, 12, 0]]).open();
    let before = joined(h.schematic());
    h.apply(&corner((2, 0), (0, 3))).unwrap();
    assert_eq!(wires(&h), [[2, 3, 7, 0], [7, 0, 12, 0]]);
    assert_ne!(joined(h.schematic()), before);
}

#[test]
fn a_dot_goes_along_with_all_that_it_joins() {
    let small = Small::default().wires(&[[0, 0, 5, 0], [5, 0, 10, 0], [5, 0, 5, 6]]);
    let mut h = small.dots(&[(5, 0)]).label("A", 5, 0).open();
    h.apply(&corner((5, 0), (2, 0))).unwrap();
    assert_eq!(dots(&h), [(7, 0)]);
    assert_eq!(wires(&h), [[0, 0, 7, 0], [5, 6, 7, 0], [7, 0, 10, 0]]);
    assert_eq!(h.schematic().sheets[0].labels[0].at, at(7, 0));
}

#[test]
fn an_end_comes_off_its_pin_and_goes_on_another() {
    let mut h = two_parts().wires(&[[2, 0, 8, 0]]).open();
    h.apply(&corner((8, 0), (4, 0))).unwrap();
    assert_eq!(wires(&h), [[2, 0, 12, 0]]);
    let both = joined(h.schematic());
    h.apply(&corner((12, 0), (-3, 0))).unwrap();
    assert_eq!(wires(&h), [[2, 0, 9, 0]]);
    assert_ne!(joined(h.schematic()), both);
}

#[test]
fn a_locked_wire_keeps_its_corner() {
    let mut h = Small::default().wires(&[[0, 0, 5, 0], [5, 0, 5, 6]]).open();
    let lock = |locked| Command::Lock {
        items: vec![on(Item::Wire(0))],
        locked,
    };
    h.apply(&lock(true)).unwrap();
    let outcome = h.apply(&corner((5, 0), (2, 0))).unwrap();
    assert!(outcome.change.is_empty());
    assert_eq!(outcome.locked, [on(Item::Wire(0))]);
}

/// A corner of a wire and how far to take it, to where nothing else is. None where the wire would come off something, or
/// would be drawn over something it joins.
fn some_corner(dice: &mut Dice, s: &Schematic) -> Option<Command> {
    let sheet = s.instances[dice.below(s.instances.len())].sheet;
    let all = &s.sheets[sheet];
    let wire = dice.below(all.wires.len().max(1));
    let from = all.wires.get(wire)?;
    let from = dice.pick(&[from.start, from.end]);
    let by = at(dice.below(13) as Nm - 6, dice.below(13) as Nm - 6);
    let to = from + by;
    let mut held = (**all).clone();
    (held.wires, held.labels, held.junctions) = Default::default();
    let ends_here = |w: &Wire| [w.start, w.end].contains(&from);
    let passes = |w: &Wire| !ends_here(w) && touches(w.start, w.end, from, 1);
    let is_held = places(&held).contains(&from) || all.wires.iter().any(passes);
    let is_on = |w: &Wire| touches(w.start, w.end, to, 1);
    let is_taken = places(all).contains(&to) || all.wires.iter().any(is_on);
    let pulled = all.wires.iter().filter(|w| ends_here(w));
    let mut far = pulled.map(|w| if w.start == from { w.end } else { w.start });
    let in_the_way = |far: Point| {
        places(all)
            .iter()
            .any(|&p| p != far && p != from && touches(far, to, p, 1))
    };
    (!is_held && !is_taken && !far.any(in_the_way)).then_some(Command::MoveCorner {
        wire: SheetItem {
            sheet: sheet as u32,
            item: Item::Wire(wire as u32),
        },
        at: from,
        by,
    })
}

/// Many corners one after another, each on what the last one left.
#[test]
#[ignore = "needs the corpus"]
fn moving_corners_changes_no_nets() {
    let wrong = Mutex::new(vec![]);
    let moved = AtomicUsize::new(0);
    each(&projects(), |path| {
        let Some(loaded) = open(path) else { return };
        let mut s = loaded.schematic.clone();
        let nets = nets_by_uuid(&s);
        let mut dice = Dice::of(path);
        for _ in 0..200 {
            let Some(command) = some_corner(&mut dice, &s) else {
                continue;
            };
            let Ok(after) = command.on(&s) else { continue };
            moved.fetch_add(1, Relaxed);
            if nets_by_uuid(&after.schematic) != nets || clashes(&after.schematic) > clashes(&s) {
                let what = format!("{}: {command:?}{}", shown(path), what_changed(&s, &after));
                wrong.lock().unwrap().push(what);
            } else {
                s = after.schematic;
            }
        }
    });
    let wrong = wrong.lock().unwrap();
    println!("{moved:?} moved, {} wrong", wrong.len());
    wrong
        .iter()
        .take(12)
        .for_each(|w| println!("{}", w.chars().take(1500).collect::<String>()));
    // In issue23578 a label slides along its wire to right where that crosses another one.
    assert!(wrong.len() <= 1);
}

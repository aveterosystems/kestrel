//! Numbers of parts. What each part gets is tested beside the code that counts.

use ecad_edit::schematic::*;
use ecad_nets::Item;

use super::small::*;

fn names(h: &History) -> Vec<&str> {
    h.schematic().sheets[0]
        .symbols
        .iter()
        .map(|s| &*s.instances[0].reference)
        .collect()
}

fn parts(names: &[&str]) -> History {
    let small = Small::default();
    let place = |(small, n): (Small, i64), name: &&str| (small.part(resistor(), name, n * 9, 0), n + 1);
    names.iter().fold((small, 0), place).0.open()
}

#[test]
fn parts_are_numbered_and_cleared() {
    let mut h = parts(&["R?", "R4", "R", "#PWR?"]);
    h.apply(&Command::Number(Numbering::default())).unwrap();
    assert_eq!(names(&h), ["R1", "R4", "R2", "#PWR1"]);
    assert!(
        h.apply(&Command::Number(Numbering::default()))
            .unwrap()
            .change
            .is_empty()
    );
    h.apply(&Command::Number(Numbering {
        again: true,
        ..Numbering::default()
    }))
    .unwrap();
    assert_eq!(names(&h), ["R1", "R2", "R3", "#PWR1"]);
    let one = Parts::Chosen {
        items: vec![on(Item::Symbol(1))],
        on: None,
    };
    h.apply(&Command::ClearNumbers(one.clone())).unwrap();
    assert_eq!(names(&h), ["R1", "R?", "R3", "#PWR1"]);
    h.apply(&Command::ClearNumbers(Parts::All)).unwrap();
    assert_eq!(names(&h), ["R?", "R?", "R?", "#PWR?"]);
    h.apply(&Command::Number(Numbering {
        parts: one,
        count: Count::From(5),
        ..Numbering::default()
    }))
    .unwrap();
    assert_eq!(names(&h), ["R?", "R5", "R?", "#PWR?"]);
}

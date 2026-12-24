//! What names alone join on a sheet and through the pins of child sheets, and what they do not.
//!
//! `cargo test --release -p ecad-nets --test small -- --ignored` asks KiCad the same.

use crate::common::kicad;
use crate::files::*;
use crate::pads::{Netlist, ours, theirs};

/// Parts R1 to R4 are on the top sheet. The sheet below holds R8 where it is used as `one`, and R9 as `two`.
struct Case {
    what: String,
    top: String,
    below: String,
    /// The parts on every net that joins several.
    joined: &'static [&'static str],
    /// What KiCad 10.0.0 says where it has a fault, and what fault.
    kicad: Option<(&'static [&'static str], &'static str)>,
}

fn case(what: impl Into<String>, top: &[String], below: String, joined: &'static [&'static str]) -> Case {
    Case {
        what: what.into(),
        top: top.concat(),
        below,
        joined,
        kicad: None,
    }
}

const LABELS: [&str; 3] = ["label", "global_label", "hierarchical_label"];
const RENAMED: &str = "loses the wires of a pin that shares its name (issue 21798)";

const SUPPLIES: &str = "leaves out the other sheets of one supply when the wire that joins two goes on through a pin";
const MEMBERS: &str = "leaves out the other sheets of what a net of a bus is joined to";

const ONE: (f64, f64) = (100.0, 110.0);
const TWO: (f64, f64) = (100.0, 150.0);

/// A part on the top sheet with its first pin on a label.
fn part(reference: &str, y: f64, kind: &str, name: &str) -> String {
    symbol("R", (50.0, y), "1k", &[("/top", reference)]) + &label(kind, name, (47.46, y))
}

/// A bus from `x` to a pin of a child sheet.
fn bus_to(pin: (f64, f64)) -> String {
    wire("bus", (80.0, pin.1), pin)
}

/// A part whose wire enters the bus that `bus_to` lays, as `name`.
fn part_on_bus(reference: &str, pin: (f64, f64), name: &str) -> String {
    let y = pin.1 + 2.54;
    [
        entry((80.0, pin.1), (-2.54, 2.54)),
        wire("wire", (72.54, y), (77.46, y)),
        label("label", name, (75.0, y)),
        symbol("R", (70.0, y), "1k", &[("/top", reference)]),
    ]
    .concat()
}

/// Another bus, with a label and a part on its second net.
fn labelled_bus(reference: &str, kind: &str, name: &str, member: &str) -> String {
    [
        wire("bus", (30.0, 20.0), (40.0, 20.0)),
        label(kind, name, (30.0, 20.0)),
        entry((40.0, 20.0), (2.54, 2.54)),
        wire("wire", (42.54, 22.54), (47.46, 22.54)),
        part(reference, 22.54, "label", member),
    ]
    .concat()
}

fn below(name: &str, member: Option<&str>) -> String {
    let part = symbol("R", (50.0, 50.0), "1k", &[("/top/one", "R8"), ("/top/two", "R9")]);
    let Some(member) = member else {
        return part + &label("hierarchical_label", name, (47.46, 50.0));
    };
    [
        part,
        wire("bus", (30.0, 47.46), (40.0, 47.46)),
        label("hierarchical_label", name, (30.0, 47.46)),
        entry((40.0, 47.46), (2.54, 2.54)),
        wire("wire", (42.54, 50.0), (47.46, 50.0)),
        label("label", member, (45.0, 50.0)),
    ]
    .concat()
}

fn sheet_below(name: &str, pin: &str, at: (f64, f64)) -> String {
    child(name, "b.kicad_sch", &[(pin, at)])
}

/// A pin of a child sheet and a label of the same name join only where they touch.
fn pins_and_labels() -> Vec<Case> {
    let mut all = vec![];
    for kind in LABELS {
        let apart = [part("R1", 20.0, kind, "IN"), sheet_below("one", "IN", ONE)];
        let wired = [
            part("R1", ONE.1, kind, "IN"),
            wire("wire", (47.46, ONE.1), ONE),
            sheet_below("one", "IN", ONE),
        ];
        all.push(case(format!("{kind} apart from a pin"), &apart, below("IN", None), &[]));
        all.push(case(
            format!("{kind} wired to a pin"),
            &wired,
            below("IN", None),
            &["R1 R8"],
        ));
        for (name, member) in [("D[0..3]", "D1"), ("G{D[0..3]}", "G.D1")] {
            let mut top = vec![labelled_bus("R1", kind, name, member), sheet_below("one", name, ONE)];
            let below = below(name, Some(member));
            all.push(case(
                format!("{kind} {name} apart from a pin"),
                &top,
                below.clone(),
                &[],
            ));
            top.push(bus_to(ONE));
            all.push(case(
                format!("{kind} {name} apart from a pin with a bus"),
                &top,
                below.clone(),
                &[],
            ));
            top.push(label(kind, name, (90.0, ONE.1)));
            all.push(case(
                format!("{kind} {name} on the bus of a pin too"),
                &top,
                below,
                &["R1 R8"],
            ));
        }
    }
    let two = [sheet_below("one", "IN", ONE), sheet_below("two", "IN", TWO)];
    all.push(case("two pins of one name", &two, below("IN", None), &[]));
    let mut two = two.to_vec();
    two.push(wire("wire", ONE, TWO));
    all.push(case(
        "two pins with a wire between them",
        &two,
        below("IN", None),
        &["R8 R9"],
    ));
    all
}

/// The nets of a bus at a pin join those of their names on the sheet, unless the name of the bus is shared.
fn members_of_pins() -> Vec<Case> {
    let mut all = vec![];
    let below = below("D[0..3]", Some("D1"));
    let one = sheet_below("one", "D[0..3]", ONE);
    let two = sheet_below("two", "D[0..3]", TWO);
    for kind in LABELS {
        let top = [one.clone(), part("R1", 20.0, kind, "D1")];
        all.push(case(
            format!("{kind} of a net of the only pin"),
            &top,
            below.clone(),
            &["R1 R8"],
        ));
        let top = [one.clone(), two.clone(), part("R1", 20.0, kind, "D1")];
        all.push(case(format!("{kind} of a net of two pins"), &top, below.clone(), &[]));
    }
    let entered = [one.clone(), bus_to(ONE), part_on_bus("R1", ONE, "D1")];
    all.push(case("a wire in the bus of a pin", &entered, below.clone(), &["R1 R8"]));
    let mut more = entered.to_vec();
    more.push(two.clone());
    let kicad = Some((&[][..], RENAMED));
    all.push(Case {
        kicad,
        ..case("a wire in the bus of one of two pins", &more, below.clone(), &["R1 R8"])
    });
    more.extend([bus_to(TWO), part_on_bus("R2", TWO, "D1")]);
    all.push(Case {
        kicad: Some((&["R1 R2"], RENAMED)),
        ..case(
            "wires of one name in the buses of two pins",
            &more,
            below.clone(),
            &["R1 R2 R8 R9"],
        )
    });
    let mut named = entered.to_vec();
    named.push(labelled_bus("R2", "label", "D[0..3]", "D1"));
    all.push(Case {
        kicad: Some((&["R1 R2"], RENAMED)),
        ..case(
            "a wire in the bus of a pin, and a label of the bus elsewhere",
            &named,
            below.clone(),
            &["R1 R2 R8"],
        )
    });
    let other = [
        one,
        bus_to(ONE),
        part_on_bus("R1", ONE, "D2"),
        labelled_bus("R2", "label", "D[0..3]", "D1"),
    ];
    all.push(case("a wire of another net in the bus of the pin", &other, below, &[]));
    all
}

/// Of two pins with one bus in braces, KiCad gives the last the nets of those names, and the other none.
/// We follow it, as its netlist is what the board is made from.
fn members_of_groups() -> Vec<Case> {
    let name = "G{D[0..3]}";
    let below = below(name, Some("G.D1"));
    let pins = [sheet_below("one", name, ONE), sheet_below("two", name, TWO)];
    let far = [&pins[..], &[part("R1", 20.0, "label", "G.D1")]].concat();
    let entered = [
        &pins[..],
        &[
            bus_to(ONE),
            part_on_bus("R1", ONE, "G.D1"),
            bus_to(TWO),
            part_on_bus("R2", TWO, "G.D1"),
        ],
    ]
    .concat();
    vec![
        case("a net of two pins in braces", &far, below.clone(), &["R1 R9"]),
        case(
            "wires of one name in the buses of two pins in braces",
            &entered,
            below,
            &["R1 R2 R9"],
        ),
    ]
}

/// Labels join by name on their own sheet, whatever kind they are, and only global ones beyond it.
fn labels() -> Vec<Case> {
    let mut all = vec![];
    for (n, a) in LABELS.into_iter().enumerate() {
        for b in &LABELS[n..] {
            let top = [part("R1", 20.0, a, "IN"), part("R2", 30.0, b, "IN")];
            all.push(case(format!("{a} and {b}"), &top, String::new(), &["R1 R2"]));
        }
        let top = [part("R1", 20.0, a, "IN"), child("one", "b.kicad_sch", &[])];
        let in_child =
            |kind| symbol("R", (50.0, 50.0), "1k", &[("/top/one", "R8")]) + &label(kind, "IN", (47.46, 50.0));
        let joined: &[&str] = if a == "global_label" { &["R1 R8"] } else { &[] };
        all.push(case(
            format!("{a} and a global label below"),
            &top,
            in_child("global_label"),
            joined,
        ));
        all.push(case(format!("{a} and a label below"), &top, in_child("label"), &[]));
    }
    all
}

/// One wire below joins two names, and everything on either of them with it.
fn two_names_on_one_wire() -> Vec<Case> {
    let supply = |y, name, path| symbol("GND", (47.46, y), name, &[(path, "#PWR1")]);
    let powered = |reference, y, name| symbol("R", (50.0, y), "1k", &[("/top", reference)]) + &supply(y, name, "/top");
    let plain = below("X", None);
    let both = plain.clone() + &supply(50.0, "GND", "/top/one") + &label("global_label", "+5V", (47.46, 50.0));
    let top = [
        powered("R1", 50.0, "+5V"),
        powered("R2", 70.0, "GND"),
        child("one", "b.kicad_sch", &[]),
    ];
    let supplies = case("two supplies below", &top, both, &["R1 R2 R8"]);

    let lead = [wire("wire", (52.54, TWO.1), TWO), sheet_below("one", "X", TWO)];
    let top = [&[powered("R1", TWO.1, "+5V"), powered("R2", 70.0, "GND")], &lead[..]].concat();
    let led = plain + &supply(50.0, "GND", "/top/one");
    let through = Case {
        kicad: Some((&["R2 R8"], SUPPLIES)),
        ..case("a supply below on the pin of another", &top, led, &["R1 R2 R8"])
    };

    let top = [
        child("one", "b.kicad_sch", &[("D[0..3]", ONE), ("X", TWO)]),
        labelled_bus("R1", "label", "D[0..3]", "D1"),
        bus_to(ONE),
        label("label", "D[0..3]", (90.0, ONE.1)),
        lead[0].clone(),
        part("R2", TWO.1, "label", "Y"),
    ];
    let both = below("D[0..3]", Some("D1")) + &label("hierarchical_label", "X", (47.46, 50.0));
    let member = Case {
        kicad: Some((&["R1 R8"], MEMBERS)),
        ..case("a net of a bus and another net below", &top, both, &["R1 R2 R8"])
    };
    vec![supplies, through, member]
}

/// The parts on every net that joins several.
fn joined(all: &Netlist) -> Vec<String> {
    let several = all.values().filter(|pads| pads.len() > 1);
    let mut all: Vec<String> = several
        .map(|pads| pads.iter().map(|p| &*p.0).collect::<Vec<_>>().join(" "))
        .collect();
    all.sort();
    all
}

fn cases() -> Vec<Case> {
    [
        pins_and_labels(),
        members_of_pins(),
        members_of_groups(),
        labels(),
        two_names_on_one_wire(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[test]
fn names_join_only_what_they_should() {
    let wrong: Vec<String> = cases()
        .iter()
        .filter_map(|c| {
            let (s, nets) = load(&c.top, &c.below);
            let found = joined(&ours(&s, &nets));
            (found != c.joined).then(|| format!("{}: {found:?} and not {:?}", c.what, c.joined))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "needs KiCad"]
fn names_join_for_kicad_what_they_join_here() {
    let mut wrong = vec![];
    for c in cases() {
        let folder = written(&c.top, &c.below);
        let [top, out] = ["t.kicad_sch", "t.net"].map(|n| folder.0.join(n));
        kicad(&[
            "sch",
            "export",
            "netlist",
            "-o",
            out.to_str().unwrap(),
            top.to_str().unwrap(),
        ]);
        let found = theirs(&out).map(|n| joined(&n));
        let (expected, fault) = c.kicad.unwrap_or((c.joined, "agrees"));
        println!("{}: {found:?}, {fault}", c.what);
        if found.as_deref().is_none_or(|f| f != expected) {
            wrong.push(format!("{}: {found:?} and not {expected:?}", c.what));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

//! A schematic against its board, small enough to work out by hand.

use ecad_check::parity::{Change, Difference, Mark, Match, NewName, compare, renamed_nets};
use ecad_kicad::load_board;
use ecad_model::Board;

#[path = "../../kicad/tests/common/mod.rs"]
mod common;
mod small;
use common::Folder;
use small::{Placed, label, property, schematic, symbol, wire};

/// A footprint with pads 1 and 2 on these nets.
struct Placement<'a> {
    reference: &'a str,
    /// The uuid of its symbol.
    link: &'a str,
    nets: [&'a str; 2],
    more: &'a str,
}

fn footprint(p: &Placement) -> String {
    let pad = |number: usize| {
        let net = p.nets[number - 1];
        let net = if net.is_empty() {
            String::new()
        } else {
            format!("(net \"{net}\")")
        };
        format!("(pad \"{number}\" smd rect (at {number} 0) (size 0.5 0.5) (layers \"F.Cu\") {net} (uuid \"p\"))")
    };
    let Placement {
        reference, link, more, ..
    } = p;
    let value = if more.contains("\"Value\"") {
        ""
    } else {
        "(property \"Value\" \"R\" (at 0 0 0) (layer \"F.Fab\"))"
    };
    format!(
        "(footprint \"L:R_1\" (layer \"F.Cu\") (uuid \"f\") (at 10 10) (path \"/{link}\")
          (property \"Reference\" \"{reference}\" (at 0 0 0) (layer \"F.SilkS\")) {value} {more} {} {})",
        pad(1),
        pad(2)
    )
}

fn board(footprints: &[Placement]) -> Board {
    let folder = Folder::new("parity");
    let file = folder.0.join("t.kicad_pcb");
    let footprints: String = footprints.iter().map(footprint).collect();
    let layers = "(layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal) (5 \"F.SilkS\" user) (35 \"F.Fab\" user))";
    let text = format!(
        "(kicad_pcb (version 20260206) (generator \"pcbnew\") (general (thickness 1.6)) {layers} {footprints})"
    );
    std::fs::write(&file, text).unwrap();
    load_board(&file).unwrap().board
}

const PLAIN: Placement = Placement {
    reference: "R1",
    link: "R1-1",
    nets: ["/A", "/B"],
    more: "",
};

/// R1 from net A to net B.
fn differences(more: &str, board: &Board, by: Match) -> Vec<Difference> {
    let footprint = property("Footprint", "L:R_1");
    let r = symbol(&Placed {
        id: "R",
        reference: "R1",
        at: (50.8, 50.8),
        unit: 1,
        more: &(footprint + more),
    });
    let ends = [(48.26, 50.8), (53.34, 50.8)];
    let names = [label("label", "A", (45.72, 50.8)), label("label", "B", (55.88, 50.8))];
    let wires = [wire((45.72, 50.8), ends[0]), wire(ends[1], (55.88, 50.8))];
    let (schematic, nets) = schematic(&[vec![r], names.into(), wires.into()].concat());
    compare(&schematic, &nets, board, by)
}

fn changes(more: &str, footprints: &[Placement], by: Match) -> Vec<Change> {
    let found = differences(more, &board(footprints), by);
    found.into_iter().map(|d| d.change).collect()
}

#[test]
fn nothing_differs_on_a_board_that_agrees() {
    for by in [Match::References, Match::Links] {
        assert_eq!(changes("", &[PLAIN], by), []);
    }
}

#[test]
fn a_missing_part_comes_with_all_it_needs() {
    let found = differences(&property("Maker", "Acme"), &board(&[]), Match::Links);
    let [
        Difference {
            change: Change::Add,
            part: Some(part),
            footprint: None,
            text,
            ..
        },
    ] = &found[..]
    else {
        panic!("{found:?}")
    };
    assert_eq!((&*part.reference, &*part.value, &*part.footprint), ("R1", "R", "L:R_1"));
    assert_eq!(part.links, ["/R1-1"]);
    assert_eq!((&*part.sheet, &*part.sheet_file), ("/", "t.kicad_sch"));
    assert_eq!(part.fields[0], ("Maker".into(), "Acme".into()));
    let pins: Vec<_> = part.pins.iter().map(|p| (&*p.number, &*p.net)).collect();
    assert_eq!(pins, [("1", "/A"), ("2", "/B")]);
    assert_eq!(text, "R1 (R) is not on the board.");
}

#[test]
fn a_part_keeps_its_place_under_a_new_reference() {
    let renamed = [Placement {
        reference: "R7",
        ..PLAIN
    }];
    assert_eq!(changes("", &renamed, Match::Links), [Change::Rename("R1".into())]);
    // The reference alone finds nothing.
    let by_reference = changes("", &renamed, Match::References);
    assert!(
        matches!(by_reference[..], [Change::Add, Change::Remove]),
        "{by_reference:?}"
    );
    // A symbol that was drawn again is found by its reference, and linked.
    let redrawn = [Placement { link: "old", ..PLAIN }];
    assert_eq!(changes("", &redrawn, Match::Links), [Change::Link("/R1-1".into())]);
}

#[test]
fn footprints_without_a_part_go_but_not_those_of_the_board_alone() {
    let other = |reference, more| Placement {
        reference,
        link: "none",
        more,
        ..PLAIN
    };
    let all = [
        PLAIN,
        other("R1", ""),
        other("R9", ""),
        other("H1", "(attr board_only)"),
    ];
    assert_eq!(
        changes("", &all, Match::References),
        [Change::RemoveRepeated(0), Change::Remove]
    );
}

#[test]
fn values_fields_and_marks_differ() {
    let set = |name: &str, value: &str| Change::SetField {
        name: name.into(),
        value: value.into(),
    };
    let one = |more: &str, board: &str| {
        let footprint = Placement { more: board, ..PLAIN };
        changes(more, &[footprint], Match::References)
    };
    assert_eq!(one(&property("Value", "10k"), ""), [Change::SetValue("10k".into())]);
    assert_eq!(one(&property("Maker", "Acme"), ""), [set("Maker", "Acme")]);
    assert_eq!(
        one(
            &property("Maker", ""),
            "(property \"Maker\" \"Old\" (at 0 0 0) (layer \"F.Fab\"))"
        ),
        [set("Maker", "")]
    );
    // Two ways to write that there is no data sheet.
    let none = "(property \"Datasheet\" \"~\" (at 0 0 0) (layer \"F.Fab\"))";
    assert_eq!(one(&property("Datasheet", ""), none), []);
    assert_eq!(one("(dnp yes)", ""), [Change::SetMark(Mark::DoNotFit, true)]);
    assert_eq!(
        one("", "(attr exclude_from_bom)"),
        [Change::SetMark(Mark::NotInBom, false)]
    );
    assert_eq!(
        one("(in_pos_files no)", ""),
        [Change::SetMark(Mark::NotInPositions, true)]
    );
}

#[test]
fn pads_move_to_the_nets_of_their_pins() {
    let to = |pad, net: &str| Change::MoveToNet {
        pad,
        net: Some(net.into()),
    };
    let on = |nets| Placement { nets, ..PLAIN };
    assert_eq!(changes("", &[on(["/A", ""])], Match::References), [to(1, "/B")]);
    let swapped = changes("", &[on(["/B", "/A"])], Match::References);
    assert_eq!(swapped, [to(0, "/A"), to(1, "/B")]);
}

#[test]
fn a_net_is_renamed_when_all_its_pads_leave_for_one_other() {
    let names = |footprints: &[Placement]| {
        let board = board(footprints);
        renamed_nets(&board, &differences("", &board, Match::References))
    };
    let on = Placement {
        nets: ["Old", "/B"],
        ..PLAIN
    };
    let renamed = [NewName {
        from: "Old".into(),
        to: "/A".into(),
    }];
    assert_eq!(names(std::slice::from_ref(&on)), renamed);
    // Something else stays on it, unless it goes too.
    let stays = |more| Placement {
        reference: "H1",
        link: "",
        nets: ["Old", ""],
        more,
    };
    assert_eq!(names(&[on, stays("(attr board_only)")]), []);
    let on = Placement {
        nets: ["Old", "/B"],
        ..PLAIN
    };
    assert_eq!(names(&[on, stays("")]), renamed);
}

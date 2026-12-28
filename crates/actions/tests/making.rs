//! Making parts for a draft: what is checked, where they are found, and that they go when the step is taken back.

mod common;

use std::sync::Arc;

use common::{board, draft, of, take};
use ecad_actions::Draft;
use ecad_model::*;
use serde_json::{Value, json};

/// The land pattern of the BMP390 from below, BST-BMP390-DS002-07, page 49, in the order of its pins.
const PADS: &str = "number, x, y, width, height
1, 0.7625, 0.5, 0.275, 0.25
2, 0.7625, 0, 0.275, 0.25
3, 0.7625, -0.5, 0.275, 0.25
4, 0.25, -0.7625, 0.25, 0.275
5, -0.25, -0.7625, 0.25, 0.275
6, -0.7625, -0.5, 0.275, 0.25
7, -0.7625, 0, 0.275, 0.25
8, -0.7625, 0.5, 0.275, 0.25
9, -0.25, 0.7625, 0.25, 0.275
10, 0.25, 0.7625, 0.25, 0.275";

/// Its pins, page 46.
const PINS: &str = "number, name, type
1, VDDIO, power
2, SCK, input
3, VSS, ground
4, SDI, bidirectional
5, SDO, bidirectional
6, ~{CSB}, input
7, INT, output
8, VSS, ground
9, VSS, ground
10, VDD, power";

fn pressure_footprint() -> Value {
    json!({ "style": "drawn", "name": "BMP390", "source": "BMP390 datasheet, page 49", "body": [2, 2],
            "pads": PADS, "from_below": true })
}

fn pressure_symbol() -> Value {
    json!({ "name": "BMP390", "footprint": "Project_parts:BMP390", "source": "BMP390 datasheet, page 46", "pins": PINS })
}

#[test]
fn a_part_is_made_used_and_taken_back() {
    let mut draft = draft();
    let made = take(&mut draft, "make_footprint", pressure_footprint()).unwrap();
    assert_eq!(made.said, "Made footprint Project_parts:BMP390, 10 pads.");
    let first = "in mm: 1 at -0.7625, 0.5 of 0.275 × 0.25, 2 at -0.7625, 0 of";
    assert!(made.left[0].contains(first), "{:?}", made.left);
    take(&mut draft, "make_symbol", pressure_symbol()).unwrap();
    let ids = |draft: &Draft| draft.made().all().iter().map(|part| part.id()).collect::<Vec<_>>();
    assert_eq!(ids(&draft), ["Project_parts:BMP390"; 2]);
    assert_eq!(draft.steps().len(), 2);
    assert!(draft.commands().is_empty());

    let circuit = json!({ "parts": [{ "reference": "U7", "symbol": "Project_parts:BMP390" }],
                          "nets": [{ "name": "GND", "pins": ["U7.VSS"] }] });
    draft_with_sheet(&mut draft);
    take(&mut draft, "make_footprint", pressure_footprint()).unwrap();
    take(&mut draft, "make_symbol", pressure_symbol()).unwrap();
    take(&mut draft, "draw_circuit", circuit).unwrap();
    let again = take(&mut draft, "make_symbol", pressure_symbol()).unwrap_err();
    assert!(again.starts_with("Project_parts:BMP390 is in use already."), "{again}");

    draft.undo().unwrap();
    assert_eq!(draft.undo().unwrap().kind.name, "make_symbol");
    assert_eq!(draft.made().all().len(), 1);
    draft.undo().unwrap();
    assert!(draft.made().is_empty());
}

/// Begins again with an empty sheet, for what is drawn there.
fn draft_with_sheet(draft: &mut Draft) {
    let mut start = of(board());
    let top = SheetInstance {
        sheet: 0,
        parent: None,
        name: "Top".into(),
        path: "/top".into(),
        page: "1".into(),
    };
    start.schematic = Schematic {
        instances: Arc::new(vec![top]),
        sheets: vec![Arc::new(Sheet::default())].into(),
        ..Schematic::default()
    };
    *draft = Draft::new(start).unwrap();
}

#[test]
fn the_same_steps_make_the_same_parts_on_another_board() {
    let mut draft = draft();
    take(&mut draft, "make_footprint", pressure_footprint()).unwrap();
    take(&mut draft, "make_symbol", pressure_symbol()).unwrap();
    let again = draft.again(of(board()), Default::default()).unwrap();
    assert_eq!(again.made().all().len(), 2);
}

#[test]
fn a_symbol_has_a_pin_for_each_pad() {
    let mut draft = draft();
    let none = take(&mut draft, "make_symbol", pressure_symbol()).unwrap_err();
    assert_eq!(none, "There's no footprint Project_parts:BMP390. Make it first.");
    take(&mut draft, "make_footprint", pressure_footprint()).unwrap();
    let with = |pins: String| {
        let mut given = pressure_symbol();
        given["pins"] = pins.into();
        given
    };
    let less = PINS.replace("\n7, INT, output", "");
    let error = take(&mut draft, "make_symbol", with(less)).unwrap_err();
    assert_eq!(error, "The symbol has no pin for pad 7, which has to be there too.");
    let more = format!("{PINS}\n11, EP, ground");
    let error = take(&mut draft, "make_symbol", with(more)).unwrap_err();
    assert_eq!(error, "Pin 11 has no pad on this footprint.");
    assert_eq!(draft.steps().len(), 1);
}

#[test]
fn a_copy_gets_the_pin_of_an_exposed_pad() {
    let mut draft = draft();
    let package = |exposed: Value| {
        json!({ "style": "no_lead", "name": "DFN-8", "source": "Datasheet, page 20", "body": ["2.9-3.1", "2.9-3.1"],
                "sides": [4, 0, 4, 0], "pitch": 0.65, "lead_length": "0.3-0.5", "lead_width": "0.25-0.35",
                "exposed": exposed })
    };
    let made = take(
        &mut draft,
        "make_footprint",
        package(json!({ "size": [1.5, 1.5], "vias": [2, 2] })),
    );
    assert_eq!(made.unwrap().said, "Made footprint Project_parts:DFN-8, 9 pads.");
    let pins = (1..=8).map(|n| format!("{n}, P{n}, passive\n")).collect::<String>();
    let symbol = |more: Value| {
        let mut given = json!({ "name": "CHARGER", "footprint": "Project_parts:DFN-8", "source": "Datasheet, page 3" });
        given.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        given
    };
    let lacks = take(&mut draft, "make_symbol", symbol(json!({ "pins": pins }))).unwrap_err();
    assert_eq!(lacks, "The symbol has no pin for pad 9, which has to be there too.");
    let whole = format!("{pins}9, EP, ground");
    take(&mut draft, "make_symbol", symbol(json!({ "pins": whole }))).unwrap();

    // The symbol has pads 3 and 5 the other way round in another package.
    let copy = json!({ "copy_of": "Project_parts:CHARGER", "name": "OTHER", "numbers": { "3": "5", "5": "3" } });
    take(&mut draft, "make_symbol", symbol(copy)).unwrap();
    let nothing = json!({ "copy_of": "Project_parts:CHARGER", "name": "SAME" });
    let nothing = take(&mut draft, "make_symbol", symbol(nothing)).unwrap_err();
    assert_eq!(nothing, "Give the copy pins to add, or numbers to change.");

    // The symbols are for a footprint with that pad.
    let without = take(&mut draft, "make_footprint", package(Value::Null)).unwrap_err();
    assert!(without.contains("Pin 9 has no pad on this footprint."), "{without}");
}

#[test]
fn a_footprint_keeps_what_the_board_asks_for() {
    let start = |clearance: f64| {
        let mut board = board();
        board.limits = Arc::new(Limits {
            clearance: Some(mm(clearance)),
            hole: Some(mm(0.3)),
            annular_ring: Some(mm(0.15)),
            ..Limits::default()
        });
        Draft::new(of(board)).unwrap()
    };
    let pads = |rows: &str| json!({ "style": "drawn", "name": "X", "source": "Page 1", "body": [2, 2], "pads": rows });
    let near = "1, -0.5, 0, 0.4, 0.4\n2, 0.05, 0, 0.4, 0.4";
    let error = take(&mut start(0.2), "make_footprint", pads(near)).unwrap_err();
    assert_eq!(
        error,
        "The board doesn't allow this footprint. Copper clearance, pads 1 and 2: 0.15 mm, needs 0.2 mm. Look at the \
         figures again."
    );
    let done = take(&mut start(0.1), "make_footprint", pads(near)).unwrap();
    assert!(
        done.left[2].starts_with("Closer than the Default class has it"),
        "{:?}",
        done.left
    );
    let thin = "1, -2, 0, 0.5, 0.5, round, 0.3\n2, 2, 0, 1, 1, round, 0.2";
    let error = take(&mut start(0.2), "make_footprint", pads(thin)).unwrap_err();
    assert!(
        error.contains("Annular ring out of range, pad 1: 0.1 mm, needs 0.15 mm"),
        "{error}"
    );
    assert!(
        error.contains("Hole size out of range, pad 2: 0.2 mm, needs 0.3 mm"),
        "{error}"
    );
}

#[test]
fn what_is_missing_is_said() {
    let mut draft = draft();
    let mut error = |given: Value| take(&mut draft, "make_footprint", given).unwrap_err();
    assert_eq!(error(json!({ "style": "chip" })), "make_footprint needs source.");
    let blank = json!({ "style": "chip", "source": " " });
    assert_eq!(
        error(blank),
        "source has to say which document and page the figures are from."
    );
    let unread = error(json!({ "style": "chip", "source": "Page 1", "pitch": "wide" }));
    assert!(
        unread.starts_with("Couldn't read the sizes: Couldn't read the size “wide”."),
        "{unread}"
    );
    let both = error(json!({ "style": "chip", "source": "Page 1", "pads": "1, 0, 0, 1, 1" }));
    assert!(both.starts_with("pads go with the style drawn."), "{both}");
}

/// GCT USB4105, drawing revision B, page 1: slots for the shell, pegs nearer to the pads than KiCad's usual 0.25 mm, and
/// contacts of both rows on one pad.
#[test]
fn a_usb_socket_is_made_as_its_drawing_has_it() {
    let pads = "A1, -3.2, -2.665, 0.6, 1.15, square\nB12, -3.2, -2.665, 0.6, 1.15, square\n\
                S1, -4.32, -2.09, 1, 2.1, oval, 0.6x1.7\n, -2.89, -1.59, 0.65, 0.65, round, 0.65";
    let socket = |pads: &str| {
        json!({ "style": "drawn", "name": "USB4105", "source": "USB4105 drawing, page 1", "body": [8.94, 7.35],
            "pads": pads })
    };
    let mut board = board();
    Arc::make_mut(&mut board.limits).hole_clearance = Some(mm(0.25));
    let mut strict = Draft::new(of(board)).unwrap();
    let done = take(&mut strict, "make_footprint", socket(pads)).unwrap();
    assert_eq!(done.said, "Made footprint Project_parts:USB4105, 3 pads.");
    let left = done.left.join("\n");
    for said in [
        "hole without copper at -2.89, -1.59 of 0.65 × 0.65",
        "S1 at -4.32, -2.09 of 1 × 2.1 with a hole of 0.6 × 1.7",
        "In one place, so they have to be on one net: Pads A1 and B12",
        "The land pattern has less than the board's limit, which its maker may allow: Hole too close to copper, pads A1 \
         and without a number: 0.175 mm, needs 0.25 mm",
    ] {
        assert!(left.contains(said), "{said}\n{left}");
    }
    let shifted = pads.replace("B12, -3.2", "B12, -3.1");
    let error = take(&mut draft(), "make_footprint", socket(&shifted)).unwrap_err();
    assert_eq!(error, "Pads A1 and B12 overlap.");
}

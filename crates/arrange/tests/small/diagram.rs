//! The first sheet as a block diagram of the others, with a cover.

use std::collections::BTreeSet;

use ecad_arrange::{BlockDiagram, BlockKind, Cover, DrawnDiagram, add_sheet, block_diagram};
use ecad_edit::TitleLine;
use ecad_edit::schematic::Command;
use ecad_model::{LabelKind, PortShape, SchFill, WireHops};

use super::sheets::{all_joined_to, everywhere};
use super::*;

/// Sheets with one double amplifier each: their names, and the nets that go on elsewhere with the pins on them.
fn project(sheets: &[(&str, &[(&str, &str)])]) -> Schematic {
    let mut schematic = empty();
    for (n, (name, nets)) in sheets.iter().enumerate() {
        schematic = with_circuit(&schematic, name, n + 1, nets);
    }
    schematic
}

fn with_circuit(schematic: &Schematic, name: &str, number: usize, nets: &[(&str, &str)]) -> Schematic {
    let file = format!("{}.kicad_sch", name.to_lowercase());
    let (_, with_sheet) = add_sheet(schematic, name, &file).unwrap();
    let chip = format!("U{number}");
    let pin = |pin: &str| format!("{chip}.{pin}");
    let mut joins: Vec<Join> = nets.iter().map(|(net, on)| everywhere(net, &[&pin(on)])).collect();
    joins.push(Join::of(Some("GND"), &[&pin("4")]));
    joins.push(Join::of(Some("+3V3"), &[&pin("8")]));
    let request = Request {
        sheet: with_sheet.sheets.len() as u32 - 1,
        parts: vec![NewPart {
            group: Some(name.into()),
            ..NewPart::new(amplifiers(), &chip)
        }],
        nets: joins,
        power: vec![supply("GND", true), supply("+3V3", false)],
        ..Request::default()
    };
    draw(&with_sheet, &request).schematic
}

/// A sensor that a controller reads, which drives a motor.
fn three() -> Schematic {
    project(&[
        ("Sensor", &[("LEVEL", "1"), ("RANGE", "3")]),
        (
            "Controller",
            &[("LEVEL", "3"), ("RANGE", "1"), ("DRIVE", "7"), ("FAULT", "5")],
        ),
        ("Motor", &[("DRIVE", "3"), ("FAULT", "1")]),
    ])
}

fn drawn(schematic: &Schematic) -> DrawnDiagram {
    let wanted = BlockDiagram {
        about: vec![("Sensor".into(), "Measures the level in the tank".into())],
        ..BlockDiagram::default()
    };
    block_diagram(schematic, &wanted).unwrap()
}

fn kinds(schematic: &Schematic) -> Vec<LabelKind> {
    let sheets = schematic.sheets.iter().skip(1);
    sheets
        .flat_map(|sheet| sheet.labels.iter().map(|label| label.kind))
        .collect()
}

#[test]
fn signals_go_through_the_pins_of_the_boxes() {
    let before = three();
    let done = drawn(&before);
    let names: Vec<&str> = done.signals.iter().map(|name| &**name).collect();
    assert_eq!(names, ["DRIVE", "FAULT", "LEVEL", "RANGE"]);
    assert!(done.by_name.is_empty() && done.joined.is_empty());
    for (one, other) in [("U1.1", "U2.3"), ("U2.7", "U3.3")] {
        let mut both = [one, other];
        both.sort_unstable();
        assert_eq!(all_joined_to(&done.schematic, one), both);
    }
    assert!(
        kinds(&done.schematic)
            .iter()
            .all(|kind| matches!(kind, LabelKind::Hierarchical(_)))
    );
    let top = &done.schematic.sheets[0];
    let pins: Vec<(&str, usize)> = top.children.iter().map(|one| (&*one.name, one.pins.len())).collect();
    assert_eq!(pins, [("Sensor", 2), ("Controller", 4), ("Motor", 2)]);
    let level = top.children[0].pins.iter().find(|pin| &*pin.text == "LEVEL").unwrap();
    assert_eq!(level.kind, LabelKind::Hierarchical(PortShape::Output));
    // What feeds the controller stands at its left, straight across from it.
    assert!(top.children[0].at.x < top.children[1].at.x && top.children[1].at.x < top.children[2].at.x);
    let is_level = |wire: &ecad_model::Wire| wire.start.y == wire.end.y;
    assert!(top.wires.len() == 4 && top.wires.iter().all(is_level));
    // The names of supplies hold everywhere, so they need no pins.
    assert_eq!(all_joined_to(&done.schematic, "U1.4"), ["U1.4", "U2.4", "U3.4"]);
}

#[test]
fn drawing_it_again_changes_nothing() {
    let first = drawn(&three());
    let again = block_diagram(&first.schematic, &BlockDiagram::default()).unwrap();
    let look = |schematic: &Schematic| {
        let top = &schematic.sheets[0];
        let boxes: Vec<_> = top
            .children
            .iter()
            .map(|one| (one.at, one.size, one.pins.len()))
            .collect();
        let texts: Vec<_> = top.texts.iter().map(|text| (text.text.clone(), text.at)).collect();
        let wires: BTreeSet<_> = top
            .wires
            .iter()
            .map(|wire| (wire.start.x, wire.start.y, wire.end.x))
            .collect();
        (boxes, texts, wires)
    };
    assert_eq!(look(&first.schematic), look(&again.schematic));
    assert!(again.renamed.is_empty());
    assert_eq!(kinds(&first.schematic), kinds(&again.schematic));
}

/// The new sheet has a global label where the others have pins by now.
#[test]
fn a_later_sheet_joins_by_the_same_name() {
    let first = drawn(&three());
    let more = with_circuit(&first.schematic, "Display", 4, &[("LEVEL", "5")]);
    assert_eq!(all_joined_to(&more, "U4.5"), ["U4.5"]);
    let done = drawn(&more);
    assert_eq!(done.joined.iter().map(|name| &**name).collect::<Vec<_>>(), ["LEVEL"]);
    assert_eq!(all_joined_to(&done.schematic, "U4.5"), ["U1.1", "U2.3", "U4.5"]);
}

/// Every sheet shares one net with every other, so some boxes have no channel in common.
#[test]
fn a_name_joins_what_no_wire_reaches() {
    let done = drawn(&project(&[
        ("One", &[("A", "1"), ("RESET", "3")]),
        ("Two", &[("A", "3"), ("B", "1"), ("RESET", "5")]),
        ("Three", &[("B", "3"), ("C", "1"), ("RESET", "5")]),
        ("Four", &[("C", "3"), ("RESET", "7")]),
    ]));
    let reset = all_joined_to(&done.schematic, "U1.3");
    assert_eq!(reset, ["U1.3", "U2.5", "U3.5", "U4.7"]);
}

#[test]
fn the_first_sheet_has_to_be_free_of_parts() {
    let with_parts = draw(&empty(), &amplifier()).schematic;
    let (_, with_sheet) = add_sheet(&with_parts, "Other", "other.kicad_sch").unwrap();
    let why = block_diagram(&with_sheet, &BlockDiagram::default())
        .unwrap_err()
        .to_string();
    assert!(why.contains("has parts on it"), "{why}");

    // They go to a sheet of their own, and stay joined.
    let wanted = BlockDiagram {
        lower_to: Some("Amplifier".into()),
        ..BlockDiagram::default()
    };
    let done = block_diagram(&with_sheet, &wanted).unwrap();
    let sheets = &done.schematic.sheets;
    assert!(sheets[0].symbols.is_empty() && sheets[0].shapes.is_empty());
    assert_eq!(sheets[2].symbols.len(), with_sheet.sheets[0].symbols.len());
    assert_eq!(all_joined_to(&done.schematic, "R1.2"), ["R1.2", "R2.1", "U1.2"]);
    assert!(
        done.renamed.contains(&("/IN".into(), "/Amplifier/IN".into())),
        "{:?}",
        done.renamed
    );
}

#[test]
fn the_cover_is_page_one_and_lists_the_sheets() {
    let wanted = BlockDiagram {
        about: vec![("Motor".into(), "Drives the pump".into())],
        cover: Some(Cover {
            about: "Keeps the level of a tank.".into(),
            figures: vec![("Supply".into(), "3.3 V".into())],
        }),
        title: vec![(TitleLine::Title, "Tank controller".into())],
        ..BlockDiagram::default()
    };
    let done = block_diagram(&three(), &wanted).unwrap().schematic;
    let page = |name: &str| {
        done.instances
            .iter()
            .find(|one| &*one.name == name)
            .map(|one| &*one.page)
    };
    assert_eq!(done.instances[0].page.as_ref(), "2");
    assert_eq!(
        [page("Cover"), page("Sensor"), page("Motor")],
        [Some("1"), Some("3"), Some("5")]
    );
    // Every sheet says what project it is of.
    assert!(done.sheets.iter().all(|sheet| &*sheet.title.title == "Tank controller"));
    let cover = done.sheets.last().unwrap();
    assert_eq!(&*cover.title.title, "Tank controller");
    let cells = |n: usize| -> Vec<&str> { cover.tables[n].cells.iter().map(|cell| &*cell.text).collect() };
    let list = cells(0);
    assert_eq!(list[..3], ["Page", "Sheet", "What it holds"]);
    assert_eq!(list[list.len() - 3..], ["5", "Motor", "Drives the pump"]);
    assert_eq!(cells(1), ["Key figures", "", "Supply", "3.3 V"]);

    // A later sheet comes into the list, and the rest of the cover stays.
    let more = with_circuit(&done, "Display", 4, &[("LEVEL", "5")]);
    let again = block_diagram(&more, &BlockDiagram::default()).unwrap().schematic;
    let cover = again.sheets.iter().find(|sheet| !sheet.tables.is_empty()).unwrap();
    assert_eq!(cover.tables.len(), 2);
    let lists = cover.tables.iter().filter(|table| &*table.cells[0].text == "Page");
    assert_eq!(lists.map(|table| table.rows.len()).collect::<Vec<_>>(), [6]);
    assert!(cover.texts.iter().any(|text| text.text.contains("Keeps the level")));
}

#[test]
fn a_long_cover_gets_larger_paper_and_its_tables_stay_below_the_text() {
    let cover = |figures: usize, words: usize| {
        let wanted = BlockDiagram {
            cover: Some(Cover {
                about: "Keeps the level of a tank. ".repeat(words).into(),
                figures: (0..figures)
                    .map(|n| (format!("Figure {n}").into(), "1 V".into()))
                    .collect(),
            }),
            ..BlockDiagram::default()
        };
        let done = block_diagram(&three(), &wanted).unwrap().schematic;
        done.sheets.last().unwrap().clone()
    };
    assert_eq!(&*cover(5, 1).title.paper, "A4");
    let long = cover(20, 60);
    assert_eq!(&*long.title.paper, "A3");
    let lines = long.texts.iter().find(|text| text.text.starts_with("Keeps")).unwrap();
    let end = lines.at.y + lines.text.lines().count() as i64 * lines.style.size.1 * 8 / 5;
    assert!(long.tables.iter().all(|table| table.at.y > end));
}

#[test]
fn a_box_and_its_line_on_the_cover_have_the_colour_of_its_kind() {
    let wanted = BlockDiagram {
        kinds: vec![
            ("motor".into(), BlockKind::Drive),
            ("Sensor".into(), BlockKind::Analogue),
        ],
        cover: Some(Cover::default()),
        ..BlockDiagram::default()
    };
    let first = block_diagram(&three(), &wanted).unwrap().schematic;
    let again = block_diagram(&first, &BlockDiagram::default()).unwrap().schematic;
    for done in [&first, &again] {
        let colour = |name: &str| {
            let one = done.sheets[0].children.iter().find(|one| &*one.name == name).unwrap();
            assert_eq!(one.fill.is_some(), one.border.is_some());
            one.fill
        };
        assert!(colour("Motor").is_some() && colour("Motor") != colour("Sensor"));
        assert_eq!(colour("Controller"), None);
        let cover = done.sheets.iter().find(|sheet| !sheet.tables.is_empty()).unwrap();
        let line = cover.tables[0]
            .cells
            .iter()
            .find(|cell| &*cell.text == "Motor")
            .unwrap();
        assert_eq!(Some(line.fill), colour("Motor").map(SchFill::Colour));
    }
}

#[test]
fn the_first_diagram_lets_wires_hop_and_later_ones_leave_that_alone() {
    let first = drawn(&three()).schematic;
    assert_eq!(first.wire_hops, WireHops::Medium);
    let off = Command::WireHops(WireHops::Off).on(&first).unwrap().schematic;
    assert_eq!(drawn(&off).schematic.wire_hops, WireHops::Off);
}

//! Blocks in frames with their titles and notes, and the title block.

use std::sync::Arc;

use ecad_arrange::{Join, NewPart, Request, Watch, add_sheet, rearrange};
use ecad_edit::TitleLine;
use ecad_edit::schematic::{Command, History, New, SheetItem, Wires};
use ecad_model::*;
use ecad_nets::Item;

use crate::{draw, in_groups, parts::*, refusal};

/// The frame around the title of each block.
fn frame(schematic: &Schematic, title: &str) -> Rect {
    let sheet = &schematic.sheets[0];
    let title = text(schematic, title).at;
    let frames = sheet.shapes.iter().filter_map(|shape| match shape.kind {
        ShapeKind::Rect { a, b, .. } => Some(Rect::around([a, b])),
        _ => None,
    });
    let mut around = frames.filter(|frame| holds(*frame, title));
    let frame = around.next().unwrap();
    assert!(around.next().is_none(), "two frames around one title");
    frame
}

fn holds(frame: Rect, at: Point) -> bool {
    frame.min.x < at.x && at.x < frame.max.x && frame.min.y < at.y && at.y < frame.max.y
}

fn text<'a>(schematic: &'a Schematic, text: &str) -> &'a SchText {
    let mut texts = schematic.sheets[0].texts.iter();
    texts.find(|one| &*one.text == text).unwrap()
}

fn place(schematic: &Schematic, reference: &str) -> Point {
    let mut symbols = schematic.sheets[0].symbols.iter();
    symbols
        .find(|s| &*s.instances[0].reference == reference)
        .unwrap()
        .place
        .at
}

fn note(block: &str, text: &str) -> Request {
    Request {
        notes: vec![(block.into(), text.into())],
        ..Request::default()
    }
}

/// A resistor from a net to ground in a block.
pub fn more(reference: &str, group: &str, net: &str) -> Request {
    let mut part = NewPart::new(resistor(), reference);
    part.group = Some(group.into());
    Request {
        nets: vec![
            Join::of(Some(net), &[&format!("{reference}.1")]),
            Join::of(Some("GND"), &[&format!("{reference}.2")]),
        ],
        parts: vec![part],
        power: vec![supply("GND", true), supply("VCC", false)],
        ..Request::default()
    }
}

#[test]
fn a_block_has_a_frame_with_its_notes_and_the_title_block_is_filled_in_one_step() {
    let mut request = in_groups();
    request.notes = vec![("Amplifier".into(), "Gain 10 = 1 + R1 / R2.".into())];
    request.title = vec![
        (TitleLine::Title, "Preamplifier".into()),
        (TitleLine::Revision, "A".into()),
    ];
    let drawing = draw(&empty(), &request);
    let after = &drawing.schematic;
    let (amplifier, feedback) = (frame(after, "Amplifier"), frame(after, "Feedback"));
    assert!(!amplifier.intersects(&feedback));
    assert!(holds(amplifier, text(after, "Gain 10 = 1 + R1 / R2.").at));
    assert!(holds(amplifier, place(after, "U1")) && holds(feedback, place(after, "R1")));
    let title = &after.sheets[0].title;
    assert_eq!((&*title.title, &*title.revision), ("Preamplifier", "A"));

    let mut history = History::new(empty());
    history.apply_as_one(&drawing.outcomes, "Draw circuit");
    history.undo();
    let sheet = &history.schematic().sheets[0];
    assert!(sheet.shapes.is_empty() && sheet.texts.is_empty() && sheet.title.title.is_empty());
}

#[test]
fn a_new_part_goes_into_the_frame_of_its_block() {
    let before = draw(&empty(), &in_groups()).schematic;
    let drawing = draw(&before, &more("R3", "Feedback", "OUT"));
    let after = &drawing.schematic;
    assert_eq!(after.sheets[0].shapes.len(), 2);
    let feedback = frame(after, "Feedback");
    assert!(
        ["R1", "R2", "R3"]
            .iter()
            .all(|name| holds(feedback, place(after, name)))
    );
    assert!(!feedback.intersects(&frame(after, "Amplifier")));
    assert!(joined_to(after, "R3.1").contains(&"U1.1".to_owned()));
    assert_eq!(drawing.figures.overlaps, 0);
}

#[test]
fn a_note_is_changed_and_taken_away() {
    let before = draw(&empty(), &in_groups()).schematic;
    let first = draw(&before, &note("Feedback", "R1 / R2 = 9")).schematic;
    let feedback = |schematic: &Schematic, words: &str| holds(frame(schematic, "Feedback"), text(schematic, words).at);
    assert!(feedback(&first, "R1 / R2 = 9"));
    let second = draw(&first, &note("Feedback", "Gain 10")).schematic;
    assert!(feedback(&second, "Gain 10"));
    assert_eq!(second.sheets[0].texts.len(), 3);
    let none = draw(&second, &note("Feedback", "")).schematic;
    assert_eq!(none.sheets[0].texts.len(), 2);
    let refused = refusal(&none, &note("Output", "5 V"));
    assert_eq!(refused, "There's no block called “Output” on this sheet.");
}

#[test]
fn blocks_that_somebody_moved_stay_there() {
    let before = draw(&empty(), &in_groups()).schematic;
    let sheet = &before.sheets[0];
    let all = |count: usize, item: fn(u32) -> Item| (0..count as u32).map(item);
    let items = all(sheet.symbols.len(), Item::Symbol)
        .chain(all(sheet.wires.len(), Item::Wire))
        .chain(all(sheet.junctions.len(), Item::Junction))
        .chain(all(sheet.labels.len(), Item::Label))
        .chain(all(sheet.texts.len(), Item::Text))
        .chain(all(sheet.shapes.len(), Item::Shape));
    let by = Point::new(11 * 1_270_000, 7 * 1_270_000);
    let command = Command::Move {
        items: items.map(|item| SheetItem { sheet: 0, item }).collect(),
        by,
        wires: Wires::Leave,
    };
    let moved = command.on(&before).unwrap().schematic;
    let after = draw(&moved, &more("R3", "Load", "OUT")).schematic;
    assert_eq!(frame(&after, "Amplifier"), frame(&moved, "Amplifier"));
    assert_eq!(place(&after, "U1"), place(&before, "U1") + by);
    let load = frame(&after, "Load");
    assert!(
        ["Amplifier", "Feedback"]
            .iter()
            .all(|name| !frame(&after, name).intersects(&load))
    );
}

#[test]
fn a_pull_up_goes_to_the_chip_that_it_serves() {
    let mut request = in_groups();
    let mut part = NewPart::new(resistor(), "R3");
    part.group = Some("Pull-ups".into());
    request.parts.push(part);
    request.nets.retain(|net| net.name.as_deref() != Some("IN"));
    request.nets.push(Join::of(Some("IN"), &["U1.3", "R3.2"]));
    request.nets.push(Join::of(Some("VCC"), &["R3.1"]));
    let after = draw(&empty(), &request).schematic;
    assert!(holds(frame(&after, "Amplifier"), place(&after, "R3")));
    assert!(after.sheets[0].texts.iter().all(|text| &*text.text != "Pull-ups"));
}

#[test]
fn blocks_that_are_alike_look_alike() {
    let mut request = in_groups();
    for part in &mut request.parts {
        part.group = Some("Channel 1".into());
    }
    let two = |name: &str| match name {
        "U1" => "U2".to_owned(),
        "R1" => "R3".to_owned(),
        "R2" => "R4".to_owned(),
        "GND" | "VCC" => name.to_owned(),
        _ => format!("{name}2"),
    };
    let first = request.clone();
    request.parts.extend(first.parts.iter().map(|part| NewPart {
        reference: two(&part.reference).into(),
        group: Some("Channel 2".into()),
        ..part.clone()
    }));
    request.nets.extend(first.nets.iter().map(|net| {
        Join {
            everywhere: false,
            name: net.name.as_ref().map(|name| two(name).into()),
            pins: net
                .pins
                .iter()
                .map(|pin| ecad_arrange::Pin {
                    part: two(&pin.part).into(),
                    number: pin.number.clone(),
                })
                .collect(),
        }
    }));
    let after = draw(&empty(), &request).schematic;
    let (one, other) = (frame(&after, "Channel 1"), frame(&after, "Channel 2"));
    assert_eq!(one.max - one.min, other.max - other.min);
    assert!(one.min.x == other.min.x || one.min.y == other.min.y);
    for (a, b) in [("U1", "U2"), ("R1", "R3"), ("R2", "R4")] {
        assert_eq!(place(&after, a) - one.min, place(&after, b) - other.min, "{a} {b}");
    }
}

#[test]
fn a_sheet_with_frames_is_arranged_with_all_that_is_in_them() {
    let before = draw(&empty(), &in_groups()).schematic;
    let before = draw(&before, &note("Amplifier", "Gain 10")).schematic;
    let inside = frame(&before, "Feedback");
    let words = SchText {
        text: "Keep short".into(),
        at: Point::new(inside.min.x + mm(6.0), inside.max.y - mm(4.0)),
        ..text(&before, "Gain 10").clone()
    };
    let add = Command::Add {
        sheet: 0,
        new: vec![New::Text(SchText { src: None, ..words })],
    };
    let before = add.on(&before).unwrap().schematic;
    let after = rearrange(&before, 0, &[], Watch::default()).unwrap().schematic;
    assert_eq!(after.sheets[0].shapes.len(), 2);
    assert_eq!(after.sheets[0].texts.len(), 4);
    assert!(holds(frame(&after, "Feedback"), text(&after, "Keep short").at));
    assert!(holds(frame(&after, "Amplifier"), text(&after, "Gain 10").at));
    assert_eq!(joined_to(&after, "R1.2"), joined_to(&before, "R1.2"));
}

#[test]
fn the_paper_grows_when_blocks_have_no_room() {
    let mut small = empty();
    let mut sheet = Sheet::clone(&small.sheets[0]);
    sheet.title.paper = "A5".into();
    small.sheets = vec![Arc::new(sheet)].into();
    let mut request = Request::default();
    for n in 1..=40 {
        let one = more(&format!("R{n}"), &format!("Load {n}"), &format!("OUT{n}"));
        request.parts.extend(one.parts);
        request.nets.extend(one.nets);
        request.power = one.power;
    }
    let after = draw(&small, &request).schematic;
    assert_eq!(&*after.sheets[0].title.paper, "A4");
}

#[test]
fn a_signal_goes_on_on_a_further_sheet() {
    let first = draw(&empty(), &in_groups()).schematic;
    let (_, second) = add_sheet(&first, "Load", "load.kicad_sch").unwrap();
    let (_, third) = add_sheet(&second, "Filter", "filter.kicad_sch").unwrap();
    let sheets = frame(&third, "Sheets");
    let children = &third.sheets[0].children;
    assert_eq!(children.len(), 2);
    assert!(children.iter().all(|child| holds(sheets, child.at)));
    assert!(!sheets.intersects(&frame(&third, "Amplifier")));

    // The name holds on the first sheet alone until somebody wants more of it.
    let out = |sheet: u32, pins: &[&str]| Request {
        sheet,
        nets: vec![Join {
            everywhere: true,
            ..Join::of(Some("OUT"), pins)
        }],
        ..Request::default()
    };
    let named = draw(&third, &out(0, &["U1.1"])).schematic;
    let mut load = more("R3", "Load", "OUT");
    load.sheet = 1;
    load.nets[0].everywhere = true;
    let after = draw(&named, &load).schematic;
    let nets = ecad_nets::Nets::build(&after);
    let net = nets.named("OUT").unwrap();
    let sheets: std::collections::BTreeSet<_> = nets.items(net).iter().map(|item| item.0).collect();
    assert_eq!(sheets.len(), 2, "joined on both sheets");
    assert_eq!(joined_to(&after, "U1.1"), joined_to(&first, "U1.1"));
}

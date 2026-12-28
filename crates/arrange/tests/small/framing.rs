//! Putting a frame around parts by hand.

use ecad_arrange::{block_of, frame_block};
use ecad_edit::schematic::{History, SheetItem};
use ecad_model::*;
use ecad_nets::Item;

use crate::{amplifier, blocks::more, draw, in_groups, parts::*};

/// Parts of the sheet by their references.
fn chosen(schematic: &Schematic, references: &[&str]) -> Vec<SheetItem> {
    let symbols = schematic.sheets[0].symbols.iter().enumerate();
    let is_wanted = |symbol: &Symbol| references.contains(&&*symbol.instances[0].reference);
    let wanted = symbols.filter(|(_, symbol)| is_wanted(symbol));
    wanted
        .map(|(n, _)| SheetItem {
            sheet: 0,
            item: Item::Symbol(n as u32),
        })
        .collect()
}

fn framed(schematic: &Schematic, references: &[&str], name: &str, notes: &str) -> Schematic {
    let mut history = History::new(schematic.clone());
    let outcomes = frame_block(schematic, &chosen(schematic, references), name, notes).unwrap();
    history.apply_as_one(&outcomes, "Frame as block");
    history.schematic().clone()
}

fn refusal(schematic: &Schematic, references: &[&str], name: &str) -> String {
    let done = frame_block(schematic, &chosen(schematic, references), name, "");
    done.err().unwrap().to_string()
}

fn block(schematic: &Schematic, references: &[&str]) -> (String, String) {
    let (name, note) = block_of(schematic, &chosen(schematic, references)).unwrap();
    (name.to_string(), note.to_string())
}

/// How large the only frame there is is.
fn size(schematic: &Schematic) -> Point {
    let [shape] = &schematic.sheets[0].shapes[..] else {
        panic!("not one frame")
    };
    let ShapeKind::Rect { a, b, .. } = shape.kind else {
        panic!("no rectangle")
    };
    b - a
}

const ALL: [&str; 3] = ["U1", "R1", "R2"];

#[test]
fn parts_get_a_frame_that_is_a_block_like_any_other() {
    let plain = draw(&empty(), &amplifier()).schematic;
    assert!(block_of(&plain, &chosen(&plain, &ALL)).is_none());
    let after = framed(&plain, &ALL, "Amplifier", "Gain 10");
    assert_eq!(block(&after, &["R1"]), ("Amplifier".into(), "Gain 10".into()));
    assert_eq!(joined_to(&after, "R1.2"), joined_to(&plain, "R1.2"));

    let again = framed(&after, &["R1"], "Preamplifier", "");
    assert_eq!(block(&again, &ALL), ("Preamplifier".into(), String::new()));
    let same = frame_block(&again, &chosen(&again, &["R2"]), "Preamplifier", "");
    assert!(same.unwrap().is_empty(), "a step that changes nothing");
}

#[test]
fn a_frame_grows_around_a_part_that_joins_it() {
    let before = framed(&draw(&empty(), &amplifier()).schematic, &ALL, "Amplifier", "");
    let small = size(&before);
    let mut more = more("R9", "", "IN");
    more.parts[0].group = None;
    let with = draw(&before, &more).schematic;
    let after = framed(&with, &["U1", "R9"], "Amplifier", "");
    let grown = size(&after);
    assert!(grown.x > small.x || grown.y > small.y);
    assert_eq!(block(&after, &["R9"]).0, "Amplifier");
}

#[test]
fn a_frame_that_would_be_in_the_way_is_refused() {
    let groups = draw(&empty(), &in_groups()).schematic;
    assert_eq!(
        refusal(&groups, &["U1", "R1"], "One"),
        "The selection is in two blocks. Select the parts of one."
    );
    assert_eq!(
        refusal(&groups, &["U1"], "Feedback"),
        "There's a block called “Feedback” already."
    );
    assert_eq!(refusal(&groups, &[], "One"), "Select the parts of the block first.");
    let plain = draw(&empty(), &amplifier()).schematic;
    assert_eq!(
        refusal(&plain, &["R1"], "One"),
        "The frame would cut through something. Move that away first, or select it too."
    );
}

//! Drawing a circuit in several steps, each a block, with what is left to do told after each.

mod common;

use common::{chip, draft_with_chip as draft, take};
use ecad_actions::Draft;
use serde_json::{Value, json};

/// What is told as still open after a step.
fn open(draft: &mut Draft, given: Value) -> Vec<String> {
    let done = take(draft, "draw_circuit", given).unwrap();
    let is_open = |line: &String| {
        ["Named for all", "Nets without", "Pins neither"]
            .iter()
            .any(|start| line.starts_with(start))
    };
    done.left.into_iter().filter(is_open).collect()
}

#[test]
fn each_step_says_what_the_whole_schematic_waits_for() {
    let mut draft = draft();
    let first = json!({
        "parts": [chip("U1")],
        "nets": [{ "name": "GND", "pins": ["U1.VSS"] },
                 { "name": "SCK", "pins": ["U1.SCK"], "all_sheets": true },
                 { "name": "SDI", "pins": ["U1.SDI"], "all_sheets": true }],
    });
    assert_eq!(
        open(&mut draft, first),
        [
            "Named for all sheets, but on one so far: SCK, SDI on Top",
            "Pins neither joined nor in unused yet: U1.1, U1.5, U1.6, U1.7",
        ]
    );
    // The other sheet has one of them. A part with more open pins is told by how many they are.
    let second = json!({
        "sheet": "Second", "new_sheet": true,
        "parts": [chip("U2")],
        "nets": [{ "name": "SCK", "pins": ["U2.SCK"], "all_sheets": true }, { "name": "GND", "pins": ["U2.VSS"] }],
    });
    assert_eq!(
        open(&mut draft, second),
        [
            "Named for all sheets, but on one so far: SDI on Top",
            "Pins neither joined nor in unused yet: U1.1, U1.5, U1.6, U1.7, U2 5 pins",
        ]
    );
    // Nothing is told once all is done.
    let last = json!({
        "sheet": "Second",
        "nets": [{ "name": "SDI", "pins": ["U2.SDI"], "all_sheets": true }],
        "unused": ["U2.1", "U2.5", "U2.6", "U2.7"],
    });
    open(&mut draft, last);
    assert!(
        open(
            &mut draft,
            json!({ "sheet": "Top", "unused": ["U1.1", "U1.5", "U1.6", "U1.7"] })
        )
        .is_empty()
    );
}

#[test]
fn nets_without_a_name_are_told_until_they_have_one() {
    let mut draft = draft();
    let first = json!({
        "parts": [chip("U1"), chip("U2")],
        "nets": [{ "pins": ["U1.1", "U2.1"] }, { "name": "ALERT", "pins": ["U1.5", "U2.5"] }],
        "unused": ["U1.2", "U1.3", "U1.4", "U1.6", "U1.7", "U1.8", "U2.2", "U2.3", "U2.4", "U2.6", "U2.7", "U2.8"],
    });
    assert_eq!(
        open(&mut draft, first),
        ["Nets without a name. Give each one in nets, with one of its pins: U1.1 to U2.1"]
    );
    let name = json!({ "nets": [{ "name": "SENSE", "pins": ["U1.1"] }] });
    let done = take(&mut draft, "draw_circuit", name).unwrap();
    assert_eq!(done.said, "Named SENSE.");
    assert!(done.left.is_empty(), "{:?}", done.left);
}

#[test]
fn a_step_holds_no_more_than_a_block() {
    let mut draft = draft();
    let chips = |count: usize| (1..=count).map(|n| chip(&format!("U{n}"))).collect::<Vec<_>>();
    let refused = take(&mut draft, "draw_circuit", json!({ "parts": chips(31) })).unwrap_err();
    assert!(refused.starts_with("31 parts are too many for one step."), "{refused}");
    take(&mut draft, "draw_circuit", json!({ "parts": chips(30) })).unwrap();
}

/// The board of a net's colour follows the schematic, so it can be given before the parts are on the board.
#[test]
fn a_net_of_the_schematic_gets_its_colour_before_the_board_has_it() {
    let mut draft = draft();
    let given = json!({
        "parts": [chip("U1"), chip("U2")],
        "nets": [{ "name": "SPI_CLOCK", "pins": ["U1.SCK", "U2.SCK"], "all_sheets": true }],
    });
    take(&mut draft, "draw_circuit", given).unwrap();
    assert!(draft.board().nets.iter().all(|net| &*net.name != "SPI_CLOCK"));
    let colours = json!({ "colours": [{ "nets": ["spi_clock"], "colour": "#3c78d0" }] });
    let done = take(&mut draft, "set_net_colours", colours).unwrap();
    assert_eq!(done.said, "Colours: SPI_CLOCK #3c78d0.");
    let settings = &draft.board().net_settings;
    assert_eq!(settings.sheet_colour("SPI_CLOCK", "Default"), Some(0x3c78d0));
    assert_eq!(settings.board_colour("SPI_CLOCK", "Default"), Some(0x3c78d0));
    let wrong = json!({ "colours": [{ "nets": ["SPI_CLOK"], "colour": "#3c78d0" }] });
    let refused = take(&mut draft, "set_net_colours", wrong).unwrap_err();
    assert_eq!(refused, "There is no net SPI_CLOK. Close: SPI_CLOCK.");
}

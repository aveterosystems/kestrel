//! Writing the silkscreen by name: which texts it takes from the design, which from whoever asks, and what it leaves.

mod common;

use std::sync::Arc;

use common::{board, draft_with_names, of, take};
use ecad_actions::{Draft, OnSide, TextKind, wordings};
use ecad_edit::Command;
use ecad_model::*;
use serde_json::{Value, json};

/// A terminal block J1 with a relay's contacts and a part U2, on a board with silkscreen on both sides.
fn relay() -> Draft {
    let mut board = board();
    let silk = |name: &str, side| Layer {
        name: name.into(),
        title: None,
        kind: LayerKind::Silk,
        side,
    };
    Arc::make_mut(&mut board.layers).extend([silk("F.SilkS", Side::Top), silk("B.SilkS", Side::Bottom)]);
    let names = ["", "/K1_COM", "/K1_NO", "/K1_NC"];
    board.nets = Arc::new(
        names
            .map(|name| Net {
                name: name.into(),
                class: 0,
            })
            .to_vec(),
    );
    let connector = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    connector.properties[0].value = "J1".into();
    connector.library = "TerminalBlock:TerminalBlock_1x03".into();
    for (n, pad) in connector.pads.iter_mut().enumerate() {
        pad.number = (n + 1).to_string().into();
        pad.function = Some(format!("Pin_{}", n + 1).into());
        pad.kind = PadKind::Through;
    }
    Draft::new(of(board)).unwrap()
}

/// What is ours on the board, in the order of where it stands.
fn texts(draft: &Draft) -> Vec<String> {
    let board = draft.board();
    let own = board
        .texts
        .iter()
        .filter(|text| text.src.is_some_and(|src| board.markings.contains_key(&src)));
    let mut own: Vec<&Text> = own.collect();
    own.sort_by_key(|text| (text.layer.0, text.at.y));
    own.iter().map(|text| text.text.to_string()).collect()
}

fn given(texts: Value) -> Value {
    json!({ "texts": texts })
}

/// The part next to J1 leaves no room for a text at its pins.
#[test]
fn a_list_of_pins_is_only_for_a_connector_that_nothing_names() {
    let crowded = |name: Option<&str>| {
        let mut board = relay().board().clone();
        let silk = LayerId(board.layers.iter().position(|layer| &*layer.name == "F.SilkS").unwrap() as u8);
        let mut parts = board.footprints.to_vec();
        for x in [-8.4, -3.6] {
            let mut wall = (*parts[1]).clone();
            wall.place.at.x = mm(x);
            for pad in &mut wall.pads {
                (pad.size, pad.kind) = ((mm(3.0), mm(3.0)), PadKind::Through);
                pad.layers = (0..board.layers.len() as u8).map(LayerId).collect();
            }
            parts.push(Arc::new(wall));
        }
        board.footprints = Arc::new(parts);
        if let Some(name) = name {
            let mut text = common::name_on(silk, name);
            text.at = Point::mm(-6.0, -5.5);
            Arc::make_mut(&mut board.texts).push(text);
        }
        let mut draft = Draft::new(of(board)).unwrap();
        let done = take(&mut draft, "place_names", json!({ "kinds": ["pins", "functions"] }));
        done.map(|_| texts(&draft))
    };
    assert_eq!(crowded(None).unwrap(), ["1 COM\n2 NO\n3 NC"]);
    let why = crowded(Some("RELAY")).unwrap_err();
    assert_eq!(why, "Nothing to improve. No room for the text of: J1 pins.");
}

#[test]
fn pins_get_their_nets_in_one_step_and_the_rest_is_asked_for() {
    let mut draft = relay();
    let done = take(&mut draft, "place_names", json!({})).unwrap();
    assert_eq!(texts(&draft), ["COM", "NO", "NC"]);
    assert_eq!(done.said, "Placed 3 texts.");
    assert_eq!(done.left, ["Nothing says what these are for. Give texts for: J1."]);
    let why = take(&mut draft, "place_names", json!({})).unwrap_err();
    assert!(why.starts_with("The silkscreen is clear already."), "{why}");
}

#[test]
fn words_that_are_given_stay_when_it_is_done_again() {
    let mut draft = relay();
    let words =
        given(json!({ "J1": "RELAY 1\n230 V 5 A", "J1.2": "OPEN", "J1 warning": "HOT", "board": "Relay board" }));
    let done = take(&mut draft, "place_names", words).unwrap();
    assert_eq!((done.said.as_str(), done.left.len()), ("Placed 6 texts.", 0));
    let first = texts(&draft);
    for words in ["RELAY 1\n230 V 5 A", "OPEN", "HOT", "Relay board", "COM", "NC"] {
        assert!(first.contains(&words.to_owned()), "{first:?}");
    }
    assert_eq!(
        take(&mut draft, "place_names", json!({})).unwrap_err(),
        "The silkscreen is clear already."
    );
    let says = wordings(draft.board(), &Schematic::default());
    let of = |name: &str| {
        says.iter()
            .find(|one| one.name == name)
            .map(|one| (one.kind, &*one.says))
    };
    assert_eq!(of("J1.2"), Some((TextKind::Pins, "OPEN")));
    assert_eq!(of("J1 warning"), Some((TextKind::Warnings, "HOT")));
    // Without words it goes away again.
    take(&mut draft, "place_names", given(json!({ "J1 warning": "" }))).unwrap();
    assert!(!texts(&draft).contains(&"HOT".to_owned()));
}

#[test]
fn only_the_kinds_that_are_asked_for_change() {
    let mut draft = relay();
    take(&mut draft, "place_names", given(json!({ "J1": "RELAY 1" }))).unwrap();
    let before = draft.board().texts.clone();
    // The pins get another height, and the function keeps its text.
    let done = take(&mut draft, "place_names", json!({ "kinds": ["pins"], "text_mm": 1.5 })).unwrap();
    assert_eq!(done.said, "Placed 3 texts.");
    let height = |says: &str| {
        draft
            .board()
            .texts
            .iter()
            .find(|text| *text.text == *says)
            .unwrap()
            .style
            .size
            .1
    };
    assert_eq!((height("COM"), height("RELAY 1")), (mm(1.5), mm(1.2)));
    assert!(
        draft
            .board()
            .texts
            .contains(before.iter().find(|text| &*text.text == "RELAY 1").unwrap())
    );
}

#[test]
fn both_sides_can_say_it_where_pins_go_through() {
    let mut draft = relay();
    take(&mut draft, "place_names", json!({ "side": "both" })).unwrap();
    assert_eq!(texts(&draft), ["COM", "NO", "NC", "COM", "NO", "NC"]);
    let is_mirrored = |text: &Text| draft.board().layers[text.layer.0 as usize].side == Side::Bottom;
    assert!(
        draft
            .board()
            .texts
            .iter()
            .all(|text| text.style.mirrored == is_mirrored(text))
    );
    // The far ones go once one side is enough.
    take(&mut draft, "place_names", json!({ "side": OnSide::Part.name() })).unwrap();
    assert_eq!(texts(&draft), ["COM", "NO", "NC"]);
}

#[test]
fn texts_that_somebody_changed_or_drew_are_kept() {
    let mut draft = relay();
    take(&mut draft, "place_names", json!({})).unwrap();
    let mut board = draft.board().clone();
    let texts_of = Arc::make_mut(&mut board.texts);
    let at = texts_of.iter().position(|text| &*text.text == "NO").unwrap();
    texts_of[at].text = "N.O.".into();
    let mine = Text {
        src: None,
        at: Point::mm(0.0, 8.0),
        ..common::name_on(LayerId(5), "Mine")
    };
    let board = Command::Add(vec![ecad_edit::New::Text(mine)]).on(&board).unwrap().board;
    let mut draft = Draft::new(of(board)).unwrap();
    let why = take(&mut draft, "place_names", json!({})).unwrap_err();
    assert!(why.starts_with("The silkscreen is clear already."), "{why}");
    let all: Vec<&str> = draft.board().texts.iter().map(|text| &*text.text).collect();
    assert!(
        all.contains(&"N.O.") && all.contains(&"Mine") && !all.contains(&"NO"),
        "{all:?}"
    );
}

#[test]
fn what_cannot_be_written_is_refused_with_what_can() {
    let refused = [
        (
            json!({ "kinds": ["names"] }),
            "kinds can't be names. It takes functions, pins, polarity, warnings, board.",
        ),
        (
            json!({ "side": "top" }),
            "side can't be top. It takes part, other, both.",
        ),
        (
            json!({ "text_mm": 0.2 }),
            "text_mm has to be a number from 0.5 to 5, and is 0.2.",
        ),
        (json!({ "parts": [] }), "parts is empty. Leave it out for all of them."),
        (
            given(json!(["J1"])),
            "texts has to be names with words, such as {\"J1\": \"24 V 5 A max\"}.",
        ),
        (given(json!({ "J1.9": "GND" })), "J1 has no pin 9."),
        (given(json!({ "J9": "OUT" })), "There is no part J9. There are J1."),
    ];
    for (given, why) in refused {
        assert_eq!(take(&mut relay(), "place_names", given).unwrap_err(), why);
    }
    let long = take(&mut relay(), "place_names", given(json!({ "J1": "x".repeat(81) }))).unwrap_err();
    assert_eq!(long, "The text of J1 has 81 letters. 80 is the most.");
}

#[test]
fn references_are_hidden_unless_they_are_asked_for() {
    let visible = |draft: &Draft| -> Vec<bool> {
        let parts = draft.board().footprints.iter();
        parts
            .map(|part| part.properties[0].text.as_ref().unwrap().visible)
            .collect()
    };
    let mut draft = draft_with_names();
    let shown = json!({ "references": "shown" });
    let done = take(&mut draft, "place_names", shown.clone()).unwrap();
    assert!(done.said.contains("2 references"), "{}", done.said);
    assert_eq!((visible(&draft), done.left.len()), (vec![true; 2], 0));
    // Some kinds alone leave them, and all of it hides them.
    let _ = take(&mut draft, "place_names", json!({ "kinds": ["pins"] }));
    assert_eq!(visible(&draft), [true; 2]);
    let first = draft.board().footprints[0].reference().to_owned();
    let done = take(&mut draft, "place_names", json!({ "parts": [first] })).unwrap();
    assert!(done.said.contains("Hid 1 reference."), "{}", done.said);
    assert_eq!(visible(&draft), [false, true]);
    take(&mut draft, "place_names", json!({})).unwrap();
    assert_eq!(visible(&draft), [false; 2]);
    let done = take(&mut draft, "place_names", shown).unwrap();
    assert!(done.said.contains("2 references"), "{}", done.said);
    assert_eq!(visible(&draft), [true; 2]);
}

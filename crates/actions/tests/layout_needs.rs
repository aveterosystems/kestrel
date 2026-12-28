//! What is said of the needs of the layout, and that placing goes by it.

mod common;

use std::sync::Arc;

use common::{of, sketch, take};
use ecad_actions::{
    Draft,
    needs::{Listed, Sort, all_of, ask, heading, needs_of, source, without_limit},
};
use ecad_edit::History;
use ecad_model::*;
use ecad_needs::{Ask, Corrections, Need, Origin};
use serde_json::{Value, json};

const YARD: u8 = 5;

/// A chip with a capacitor at its supply pin, a resistor and a capacitor in a row at its output, and a second chip.
fn board() -> Board {
    let mut board = common::board();
    let names = ["", "VDD", "GND", "SIG", "RC", "OUT"];
    board.nets = Arc::new(
        names
            .map(|name| Net {
                name: name.into(),
                class: 0,
            })
            .to_vec(),
    );
    Arc::make_mut(&mut board.layers).push(Layer {
        name: "F.CrtYd".into(),
        title: None,
        kind: LayerKind::Courtyard,
        side: Side::Top,
    });
    board.footprints = Arc::new(vec![
        part("U1", (-6., 0.), &[(1, "VDD"), (2, "GND"), (3, "IO")]),
        part("U2", (6., 0.), &[(3, "IO"), (2, "GND"), (5, "OUT")]),
        part("C1", (0., -6.), &[(1, ""), (2, "")]),
        part("R1", (0., 0.), &[(3, ""), (4, "")]),
        part("C2", (0., 6.), &[(4, ""), (2, "")]),
    ]);
    board
}

/// Its pads 2 mm apart in a column, each 1 mm wide, with a courtyard of 0.5 mm round them.
fn part(reference: &str, place: sketch::At, pins: &[(u32, &str)]) -> Arc<Footprint> {
    let pads = pins.iter().enumerate().map(|(n, &(net, function))| Pad {
        number: (n + 1).to_string().into(),
        function: Some(function.into()),
        pin_type: if ["VDD", "GND"].contains(&function) {
            "power_in"
        } else {
            "passive"
        }
        .into(),
        ..sketch::pad(net, (0., 2.0 * n as f64))
    });
    let low = 2.0 * (pins.len() - 1) as f64 + 1.0;
    let corners = [(-1., -1.), (1., -1.), (1., low), (-1., low), (-1., -1.)];
    Arc::new(Footprint {
        properties: vec![Property {
            name: "Reference".into(),
            value: reference.into(),
            text: None,
        }],
        uuid: reference.into(),
        shapes: corners
            .windows(2)
            .map(|ends| sketch::line(YARD, 0, ends[0], ends[1]))
            .collect(),
        ..sketch::part(place, pads.collect())
    })
}

fn draft() -> Draft {
    Draft::new(of(board())).unwrap()
}

fn set(draft: &mut Draft, needs: Value) -> Result<ecad_actions::Done, String> {
    take(draft, "set_layout_needs", json!({ "needs": needs }))
}

fn refused(need: Value) -> String {
    set(&mut draft(), json!([need])).unwrap_err()
}

fn listed(board: &Board) -> Vec<(String, bool)> {
    let all = all_of(board, &Schematic::default()).into_iter();
    all.map(|Listed { need, is_wrong }| (heading(board, &need.ask), is_wrong))
        .collect()
}

fn needs(board: &Board) -> Vec<Need> {
    needs_of(board, &Schematic::default())
}

fn from_the_sheet(ask: &str, of: &[&str]) -> Value {
    json!({ "ask": ask, "of": of, "why": "It says so.", "source": "U1 data sheet", "page": 12 })
}

#[test]
fn a_document_says_otherwise_than_what_was_found_and_one_undo_takes_it_back() {
    let mut draft = draft();
    let found = needs(draft.board());
    assert!(
        listed(draft.board()).contains(&("C1 close to U1.1".into(), false)),
        "{:?}",
        listed(draft.board())
    );
    let mut near = from_the_sheet("near", &["C1", "U1.GND"]);
    near["mm"] = 2.5.into();
    let done = set(&mut draft, json!([near, from_the_sheet("edge", &["U2"])])).unwrap();
    assert_eq!(done.said, "Added 2 layout needs.");
    let now = needs(draft.board());
    let near = now
        .iter()
        .find(|need| matches!(&need.ask, Ask::Near { what, .. } if &**what.part() == "C1"))
        .unwrap();
    let was = found.iter().find(|need| need.ask.key() == near.ask.key()).unwrap();
    assert_eq!(near.kind, was.kind, "it is still the capacitor of a supply");
    let Origin::Document(document) = &near.origin else {
        panic!("{near:?}")
    };
    assert_eq!((&*document.title, &*document.page), ("U1 data sheet", "12"));
    assert_eq!(
        listed(draft.board())
            .iter()
            .filter(|one| one.0.starts_with("C1 close"))
            .count(),
        1
    );

    // The proposal carries it as one of its commands, and one undo takes back the lot.
    take(
        &mut draft,
        "move_parts",
        json!({ "parts": [{ "part": "U2", "x_mm": 7, "y_mm": 0 }] }),
    )
    .unwrap();
    let mut history = History::new(draft.from().board.clone());
    let mut outcomes: Vec<ecad_edit::Outcome> = vec![];
    for command in draft.commands() {
        let board = outcomes.last().map_or(history.board(), |last| &last.board);
        outcomes.push(command.on(board).unwrap());
    }
    history.apply_as_one(&outcomes, "Accept draft");
    assert_eq!(needs(history.board()), now);
    history.undo().unwrap();
    assert_eq!((needs(history.board()), history.undo()), (found, None));
}

#[test]
fn what_the_assistant_thinks_right_is_not_said_by_the_user() {
    let mut draft = draft();
    let own = json!({ "ask": "edge", "of": ["U2"], "why": "The cable", "source": "assistant" });
    set(&mut draft, json!([own])).unwrap();
    let said = Corrections::on(draft.board()).needs;
    assert_eq!(
        (&*said[0].reason, source(&said[0].origin)),
        ("The cable.", "the assistant".to_owned())
    );
    assert!(
        matches!(said[0].origin, Origin::Document(_)),
        "the user's word stays above it"
    );
}

#[test]
fn what_is_wrong_stays_on_the_list_and_can_be_taken_back() {
    let mut draft = draft();
    let wrong = |is: &str| json!([{ "ask": "near", "of": ["C1"], "is": is }]);
    let before = listed(draft.board());
    assert_eq!(
        set(&mut draft, wrong("wrong")).unwrap().said,
        "Marked 1 layout need as wrong."
    );
    assert!(listed(draft.board()).contains(&("C1 close to U1.1".into(), true)));
    assert!(
        !needs(draft.board())
            .iter()
            .any(|need| matches!(&need.ask, Ask::Near { what, .. } if &**what.part() == "C1"))
    );
    let again = set(&mut draft, wrong("wrong")).unwrap_err();
    assert_eq!(again, "That is marked as wrong already.");
    assert_eq!(
        set(&mut draft, wrong("taken_back")).unwrap().said,
        "Took back 1 correction."
    );
    assert_eq!(listed(draft.board()), before);
    assert!(Corrections::on(draft.board()).is_empty() && draft.board().layout_needs.is_none());
    let nothing = set(&mut draft, wrong("taken_back")).unwrap_err();
    assert_eq!(nothing, "Nothing was said of that, so there is nothing to take back.");
}

#[test]
fn a_need_that_can_not_be_is_refused_with_what_can() {
    let near = |of: [&str; 2]| from_the_sheet("near", &of);
    for (need, why) in [
        (
            near(["C9", "U1.1"]),
            "near C9, U1.1: There is no part C9. There are C1, C2.",
        ),
        (near(["C1", "U1.7"]), "near C1, U1.7: U1 has no pin 7. It has 1, 2, 3."),
        (
            near(["C1", "U2"]),
            "near C1, U2: U2 is a whole part. Name the pin, such as U2.1.",
        ),
        (
            near(["C1", "U1.3"]),
            "near C1, U1.3: C1 isn't joined to U1.3, which is on SIG. It is on VDD, GND. Pins of U1 on its nets: 1, 2.",
        ),
        (
            near(["C1", "U2.3"]),
            "near C1, U2.3: C1 isn't joined to U2.3, which is on OUT. It is on VDD, GND. Pins of U2 on its nets: 2.",
        ),
        (
            near(["U1.1", "U1.2"]),
            "near U1.1, U1.2: U1.1 and U1.2 are on one part.",
        ),
        (
            from_the_sheet("loop", &["C1.1", "U1.1", "U2.2", "C1.2"]),
            "loop C1.1, U1.1, U2.2, C1.2: The loop is open between U1.1 and U2.2: they are on VDD and GND. Name both pins \
             of each part it goes through.",
        ),
        (
            from_the_sheet("loop", &["C1.1", "U1.1"]),
            "loop C1.1, U1.1: A loop takes three pins or more, in the order of the current.",
        ),
        (
            from_the_sheet("together", &["C1", "C1"]),
            "together C1, C1: A part is named twice in C1, C1.",
        ),
        (
            from_the_sheet("apart", &["C1", "C2"]),
            "apart C1, C2: apart needs mm, the least there has to be between them.",
        ),
        (
            from_the_sheet("beside", &["C1"]),
            "beside C1: ask has to be one of near, loop, order, together, edge, apart, same_side.",
        ),
        (
            json!({ "ask": "edge", "of": ["U1"], "why": "The case." }),
            "edge U1: source is missing: the title of the document, user, or assistant for what you think right yourself.",
        ),
        (
            json!({ "ask": "edge", "of": ["U1"], "source": "user" }),
            "edge U1: why is missing.",
        ),
        (
            json!({ "ask": "edge", "of": ["U1"], "why": "The case.", "source": "AN1" }),
            "edge U1: page is missing: where AN1 says so.",
        ),
        (
            json!({ "ask": "edge", "of": ["U1"], "is": "wrong" }),
            "That isn't on the list. read_layout_needs has what is.",
        ),
        (
            json!({ "ask": "edge", "of": ["U1"], "limit": 3 }),
            "edge U1: There is no limit. It takes ask, of, mm, why, source, page, is.",
        ),
    ] {
        assert_eq!(refused(need), why);
    }
    let whole = from_the_sheet("loop", &["C1.1", "U1.1", "U1.2", "C1.2"]);
    set(&mut draft(), json!([whole])).unwrap();
    // Through a part with two pins it is joined, as in a snubber.
    let mut snubber = near(["C2", "U1.3"]);
    snubber["mm"] = 5.into();
    set(&mut draft(), json!([snubber])).unwrap();
    let twice = json!([near(["C1", "U1.1"]), near(["C1.1", "U1.2"])]);
    let twice = set(&mut draft(), twice).unwrap_err();
    assert!(twice.contains("it is in the list twice"), "{twice}");
}

/// The usual correction: a capacitor was found to belong at one pin, and belongs at another.
#[test]
fn wrong_at_one_pin_and_needed_at_another_is_one_correction() {
    let wrong = json!({ "ask": "near", "of": ["C1", "U1.1"], "is": "wrong" });
    let (mut plain, only) = (draft(), json!([from_the_sheet("near", &["C1", "U1.2"])]));
    set(&mut plain, only).unwrap();
    for both in [
        json!([wrong, from_the_sheet("near", &["C1", "U1.2"])]),
        json!([from_the_sheet("near", &["C1", "U1.2"]), wrong]),
    ] {
        let mut draft = draft();
        set(&mut draft, both).unwrap();
        assert_eq!(draft.board().layout_needs, plain.board().layout_needs);
    }
}

/// C1 shares its supply and the ground with U1.
#[test]
fn near_a_whole_part_is_near_the_pin_they_share() {
    let (mut draft, mut plain) = (draft(), self::draft());
    set(&mut draft, json!([from_the_sheet("near", &["C1", "U1"])])).unwrap();
    set(&mut plain, json!([from_the_sheet("near", &["C1", "U1.1"])])).unwrap();
    assert_eq!(draft.board().layout_needs, plain.board().layout_needs);
}

#[test]
fn what_is_no_longer_on_the_list_doesnt_stop_the_rest() {
    let gone = json!({ "ask": "edge", "of": ["U1"], "is": "wrong" });
    let mut draft = draft();
    let done = set(&mut draft, json!([gone, from_the_sheet("near", &["C1", "U1.2"])])).unwrap();
    assert!(draft.board().layout_needs.is_some());
    assert_eq!(done.left, ["That isn't on the list. read_layout_needs has what is."]);
}

/// KiCad gives a pin that is joined to nothing a net of its own.
#[test]
fn a_pin_that_is_joined_to_nothing_has_nothing_close_to_it() {
    let mut board = board();
    let name = "unconnected-(U1-IO-Pad3)".into();
    Arc::make_mut(&mut board.nets).push(Net { name, class: 0 });
    let chip = Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[0]);
    chip.pads[2].net = NetId(6);
    for of_pins in [["C1", "U1.3"], ["U1.3", "C1.1"]] {
        let need = json!([from_the_sheet("near", &of_pins)]);
        let why = set(&mut Draft::new(of(board.clone())).unwrap(), need).unwrap_err();
        assert!(why.ends_with(": U1.3 isn't connected to anything."), "{why}");
    }
}

#[test]
fn a_figure_that_no_layout_can_give_is_refused() {
    let with = |ask: &str, of: [&str; 2], figure: f64| {
        let mut need = from_the_sheet(ask, &of);
        need["mm"] = figure.into();
        json!([need])
    };
    // Each pad lies 0.5 mm inside its courtyard, whose drawing may touch the next.
    let near = |figure| set(&mut draft(), with("near", ["C1", "U1.1"], figure));
    assert_eq!(
        near(0.9).unwrap_err(),
        "C1 can't come closer to U1.1 than 1 mm: that far their pads lie inside the courtyards. Ask for that or more."
    );
    assert!(near(1.0).is_ok());
    assert_eq!(
        near(0.0).unwrap_err(),
        "near C1, U1.1: mm has to be a number from 0.01 to 1000, and is 0.0."
    );
    // Under the chip there is room.
    let mut board = board();
    Arc::make_mut(&mut Arc::make_mut(&mut board.footprints)[2]).side = Side::Bottom;
    assert!(set(&mut Draft::new(of(board)).unwrap(), with("near", ["C1", "U1.1"], 0.9)).is_ok());
    // The board is 20 mm by 20 mm.
    let apart = |figure| set(&mut draft(), with("apart", ["U1", "U2"], figure));
    assert_eq!(apart(30.0).unwrap_err(), "The board is only 28.2 mm across.");
    assert!(apart(28.0).is_ok());
}

#[test]
fn a_need_that_is_there_is_said_once_and_the_users_word_stands() {
    let mut draft = draft();
    let edge = from_the_sheet("edge", &["U2"]);
    set(&mut draft, json!([edge])).unwrap();
    let again = set(&mut draft, json!([edge])).unwrap_err();
    assert_eq!(again, "Already on the list: U2 at the board edge.");
    let done = set(&mut draft, json!([edge, from_the_sheet("together", &["U1", "R1"])])).unwrap();
    assert_eq!(
        (done.said.as_str(), &done.left[..]),
        (
            "Added 1 layout need.",
            &["Already on the list: U2 at the board edge.".to_owned()][..]
        )
    );

    let user =
        json!([{ "ask": "near", "of": ["C1", "U1.1"], "mm": 4, "why": "Room for the heatsink.", "source": "user" }]);
    set(&mut draft, user).unwrap();
    let mut other = from_the_sheet("near", &["C1", "U1.1"]);
    other["mm"] = 2.into();
    let why = set(&mut draft, json!([other])).unwrap_err();
    assert_eq!(why, "The user asks for something else there. Ask them first.");
}

#[test]
fn placing_goes_by_what_was_said() {
    let gap = |draft: &mut Draft| {
        take(draft, "place_parts", json!({ "parts": ["*"] })).unwrap();
        let board = draft.board();
        let need = ask(board, Sort::Near, &["C1", "U2.2"], Some(mm(1.5))).unwrap();
        let need = Need {
            ask: need,
            ..needs(board)[0].clone()
        };
        ecad_needs::judge(board, &[need])[0].met.unwrap()
    };
    assert!(
        !gap(&mut draft()),
        "the capacitor of the first chip is found to belong there"
    );
    let mut told = draft();
    let mut need = from_the_sheet("near", &["C1", "U2.2"]);
    need["mm"] = 1.5.into();
    set(&mut told, json!([need])).unwrap();
    assert!(gap(&mut told));
}

/// No source says how far in a connector may be, so its need can't be missed, and it used to pass without a word.
#[test]
fn a_part_that_finds_no_room_at_the_edge_is_named() {
    let placed = |board: Board| {
        let mut draft = Draft::new(of(board)).unwrap();
        set(&mut draft, json!([from_the_sheet("edge", &["C2"])])).unwrap();
        take(&mut draft, "place_parts", json!({ "parts": ["C2"] })).unwrap()
    };
    let is_named = |done: &ecad_actions::Done| {
        let says = |text: &String| text.contains("No room at the board edge for C2");
        says(&done.said) && done.left.iter().any(says)
    };
    // Nothing but the edge pulls at it.
    let mut free = board();
    let alone = part("C2", (0., 6.), &[(0, ""), (0, "")]);
    Arc::make_mut(&mut free.footprints)[4] = alone;
    let mut full = free.clone();
    assert!(!is_named(&placed(free)));
    // Old tracks of another net along every edge.
    let corners = [(-8., -8.), (8., -8.), (8., 8.), (-8., 8.), (-8., -8.)];
    let mut wall = |ends: &[sketch::At]| Track {
        width: 4 * MM,
        ..sketch::track(5, 0, ends[0], ends[1])
    };
    full.tracks = Arc::new(corners.windows(2).map(&mut wall).collect());
    assert!(is_named(&placed(full)));
}

/// Its courtyard keeps 2.5 mm in front of the antenna clear. That is at the edge when the antenna is not.
#[test]
fn placing_has_the_antenna_of_a_module_at_the_edge() {
    let mut board = board();
    let fab = board.layers.len() as u8;
    Arc::make_mut(&mut board.layers).push(Layer {
        name: "F.Fab".into(),
        title: None,
        kind: LayerKind::Fab,
        side: Side::Top,
    });
    let outline = |layer, (left, top): sketch::At, (right, bottom): sketch::At| {
        let corners = [(left, top), (right, top), (right, bottom), (left, bottom), (left, top)];
        let lines: Vec<Shape> = corners
            .windows(2)
            .map(|ends| sketch::line(layer, 0, ends[0], ends[1]))
            .collect();
        lines
    };
    let parts = Arc::make_mut(&mut board.footprints);
    let module = Arc::make_mut(&mut parts[0]);
    module.library = "RF_Module:ESP32-WROOM-32".into();
    module.shapes = outline(fab, (-3., -5.), (3., 5.));
    module.shapes.extend(outline(YARD, (-3.5, -7.5), (3.5, 5.5)));
    let mut draft = Draft::new(of(board)).unwrap();
    take(&mut draft, "place_parts", json!({ "parts": ["*"] })).unwrap();
    let needs = needs(draft.board());
    let judged = ecad_needs::judge(draft.board(), &needs);
    let at = needs
        .iter()
        .position(|need| need.kind == ecad_needs::Kind::Antenna)
        .unwrap();
    assert_eq!(judged[at].met, Some(true), "{:?}", judged[at]);
}

#[test]
fn a_part_that_no_source_gives_a_limit_for_is_said_with_how_far_off_it_is() {
    let board = board();
    let near = |of: [&str; 2], limit| Need {
        ask: ask(&board, Sort::Near, &of, limit).unwrap(),
        ..needs(&board)[0].clone()
    };
    let said = |needs: &[Need]| without_limit(&board, needs, &ecad_needs::judge(&board, needs));
    let (close, far) = (near(["C1", "U1.2"], None), near(["C2", "U1.2"], None));
    let judged = near(["C1", "U1.2"], Some(mm(1.0)));
    assert_eq!(said(std::slice::from_ref(&judged)), None);
    let all = said(&[judged, close, far]).unwrap();
    assert!(
        all.starts_with("Without a limit from a source: 2 parts. The furthest is C2, ")
            && all.ends_with(" mm from U1.2."),
        "{all}"
    );
}

#[test]
fn a_move_says_what_it_did_to_the_layout() {
    let mut draft = draft();
    let mut near = from_the_sheet("near", &["C1", "U1.1"]);
    near["mm"] = 3.into();
    set(&mut draft, json!([near])).unwrap();
    let mut to = |x: f64, y: f64| {
        let spot = json!({ "parts": [{ "part": "C1", "x_mm": x, "y_mm": y }] });
        take(&mut draft, "move_parts", spot).unwrap()
    };
    let far = to(6., -7.);
    assert!(
        far.left
            .iter()
            .any(|line| line.starts_with("C1 is ") && line.contains("U1.1")),
        "{far:?}"
    );
    let over = to(-6., 0.);
    assert!(over.left.contains(&"U1 overlaps C1".to_owned()), "{over:?}");
    let good = to(-3., 0.);
    assert!(!good.left.iter().any(|line| line.contains("C1")), "{good:?}");
    assert!(good.said.contains("Estimated tracks"), "{good:?}");
    let off = to(40., 0.);
    assert!(off.left[0].starts_with("C1 is off the board"), "{off:?}");
    assert!(
        off.said.ends_with("Still beside the board, and not counted: 1 part."),
        "{off:?}"
    );
}

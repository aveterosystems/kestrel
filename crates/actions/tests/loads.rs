//! What is said of supplies, loads and heat, by whom, and what of that counts.

mod common;

use std::sync::Arc;

use common::{of, sketch, take};
use ecad_actions::{
    Draft, Watch,
    loads::{assumed, loads_of},
};
use ecad_model::*;
use ecad_sim::{Basis, Demand, Setup};
use serde_json::{Value, json};

/// A connector that feeds a regulator, which feeds a chip. A relay switches what comes in at one pin of a second
/// connector to another.
fn board() -> Board {
    let mut board = common::board();
    let names = ["", "+5V", "+3V3", "GND", "COM", "NO"];
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    board.nets = Arc::new(names.map(net).to_vec());
    board.footprints = Arc::new(vec![
        part("J1", -8., &[(1, "passive"), (3, "passive")]),
        part("U1", -4., &[(1, "power_in"), (3, "power_in"), (2, "power_out")]),
        part("U2", 0., &[(2, "power_in"), (3, "power_in")]),
        part("K1", 4., &[(1, "passive"), (4, "passive"), (5, "passive")]),
        part("J2", 8., &[(4, "passive"), (5, "passive")]),
    ]);
    board
}

fn part(reference: &str, x: f64, pins: &[(u32, &str)]) -> Arc<Footprint> {
    let pads = pins.iter().enumerate().map(|(n, &(net, kind))| Pad {
        number: (n + 1).to_string().into(),
        pin_type: kind.into(),
        ..sketch::pad(net, (0., 2.0 * n as f64))
    });
    Arc::new(Footprint {
        properties: vec![Property {
            name: "Reference".into(),
            value: reference.into(),
            text: None,
        }],
        uuid: reference.into(),
        ..sketch::part((x, 0.), pads.collect())
    })
}

fn draft() -> Draft {
    Draft::new(of(board())).unwrap()
}

fn set(draft: &mut Draft, loads: Value) -> Result<String, String> {
    take(draft, "set_loads", json!({ "loads": loads })).map(|done| format!("{}\n{}", done.said, done.left.join("\n")))
}

fn sheet(part: &str, net: &str, amps: f64) -> Value {
    json!({ "part": part, "net": net, "amps": amps, "source": "TLV1117 datasheet", "page": 4 })
}

#[test]
fn each_figure_keeps_where_it_is_from() {
    let mut draft = draft();
    let said = set(
        &mut draft,
        json!([
            sheet("U2", "+3V3", 0.3),
            { "part": "J1", "net": "+5V", "volts": 5, "source": "user" },
            { "part": "U1", "net": "+5V", "amps": 0.3, "source": "assistant", "why": "a linear regulator passes it on" },
            { "part": "U1", "watts": 0.51, "source": "assistant", "why": "0.3 A at 1.7 V" },
            { "part": "U2", "watts": 0.99, "source": "assistant", "why": "all it takes" },
        ]),
    );
    assert_eq!(said.unwrap(), "Set 1 supply, 2 loads, 2 heat sources. 3 assumed.\n");
    let loads = loads_of(draft.board());
    let basis = |net: &str| &loads.sources.iter().find(|s| s.from.net == net).unwrap().basis;
    assert!(basis("+5V").is_user());
    // Its name says 3.3 V, and its pin that U1 gives it.
    assert_eq!(*basis("+3V3"), Basis::Design);
    let fed = loads.sources.iter().find(|s| s.from.net == "+3V3").unwrap();
    assert_eq!((fed.volts, &*fed.from.part), (3.3, "U1"));
    assert_eq!(fed.to.as_ref().unwrap().net, "GND", "the way back counts");
    assert_eq!(loads.loads[0].draws, Demand::Amps(0.3));
    assert_eq!(loads.loads[0].basis.in_words(), "TLV1117 datasheet, page 4");
    assert_eq!(assumed(&loads), ["U1 on +5V", "heat of U1", "heat of U2"]);
}

#[test]
fn a_relay_passes_its_current_from_one_pin_of_a_connector_to_another() {
    let mut draft = draft();
    let said = set(
        &mut draft,
        json!([
            { "part": "J2", "net": "COM", "volts": 24, "source": "user" },
            { "part": "K1", "net": "COM", "amps": 5, "source": "user" },
            { "part": "K1", "net": "NO", "volts": 24, "source": "user" },
            { "part": "J2", "net": "NO", "amps": 5, "source": "user" },
        ]),
    );
    let said = said.unwrap();
    assert!(said.starts_with("Set 2 supplies, 2 loads.\n"), "{said}");
    assert!(!said.contains("K1"), "it gives on all that it takes: {said}");
    assert_eq!(loads_of(draft.board()).loads.len(), 2);
}

#[test]
fn what_is_missing_is_said() {
    let mut draft = draft();
    let said = set(&mut draft, json!([sheet("U2", "+3V3", 0.5)])).unwrap();
    for line in [
        "Nothing takes current yet from +5V.",
        "U1 feeds +3V3 and takes nothing, so the current into it is missing.",
        "U2 takes 1.65 W that it doesn't pass on, and has no heat set.",
    ] {
        assert!(said.contains(line), "{said}");
    }
    let said = set(&mut draft, json!([sheet("U1", "+5V", 0.5)])).unwrap();
    assert!(said.contains("U1 takes 0.85 W that it doesn't pass on"), "{said}");
    assert!(
        !said.contains("Nothing takes") && !said.contains("is missing"),
        "{said}"
    );
    let said = set(&mut draft, json!([sheet("U1", "+5V", 0.2)])).unwrap();
    assert!(said.contains("U1 gives 1.65 W and takes only 1 W."), "{said}");
}

#[test]
fn what_the_user_has_set_is_only_changed_by_their_word() {
    let mut draft = draft();
    let by = |amps: f64, source: &str| json!([{ "part": "U2", "net": "+3V3", "amps": amps, "source": source, "why": "a guess" }]);
    set(&mut draft, by(0.2, "user")).unwrap();
    let why = set(&mut draft, by(0.4, "assistant")).unwrap_err();
    assert!(why.contains("the user has set U2 on +3V3, 0.2 A"), "{why}");
    let feeds_back = json!([{ "part": "U2", "net": "+3V3", "volts": 3.3, "source": "assistant", "why": "a guess" }]);
    assert!(set(&mut draft, feeds_back).is_err(), "that would take the load away");
    let removes = json!([{ "part": "U2", "net": "+3V3", "remove": true }]);
    assert!(set(&mut draft, removes).is_err());
    assert_eq!(loads_of(draft.board()).loads[0].draws, Demand::Amps(0.2));
    set(&mut draft, by(0.3, "user")).unwrap();
    // What was only assumed gives way, and that is said.
    let heat = |watts: f64| json!([{ "part": "U2", "watts": watts, "source": "assistant", "why": "a guess" }]);
    set(&mut draft, heat(1.)).unwrap();
    let said = set(&mut draft, heat(2.)).unwrap();
    assert!(
        said.contains("Before, heat of U2 was 1 W. Source: Assumed: a guess."),
        "{said}"
    );
}

#[test]
fn what_cannot_be_is_refused_and_changes_nothing() {
    let mut draft = draft();
    for (load, why) in [
        (
            json!({ "part": "U9", "net": "+3V3", "amps": 1, "source": "user" }),
            "no part U9",
        ),
        (
            json!({ "part": "U2", "net": "+9V", "amps": 1, "source": "user" }),
            "no net +9V",
        ),
        (
            json!({ "part": "U2", "net": "+5V", "amps": 1, "source": "user" }),
            "no pin there",
        ),
        (
            json!({ "part": "U2", "net": "+3V3", "amps": -1, "source": "user" }),
            "above 0",
        ),
        (
            json!({ "part": "U2", "net": "+3V3", "amps": 20000, "source": "user" }),
            "above 0",
        ),
        (json!({ "part": "U2", "net": "+3V3", "amps": 1 }), "source is missing"),
        (
            json!({ "part": "U2", "net": "+3V3", "amps": 1, "source": "assistant" }),
            "why is missing",
        ),
        (
            json!({ "part": "U2", "net": "+3V3", "amps": 1, "source": "Datasheet" }),
            "page is missing",
        ),
        (json!({ "part": "U2", "net": "+3V3", "source": "user" }), "give volts"),
        (json!({ "part": "U2", "amps": 1, "source": "user" }), "need a net"),
        (
            json!({ "part": "U2", "net": "+3V3", "amps": 1, "volts": 3, "source": "user" }),
            "one of",
        ),
        (json!({ "part": "U2", "watt": 1, "source": "user" }), "There is no watt"),
        (
            json!({ "part": "K1", "net": "NO", "amps": 1, "source": "user" }),
            "what feeds NO",
        ),
        (json!({ "part": "U2", "remove": true }), "nothing to remove"),
    ] {
        let told = set(&mut draft, json!([load])).unwrap_err();
        assert!(told.contains(why), "{told}");
    }
    assert!(set(&mut draft, json!([])).is_err());
    assert_eq!(draft.board().loads, None);
}

#[test]
fn loads_go_with_the_draft_and_its_undo() {
    let mut draft = draft();
    set(&mut draft, json!([sheet("U2", "+3V3", 0.5)])).unwrap();
    let again = draft.again(of(board()), Watch::default()).unwrap();
    assert_eq!(again.board().loads, draft.board().loads);
    assert_eq!(draft.commands().len(), 1);
    assert!(
        set(&mut draft, json!([sheet("U2", "+3V3", 0.5)])).is_err(),
        "nothing new"
    );
    set(&mut draft, json!([{ "part": "U2", "net": "+3V3", "remove": true }])).unwrap();
    assert!(loads_of(draft.board()).loads.is_empty());
    draft.undo();
    draft.undo();
    assert_eq!(draft.board().loads, None);
}

#[test]
fn a_question_tries_loads_without_a_source() {
    let (board, mut setup) = (board(), Setup::default());
    let given = json!([{ "part": "U2", "net": "+3V3", "amps": 0.5 }]);
    ecad_actions::loads::tried(&given, &board, &Schematic::default(), &mut setup).unwrap();
    assert_eq!((setup.sources.len(), setup.loads.len()), (1, 1));
}

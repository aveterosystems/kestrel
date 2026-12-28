//! Giving nets and classes their colours.

mod common;

use common::{draft, take};
use ecad_edit::History;
use serde_json::{Value, json};

fn refused(colours: Value) -> String {
    take(&mut draft(), "set_net_colours", json!({ "colours": colours })).unwrap_err()
}

#[test]
fn a_net_has_its_own_colour_before_that_of_its_class() {
    let mut draft = draft();
    let class = json!({ "class": "Power", "nets": ["1", "2"], "track_mm": 0.6 });
    take(&mut draft, "set_net_class", class).unwrap();
    let colours = json!([{ "class": "Power", "colour": "#d04a3c" }, { "nets": ["2"], "colour": "#8A8A8A" }]);
    let done = take(&mut draft, "set_net_colours", json!({ "colours": colours })).unwrap();
    assert_eq!(done.said, "Colours: class Power #d04a3c; 2 #8a8a8a.");
    let settings = &draft.board().net_settings;
    assert_eq!(settings.board_colour("1", "Power"), Some(0xd04a3c));
    assert_eq!(settings.sheet_colour("1", "Power"), Some(0xd04a3c));
    assert_eq!(settings.board_colour("2", "Power"), Some(0x8a8a8a));
    assert_eq!(settings.board_colour("3", "Default"), None);
    // The class is made as it was.
    let width = settings.class("Power").unwrap().values.track_width;
    assert_eq!(width, Some(ecad_model::mm(0.6)));

    // The same steps fit the board they began from.
    let mut history = History::new(draft.from().board.clone());
    for command in draft.commands() {
        history.apply(&command).unwrap();
    }
    assert_eq!(history.board().net_settings, draft.board().net_settings);
}

#[test]
fn a_colour_is_taken_away_and_the_last_one_counts() {
    let mut draft = draft();
    take(&mut draft, "set_net_class", json!({ "class": "Bus", "nets": ["3"] })).unwrap();
    let twice = json!([
        { "class": "Bus", "colour": "#112233" },
        { "class": "Bus", "colour": "#445566" },
        { "nets": ["1"], "colour": "#778899" },
    ]);
    take(&mut draft, "set_net_colours", json!({ "colours": twice })).unwrap();
    assert_eq!(draft.board().net_settings.board_colour("3", "Bus"), Some(0x445566));
    let none = json!([{ "class": "Bus", "colour": "none" }, { "nets": ["1"], "colour": "none" }]);
    take(&mut draft, "set_net_colours", json!({ "colours": none })).unwrap();
    assert!(!draft.board().net_settings.has_colours());
}

#[test]
fn what_cannot_be_coloured_is_refused_with_what_can() {
    let one_of = "Each colour takes nets or a class, one of the two.";
    assert_eq!(refused(json!([{ "colour": "#112233" }])), one_of);
    assert_eq!(
        refused(json!([{ "nets": ["1"], "class": "Bus", "colour": "#112233" }])),
        one_of
    );
    assert_eq!(
        refused(json!([{ "class": "Bus", "colour": "#112233" }])),
        "There is no net class Bus. Make it with set_net_class."
    );
    assert_eq!(
        refused(json!([{ "class": "Default", "colour": "#112233" }])),
        "The default class has no colour. Give its nets one."
    );
    for colour in [
        json!("red"),
        json!("#12345"),
        json!("#12345g"),
        json!("#+12345"),
        json!(7),
        json!(null),
    ] {
        let why = refused(json!([{ "nets": ["1"], "colour": colour }]));
        assert_eq!(
            why,
            format!("colour has to be such as #d04a3c, or none, and is {colour}.")
        );
    }
    assert!(refused(json!([])).starts_with("colours has to be a list"));
    assert!(refused(json!([{ "nets": ["VBUS"], "colour": "#112233" }])).starts_with("There is no net VBUS."));
}

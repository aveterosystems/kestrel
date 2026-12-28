//! Laying out sets of parts like one that is done, with three amplifiers that are joined alike.

mod common;

use std::path::Path;

use common::{of, take};
use ecad_actions::Draft;
use ecad_model::*;
use serde_json::json;

/// Three amplifiers, each with U, R from its output to its input, and C from its output to ground.
fn draft() -> Draft {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../edit/tests/files/amplifiers.kicad_pcb");
    Draft::new(of(ecad_kicad::load_board(&file).unwrap().board)).unwrap()
}

fn place(draft: &Draft, name: &str) -> Placement {
    let parts = &draft.board().footprints;
    parts.iter().find(|part| part.reference() == name).unwrap().place
}

/// Where a part is and how it is turned, seen from another one.
fn seen_from(draft: &Draft, from: &str, name: &str) -> (Point, f64) {
    let (from, to) = (place(draft, from), place(draft, name));
    let turned = Placement {
        at: Point::ZERO,
        angle: -from.angle,
    };
    (turned.apply(to.at - from.at), (to.angle - from.angle).rem_euclid(360.))
}

#[test]
fn all_sets_are_laid_out_about_their_main_part() {
    let mut draft = draft();
    // They are alike to begin with.
    let first = json!({ "parts": [{ "part": "R1", "x_mm": 101, "y_mm": 97, "angle": 90 }] });
    take(&mut draft, "move_parts", first).unwrap();
    let (was, before) = (place(&draft, "U2"), place(&draft, "R2"));
    let done = take(&mut draft, "repeat_layout", json!({ "parts": ["C1", "R1", "U1"] })).unwrap();
    assert!(done.said.starts_with("Laid out 2 sets alike: U2, "), "{}", done.said);
    assert_eq!(place(&draft, "U2"), was);
    for n in [2, 3] {
        for part in ["R", "C"] {
            let copy = seen_from(&draft, &format!("U{n}"), &format!("{part}{n}"));
            assert_eq!(copy, seen_from(&draft, "U1", &format!("{part}1")), "{part}{n}");
        }
    }
    draft.undo().unwrap();
    assert_eq!(place(&draft, "R2"), before, "one step");
}

#[test]
fn a_set_goes_where_one_of_its_parts_is_to_be() {
    let mut draft = draft();
    let third = place(&draft, "R3");
    let to = json!([{ "part": "C2", "x_mm": 150, "y_mm": 90, "angle": 90 }]);
    let done = take(
        &mut draft,
        "repeat_layout",
        json!({ "parts": ["U1", "R1", "C1"], "to": to }),
    )
    .unwrap();
    assert!(done.said.starts_with("Laid out 1 set alike: C2, "), "{}", done.said);
    assert_eq!(
        place(&draft, "C2"),
        Placement {
            at: Point::mm(150., 90.),
            angle: 90.
        }
    );
    assert_eq!(seen_from(&draft, "C2", "U2"), seen_from(&draft, "C1", "U1"));
    assert_eq!(seen_from(&draft, "C2", "R2"), seen_from(&draft, "C1", "R1"));
    assert_eq!(place(&draft, "R3"), third, "it wasn't asked for");
}

#[test]
fn what_cannot_be_is_said() {
    let mut draft = draft();
    let mut error = |given| take(&mut draft, "repeat_layout", given).unwrap_err();
    let parts = ["U1", "R1", "C1"];
    let own = error(json!({ "parts": parts, "to": [{ "part": "R1", "x_mm": 1, "y_mm": 1 }] }));
    assert!(own.starts_with("R1 is in no set like this. These are: U2, "), "{own}");
    let twice = error(json!({ "parts": parts, "to": [{ "part": "R2" }, { "part": "C2" }] }));
    assert!(twice.starts_with("Give one part of each set in to."), "{twice}");
    let none = error(json!({ "parts": ["U1", "R1", "C1", "R2"] }));
    assert!(none.starts_with("There is no other set like this."), "{none}");
    assert!(error(json!({ "parts": [] })).starts_with("Name the parts"));
}

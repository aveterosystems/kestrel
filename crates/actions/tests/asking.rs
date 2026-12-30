//! What the assistant gives an action, and what it is told when that can't be used.

mod common;

use common::{draft, take};
use ecad_actions::{ALL, find};
use serde_json::{Value, json};

fn refused(name: &str, given: Value) -> String {
    take(&mut draft(), name, given).unwrap_err()
}

#[test]
fn every_action_is_found_by_its_name_and_takes_what_it_needs() {
    for kind in &ALL {
        assert_eq!(find(kind.name).unwrap().name, kind.name);
        let takes = (kind.takes)();
        assert!(kind.needs.iter().all(|need| takes[*need].is_object()), "{}", kind.name);
    }
}

#[test]
fn what_an_action_doesn_t_know_is_refused_by_name() {
    assert_eq!(
        refused("route_nets", json!({ "net": "1" })),
        "route_nets has no net. It takes layers, minutes, nets, pairs, path_areas, supply_areas, supply_mm."
    );
    assert_eq!(
        refused("add_teardrops", json!({ "nets": ["1"] })),
        "add_teardrops has no nets. It takes nothing."
    );
    assert_eq!(refused("unroute", json!({})), "unroute needs nets.");
}

#[test]
fn a_name_that_isn_t_there_is_answered_with_those_that_are() {
    assert_eq!(
        refused("route_nets", json!({ "nets": ["9"] })),
        "There is no net 9. Use find to look for it."
    );
    assert_eq!(
        refused("route_nets", json!({ "layers": ["B.Cu"] })),
        "There is no copper layer B.Cu. There are L0, L1, L2, L3."
    );
    assert_eq!(
        refused("fan_out", json!({ "part": "U9" })),
        "There is no part U9. There are U1, U2."
    );
}

#[test]
fn figures_out_of_bounds_are_refused() {
    let given = json!({ "net": "1", "layers": ["L3"], "clearance_mm": 50 });
    assert_eq!(
        refused("add_area", given),
        "clearance_mm has to be a number from 0.05 to 5, and is 50."
    );
    let given = json!({ "parts": [{ "part": "U1", "x_mm": 3 }] });
    assert_eq!(refused("move_parts", given), "U1 needs both x_mm and y_mm, or neither.");
    let given = json!({ "parts": [{ "part": "U1", "rotate": 90 }] });
    assert_eq!(
        refused("move_parts", given),
        "A part to move has no rotate. It takes part, x_mm, y_mm, angle, side, edge."
    );
    let given = json!({ "parts": [{ "part": "U1", "edge": "left", "x_mm": 3 }] });
    assert_eq!(
        refused("move_parts", given),
        "U1 at the left edge gets its x_mm from that. Leave it out."
    );
    let given = json!({ "parts": [{ "part": "U1", "edge": "front" }] });
    assert_eq!(
        refused("move_parts", given),
        "edge of U1 has to be one of right, top, left, bottom, and is \"front\"."
    );
}

//! What an answer says of the ground without being asked.

mod common;

use std::sync::Arc;

use common::{of, take};
use ecad_actions::Draft;
use serde_json::json;

/// The small board whose net 2 is a ground.
fn with_ground() -> Draft {
    let mut board = common::board();
    Arc::make_mut(&mut board.nets)[2].name = "GND".into();
    Draft::new(of(board)).unwrap()
}

#[test]
fn routing_says_how_whole_the_ground_is_by_itself() {
    let mut draft = with_ground();
    take(&mut draft, "add_area", json!({ "net": "GND", "layers": "L3" })).unwrap();
    let nets = json!({ "nets": ["1", "3"], "layers": ["L0", "L3"] });
    let done = take(&mut draft, "route_nets", nets).unwrap();
    let ground: Vec<&String> = done
        .left
        .iter()
        .filter(|line| line.starts_with("Ground layer L3: "))
        .collect();
    assert_eq!(ground.len(), 1, "{:?}", done.left);
    assert!(
        done.left.last().unwrap().contains("Ways through the ground: "),
        "{:?}",
        done.left
    );

    // Without an area it says that there is none, and without a ground net nothing.
    let done = take(&mut with_ground(), "route_nets", json!({})).unwrap();
    assert!(
        done.left.iter().any(|line| line.starts_with("No ground layer")),
        "{:?}",
        done.left
    );
    let done = take(&mut common::draft(), "route_nets", json!({})).unwrap();
    assert!(
        !done
            .left
            .iter()
            .any(|line| line.contains("Ground") || line.contains("ground")),
        "{:?}",
        done.left
    );
}

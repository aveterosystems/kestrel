//! The limits that `set_layers` gives a board in a draft.

mod common;

use std::sync::Arc;

use common::{board, of, take};
use ecad_actions::Draft;
use ecad_edit::MakerLimits;
use ecad_model::*;
use serde_json::json;

/// Four copper layers of 35 µm, with these limits.
fn draft(limits: Limits) -> Draft {
    let sheet = |layer| StackLayer {
        name: "".into(),
        kind: StackKind::Copper(LayerId(layer)),
        thickness: 35_000,
        material: None,
        colour: None,
        permittivity: None,
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: Default::default(),
    };
    let board = Board {
        stackup: Arc::new((0..4).map(sheet).collect()),
        limits: Arc::new(limits),
        ..board()
    };
    Draft::new(of(board)).unwrap()
}

#[test]
fn a_maker_is_taken_by_name_and_only_made_stricter() {
    let mut draft = draft(Limits {
        hole: Some(400_000),
        ..Limits::default()
    });
    let given = json!({ "copper_layers": 4, "maker": "JLCPCB", "limits_mm": { "hole": 0.25, "copper_to_edge": 0.3 } });
    let done = take(&mut draft, "set_layers", given).unwrap();
    assert_eq!(
        done.said,
        "Limits of JLCPCB, usual service: clearance 0.09 mm, track width 0.09 mm, via size 0.45 mm, annular ring \
         0.075 mm, hole 0.25 mm, hole to hole 0.2 mm, hole to copper 0.2 mm, copper to edge 0.3 mm. Less than before: \
         hole was 0.4 mm."
    );
    assert!(done.left.iter().any(|line| line.contains("https://jlcpcb.com/")));
    let (maker, others) = MakerLimits::on(draft.board()).unwrap();
    assert_eq!((maker.name, others), ("JLCPCB", vec![Limit::Hole, Limit::CopperToEdge]));

    let mut refused = |given| take(&mut draft, "set_layers", given).unwrap_err();
    assert_eq!(
        refused(json!({ "copper_layers": 4, "limits_mm": { "hole": 0.2 } })),
        "The board's limit is 0.25 mm for hole. Only the user can go below it, in Board setup under Board limits."
    );
    assert!(
        refused(json!({ "copper_layers": 4, "maker": "JLCPCB", "limits_mm": { "hole": 0.15 } })).contains("JLCPCB")
    );
    assert!(refused(json!({ "copper_layers": 4, "maker": "AISLER HASL" })).contains("There are: JLCPCB, OSH Park"));
    assert!(refused(json!({ "copper_layers": 4, "maker": "Someone" })).starts_with("maker can be: JLCPCB"));
    assert!(refused(json!({ "copper_layers": 4, "limits_mm": { "via": 1 } })).contains("via_size"));
    draft.undo().unwrap();
    assert_eq!(draft.board().limits.hole, Some(400_000));
}

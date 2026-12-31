//! What routing makes of the loads that are set: wide enough tracks, and what the simulation says of them.

mod common;

use std::sync::Arc;

use common::{of, sketch, take};
use ecad_actions::Draft;
use ecad_model::*;
use ecad_route::current;
use serde_json::json;

/// J1 feeds U2 with 3.3 V, 16 mm away, with 3 A.
fn draft(own_width: Option<Nm>) -> Draft {
    let mut board = common::board();
    Arc::make_mut(&mut board.nets)[1].name = "+3V3".into();
    let part = |reference: &str, x: f64| {
        let name = Property {
            name: "Reference".into(),
            value: reference.into(),
            text: None,
        };
        Arc::new(Footprint {
            properties: vec![name],
            ..sketch::part((x, 0.), vec![sketch::pad(1, (0., 0.))])
        })
    };
    board.footprints = Arc::new(vec![part("J1", -8.), part("U2", 8.)]);
    let sheet = |kind, thickness| StackLayer {
        kind,
        thickness,
        name: "".into(),
        material: None,
        colour: None,
        permittivity: Some(4.4),
        loss_tangent: None,
        roughness: Default::default(),
        spec_frequency: None,
        dielectric_model: DielectricModel::Constant,
    };
    board.stackup = (0..7)
        .map(|n| match n % 2 {
            0 => sheet(StackKind::Copper(LayerId(n / 2)), 35_000),
            _ => sheet(StackKind::Prepreg, mm(0.4)),
        })
        .collect::<Vec<_>>()
        .into();
    if let Some(width) = own_width {
        let own = NetClass {
            track_width: Some(width),
            name: "Thin".into(),
            ..board.classes[0].clone()
        };
        Arc::make_mut(&mut board.classes).push(own);
        Arc::make_mut(&mut board.nets)[1].class = 1;
    }
    let mut draft = Draft::new(of(board)).unwrap();
    let loads = json!([
        { "part": "J1", "net": "+3V3", "volts": 3.3, "source": "user" },
        { "part": "U2", "net": "+3V3", "amps": 3., "source": "user" },
    ]);
    take(&mut draft, "set_loads", json!({ "loads": loads })).unwrap();
    draft
}

fn tracks_only() -> serde_json::Value {
    json!({ "supply_areas": false, "path_areas": false })
}

#[test]
fn a_supply_is_as_wide_as_its_loads_need_and_the_loss_is_said() {
    let mut draft = draft(None);
    let done = take(&mut draft, "route_nets", tracks_only()).unwrap();
    let needed = current::width_for(3., 35_000, true);
    assert!(needed > mm(1.0));
    let widest = draft.board().tracks.iter().map(|track| track.width).max();
    assert!(widest >= Some(needed), "{widest:?} of {needed}: {}", done.said);
    assert!(done.said.contains("Simulated: at most 0."), "{}", done.said);
    assert!(!done.said.contains("Over the limit"), "{}", done.said);
}

/// 16 mm of 0.2 mm in 35 µm copper are 39 mΩ, and 3 A lose 118 mV there: 3.6 %.
#[test]
fn a_supply_that_loses_too_much_is_named_with_its_place() {
    let mut draft = draft(Some(mm(0.2)));
    let done = take(&mut draft, "route_nets", tracks_only()).unwrap();
    assert!(
        done.said.contains("Over the limit of 3 %: +3V3 at U2."),
        "{}",
        done.said
    );
    let share = done
        .places
        .iter()
        .find_map(|place| place.text.split_once(" % lost: +3V3 at U2"));
    let share: f64 = share.unwrap().0.parse().unwrap();
    assert!((3.3..3.9).contains(&share), "{share}");
}

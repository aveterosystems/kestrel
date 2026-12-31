use ecad_model::{Footprint, Net, NetId, Pad, Property};
use ecad_route::OpenConnection;

use super::*;

fn many(wanted: usize, open: usize, of: &str) -> String {
    said(&with(wanted, open), of, &crate::words::mm)
}

fn with(wanted: usize, open: usize) -> Many {
    let one = OpenConnection {
        net: NetId(1),
        from: Vec::new(),
        to: Vec::new(),
        shut_in: None,
    };
    Many {
        wanted,
        open: vec![one; open],
        ..Many::default()
    }
}

#[test]
fn what_came_of_it_is_said_with_what_is_left() {
    assert_eq!(many(0, 0, ""), "Nothing to route.");
    assert_eq!(many(1, 0, " of GND"), "Routed 1 connection of GND: 0 mm, 0 vias.");
    assert_eq!(many(5, 2, ""), "Routed 3 of 5 connections: 0 mm, 0 vias. 2 still open.");
    assert_eq!(many(2, 2, ""), "No room to route 2 connections.");
}

#[test]
fn what_is_open_when_the_time_is_up_is_said_so() {
    let mut late = with(5, 2);
    late.is_out_of_time = true;
    let said = |many: &Many| said(many, "", &crate::words::mm);
    assert_eq!(
        said(&late),
        "Routed 3 of 5 connections: 0 mm, 0 vias. 2 still open when the time was up. Allow more, or route again to go on."
    );
    late.wanted = 2;
    assert_eq!(
        said(&late),
        "The time was up before any of 2 connections was routed. Allow more."
    );
}

#[test]
fn a_board_is_too_full_by_the_share_that_is_open() {
    let is_full = |wanted, open| is_too_full(&with(wanted, open));
    assert_eq!([is_full(136, 28), is_full(100, 5)], [true, true]);
    assert_eq!([is_full(10, 4), is_full(500, 5), is_full(136, 0)], [false; 3]);
}

#[test]
fn too_few_vias_are_said_with_how_many_are_needed() {
    let few = FewVias {
        net: NetId(2),
        pad: Thing::Pad(0, 1),
        at: Default::default(),
        has: 1,
        needs: 2,
    };
    assert_eq!(
        few_vias(&few, &board()),
        "Too few vias for the current: GND 1 of 2 at U1.2, no room for more"
    );
}

/// A part U1 with two pins, and a net of each.
fn board() -> Board {
    let reference = Property {
        name: "Reference".into(),
        value: "U1".into(),
        text: None,
    };
    let pad = |number: &str| Pad {
        number: number.into(),
        ..Pad::default()
    };
    let part = Footprint {
        properties: vec![reference],
        pads: vec![pad("1"), pad("2")],
        ..Footprint::default()
    };
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    Board {
        footprints: vec![part.into()].into(),
        nets: vec![net(""), net("VM"), net("GND")].into(),
        ..Board::default()
    }
}

#[test]
fn where_it_is_narrow_is_said_with_how_long_it_may_be() {
    let said = |net, width, usual, length| {
        let neck = Neck {
            net: NetId(net),
            pad: Thing::Pad(0, net - 1),
            at: Default::default(),
            layer: Default::default(),
            width,
            usual,
            length,
            longest: 2_400_000,
        };
        narrow(&neck, &board(), &crate::words::mm)
    };
    assert_eq!(
        said(1, 200_000, 1_000_000, Some(1_934_567)),
        "VM 0.2 mm for 1.93 mm at U1.1 (usually 1 mm, at most 2.4 mm long)"
    );
    assert_eq!(
        said(2, 600_000, 800_000, None),
        "GND via of 0.6 mm at U1.2 (usually 0.8 mm)"
    );
}

#[test]
fn a_pad_that_is_shut_in_is_said_with_what_is_round_it() {
    let ends = |pad| vec![ItemId::Pad { footprint: 0, pad }];
    let open = OpenConnection {
        net: NetId(1),
        from: ends(1),
        to: ends(0),
        shut_in: Some(ShutIn {
            pad: Thing::Pad(0, 0),
            by: vec![Thing::Pad(0, 1), Thing::Track(3), Thing::Track(4)],
            width: 200_000,
            clearance: 400_000,
            via: 600_000,
        }),
    };
    let many = Many {
        open: vec![open],
        ..Many::default()
    };
    assert_eq!(
        left(&many, &board(), &crate::words::mm),
        [
            "VM: U1.2 to U1.1 (U1.1 is shut in by U1.2, a track: no room for a 0.2 mm track with 0.4 mm clearance, \
          or a 0.6 mm via)"
        ]
    );
}

#[test]
fn a_window_gets_a_place_for_each_with_the_open_ones_first_and_the_harmless_ones_last() {
    let neck = |at, length| Neck {
        net: NetId(1),
        pad: Thing::Pad(0, 0),
        at: Point::mm(at, 0.),
        layer: ecad_model::LayerId(2),
        width: 200_000,
        usual: 1_000_000,
        length: Some(length),
        longest: 2_000_000,
    };
    let many = Many {
        wanted: 1,
        open: vec![OpenConnection {
            net: NetId(1),
            from: Vec::new(),
            to: vec![ItemId::Pad { footprint: 0, pad: 1 }],
            shut_in: None,
        }],
        necks: vec![neck(1., 3_000_000), neck(2., 1_000_000)],
        ..Many::default()
    };
    let mut board = board();
    let part = std::sync::Arc::make_mut(&mut std::sync::Arc::make_mut(&mut board.footprints)[0]);
    part.place.at = Point::mm(7., 0.);
    let world = crate::world_of(&board, &Default::default());
    let told = of(
        &many,
        Vec::new(),
        &Run {
            world: &world,
            schematic: &Default::default(),
            watch: Default::default(),
            length: &crate::words::mm,
        },
    );
    let places: Vec<_> = told
        .places
        .iter()
        .map(|place| (place.text.as_str(), place.at.x, place.layer))
        .collect();
    let layer = Some(ecad_model::LayerId(2));
    assert_eq!(
        places,
        [
            ("Not routed: VM a track to U1.2", 7_000_000, None),
            (
                "Too long for the heat: VM 0.2 mm for 3 mm at U1.1 (usually 1 mm, at most 2 mm long)",
                1_000_000,
                layer
            ),
            (
                "Neck: VM 0.2 mm for 1 mm at U1.1 (usually 1 mm, at most 2 mm long)",
                2_000_000,
                layer
            ),
        ]
    );
    // The assistant gets the first two as lines, and the last in the sentence.
    assert_eq!(told.left.len(), 2);
    assert!(told.said.contains("1 neck too long for the heat.") && told.said.contains("Narrower at pads: VM"));
}

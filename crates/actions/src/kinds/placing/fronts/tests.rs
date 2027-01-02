use std::sync::Arc;

use ecad_model::*;

use super::*;

/// A part whose pads are 2 mm apart from top to bottom, each on a net.
fn part(reference: &str, nets: &[u32]) -> Arc<Footprint> {
    let pad = |(n, &net): (usize, &u32)| Pad {
        number: (n + 1).to_string().into(),
        at: Point::mm(0.0, 2.0 * n as f64),
        size: (MM, MM),
        net: NetId(net),
        ..Pad::default()
    };
    let reference = Property {
        name: "Reference".into(),
        value: reference.into(),
        text: None,
    };
    Arc::new(Footprint {
        properties: vec![reference],
        pads: nets.iter().enumerate().map(pad).collect(),
        ..Footprint::default()
    })
}

#[test]
fn what_guards_a_line_comes_first_then_what_it_goes_through_and_supplies_have_none() {
    let names = ["", "GND", "+3V3", "SDA", "SCL", "SDA_MCU", "BUS"];
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    let parts = [
        part("J1", &[1, 2, 3, 4, 6]),
        part("R1", &[5, 3]),
        part("D1", &[4, 1]),
        part("C1", &[2, 1]),
        part("U1", &[5, 4, 1, 2, 6]),
        // Six parts on a net are no longer there for the connector.
        part("R2", &[6, 0]),
        part("R3", &[6, 0]),
        part("R4", &[6, 0]),
        part("R5", &[6, 0]),
    ];
    let board = Board {
        nets: Arc::new(names.map(net).to_vec()),
        footprints: Arc::new(parts.to_vec()),
        ..Board::default()
    };
    let needs = |board: &Board| -> Vec<Wanted> {
        let wishes = fronts(board, &Schematic::default(), &[]);
        wishes.into_iter().map(|wish| wish.need).collect()
    };
    let [Wanted::InFront { part: 0, rows, .. }] = &needs(&board)[..] else {
        panic!("{:?}", needs(&board))
    };
    let row = |part, pad, is_beside| Row {
        parts: vec![PadRef { part, pad }],
        is_beside,
    };
    assert_eq!(rows[..], [row(2, 0, true), row(1, 1, false)]);
}

#[test]
fn parts_stand_at_the_end_of_pins_that_the_edge_of_the_board_is_before() {
    let names = ["", "GND", "CLK", "DAT"];
    let nets = names.map(|name| Net {
        name: name.into(),
        class: 0,
    });
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Top,
    };
    let layers = [
        layer("Edge.Cuts", LayerKind::Edge),
        layer("F.Fab", LayerKind::Fab),
        layer("F.Cu", LayerKind::Copper(CopperUse::Signal)),
    ];
    let drawn = |layer, from: (f64, f64), to: (f64, f64)| Shape {
        kind: ShapeKind::Rect {
            a: Point::mm(from.0, from.1),
            b: Point::mm(to.0, to.1),
            radius: 0,
        },
        layer: LayerId(layer),
        width: MM / 10,
        style: LineStyle::Solid,
        fill: Fill::None,
        net: NetId::NONE,
        src: None,
    };
    let faces = |x: f64, over: f64| {
        // It opens to the left, as its body reaches out further over its pins there.
        let mut socket = part("J1", &[2, 3, 1]);
        let own = Arc::make_mut(&mut socket);
        own.place.at = Point::mm(x, 20.0);
        for pad in &mut own.pads {
            pad.layers = std::iter::once(LayerId(2)).collect();
        }
        own.shapes = vec![drawn(1, (-over, -1.0), (1.0, 5.0))];
        let board = Board {
            nets: Arc::new(nets.to_vec()),
            layers: Arc::new(layers.to_vec()),
            shapes: Arc::new(vec![drawn(0, (0.0, 0.0), (40.0, 40.0))]),
            footprints: Arc::new(vec![socket, part("R1", &[2, 1])]),
            ..Board::default()
        };
        let wishes = fronts(&board, &Schematic::default(), &[]);
        let Some(Wanted::InFront { faces, .. }) = wishes.first().map(|wish| &wish.need) else {
            panic!("{wishes:?}")
        };
        faces.rem_euclid(360.0)
    };
    assert_eq!((faces(30.0, 10.0), faces(39.0, 10.0) % 180.0), (0.0, 90.0));
    // With the room for them on its left, it was only drawn as if it opened there.
    assert_eq!(faces(39.0, 2.0), 180.0);
}

#[test]
fn parts_stand_at_the_end_of_the_pins_of_a_socket_whose_body_is_before_them() {
    let socket = |ends: f64| {
        let mut socket = part("J1", &[2, 3, 4, 1, 1]);
        for tab in &mut Arc::make_mut(&mut socket).pads[3..] {
            tab.at.x = (ends * MM as f64) as Nm;
        }
        socket
    };
    let found = |ends: f64| {
        let names = ["", "GND", "CLK", "DAT", "CMD"];
        let nets = names.map(|name| Net {
            name: name.into(),
            class: 0,
        });
        let board = Board {
            nets: Arc::new(nets.to_vec()),
            footprints: Arc::new(vec![socket(ends), part("R1", &[2, 1])]),
            ..Board::default()
        };
        let wishes = fronts(&board, &Schematic::default(), &[]);
        let [Wanted::InFront { faces, .. }] = wishes.iter().map(|wish| &wish.need).collect::<Vec<_>>()[..] else {
            panic!("{wishes:?}")
        };
        *faces
    };
    assert_eq!((found(-12.0) - found(12.0)).abs(), 90.0);
}

#[test]
fn half_of_the_lines_go_to_each_end_of_the_pins_and_a_resistor_in_a_line_stands_in_the_second_row() {
    let names = ["", "GND", "+3V3", "CLK", "CMD", "D0", "D1", "MCU_CLK"];
    let nets = names.map(|name| Net {
        name: name.into(),
        class: 0,
    });
    let mut socket = part("J1", &[3, 4, 5, 6, 1, 1]);
    // Its tabs, one at each end.
    let tabs = &mut Arc::make_mut(&mut socket).pads[4..];
    tabs[0].at = Point::new(-12 * MM, -2 * MM);
    tabs[1].at = Point::new(-12 * MM, 8 * MM);
    let parts = [
        socket,
        part("D1", &[3, 1]),
        part("D2", &[4, 1]),
        part("D3", &[5, 1]),
        part("D4", &[6, 1]),
        part("R1", &[3, 7]),
        part("R2", &[4, 2]),
        part("R3", &[5, 2]),
    ];
    let board = Board {
        nets: Arc::new(nets.to_vec()),
        footprints: Arc::new(parts.to_vec()),
        ..Board::default()
    };
    let mut ends: Vec<(f64, Vec<Vec<u32>>)> = Vec::new();
    for wish in fronts(&board, &Schematic::default(), &[]) {
        let Wanted::InFront { faces, rows, .. } = wish.need else {
            unreachable!()
        };
        assert!(rows.iter().all(|row| row.is_beside));
        let numbers = |row: &Row| row.parts.iter().map(|pad| pad.part).collect();
        ends.push((faces.rem_euclid(360.0), rows.iter().map(numbers).collect()));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0));
    let up_and_down = [(90.0, vec![vec![1, 2], vec![5, 6]]), (270.0, vec![vec![3, 4], vec![7]])];
    assert_eq!(ends, up_and_down);
}

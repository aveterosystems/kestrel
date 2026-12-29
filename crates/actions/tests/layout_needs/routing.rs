//! That routing goes by what the circuit needs.

use super::*;

/// A connector and a chip with a diode off the straight way between them, whose line may come in through a resistor.
fn line(diode: &str, resistor: bool) -> Board {
    let mut board = board();
    let came = if resistor { 3 } else { 4 };
    let of = |library: &str, part: Arc<Footprint>| {
        Arc::new(Footprint {
            library: library.into(),
            ..(*part).clone()
        })
    };
    let mut parts = vec![
        of(
            "Connector_USB:USB_C",
            part(
                "J1",
                if resistor { (-9., 2.) } else { (-6., -4.) },
                &[(came, "D"), (2, "GND")],
            ),
        ),
        of(diode, part("D1", (-3., 3.), &[(4, "K"), (2, "A")])),
        of("Lib:Chip", part("U1", (6., -4.), &[(4, "DP"), (2, "GND"), (1, "VDD")])),
    ];
    if resistor {
        let mut series = part("R1", (-6., -6.), &[(3, ""), (4, "")]);
        Arc::make_mut(&mut series).properties.push(Property {
            name: "Value".into(),
            value: "22".into(),
            text: None,
        });
        parts.push(series);
    }
    board.footprints = Arc::new(parts);
    board
}

/// Whether the line gets from what it comes in at to the chip without going through the diode.
fn goes_round(board: &Board, from: &str) -> bool {
    let pad = |reference: &str| {
        let part = board.footprints.iter().find(|part| &*part.uuid == reference).unwrap();
        let pad = part.pads.iter().find(|pad| pad.net == NetId(4)).unwrap();
        part.place.apply(pad.at)
    };
    let lines: Vec<[Point; 2]> = board
        .tracks
        .iter()
        .filter(|track| track.net == NetId(4))
        .filter_map(|track| match track.shape {
            TrackShape::Line { start, end } => Some([start, end]),
            TrackShape::Arc(_) => None,
        })
        .collect();
    let near = |a: Point, b: Point, most: f64| a.distance(b) < mm(most) as f64;
    let is_on = |end: Point, [a, b]: [Point; 2]| {
        !near(end, pad("D1"), 0.5) && a.distance(end) + end.distance(b) - a.distance(b) < mm(0.05) as f64
    };
    let touch = |one: [Point; 2], other: [Point; 2]| {
        one.iter().any(|&end| is_on(end, other)) || other.iter().any(|&end| is_on(end, one))
    };
    let starts = |at: Point| move |line: &[Point; 2]| line.iter().any(|&end| near(end, at, 0.5));
    let (mut reached, mut left): (Vec<_>, Vec<_>) = lines.into_iter().partition(starts(pad(from)));
    let mut next = 0;
    while let Some(&line) = reached.get(next) {
        let (more, rest) = left.into_iter().partition(|&other| touch(line, other));
        reached.extend::<Vec<_>>(more);
        left = rest;
        next += 1;
    }
    assert!(next > 0, "nothing starts at {from}");
    reached.iter().any(starts(pad("U1")))
}

#[test]
fn a_line_goes_through_its_protection() {
    for (resistor, from) in [(false, "J1"), (true, "R1")] {
        let routed = |diode: &str| {
            let mut draft = Draft::new(of(line(diode, resistor))).unwrap();
            let done = take(&mut draft, "route_nets", json!({ "nets": ["RC"], "layers": ["L0"] })).unwrap();
            // The board has a ground net and no area for it.
            let about_nets = |line: &&String| !line.starts_with("No ground layer");
            assert_eq!(done.left.iter().find(about_nets), None);
            goes_round(draft.board(), from)
        };
        assert!(routed("Diode_SMD:D"), "or this shows nothing");
        assert!(!routed("Power_Protection:X"), "from {from}");
    }
}

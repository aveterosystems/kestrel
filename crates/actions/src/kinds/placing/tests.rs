//! The way connectors look, against what their own drawings say, and the room their pins need.

use std::{path::Path, sync::Arc};

use ecad_kicad::load_footprint;
use ecad_make::footprint::{Limits, Package, Style, make, pads_from_table};
use ecad_model::*;

use super::{Wanted, Wish, facing::facing, legends::room};

fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        kind,
        title: None,
        side: Side::Top,
    };
    vec![
        layer("F.Cu", LayerKind::Copper(CopperUse::Signal)),
        layer("B.Cu", LayerKind::Copper(CopperUse::Signal)),
        layer("F.Paste", LayerKind::Paste),
        layer("F.Fab", LayerKind::Fab),
        layer("Edge.Cuts", LayerKind::Edge),
        layer("Dwgs.User", LayerKind::User),
        layer("Cmts.User", LayerKind::User),
    ]
}

#[test]
#[ignore = "needs KiCad"]
fn connectors_look_where_their_drawing_has_the_edge() {
    let folder = Path::new("/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints");
    let board = Board {
        layers: Arc::new(layers()),
        ..Board::default()
    };
    let (mut right, mut wrong) = (0, vec![]);
    for library in std::fs::read_dir(folder).unwrap().flatten() {
        for file in std::fs::read_dir(library.path()).into_iter().flatten().flatten() {
            let Ok(found) = load_footprint(&file.path(), &board.layers) else {
                continue;
            };
            let part = &found.footprint;
            let Some(text) = part.texts.iter().find(|t| t.text.to_lowercase().contains("pcb edge")) else {
                continue;
            };
            let pads: Vec<Point> = part.pads.iter().map(|pad| pad.at).collect();
            let area = Rect::around(pads);
            let middle = Point::new((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
            let way = text.at - middle;
            let is = match way.x.abs() > way.y.abs() {
                true if way.x > 0 => 0.0,
                true => 180.0,
                false if way.y < 0 => 90.0,
                false => 270.0,
            };
            let found = facing(&board, part);
            let line = format!("{:?} {is} {found:?}", file.file_name());
            // Some have the text at one end of the line, and are right if the body goes over that.
            if found.angle == is || found.overhang > 0 {
                right += 1
            } else {
                wrong.push(line)
            }
        }
    }
    assert!(right > 100 && wrong.len() < 2, "{right} right\n{}", wrong.join("\n"));
}

/// Its body reaches out furthest elsewhere, which had it placed with its wires over the board.
#[test]
fn terminal_blocks_look_where_their_wires_go_in() {
    let board = Board {
        layers: Arc::new(layers()),
        ..Board::default()
    };
    let body = Shape {
        kind: ShapeKind::Rect {
            a: Point::new(-2_500_000, -5_200_000),
            b: Point::new(7_500_000, 4_600_000),
            radius: 0,
        },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(3),
        net: NetId(0),
        src: None,
    };
    let block = |library: &str, side| Footprint {
        library: library.into(),
        side,
        shapes: vec![body.clone()],
        ..Footprint::default()
    };
    let lying = "TerminalBlock_Phoenix:TerminalBlock_Phoenix_MKDS-1,5-2_1x02_P5.00mm_Horizontal";
    let found = facing(&board, &block(lying, Side::Top));
    assert_eq!((found.angle, found.opens, found.front), (270.0, true, 4_600_000));
    let below = facing(&board, &block(lying, Side::Bottom));
    assert_eq!((below.angle, below.opens), (90.0, true));
    let standing = "TerminalBlock_Phoenix:TerminalBlock_Phoenix_PTSM-0,5-2-2.5-V-THR_1x02_P2.50mm_Vertical";
    let up = facing(&board, &block(standing, Side::Top));
    assert_eq!((up.angle, up.opens), (270.0, false));
    // Any other part goes by where its body reaches furthest.
    assert_eq!(facing(&board, &block("Connector:Other", Side::Top)).angle, 0.0);
}

/// Every card of KiCad's library is drawn with its contacts down.
#[test]
#[ignore = "needs KiCad"]
fn cards_look_where_their_contacts_go() {
    let folder = "/Applications/KiCad/KiCad.app/Contents/SharedSupport/footprints/Connector_PCBEdge.pretty";
    let board = Board {
        layers: Arc::new(layers()),
        ..Board::default()
    };
    let (mut right, mut wrong) = (0, vec![]);
    for file in std::fs::read_dir(folder).unwrap().flatten() {
        let name = file.file_name().into_string().unwrap();
        // What a card goes into, and not a card.
        if ["Socket", "Holder", "BUS_PCI_Express_Mini"]
            .iter()
            .any(|word| name.contains(word))
        {
            continue;
        }
        let found = facing(&board, &load_footprint(&file.path(), &board.layers).unwrap().footprint);
        if found.angle == 270.0 && found.front >= found.pads {
            right += 1;
        } else {
            wrong.push(format!("{name}: {found:?}"));
        }
    }
    assert!(right > 20 && wrong.is_empty(), "{right} right\n{}", wrong.join("\n"));
}

/// Five contacts of 1 × 4 mm whose ends are 1 mm from the line below them. Above them the card goes on.
#[test]
fn a_card_looks_out_over_the_ends_of_its_contacts() {
    let board = Board {
        layers: Arc::new(layers()),
        ..Board::default()
    };
    let paste = LayerId(2);
    let card = |angle: f64, pasted: bool| {
        let pad = |n: i64| Pad {
            at: Point::mm(n as f64 * 2.0, 0.0),
            angle,
            size: (MM, 4 * MM),
            layers: [LayerId(0)].into_iter().chain(pasted.then_some(paste)).collect(),
            ..Pad::default()
        };
        let line = |from: (f64, f64), to: (f64, f64)| Shape {
            layer: LayerId(4),
            kind: ShapeKind::Line {
                start: Point::mm(from.0, from.1),
                end: Point::mm(to.0, to.1),
            },
            width: 0,
            style: LineStyle::default(),
            fill: Fill::None,
            net: NetId::NONE,
            src: Source::default(),
        };
        Footprint {
            place: Placement {
                at: Point::mm(50.0, 50.0),
                angle,
            },
            pads: (0..5).map(pad).collect(),
            // The shoulders beside it are as close, but short.
            shapes: vec![
                line((-1.0, 3.0), (9.0, 3.0)),
                line((-3.0, -2.5), (-1.0, -2.5)),
                line((-1.0, -2.5), (-1.0, 3.0)),
                line((9.0, 3.0), (9.0, -2.5)),
            ],
            ..Footprint::default()
        }
    };
    for angle in [0.0, 90.0] {
        let found = facing(&board, &card(angle, false));
        assert_eq!(found.angle, 270.0, "in its own drawing, however it is turned");
        assert_eq!((found.front, found.pads, found.overhang), (3 * MM, 2 * MM, 0));
    }
    // With paste it is a part that is soldered on, which looks out where its body reaches furthest.
    assert_eq!(facing(&board, &card(0.0, true)).front, 2 * MM);
}

/// A DisplayPort socket, whose body reaches further out over its pins than over its pegs: Molex SD-47272-001, page 1,
/// from the middle of the body.
#[test]
fn a_made_connector_looks_where_its_board_edge_is() {
    let pads = pads_from_table(
        "1, 5.5, -5.99, 0.28, 2.4\n20, -4, -5.99, 0.28, 2.4\nSH, -8.25, 3.39, 1.2, 2.3, oval, 0.6x1.7\n, 0, 4.29, 1.4, 1.4, round, 1.4",
    );
    let looks = |board_edge, from_below| {
        let package = Package {
            style: Style::Drawn,
            name: "DisplayPort".into(),
            body: Some(["16.9", "14.39"].map(|size| size.parse().unwrap())),
            pads: pads.clone().unwrap(),
            from_below,
            board_edge,
            ..Package::default()
        };
        let made = make(&package, &Limits::default()).unwrap();
        let board = Board {
            layers: Arc::new(ecad_parts::plain_layers()),
            ..Board::default()
        };
        let found = facing(&board, &made.read.footprint);
        (found.angle, found.edge)
    };
    assert_eq!(looks(Some([0.0, 6.175]), false), (270.0, Some(mm(6.175))));
    assert_eq!(looks(Some([0.0, -6.175]), false), (90.0, Some(mm(6.175))));
    assert_eq!(looks(Some([8.0, 0.0]), true), (180.0, Some(mm(8.0))));
}

/// A terminal block J1 with its pins across, on nets with these names. Its wires go in below.
fn terminal_block(names: [&str; 3], pitch: f64) -> Board {
    let pin = |n: u32| Pad {
        number: (n + 1).to_string().into(),
        function: Some(format!("Pin_{}", n + 1).into()),
        at: Point::mm(pitch * f64::from(n), 0.0),
        size: (mm(1.0), mm(1.0)),
        net: NetId(n + 1),
        ..Pad::default()
    };
    let part = Footprint {
        library: "TerminalBlock:TerminalBlock_1x03".into(),
        properties: vec![Property {
            name: "Reference".into(),
            value: "J1".into(),
            text: None,
        }],
        pads: (0..3).map(pin).collect(),
        ..Footprint::default()
    };
    let net = |name: &str| Net {
        name: name.into(),
        class: 0,
    };
    Board {
        layers: Arc::new(layers()),
        nets: Arc::new([""].into_iter().chain(names).map(net).collect()),
        footprints: Arc::new(vec![Arc::new(part)]),
        ..Board::default()
    }
}

#[test]
fn room_is_kept_behind_a_connector_for_what_is_on_its_pins() {
    let depth = |names, pitch| {
        let board = terminal_block(names, pitch);
        let room = room(&board, &Schematic::default());
        let [
            Wish {
                need: Wanted::Free { part: 0, faces, depth },
                ..
            },
        ] = room[..]
        else {
            panic!("{room:?}");
        };
        assert_eq!(faces.rem_euclid(360.0), 90.0);
        depth
    };
    // Letters of 1 mm along the row, 0.25 mm from the connector.
    assert_eq!(depth(["/K1_COM", "/K1_NO", "/K1_NC"], 5.08), mm(1.25));
    // Between pins that are closer they are turned, and as long as the longest: seven letters of up to 1 mm.
    let turned = depth(["/SWDIO", "/SWDCLK", "/NRESET"], 2.54);
    assert!((mm(5.0)..mm(8.0)).contains(&turned), "{turned}");
    // Nothing is known of pins without named nets.
    assert!(room(&terminal_block(["", "", ""], 5.08), &Schematic::default()).is_empty());
}

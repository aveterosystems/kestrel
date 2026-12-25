use std::sync::Arc;

use ecad_model::*;

use super::*;
use crate::Error;

fn layers() -> Vec<Layer> {
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: if name.starts_with('B') { Side::Bottom } else { Side::Top },
    };
    vec![
        layer("F.Cu", LayerKind::Copper(CopperUse::Signal)),
        layer("B.Cu", LayerKind::Copper(CopperUse::Signal)),
        layer("F.Mask", LayerKind::Mask),
        layer("B.Mask", LayerKind::Mask),
        layer("F.Paste", LayerKind::Paste),
        layer("F.SilkS", LayerKind::Silk),
        layer("F.CrtYd", LayerKind::Courtyard),
    ]
}

fn pad(number: &str, x: f64, y: f64) -> Pad {
    Pad {
        number: number.into(),
        kind: PadKind::Smd,
        shape: PadShape::Rect,
        at: Point::mm(x, y),
        angle: 0.0,
        size: (mm(1.5), mm(0.6)),
        offset: Point::ZERO,
        drill: None,
        layers: pad_layers(PadKind::Smd, &layers()),
        net: NetId::NONE,
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: PadJoining::default(),
        src: Some(9),
    }
}

fn line(layer: u8) -> Shape {
    Shape {
        kind: ShapeKind::Line {
            start: Point::mm(0.0, 0.0),
            end: Point::mm(1.0, 0.0),
        },
        width: mm(0.12),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(layer),
        net: NetId::NONE,
        src: Some(3),
    }
}

fn footprint() -> Footprint {
    let text = |s: &str| Text {
        text: s.into(),
        at: Point::mm(0.0, -2.0),
        angle: 0.0,
        style: TextStyle {
            size: (mm(1.0), mm(1.0)),
            thickness: Some(mm(0.15)),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        layer: LayerId(5),
        knockout: false,
        outlines: None,
        visible: true,
        src: Some(1),
    };
    Footprint {
        library: "Test".into(),
        uuid: "".into(),
        place: Placement::default(),
        side: Side::Top,
        locked: false,
        properties: vec![Property {
            name: "Reference".into(),
            value: "REF**".into(),
            text: Some(text("REF**")),
        }],
        description: None,
        path: None,
        flags: FootprintFlags::default(),
        pads: vec![pad("1", -2.0, 0.0), pad("2", 2.0, 0.0)],
        shapes: vec![line(5)],
        texts: vec![],
        zones: vec![],
        models: vec![],
        net_ties: vec![],
        clearance: None,
        pad_join: None,
        template: None,
        src: Some(0),
    }
}

fn run(f: &Footprint, command: Command) -> Result<Outcome, Error> {
    command.on(f, &layers())
}

#[test]
fn pads_drawings_and_texts_move_and_turn_together() {
    let f = footprint();
    let items = vec![Item::Pad(0), Item::Shape(0), Item::Property(0)];
    let moved = run(
        &f,
        Command::Move {
            items: items.clone(),
            by: Point::mm(1.0, 2.0),
        },
    )
    .unwrap()
    .footprint;
    assert_eq!(moved.pads[0].at, Point::mm(-1.0, 2.0));
    assert_eq!(moved.pads[1].at, f.pads[1].at, "what is not selected stays");
    assert_eq!(moved.properties[0].text.as_ref().unwrap().at, Point::mm(1.0, 0.0));
    let turned = run(
        &f,
        Command::Rotate {
            items,
            angle: 90.0,
            about: Point::ZERO,
        },
    )
    .unwrap()
    .footprint;
    // Anticlockwise on a drawing whose y goes down.
    assert_eq!(turned.pads[0].at, Point::mm(0.0, 2.0));
    assert_eq!(turned.pads[0].angle, 90.0);
    let ShapeKind::Line { end, .. } = turned.shapes[0].kind else {
        panic!()
    };
    assert_eq!(end, Point::mm(0.0, -1.0));
}

#[test]
fn deleting_leaves_the_fields_and_copies_are_new() {
    let f = footprint();
    let gone = run(
        &f,
        Command::Delete {
            items: vec![Item::Pad(0), Item::Shape(0), Item::Property(0)],
        },
    )
    .unwrap();
    assert_eq!((gone.footprint.pads.len(), gone.footprint.shapes.len()), (1, 0));
    assert_eq!(&*gone.footprint.pads[0].number, "2");
    assert!(gone.footprint.properties[0].text.is_some());
    let copied = run(
        &f,
        Command::Duplicate {
            items: vec![Item::Pad(1), Item::Property(0)],
            by: Point::mm(0.0, 1.0),
        },
    )
    .unwrap();
    assert_eq!(copied.selected, vec![Item::Pad(2)]);
    let copy = &copied.footprint.pads[2];
    assert_eq!((copy.at, copy.src), (Point::mm(2.0, 1.0), None));
    assert_eq!(
        run(
            &f,
            Command::Delete {
                items: vec![Item::Pad(7)]
            }
        )
        .unwrap_err(),
        command::GONE
    );
}

#[test]
fn a_pad_takes_the_layers_and_hole_of_its_kind_and_refuses_what_cannot_be() {
    let f = footprint();
    let set = |to| {
        run(
            &f,
            Command::Set {
                items: vec![Item::Pad(0)],
                to: Setting::Pad(to),
            },
        )
    };
    let through = set(PadSetting::Kind(PadKind::Through))
        .unwrap()
        .footprint
        .pads
        .remove(0);
    assert_eq!(through.drill, Some((mm(0.3), mm(0.3))));
    let names: Vec<_> = through
        .layers
        .iter()
        .map(|l| layers()[l.0 as usize].name.clone())
        .collect();
    assert_eq!(names.join(" "), "F.Cu B.Cu F.Mask B.Mask");
    assert_eq!(
        set(PadSetting::Width(0)).unwrap_err(),
        Error::Unfit("A pad has to be larger than nothing.")
    );
    let back = run(
        &f,
        Command::Set {
            items: vec![Item::Pad(0)],
            to: Setting::Pad(PadSetting::Kind(PadKind::Through)),
        },
    );
    let mut wide = back.unwrap().footprint;
    let too_big = run(
        &wide,
        Command::Set {
            items: vec![Item::Pad(0)],
            to: Setting::Pad(PadSetting::Drill(mm(0.7))),
        },
    );
    assert_eq!(too_big.unwrap_err(), Error::Unfit("The hole is larger than the pad."));
    wide = run(
        &wide,
        Command::Set {
            items: vec![Item::Pad(0)],
            to: Setting::Pad(PadSetting::Kind(PadKind::Smd)),
        },
    )
    .unwrap()
    .footprint;
    assert_eq!((wide.pads[0].drill, wide.pads[0].layers), (None, f.pads[0].layers));
    let round = set(PadSetting::Shape(PadShape::Circle)).unwrap().footprint;
    assert_eq!(
        round.pads[0].size,
        (mm(1.5), mm(1.5)),
        "a round pad is as high as it is wide"
    );
}

#[test]
fn drawings_and_texts_take_their_settings() {
    let f = footprint();
    let items = vec![Item::Shape(0), Item::Property(0)];
    let set = |to| {
        run(
            &f,
            Command::Set {
                items: items.clone(),
                to,
            },
        )
        .map(|o| o.footprint)
    };
    assert_eq!(set(Setting::Layer(LayerId(6))).unwrap().shapes[0].layer, LayerId(6));
    assert_eq!(set(Setting::Width(mm(0.2))).unwrap().shapes[0].width, mm(0.2));
    assert!(set(Setting::Width(-1)).is_err());
    let moved = set(Setting::X(mm(5.0))).unwrap();
    assert_eq!(setting::first_point(&moved.shapes[0].kind), Point::mm(5.0, 0.0));
    let named = set(Setting::Text("U?".into())).unwrap();
    assert_eq!(
        (named.reference(), &*named.properties[0].text.as_ref().unwrap().text),
        ("U?", "U?")
    );
    assert!(
        set(Setting::Text(" ".into())).is_err(),
        "a text that says nothing is refused"
    );
    let big = set(Setting::TextSize(mm(2.0))).unwrap();
    let style = &big.properties[0].text.as_ref().unwrap().style;
    assert_eq!((style.size, style.thickness), ((mm(2.0), mm(2.0)), Some(mm(0.3))));
}

#[test]
fn numbers_count_on_from_their_last_digits() {
    assert_eq!(&*next_number("1", 7), "8");
    assert_eq!(&*next_number("A9", 1), "A10");
    assert_eq!(&*next_number("07", 1), "08");
    assert_eq!(&*next_number("EP", 0), "EP");
    assert_eq!(&*next_number("EP", 2), "EP2");
    assert_eq!(&*next_number("", 3), "3");
}

#[test]
fn an_array_makes_a_grid_numbered_on_from_the_pad() {
    let f = footprint();
    let made = run(
        &f,
        Command::Array {
            pad: Item::Pad(0),
            columns: 2,
            rows: 3,
            pitch: Point::mm(1.0, 0.5),
        },
    )
    .unwrap();
    assert_eq!(made.selected.len(), 6);
    let numbers: Vec<_> = made
        .footprint
        .pads
        .iter()
        .map(|p| (p.number.to_string(), p.at))
        .collect();
    assert_eq!(numbers[0], ("1".into(), Point::mm(-2.0, 0.0)));
    assert_eq!(numbers[2], ("2".into(), Point::mm(-1.0, 0.0)));
    assert_eq!(numbers[6], ("6".into(), Point::mm(-1.0, 1.0)));
    let wrong = |columns, rows, pitch| {
        run(
            &f,
            Command::Array {
                pad: Item::Pad(0),
                columns,
                rows,
                pitch,
            },
        )
        .is_err()
    };
    assert!(wrong(0, 1, Point::mm(1.0, 1.0)));
    assert!(wrong(1000, 1000, Point::mm(1.0, 1.0)));
    assert!(wrong(2, 1, Point::mm(0.0, 1.0)), "pads on top of each other");
    assert!(
        run(
            &f,
            Command::Array {
                pad: Item::Shape(0),
                columns: 2,
                rows: 1,
                pitch: Point::mm(1.0, 0.0)
            }
        )
        .is_err()
    );
}

#[test]
fn soic_pads_are_numbered_down_the_left_and_up_the_right() {
    let mut f = footprint();
    // An SOIC-8 with its numbers all wrong, and an exposed pad in the middle.
    let places = [
        (2.7, 1.905),
        (-2.7, -0.635),
        (2.7, -1.905),
        (-2.7, 1.905),
        (-2.7, -1.905),
        (2.7, 0.635),
        (-2.7, 0.635),
        (2.7, -0.635),
    ];
    f.pads = places.iter().map(|&(x, y)| pad("x", x, y)).collect();
    f.pads.push(pad("x", 0.0, 0.0));
    let items: Vec<_> = (0..9).map(Item::Pad).collect();
    let done = run(
        &f,
        Command::Renumber {
            items: items.clone(),
            first: "1".into(),
            order: Order::Around,
        },
    )
    .unwrap();
    let number = |x: f64, y: f64| {
        done.footprint
            .pads
            .iter()
            .find(|p| p.at == Point::mm(x, y))
            .unwrap()
            .number
            .to_string()
    };
    let left: Vec<_> = [-1.905, -0.635, 0.635, 1.905]
        .iter()
        .map(|&y| number(-2.7, y))
        .collect();
    let right: Vec<_> = [1.905, 0.635, -0.635, -1.905].iter().map(|&y| number(2.7, y)).collect();
    assert_eq!((left.join(" "), right.join(" ")), ("1 2 3 4".into(), "5 6 7 8".into()));
    assert_eq!(number(0.0, 0.0), "9");
    let rows = run(
        &f,
        Command::Renumber {
            items,
            first: "A1".into(),
            order: Order::Rows,
        },
    )
    .unwrap()
    .footprint;
    let first_row: Vec<_> = rows
        .pads
        .iter()
        .filter(|p| p.at.y == mm(-1.905))
        .map(|p| (p.at.x, p.number.to_string()))
        .collect();
    assert_eq!(first_row, vec![(mm(2.7), "A2".into()), (mm(-2.7), "A1".into())]);
}

#[test]
fn steps_are_undone_and_redone_and_a_new_one_drops_the_undone() {
    let mut history = History::new(footprint(), Arc::new(layers()));
    assert_eq!((history.version(), history.to_undo()), (0, None));
    let by = Point::mm(1.0, 0.0);
    history
        .apply(&Command::Move {
            items: vec![Item::Pad(0)],
            by,
        })
        .unwrap();
    history
        .apply(&Command::Delete {
            items: vec![Item::Shape(0)],
        })
        .unwrap();
    let saved = history.version();
    assert_eq!(history.to_undo(), Some("Delete"));
    assert!(history.undo());
    assert_eq!(history.footprint().shapes.len(), 1);
    assert_eq!(history.to_redo(), Some("Delete"));
    assert!(history.redo());
    assert_eq!(history.version(), saved);
    history.undo();
    history
        .apply(&Command::Set {
            items: vec![Item::Pad(1)],
            to: Setting::Pad(PadSetting::Number("B".into())),
        })
        .unwrap();
    assert_eq!(history.to_redo(), None);
    assert_ne!(history.version(), saved, "another step is not the one that was saved");
    // A command that changes nothing is no step.
    history.apply(&Command::Move { items: vec![], by }).unwrap();
    assert_eq!(history.to_undo(), Some("Renumber pad"));
    assert!(history.undo() && history.undo() && !history.undo());
    assert_eq!(*history.footprint().as_ref(), footprint());
}

#[test]
fn renaming_takes_the_value_along_only_where_it_was_the_name() {
    let mut f = footprint();
    f.properties.push(Property {
        name: "Value".into(),
        value: "Test".into(),
        text: None,
    });
    let renamed = run(&f, Command::Rename("SOIC-8".into())).unwrap().footprint;
    assert_eq!((&*renamed.library, renamed.value()), ("SOIC-8", "SOIC-8"));
    f.properties[1].value = "10k".into();
    let renamed = run(&f, Command::Rename("SOIC-8".into())).unwrap().footprint;
    assert_eq!(renamed.value(), "10k");
    for wrong in ["", "  ", "a/b", "Lib:Name"] {
        assert!(run(&f, Command::Rename(wrong.into())).is_err(), "{wrong}");
    }
}

use super::*;
use std::collections::HashSet;
use std::sync::Arc;

fn sides() -> Sides {
    let layer = |name: &str, kind| Layer {
        name: name.into(),
        title: None,
        kind,
        side: Side::Inner,
    };
    let copper = LayerKind::Copper(CopperUse::Signal);
    Sides::of(&Board {
        layers: Arc::new(vec![
            layer("F.Cu", copper),
            layer("In1.Cu", copper),
            layer("In2.Cu", copper),
            layer("B.Cu", copper),
            layer("F.SilkS", LayerKind::Silk),
            layer("B.SilkS", LayerKind::Silk),
            layer("Dwgs.User", LayerKind::User),
        ]),
        ..Default::default()
    })
}

fn text(angle: f64, h: HAlign, layer: u8) -> Text {
    Text {
        text: "R1".into(),
        at: Point::new(100, 20),
        angle,
        style: TextStyle {
            size: (MM, MM),
            thickness: None,
            bold: false,
            italic: false,
            mirrored: false,
            h,
            v: VAlign::Top,
            face: None,
        },
        layer: LayerId(layer),
        knockout: false,
        room: None,
        outlines: None,
        visible: true,
        src: Some(7),
    }
}

fn part(text: Text, shape: PadShape) -> Footprint {
    Footprint {
        library: "a:b".into(),
        place: Placement {
            at: Point::new(1000, 1000),
            angle: 30.0,
        },
        pads: vec![Pad {
            number: "1".into(),
            kind: PadKind::Smd,
            shape,
            at: Point::new(500, 100),
            angle: 30.0,
            size: (100, 50),
            offset: Point::new(5, 7),
            layers: LayerSet(1),
            net: NetId::NONE,
            ..Pad::default()
        }],
        texts: vec![text],
        ..Footprint::default()
    }
}

#[test]
fn a_part_turned_over_is_its_mirror_image() {
    let mut f = part(text(0.0, HAlign::Left, 4), PadShape::Rect);
    let pad_before = f.place.apply(f.pads[0].at);
    let about = Point::new(1500, 0);
    move_part(&mut f, &HashSet::new(), Motion::Over(about), &sides());
    let pad = f.place.apply(f.pads[0].at);
    let mirrored = Point::new(2 * about.x - pad_before.x, pad_before.y);
    assert!(pad.distance(mirrored) <= 2.0, "{pad:?} {mirrored:?}");
    assert_eq!((f.side, f.place.angle), (Side::Bottom, 150.0));
    assert_eq!((f.pads[0].layers, f.pads[0].angle), (LayerSet(8), 150.0));
    assert_eq!((f.texts[0].layer, f.texts[0].style.mirrored), (LayerId(5), true));
}

#[test]
fn turning_over_twice_changes_nothing() {
    let shape = PadShape::Chamfered {
        ratio: 0.2,
        round: 0.0,
        corners: [true, false, false, true],
    };
    for angle in [0.0, 90.0, 30.0, -45.0] {
        for h in [HAlign::Left, HAlign::Right] {
            let before = part(text(angle, h, 4), shape.clone());
            let mut f = before.clone();
            for _ in 0..2 {
                move_part(&mut f, &HashSet::new(), Motion::Over(Point::ZERO), &sides());
            }
            assert_eq!(f, before);
        }
    }
}

#[test]
fn texts_of_parts_stay_readable_unless_free() {
    let turn = Motion::Turn {
        about: Point::ZERO,
        angle: 180.0,
    };
    let mut f = part(text(0.0, HAlign::Left, 4), PadShape::Rect);
    move_part(&mut f, &HashSet::new(), turn, &sides());
    let t = &f.texts[0];
    assert_eq!((t.angle, t.style.h, t.style.v), (0.0, HAlign::Right, VAlign::Bottom));

    let mut f = part(text(0.0, HAlign::Left, 4), PadShape::Rect);
    move_part(&mut f, &HashSet::from([7]), turn, &sides());
    let t = &f.texts[0];
    assert_eq!((t.angle, t.style.h, t.style.v), (180.0, HAlign::Left, VAlign::Top));
}

#[test]
fn texts_are_mirrored_only_on_layers_with_a_side() {
    for (layer, other, mirrored) in [(4, 5, true), (6, 6, false)] {
        let mut t = text(20.0, HAlign::Left, layer);
        move_text(&mut t, Motion::Over(Point::ZERO), &sides());
        assert_eq!((t.at, t.angle), (Point::new(-100, 20), 340.0));
        assert_eq!((t.layer.0, t.style.mirrored), (other, mirrored));
    }
}

#[test]
fn a_blind_via_joins_the_opposite_layers() {
    let mut via = Via {
        at: Point::ZERO,
        size: 10,
        drill: 5,
        kind: ViaKind::Blind,
        span: (LayerId(0), LayerId(1)),
        pads: LayerSet(0b11),
        net: NetId::NONE,
        ..Via::default()
    };
    move_via(&mut via, Motion::Over(Point::ZERO), &sides());
    assert_eq!((via.span, via.pads), ((LayerId(2), LayerId(3)), LayerSet(0b1100)));
}

#[test]
fn what_differs_between_the_sides_changes_places() {
    let set = |layer: u8| [LayerId(layer)].into_iter().collect::<LayerSet>();
    let mut via = Via {
        size: 10,
        others: vec![(set(1), 20), (set(3), 30)],
        span: (LayerId(0), LayerId(3)),
        pads: LayerSet(0b1111),
        ..Via::default()
    };
    let sizes = |via: &Via| [0, 1, 2, 3].map(|l| via.size_on(LayerId(l)));
    assert_eq!(sizes(&via), [10, 20, 10, 30]);
    move_via(&mut via, Motion::Over(Point::ZERO), &sides());
    assert_eq!(sizes(&via), [30, 10, 20, 10]);

    let mut f = part(text(0.0, HAlign::Left, 4), PadShape::Rect);
    f.pads[0].layers = LayerSet(0b1111);
    f.pads[0].others = vec![PadLook {
        layers: set(3),
        shape: PadShape::Circle,
        size: (70, 70),
        offset: Point::new(3, 4),
    }];
    move_part(&mut f, &HashSet::new(), Motion::Over(Point::ZERO), &sides());
    let (front, back) = (f.pads[0].on(LayerId(0)), f.pads[0].on(LayerId(3)));
    assert_eq!(
        (&front.shape, front.size, front.offset),
        (&PadShape::Circle, (70, 70), Point::new(3, -4))
    );
    assert_eq!(
        (&back.shape, back.size, back.offset),
        (&PadShape::Rect, (100, 50), Point::new(5, -7))
    );
    assert_eq!(f.pads[0].on(LayerId(1)).size, (100, 50));
}

#[test]
fn a_box_turned_by_an_odd_angle_becomes_an_outline() {
    let square = |radius| Shape {
        kind: ShapeKind::Rect {
            a: Point::ZERO,
            b: Point::new(MM, MM),
            radius,
        },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::Solid,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    let turn = |angle| Motion::Turn {
        about: Point::ZERO,
        angle,
    };
    let mut s = square(0);
    move_shape(&mut s, turn(90.0), &sides());
    let (a, b) = (Point::ZERO, Point::new(MM, -MM));
    assert_eq!(s.kind, ShapeKind::Rect { a, b, radius: 0 });
    move_shape(&mut s, turn(45.0), &sides());
    assert!(matches!(&s.kind, ShapeKind::Polygon(p) if p[0].len() == 4));

    // The rounded box loses the corners of the square but for a quarter circle in each.
    let mut s = square(MM / 4);
    move_shape(&mut s, turn(45.0), &sides());
    let ShapeKind::Polygon(p) = &s.kind else {
        panic!("{s:?}")
    };
    let ring = p[0].iter().zip(p[0].iter().cycle().skip(1));
    let area = ring
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum::<f64>()
        / 2e12;
    let exact = 1.0 - (4.0 - std::f64::consts::PI) / 16.0;
    assert!((area.abs() - exact).abs() < 0.01, "{area} {exact}");
}

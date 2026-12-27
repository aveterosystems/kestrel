use std::sync::Arc;

use super::*;
use crate::{Grip, drag, drawn, grips, measured, usual_past};

fn at(x: f64, y: f64) -> Point {
    Point::new(mm(x), mm(y))
}

fn dimension(kind: DimensionKind, start: Point, end: Point) -> Dimension {
    let words = |text: &str| Arc::<str>::from(text);
    Dimension {
        kind,
        start,
        end,
        height: 0,
        layer: LayerId(0),
        style: DimensionStyle {
            line_width: mm(0.1),
            arrow: mm(1.27),
            is_inward: false,
            gap: mm(0.5),
            past: usual_past(mm(1.27)),
        },
        value: DimensionValue {
            said: None,
            prefix: words(""),
            suffix: words(""),
            unit: Some(DimensionUnit::Millimetres),
            unit_shown: UnitShown::Plain,
            precision: 4,
            is_short: false,
        },
        text_place: TextPlace::Outside,
        is_aligned: true,
        text: Some(Text {
            text: words(""),
            at: Point::ZERO,
            angle: 0.0,
            style: TextStyle {
                size: (mm(1.0), mm(1.0)),
                thickness: Some(mm(0.1)),
                bold: false,
                italic: false,
                mirrored: false,
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            room: None,
            layer: LayerId(0),
            knockout: false,
            outlines: None,
            visible: true,
            src: None,
        }),
    }
}

/// The second dimension of KiCad's `api_kitchen_sink.kicad_pcb`, whose text is where KiCad put it.
#[test]
fn the_text_is_where_kicad_puts_it() {
    let mut d = dimension(DimensionKind::Aligned, at(119.75, 76.25), at(93.25, 78.75));
    d.height = mm(2.5229);
    settle(&mut d, DimensionUnit::Millimetres);
    let text = d.text.unwrap();
    assert_eq!(&*text.text, "26.6177 mm");
    assert!((text.angle - 5.38931176).abs() < 1e-6, "{}", text.angle);
    // It is on the crossbar's own side there, one letter and its pen away.
    let bar = (at(119.75, 76.25) + at(93.25, 78.75)).x / 2;
    assert!((text.at.x - bar).abs() < mm(0.5));
}

#[test]
fn the_crossbar_goes_to_the_pointer() {
    let mut d = dimension(DimensionKind::Aligned, at(0.0, 0.0), at(10.0, 0.0));
    crossbar_to(&mut d, at(3.0, -4.0));
    settle(&mut d, DimensionUnit::Millimetres);
    let on_bar = |d: &Dimension, y: f64| {
        let shapes = drawn(d, None).shapes;
        shapes.iter().any(|s| {
            s.kind
                == ShapeKind::Line {
                    start: at(0.0, y),
                    end: at(10.0, y),
                }
        })
    };
    assert!(on_bar(&d, -4.0));
    assert_eq!(d.text.as_ref().unwrap().at, at(5.0, -5.1));
    crossbar_to(&mut d, at(3.0, 4.0));
    assert!(on_bar(&d, 4.0));
}

#[test]
fn a_straight_one_measures_across_or_down_by_where_the_pointer_is() {
    let kind = DimensionKind::Orthogonal { is_upright: false };
    let mut d = dimension(kind, at(0.0, 0.0), at(10.0, 3.0));
    crossbar_to(&mut d, at(5.0, -4.0));
    assert_eq!((measured(&d), d.height), (mm(10.0), mm(-4.0)));
    crossbar_to(&mut d, at(14.0, 1.0));
    settle(&mut d, DimensionUnit::Millimetres);
    assert_eq!((measured(&d), d.height), (mm(3.0), mm(14.0)));
    let text = d.text.as_ref().unwrap();
    assert_eq!((&*text.text, text.angle), ("3.0000 mm", 90.0));
    assert_eq!(text.at, at(12.9, 1.5));
}

#[test]
fn the_text_of_a_radius_stands_beside_its_bend_and_goes_with_it() {
    let own = DimensionUnit::Millimetres;
    let mut d = dimension(DimensionKind::Radial { on: mm(3.0) }, at(0.0, 0.0), at(5.0, 0.0));
    d.value.prefix = "R ".into();
    d.value.is_short = true;
    text_beside(&mut d, own);
    settle(&mut d, own);
    let text = d.text.clone().unwrap();
    assert_eq!((&*text.text, text.angle), ("R 5 mm", 0.0));
    // It begins two arrows past the bend, which is 8 mm out.
    let half = ecad_text::width("R 5 mm", &text.style) as Nm / 2;
    assert_eq!(text.at, at(10.54, 0.0) + Point::new(half, 0));
    end_at(&mut d, at(0.0, 5.0));
    assert_eq!(d.text.unwrap().at, at(2.54, 8.0) + Point::new(half, 0));
}

#[test]
fn a_grip_moves_its_own_part_only() {
    let kind = DimensionKind::Orthogonal { is_upright: false };
    let mut d = dimension(kind, at(0.0, 0.0), at(10.0, 3.0));
    crossbar_to(&mut d, at(5.0, -4.0));
    drag(&mut d, Grip::Start, at(1.0, 2.0));
    // The crossbar is still 4 mm above where it began.
    assert_eq!((d.start, d.height, measured(&d)), (at(1.0, 2.0), mm(-6.0), mm(9.0)));
    let bar: Vec<Point> = grips(&d)
        .into_iter()
        .filter(|(g, _)| *g == Grip::Crossbar)
        .map(|(_, p)| p)
        .collect();
    assert_eq!(bar, [at(1.0, -4.0), at(10.0, -4.0)]);
    drag(&mut d, Grip::End, at(2.0, 30.0));
    assert_eq!((d.kind, measured(&d)), (kind, mm(1.0)));
    drag(&mut d, Grip::Text, at(20.0, 20.0));
    settle(&mut d, DimensionUnit::Millimetres);
    assert_eq!((d.text_place, d.text.unwrap().at), (TextPlace::Free, at(20.0, 20.0)));

    let mut radius = dimension(DimensionKind::Radial { on: mm(3.0) }, at(0.0, 0.0), at(5.0, 0.0));
    let text = radius.text.as_ref().unwrap().at;
    drag(&mut radius, Grip::Bend, at(12.0, 4.0));
    assert_eq!(radius.kind, DimensionKind::Radial { on: mm(7.0) });
    assert_eq!(radius.text.unwrap().at, text + at(4.0, 0.0));

    let mut cross = dimension(DimensionKind::Centre, at(0.0, 0.0), at(2.0, 0.0));
    cross.text = None;
    drag(&mut cross, Grip::Start, at(5.0, 5.0));
    assert_eq!((cross.end, grips(&cross).len()), (at(7.0, 5.0), 2));
}

#[test]
fn the_mark_of_a_centre_stays_straight() {
    let mut d = dimension(DimensionKind::Centre, at(0.0, 0.0), at(0.0, 0.0));
    for (to, is) in [
        ((5.0, 1.0), (5.0, 0.0)),
        ((4.0, -5.0), (5.0, -5.0)),
        ((0.2, 3.0), (0.0, 3.0)),
    ] {
        end_at(&mut d, at(to.0, to.1));
        assert_eq!(d.end, at(is.0, is.1));
    }
}

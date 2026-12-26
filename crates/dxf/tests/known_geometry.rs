//! Drawings written here, with the exact answer worked out by hand.

use ecad_dxf::{Dxf, Placing, units};
use ecad_model::{Arc3, MM, Point, ShapeKind, mm};

/// A DXF file from its header units, blocks and entities, each written as group code and value pairs.
fn file(insunits: Option<i32>, blocks: &[&[(i32, &str)]], entities: &[&[(i32, &str)]]) -> Vec<u8> {
    let mut text = String::new();
    let mut pair = |code: i32, value: &str| text.push_str(&format!("{code}\n{value}\n"));
    pair(0, "SECTION");
    pair(2, "HEADER");
    pair(9, "$ACADVER");
    pair(1, "AC1015");
    if let Some(units) = insunits {
        pair(9, "$INSUNITS");
        pair(70, &units.to_string());
    }
    pair(0, "ENDSEC");
    pair(0, "SECTION");
    pair(2, "BLOCKS");
    for block in blocks {
        block.iter().for_each(|&(c, v)| pair(c, v));
    }
    pair(0, "ENDSEC");
    pair(0, "SECTION");
    pair(2, "ENTITIES");
    for entity in entities {
        entity.iter().for_each(|&(c, v)| pair(c, v));
    }
    pair(0, "ENDSEC");
    pair(0, "EOF");
    text.into_bytes()
}

fn shapes(bytes: &[u8], placing: &Placing) -> Vec<ShapeKind> {
    let drawing = Dxf::parse(bytes).unwrap();
    drawing
        .place(placing)
        .unwrap()
        .shapes
        .into_iter()
        .map(|s| s.kind)
        .collect()
}

fn p(x: f64, y: f64) -> Point {
    Point::mm(x, y)
}

const LINE: &[(i32, &str)] = &[(0, "LINE"), (8, "0"), (10, "0"), (20, "0"), (11, "10"), (21, "5")];

#[test]
fn lines_arcs_and_circles_land_with_y_turned_down() {
    let arc: &[(i32, &str)] = &[
        (0, "ARC"),
        (8, "0"),
        (10, "5"),
        (20, "5"),
        (40, "5"),
        (50, "0"),
        (51, "90"),
    ];
    let circle: &[(i32, &str)] = &[(0, "CIRCLE"), (8, "0"), (10, "1"), (20, "2"), (40, "3")];
    let got = shapes(&file(Some(4), &[], &[LINE, arc, circle]), &Placing::default());
    let diagonal = 5. + 5. * std::f64::consts::FRAC_1_SQRT_2;
    assert_eq!(
        got,
        [
            ShapeKind::Line {
                start: p(0., 0.),
                end: p(10., -5.)
            },
            ShapeKind::Arc(Arc3 {
                start: p(10., -5.),
                mid: p(diagonal, -diagonal),
                end: p(5., -10.)
            }),
            ShapeKind::Circle {
                centre: p(1., -2.),
                radius: 3 * MM
            },
        ]
    );
}

#[test]
fn polylines_keep_their_bulges_as_arcs() {
    let quarter = (std::f64::consts::PI / 8.).tan();
    let minus_quarter = format!("{}", -quarter);
    let polyline: &[(i32, &str)] = &[
        (0, "LWPOLYLINE"),
        (8, "0"),
        (90, "4"),
        (70, "1"),
        (10, "0"),
        (20, "0"),
        (42, "1"),
        (10, "10"),
        (20, "0"),
        (10, "10"),
        (20, "10"),
        (42, &minus_quarter),
        (10, "0"),
        (20, "10"),
    ];
    let got = shapes(&file(Some(4), &[], &[polyline]), &Placing::default());
    // A half circle anticlockwise below the chord, then a quarter circle clockwise, sagging below its chord.
    let sag = 5. * std::f64::consts::SQRT_2 - 5.;
    assert_eq!(
        got,
        [
            ShapeKind::Arc(Arc3 {
                start: p(0., 0.),
                mid: p(5., 5.),
                end: p(10., 0.)
            }),
            ShapeKind::Line {
                start: p(10., 0.),
                end: p(10., -10.)
            },
            ShapeKind::Arc(Arc3 {
                start: p(10., -10.),
                mid: p(5., -(10. - sag)),
                end: p(0., -10.)
            }),
            ShapeKind::Line {
                start: p(0., -10.),
                end: p(0., 0.)
            },
        ]
    );
}

#[test]
fn a_quadratic_spline_becomes_one_exact_cubic_curve() {
    let spline: &[(i32, &str)] = &[
        (0, "SPLINE"),
        (8, "0"),
        (70, "8"),
        (71, "2"),
        (72, "6"),
        (73, "3"),
        (40, "0"),
        (40, "0"),
        (40, "0"),
        (40, "1"),
        (40, "1"),
        (40, "1"),
        (10, "0"),
        (20, "0"),
        (30, "0"),
        (10, "6"),
        (20, "12"),
        (30, "0"),
        (10, "12"),
        (20, "0"),
        (30, "0"),
    ];
    let got = shapes(&file(Some(4), &[], &[spline]), &Placing::default());
    assert_eq!(
        got,
        [ShapeKind::Bezier([p(0., 0.), p(4., -8.), p(8., -8.), p(12., 0.)])]
    );
}

#[test]
fn an_ellipse_stays_within_the_tolerance() {
    let ellipse: &[(i32, &str)] = &[
        (0, "ELLIPSE"),
        (8, "0"),
        (10, "0"),
        (20, "0"),
        (11, "40"),
        (21, "0"),
        (40, "0.5"),
        (41, "0"),
        (42, "6.283185307179586"),
    ];
    let got = shapes(&file(Some(4), &[], &[ellipse]), &Placing::default());
    assert!(got.len() >= 4);
    for kind in &got {
        let ShapeKind::Bezier(points) = kind else {
            panic!("not a curve: {kind:?}")
        };
        for i in 0..=20 {
            let t = f64::from(i) / 20.;
            let at = |k: usize| {
                let w = [
                    (1. - t).powi(3),
                    3. * t * (1. - t).powi(2),
                    3. * t * t * (1. - t),
                    t.powi(3),
                ];
                (0..4).map(|j| w[j] * [points[j].x, points[j].y][k] as f64).sum::<f64>()
            };
            let (x, y) = (at(0) / MM as f64, at(1) / MM as f64);
            // Distance from the ellipse along its normal, near enough: its level set divided by its gradient.
            let level = (x / 40.).powi(2) + (y / 20.).powi(2) - 1.;
            let gradient = ((2. * x / 1600.).powi(2) + (2. * y / 400.).powi(2)).sqrt();
            assert!((level / gradient).abs() < 0.001 + 1e-6, "{} mm off", level / gradient);
        }
    }
}

#[test]
fn a_block_is_moved_scaled_and_turned_where_it_is_inserted() {
    let block: &[(i32, &str)] = &[
        (0, "BLOCK"),
        (8, "0"),
        (2, "B"),
        (70, "0"),
        (10, "1"),
        (20, "1"),
        (0, "LINE"),
        (8, "0"),
        (10, "1"),
        (20, "1"),
        (11, "2"),
        (21, "1"),
        (0, "ENDBLK"),
    ];
    let insert: &[(i32, &str)] = &[
        (0, "INSERT"),
        (8, "0"),
        (2, "B"),
        (10, "10"),
        (20, "20"),
        (41, "2"),
        (42, "2"),
        (50, "90"),
    ];
    let got = shapes(&file(Some(4), &[block], &[insert]), &Placing::default());
    assert_eq!(got.len(), 1);
    let ShapeKind::Line { start, end } = got[0] else {
        panic!()
    };
    assert!(
        start.distance(p(10., -20.)) < 1. && end.distance(p(10., -22.)) < 1.,
        "{start:?} {end:?}"
    );
}

#[test]
fn units_come_from_the_file_unless_chosen_and_the_scale_and_offset_follow() {
    let inches = file(Some(1), &[], &[LINE]);
    let end = |placing: &Placing| match shapes(&inches, placing)[0].clone() {
        ShapeKind::Line { end, .. } => end,
        _ => panic!(),
    };
    assert_eq!(end(&Placing::default()), p(254., -127.));
    let chosen = Placing {
        unit: Some(units::CHOICES[0]),
        ..Placing::default()
    };
    assert_eq!(end(&chosen), p(10., -5.));
    let placed = Placing {
        unit: Some(units::CHOICES[3]),
        scale: 2.,
        offset: p(5., 5.),
        ..Placing::default()
    };
    assert_eq!(end(&placed), Point::new(mm(5.) + mm(0.508), mm(5.) - mm(0.254)));
    // A file that names no unit is in millimetres, as KiCad takes it.
    assert_eq!(end_of(&file(None, &[], &[LINE])), p(10., -5.));
}

fn end_of(bytes: &[u8]) -> Point {
    match &shapes(bytes, &Placing::default())[0] {
        ShapeKind::Line { end, .. } => *end,
        _ => panic!(),
    }
}

#[test]
fn widths_come_from_the_drawing_or_the_choice_and_texts_are_counted() {
    let heavy: &[(i32, &str)] = &[
        (0, "LINE"),
        (8, "0"),
        (370, "35"),
        (10, "0"),
        (20, "0"),
        (11, "1"),
        (21, "0"),
    ];
    let text: &[(i32, &str)] = &[(0, "TEXT"), (8, "0"), (10, "0"), (20, "0"), (40, "1"), (1, "Hello")];
    let drawing = Dxf::parse(&file(Some(4), &[], &[heavy, LINE, text])).unwrap();
    let placing = Placing {
        width: MM / 20,
        ..Placing::default()
    };
    let imported = drawing.place(&placing).unwrap();
    let widths: Vec<_> = imported.shapes.iter().map(|s| s.width).collect();
    assert_eq!(widths, [mm(0.35), MM / 20]);
    assert_eq!(imported.left_out.words().as_deref(), Some("1 texts"));
}

#[test]
fn a_bad_scale_and_a_bad_file_are_refused() {
    let drawing = Dxf::parse(&file(Some(4), &[], &[LINE])).unwrap();
    let zero = Placing {
        scale: 0.,
        ..Placing::default()
    };
    assert!(drawing.place(&zero).is_err());
    assert!(Dxf::parse(b"0\nSECTION\n2\nENTITIES\n0\nLINE\n10\nnot a number\n").is_err());
}

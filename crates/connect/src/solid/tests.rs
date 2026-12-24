use ecad_model::*;

use super::pads::copper;
use super::*;

/// Numbers that look random and are the same in every run.
fn rolls(mut seed: u64) -> impl FnMut(Nm) -> Nm {
    move |below| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed % below as u64) as Nm
    }
}

/// Places along a stroke, close together.
fn walk(stroke: &Stroke, arc: Option<Arc3>) -> Vec<Point> {
    match (stroke, arc) {
        (Stroke::Arc(_), Some(arc)) => {
            let whole = arc.length();
            let bow = Bow::new(&arc).unwrap();
            (0..=400).map(|i| bow.place(whole * i as f64 / 400.0)).collect()
        }
        (stroke, _) => {
            let (a, b) = stroke.ends();
            let on = |i: Nm| a + Point::new((b.x - a.x) * i / 400, (b.y - a.y) * i / 400);
            (0..=400).map(on).collect()
        }
    }
}

#[test]
fn gaps_match_a_walk_along_both_strokes() {
    let mut roll = rolls(7);
    let mut met = 0;
    for _ in 0..600 {
        let mut stroke = |is_arc: bool| {
            let mut point = || Point::new(roll(20_000), roll(20_000));
            let arc = Arc3 {
                start: point(),
                mid: point(),
                end: point(),
            };
            if is_arc {
                (Stroke::arc(&arc), Some(arc))
            } else {
                (Stroke::Line(arc.start, arc.end), None)
            }
        };
        for kinds in [(false, false), (false, true), (true, true)] {
            let ((a, arc_a), (b, arc_b)) = (stroke(kinds.0), stroke(kinds.1));
            // A nearly flat arc runs far outside the square, too far for the walk's steps.
            if [arc_a, arc_b].iter().flatten().any(|arc| arc.length() > 60_000.0) {
                continue;
            }
            let (walk_a, walk_b) = (walk(&a, arc_a), walk(&b, arc_b));
            let nearest = walk_a.iter().flat_map(|p| walk_b.iter().map(|q| p.distance(*q)));
            let nearest = nearest.fold(f64::MAX, f64::min);
            let gap = a.gap(b);
            // No two places are nearer than the gap, and the walk comes within half a step of it.
            assert!(
                gap <= nearest + 2.0 && nearest <= gap + 160.0,
                "{a:?} {b:?}: {gap} {nearest}"
            );
            assert!((gap - b.gap(a)).abs() < 0.001);
            met += usize::from(gap == 0.0);
        }
    }
    assert!((300..1500).contains(&met), "{met}");
}

#[test]
fn edges_that_only_just_meet_do_not_touch() {
    let line = |y: f64| Solid::line(Point::mm(0.0, y), Point::mm(5.0, y), mm(0.1) as f64);
    assert!(!line(0.0).touches(&line(0.2)));
    assert!(line(0.0).touches(&line(0.19999)));
    // Without width there is nothing round to miss by.
    let boxed = |x| {
        Solid::area(
            vec![drawn::corners(Point::mm(x, 0.0), Point::mm(x + 1.0, 1.0)).to_vec()],
            0.0,
        )
    };
    assert!(boxed(0.0).touches(&boxed(1.0)));
    assert!(!boxed(0.0).touches(&boxed(1.00001)));
}

/// Whether copper is there, for a pad 2 mm by 1 mm in a turned footprint. `at` is on the unturned pad.
fn is_copper(shape: PadShape, x: f64, y: f64) -> bool {
    let pad = Pad {
        number: "1".into(),
        kind: PadKind::Smd,
        shape,
        at: Point::mm(3.0, 0.0),
        angle: 120.0,
        size: (mm(2.0), mm(1.0)),
        offset: Point::mm(0.5, 0.0),
        drill: None,
        layers: LayerSet::default(),
        net: NetId::NONE,
        function: None,
        mask_margin: None,
        paste_margin: None,
        paste_ratio: None,
        clearance: None,
        joining: Default::default(),
        src: None,
    };
    let place = Placement {
        at: Point::mm(10.0, 20.0),
        angle: 90.0,
    };
    // Turned by 90 degrees, 3 mm to the right is 3 mm up.
    let hole = Point::mm(10.0, 17.0);
    let spot = Solid::disc(hole + (pad.offset + Point::mm(x, y)).rotated(120.0), 5.0);
    copper(&pad, &place).iter().any(|solid| solid.touches(&spot))
}

#[test]
fn pads_have_the_shape_they_are_drawn_with() {
    let square = |shape: fn() -> PadShape| {
        assert!(is_copper(shape(), 0.0, 0.0));
        assert!(is_copper(shape(), 0.0, 0.49) && !is_copper(shape(), 0.0, 0.51));
        // Whether it reaches into the corner, and to the middle of the short side.
        (is_copper(shape(), 0.99, 0.49), is_copper(shape(), 0.99, 0.0))
    };
    assert_eq!(square(|| PadShape::Rect), (true, true));
    assert_eq!(square(|| PadShape::Oval), (false, true));
    assert_eq!(square(|| PadShape::RoundRect { ratio: 0.25 }), (false, true));
    // The curve of a corner of 0.25 mm passes 0.073 mm from both sides.
    let round = || PadShape::RoundRect { ratio: 0.25 };
    assert!(is_copper(round(), 0.92, 0.42) && !is_copper(round(), 0.93, 0.43));

    // One corner cut, one side longer, and extra copper off to a side.
    let cut = || PadShape::Chamfered {
        ratio: 0.4,
        round: 0.0,
        corners: [true, false, false, false],
    };
    assert!(is_copper(cut(), -0.79, -0.3) && !is_copper(cut(), -0.81, -0.3));
    assert!(is_copper(cut(), 0.99, 0.49) && is_copper(cut(), 0.99, -0.49));
    let slanted = || PadShape::Trapezoid {
        delta: Point::mm(0.4, 0.0),
    };
    let [left, right] = [-0.99, 0.99].map(|x| is_copper(slanted(), x, 0.6));
    assert!(left != right, "one side is longer");
    let custom = || PadShape::Custom {
        rect: false,
        parts: vec![Shape {
            kind: ShapeKind::Line {
                start: Point::ZERO,
                end: Point::mm(0.0, 3.0),
            },
            width: mm(0.2),
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        }],
    };
    assert!(is_copper(custom(), 0.05, 3.0) && !is_copper(custom(), 0.15, 3.0));
}

#[test]
fn outlines_are_hollow_and_fills_keep_their_holes() {
    let at = |kind: ShapeKind, fill: Fill, x: f64, y: f64| {
        let shape = Shape {
            kind,
            width: mm(0.2),
            style: LineStyle::Solid,
            fill,
            layer: LayerId(0),
            net: NetId::NONE,
            src: None,
        };
        let mut solids = Vec::new();
        drawn::shape(&shape, &Placement::default(), &mut solids);
        let spot = Solid::disc(Point::mm(x, y), 5.0);
        solids.iter().any(|solid| solid.touches(&spot))
    };
    let circle = || ShapeKind::Circle {
        centre: Point::ZERO,
        radius: mm(2.0),
    };
    assert!(at(circle(), Fill::None, 0.0, 2.05) && !at(circle(), Fill::None, 0.0, 1.0));
    assert!(at(circle(), Fill::Solid, 0.0, 1.0) && !at(circle(), Fill::Solid, 0.0, 2.15));
    let round = || ShapeKind::Rect {
        a: Point::mm(4.0, 4.0),
        b: Point::ZERO,
        radius: mm(1.0),
    };
    // The curve of a corner of 1 mm passes 0.29 mm from both sides.
    assert!(at(round(), Fill::None, 0.29, 0.29) && !at(round(), Fill::None, 0.1, 0.1));
    assert!(at(round(), Fill::None, 2.0, 4.05) && !at(round(), Fill::None, 2.0, 2.0));
    assert!(at(round(), Fill::Solid, 2.0, 2.0) && !at(round(), Fill::Solid, 0.1, 0.1));
    let ring = |a: f64, b: f64| drawn::corners(Point::mm(a, a), Point::mm(b, b)).to_vec();
    let frame = || ShapeKind::Polygon(vec![ring(0.0, 10.0), ring(3.0, 7.0)]);
    assert!(at(frame(), Fill::Solid, 1.5, 5.0) && !at(frame(), Fill::Solid, 5.0, 5.0));
    let curve = [(0.0, 0.0), (0.0, 4.0), (4.0, 4.0), (4.0, 0.0)].map(|(x, y)| Point::mm(x, y));
    // Halfway, a curve is at an eighth of its ends and three eighths of the points between.
    assert!(at(ShapeKind::Bezier(curve), Fill::None, 2.0, 3.0));
}

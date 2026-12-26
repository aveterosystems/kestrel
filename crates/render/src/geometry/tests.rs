use ecad_model::*;

use super::*;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 2.0
}

#[test]
fn distances_are_right_for_each_solid() {
    let line = Solid::Line {
        a: Point::ZERO,
        b: Point::new(1000, 0),
        r: 100.0,
    };
    assert!(close(line.distance(Point::new(500, 300)), 200.0));
    assert!(close(line.distance(Point::new(1300, 400)), 400.0));
    let boxed = Solid::Box {
        c: Point::new(5000, 5000),
        half: (1000.0, 500.0),
        r: 200.0,
        angle: 90.0,
    };
    assert!(close(boxed.distance(Point::new(5000, 6200)), 200.0));
    assert!(close(boxed.distance(Point::new(5600, 5000)), 100.0));
    assert!(close(boxed.distance(Point::new(5000, 5000)), -500.0));
    let ring = Solid::Poly(vec![
        corners(&Rect::around([Point::ZERO, Point::new(1000, 1000)])).to_vec(),
    ]);
    assert!(close(ring.distance(Point::new(500, 900)), -100.0));
    assert!(close(ring.distance(Point::new(1300, 500)), 300.0));
}

#[test]
fn an_arc_is_measured_from_its_ends_past_its_sweep() {
    let r = MM as f64;
    for (mid, inside) in [
        (Point::mm(0.5f64.sqrt(), 0.5f64.sqrt()), true),
        (Point::mm(-(0.5f64.sqrt()), -(0.5f64.sqrt())), false),
    ] {
        let arc = Arc3 {
            start: Point::new(MM, 0),
            mid,
            end: Point::new(0, MM),
        };
        let [s] = Solid::arc(&arc, 1000.0).try_into().unwrap();
        let on = s.distance(Point::mm(0.5f64.sqrt(), 0.5f64.sqrt()));
        assert_eq!(on < 0.0, inside, "{on}");
        assert!(close(s.distance(Point::new(MM, 0)), -1000.0));
        let b = s.bounds();
        assert_eq!(b.min.x < -MM / 2, !inside);
        assert!(b.max.x as f64 >= r);
    }
}

#[test]
fn outlines_follow_the_solid() {
    let arc = Arc3 {
        start: Point::mm(1.0, 0.0),
        mid: Point::mm(0.0, -1.0),
        end: Point::mm(-1.0, 0.0),
    };
    let mut all = Solid::arc(&arc, 1e5);
    all.push(Solid::Line {
        a: Point::ZERO,
        b: Point::mm(3.0, 1.0),
        r: 2e5,
    });
    all.push(Solid::Box {
        c: Point::mm(1.0, 2.0),
        half: (5e5, 3e5),
        r: 1e5,
        angle: 30.0,
    });
    for s in all {
        for p in s.outline(1000).concat() {
            assert!(s.distance(p).abs() < 3.0, "{s:?} {p:?} {}", s.distance(p));
        }
    }
}

#[test]
fn hatching_stays_inside_and_skips_holes() {
    let square = |r: f64| corners(&Rect::around([Point::mm(-r, -r), Point::mm(r, r)])).to_vec();
    let rings = vec![square(5.0), square(2.0)];
    let lines = hatch_lines(&rings, &[1, -1], MM);
    assert!(lines.len() > 30);
    for (a, b) in lines {
        let mid = Point::new((a.x + b.x) / 2, (a.y + b.y) / 2);
        assert!(inside(mid, &rings));
        assert_eq!((b.y - a.y).abs(), (b.x - a.x).abs());
    }
}

#[test]
fn dashes_leave_gaps() {
    let mut s = Shape {
        kind: ShapeKind::Line {
            start: Point::ZERO,
            end: Point::mm(15.0, 0.0),
        },
        width: MM / 10,
        style: LineStyle::Dash,
        fill: Fill::None,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    let mut out = vec![];
    shape(&s, &Placement::default(), &mut out);
    assert_eq!(out.len(), 10);
    let on = |out: &[Solid], x: f64| out.iter().any(|s| s.distance(Point::mm(x, 0.0)) <= 0.0);
    assert!(on(&out, 0.5) && !on(&out, 1.3) && on(&out, 1.6));
    s.style = LineStyle::Solid;
    out.clear();
    shape(&s, &Placement::default(), &mut out);
    assert_eq!(out.len(), 1);
}

#[test]
fn a_margin_below_zero_makes_pads_of_any_shape_smaller() {
    let square = Shape {
        kind: ShapeKind::Rect {
            a: Point::mm(-1.0, -0.5),
            b: Point::mm(1.0, 0.5),
            radius: 0,
        },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::Solid,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    for shape in [
        PadShape::Rect,
        PadShape::Trapezoid { delta: Point::ZERO },
        PadShape::Chamfered {
            ratio: 0.0,
            round: 0.2,
            corners: [false; 4],
        },
        PadShape::Custom {
            rect: true,
            parts: vec![square],
        },
    ] {
        let one = Pad {
            size: (2 * MM, MM),
            shape,
            ..Default::default()
        };
        let solids = pad(&one, &Placement::default(), (-MM / 10, -MM / 10));
        let size = solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()));
        let off = (size.max - Point::mm(0.9, 0.4), size.min - Point::mm(-0.9, -0.4));
        let far = Point::ZERO.distance(off.0).max(Point::ZERO.distance(off.1));
        assert!(far < 3000.0, "{:?} {size:?}", one.shape);
    }
}

use ecad_model::*;

use super::*;

fn p(x: f64, y: f64) -> Point {
    Point::mm(x, y)
}

fn line(a: Point, b: Point, width: f64) -> Part {
    Part::new(Core::Line(a, b), width * 5e5)
}

/// Half a turn from (x+r, y) to (x-r, y) through (x, y+r).
fn half_circle(x: f64, y: f64, r: f64) -> Part {
    let arc = Arc3 {
        start: p(x + r, y),
        mid: p(x, y + r),
        end: p(x - r, y),
    };
    Part::arc(arc, 0.0)
}

fn apart(a: Part, b: Part) -> f64 {
    let (a, b) = (Outline::new(vec![a]), Outline::new(vec![b]));
    let there = a.nearest(&b, 1e12).unwrap().distance / 1e6;
    let back = b.nearest(&a, 1e12).unwrap().distance / 1e6;
    assert!((there - back).abs() < 1e-5, "{there} one way and {back} the other");
    there
}

fn square(x: f64, y: f64, side: f64) -> Vec<Point> {
    vec![p(x, y), p(x + side, y), p(x + side, y + side), p(x, y + side)]
}

#[test]
fn distances_agree_with_what_can_be_worked_out_by_hand() {
    let dot = |x, y, r: f64| Part::new(Core::Point(p(x, y)), r * 1e6);
    let cases = [
        (dot(0.0, 0.0, 1.0), dot(5.0, 0.0, 1.5), 2.5),
        (line(p(0.0, 0.0), p(10.0, 0.0), 1.0), dot(5.0, 3.0, 0.5), 2.0),
        (
            line(p(0.0, 0.0), p(10.0, 0.0), 0.0),
            line(p(5.0, -1.0), p(5.0, 1.0), 0.0),
            0.0,
        ),
        (
            line(p(0.0, 0.0), p(10.0, 0.0), 0.2),
            line(p(12.0, 0.0), p(12.0, 9.0), 0.2),
            1.8,
        ),
        // Below the ends of the half circle its nearest place is an end, above it is the bow.
        (half_circle(0.0, 0.0, 5.0), dot(0.0, 8.0, 0.0), 3.0),
        (half_circle(0.0, 0.0, 5.0), dot(5.0, -2.0, 0.0), 2.0),
        (half_circle(0.0, 0.0, 5.0), line(p(-9.0, 7.0), p(9.0, 7.0), 0.0), 2.0),
        (half_circle(0.0, 0.0, 5.0), line(p(0.0, 0.0), p(0.0, 9.0), 0.0), 0.0),
        (half_circle(0.0, 0.0, 5.0), half_circle(0.0, 0.0, 3.0), 2.0),
        (half_circle(0.0, 0.0, 5.0), half_circle(4.0, 0.0, 5.0), 0.0),
        (Part::area(vec![square(0.0, 0.0, 4.0)], 0.0), dot(6.0, 2.0, 0.5), 1.5),
        (Part::area(vec![square(0.0, 0.0, 4.0)], 0.0), dot(2.0, 2.0, 0.0), 0.0),
        // Inside a hole of the area.
        (
            Part::area(vec![square(0.0, 0.0, 9.0), square(2.0, 2.0, 5.0)], 0.0),
            dot(4.0, 4.0, 0.5),
            1.5,
        ),
        (
            Part::area(vec![square(0.0, 0.0, 4.0)], 0.0),
            Part::area(vec![square(5.0, 0.0, 4.0)], 2e5),
            0.8,
        ),
        (
            Part::area(vec![square(0.0, 0.0, 9.0)], 0.0),
            Part::area(vec![square(3.0, 3.0, 1.0)], 0.0),
            0.0,
        ),
    ];
    for (n, (a, b, want)) in cases.into_iter().enumerate() {
        let got = apart(a, b);
        assert!((got - want).abs() < 1e-5, "case {n}: {got} instead of {want}");
    }
}

/// A ring with many short sides, where the tree has several levels.
fn gear(x: f64, y: f64, teeth: usize) -> Vec<Point> {
    let corner = |n: usize| {
        let angle = n as f64 / teeth as f64 * std::f64::consts::TAU;
        let radius = if n.is_multiple_of(2) { 5.0 } else { 4.0 };
        p(x + radius * angle.cos(), y + radius * angle.sin())
    };
    (0..teeth).map(corner).collect()
}

#[test]
fn the_tree_finds_the_same_as_asking_every_side() {
    let ring = gear(0.0, 0.0, 700);
    let area = Area::new(vec![ring.clone()]);
    for step in 0..200 {
        let angle = step as f64 * 0.7;
        let from = p(step as f64 * 0.04 * angle.cos(), step as f64 * 0.04 * angle.sin());
        let sides = ring.iter().zip(ring.iter().cycle().skip(1));
        let crossed = sides.clone().filter(|(a, b)| {
            (a.y > from.y) != (b.y > from.y) && {
                let along = (from.y - a.y) as f64 / (b.y - a.y) as f64;
                a.x as f64 + along * (b.x - a.x) as f64 > from.x as f64
            }
        });
        let inside = crossed.count() % 2 == 1;
        assert_eq!(area.contains(from), inside, "{from:?}");
        let nearest = sides.map(|(&a, &b)| from.distance(distance::on_line(from, a, b)));
        let want = if inside { 0.0 } else { nearest.fold(f64::MAX, f64::min) };
        let got = apart(Part::area(vec![ring.clone()], 0.0), Part::new(Core::Point(from), 0.0)) * 1e6;
        assert!((got - want).abs() < 2.0, "{got} instead of {want}");
    }
}

#[test]
fn what_is_near_a_place_stays_as_it_is_with_fewer_sides() {
    let area = Area::new(vec![gear(0.0, 0.0, 700)]);
    let place = Rect::around([p(3.0, -1.0), p(6.0, 1.0)]);
    let near = Area::new(area.near(&place));
    assert!(near.rings()[0].len() < 300, "{}", near.rings()[0].len());
    for step in 0..900 {
        let at = p(3.0 + (step % 30) as f64 * 0.1, -1.0 + (step / 30) as f64 * 0.066);
        assert_eq!(near.contains(at), area.contains(at), "{at:?}");
    }
}

#[test]
fn a_shrunk_area_lets_go_of_what_only_touches_it() {
    let ring = Area::new(vec![square(0.0, 0.0, 10.0), square(4.0, 4.0, 2.0)]);
    let smaller = ring.shrunk(500);
    assert_eq!(smaller.bounds().min, Point::new(500, 500));
    // The hole grows, whichever way round it is written.
    assert!(ring.contains(Point::new(3_999_900, 5_000_000)));
    assert!(!smaller.contains(Point::new(3_999_900, 5_000_000)));
    let mut turned = square(4.0, 4.0, 2.0);
    turned.reverse();
    let other = Area::new(vec![square(0.0, 0.0, 10.0), turned]).shrunk(500);
    assert!(!other.contains(Point::new(3_999_900, 5_000_000)));
}

fn pad_with(shape: PadShape, size: (f64, f64), angle: f64) -> Pad {
    Pad {
        number: "1".into(),
        kind: PadKind::Smd,
        shape,
        at: p(1.0, 0.0),
        angle,
        size: (mm(size.0), mm(size.1)),
        layers: LayerSet(1),
        net: NetId::NONE,
        ..Pad::default()
    }
}

#[test]
fn pads_reach_as_far_as_they_should() {
    let place = Placement {
        at: p(10.0, 10.0),
        angle: 0.0,
    };
    let reach = |shape: PadShape, size, angle, to: Point| {
        let pad = Outline::new(pad(&pad_with(shape, size, angle), &place, 0));
        let to = Outline::new(vec![Part::new(Core::Point(to), 0.0)]);
        pad.nearest(&to, 1e12).unwrap().distance / 1e6
    };
    let corner = p(12.0, 10.5);
    assert_eq!(reach(PadShape::Rect, (2.0, 1.0), 0.0, corner), 0.0);
    // The nearest place of a rounded corner lies on the way to the middle of its round.
    let round = 0.5 * 2f64.sqrt() - 0.5;
    assert!((reach(PadShape::Oval, (2.0, 1.0), 0.0, corner) - round).abs() < 1e-5);
    let quarter = PadShape::RoundRect { ratio: 0.25 };
    assert!((reach(quarter, (2.0, 1.0), 0.0, corner) - round / 2.0).abs() < 1e-5);
    let cut = PadShape::Chamfered {
        ratio: 0.2,
        round: 0.0,
        corners: [false, false, true, false],
    };
    assert!((reach(cut.clone(), (2.0, 1.0), 0.0, corner) - 0.02f64.sqrt()).abs() < 1e-5);
    assert_eq!(reach(cut, (2.0, 1.0), 0.0, p(12.0, 9.5)), 0.0);
    // Turned by a quarter it is one wide and two high.
    assert!((reach(PadShape::Rect, (2.0, 1.0), 90.0, p(12.0, 10.0)) - 0.5).abs() < 1e-9);
}

#[test]
fn an_unfilled_box_with_round_corners_is_hollow() {
    let mut shape = Shape {
        kind: ShapeKind::Rect {
            a: p(0.0, 0.0),
            b: p(10.0, 6.0),
            radius: mm(1.0),
        },
        width: 0,
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    };
    let middle = Part::new(Core::Point(p(5.0, 3.0)), 0.0);
    let corner = || Part::new(Core::Point(p(0.0, 0.0)), 0.0);
    let to = |shape: &Shape, part: Part| {
        let outline = Outline::new(drawing(shape, &Placement::default()));
        outline.nearest(&Outline::new(vec![part]), 1e12).unwrap().distance / 1e6
    };
    let round = 2f64.sqrt() - 1.0;
    assert!((to(&shape, middle.clone()) - 3.0).abs() < 1e-5);
    assert!((to(&shape, corner()) - round).abs() < 1e-5);
    shape.fill = Fill::Solid;
    assert_eq!(to(&shape, middle), 0.0);
    assert!((to(&shape, corner()) - round).abs() < 1e-5);
}

fn drawn(kind: ShapeKind) -> Shape {
    Shape {
        kind,
        width: mm(0.1),
        style: LineStyle::Solid,
        fill: Fill::None,
        layer: LayerId(0),
        net: NetId::NONE,
        src: None,
    }
}

fn lines(points: &[(f64, f64)]) -> Vec<Shape> {
    let line = |w: &[(f64, f64)]| {
        drawn(ShapeKind::Line {
            start: p(w[0].0, w[0].1),
            end: p(w[1].0, w[1].1),
        })
    };
    points.windows(2).map(line).collect()
}

fn closed(shapes: &[Shape]) -> Rings {
    let placed: Vec<_> = shapes.iter().map(|s| (s, Placement::default())).collect();
    close(&placed, mm(0.02))
}

#[test]
fn loose_lines_become_rings_whatever_their_order_and_direction() {
    let mut shapes = lines(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0), (0.01, 0.0)]);
    shapes.swap(0, 2);
    if let ShapeKind::Line { start, end } = &mut shapes[1].kind {
        std::mem::swap(start, end);
    }
    shapes.push(drawn(ShapeKind::Circle {
        centre: p(2.0, 1.5),
        radius: mm(1.0),
    }));
    let found = closed(&shapes);
    assert_eq!((found.rings.len(), found.faults.as_slice()), (2, &[][..]));
    let area = Area::new(found.rings);
    assert!(area.contains(p(0.5, 0.5)) && !area.contains(p(2.0, 1.5)) && !area.contains(p(5.0, 1.0)));
}

#[test]
fn an_outline_drawn_twice_is_one_ring() {
    let corners = [(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0), (0.0, 0.0)];
    let mut shapes = lines(&corners);
    shapes.extend(lines(&corners.map(|(x, y)| (x, y + 0.000_01))));
    let found = closed(&shapes);
    assert_eq!((found.rings.len(), found.faults.as_slice()), (1, &[][..]));
}

#[test]
fn gaps_and_crossings_are_told_with_the_drawings_that_make_them() {
    let gap = closed(&lines(&[(0.0, 0.0), (4.0, 0.0), (4.0, 3.0), (0.0, 3.0), (0.0, 0.1)]));
    assert!(gap.rings.is_empty());
    assert_eq!(gap.faults.len(), 1);
    let fault = gap.faults[0];
    assert_eq!(
        (fault.kind, fault.shapes, fault.at),
        (RingFaultKind::Open, (0, 3), p(0.0, 0.05))
    );

    let bow = closed(&lines(&[(0.0, 0.0), (4.0, 4.0), (4.0, 0.0), (0.0, 4.0), (0.0, 0.0)]));
    assert_eq!(bow.faults.len(), 1);
    let fault = bow.faults[0];
    assert_eq!(
        (fault.kind, fault.shapes, fault.at),
        (RingFaultKind::Crossing, (0, 2), p(2.0, 2.0))
    );
}

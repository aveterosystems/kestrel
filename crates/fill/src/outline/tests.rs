use std::f64::consts::PI;

use ecad_model::{Arc3, MM, Nm, Point};

use super::*;

fn area(ring: &Ring) -> f64 {
    let next = ring.iter().cycle().skip(1);
    let twice: f64 = ring.iter().zip(next).map(|(a, b)| (a.x * b.y - b.x * a.y) as f64).sum();
    twice.abs() / 2.0
}

/// The nearest and furthest the outline comes to a point, corners and sides.
fn range(ring: &Ring, from: Point) -> (f64, f64) {
    let next = ring.iter().cycle().skip(1);
    let sides = ring.iter().zip(next).map(|(&a, &b)| {
        let (d, q) = (b - a, from - a);
        let along = (d.x * q.x + d.y * q.y) as f64 / ((d.x * d.x + d.y * d.y) as f64).max(1.0);
        let along = along.clamp(0.0, 1.0);
        (q.x as f64 - along * d.x as f64).hypot(q.y as f64 - along * d.y as f64)
    });
    let near = sides.fold(f64::MAX, f64::min);
    (near, ring.iter().map(|p| p.distance(from)).fold(0.0, f64::max))
}

#[test]
fn circles_hold_the_real_one() {
    let centre = Point::mm(100.0, 50.0);
    for radius in [20_000, 250_000, 3 * MM] {
        let (near, far) = range(&circle(centre, radius as f64, 0), centre);
        assert!(near >= radius as f64 - 1.5, "{radius}: {near}");
        assert!(far <= (radius + 2 * TOLERANCE) as f64, "{radius}: {far}");
        let (_, far) = range(&circle_inside(centre, radius as f64), centre);
        assert!(far <= radius as f64 + 1.0);
    }
}

#[test]
fn lines_are_exactly_as_wide_as_they_should_be() {
    let (a, b) = (Point::ZERO, Point::mm(10.0, 0.0));
    let ring = line_stroke(a, b, 100_000.0, 0);
    let high = ring.iter().map(|p| p.y).max();
    assert_eq!((high, ring.iter().map(|p| p.y).min()), (Some(100_000), Some(-100_000)));
    let exact = 10.0 * 0.2 + PI * 0.01;
    assert!((area(&ring) / 1e12 - exact).abs() < 0.001);
    let turned = line_stroke(a, Point::mm(3.0, -4.0), 100_000.0, 0);
    assert!((area(&turned) / 1e12 - (5.0 * 0.2 + PI * 0.01)).abs() < 0.001);
}

#[test]
fn arcs_keep_their_width() {
    let r = 5 * MM;
    let half = |sign: Nm| Arc3 {
        start: Point::new(r, 0),
        mid: Point::new(0, sign * r),
        end: Point::new(-r, 0),
    };
    for arc in [half(1), half(-1)] {
        let ring = arc_stroke(&arc, 0.5e6);
        let exact = PI * 5.0 * 1.0 + PI * 0.25;
        // Never less than the real thing, and at most 5 µm more all the way round.
        let more = area(&ring) / 1e12 - exact;
        assert!((0.0..0.1).contains(&more), "{more}");
    }
}

#[test]
fn grown_boxes_keep_their_distance() {
    let sharp = BoxShape {
        size: (2 * MM, MM),
        radius: 0,
        cuts: [0; 4],
    };
    let still = grown_box(&sharp, 0);
    assert_eq!(still.len(), 4);
    let grown = grown_box(&sharp, 200_000);
    let exact = 2.0 + 2.0 * 0.2 * 3.0 + PI * 0.04;
    let found = area(&grown) / 1e12;
    assert!(found >= exact && found < exact + 0.003, "{found} {exact}");
    // From a corner, the outline is the clearance away in every direction outside the box.
    let corner = Point::new(MM, MM / 2);
    for p in grown.iter().filter(|p| p.x > corner.x && p.y > corner.y) {
        let d = p.distance(corner);
        assert!((199_999.0..210_000.0).contains(&d), "{d}");
    }
}

#[test]
fn round_corners_of_every_size_keep_their_distance() {
    let half = (MM, MM / 2);
    for radius in (0..=10).map(|n| n * MM / 20) {
        for grow in (1..=40).map(|n| n * 25_300) {
            let shape = BoxShape {
                size: (2 * half.0, 2 * half.1),
                radius,
                cuts: [0; 4],
            };
            // The outline has to stay this far from the middle of every round corner.
            let wanted = (radius + grow) as f64;
            let middle = Point::new(half.0 - radius, half.1 - radius);
            for middle in [
                middle,
                -middle,
                Point::new(-middle.x, middle.y),
                Point::new(middle.x, -middle.y),
            ] {
                let (near, _) = range(&grown_box(&shape, grow), middle);
                assert!((near - wanted).abs() < 2.0, "{radius} {grow}: {near} is not {wanted}");
            }
        }
    }
}

#[test]
fn round_and_cut_corners_take_away_what_they_should() {
    let shape = |radius, cuts| BoxShape {
        size: (2 * MM, MM),
        radius,
        cuts,
    };
    let round = area(&grown_box(&shape(MM / 4, [0; 4]), 0)) / 1e12;
    assert!((round - (2.0 - (4.0 - PI) * 0.0625)).abs() < 0.003, "{round}");
    let cut = area(&grown_box(&shape(0, [MM / 4, 0, 0, 0]), 0)) / 1e12;
    assert!((cut - (2.0 - 0.25 * 0.25 / 2.0)).abs() < 1e-6, "{cut}");
    // Four cuts of half the shorter side meet in the middle of the ends.
    let hexagon = grown_box(&shape(0, [MM / 2; 4]), 0);
    assert_eq!(hexagon.len(), 6);
}

#[test]
fn trapezoids_lean_the_right_way() {
    let ring = grown_trapezoid((2 * MM, MM), Point::new(200_000, 0), 0);
    let tall = |x: Nm| ring.iter().filter(|p| p.x == x).map(|p| p.y.abs()).max();
    assert_eq!((tall(-MM), tall(MM)), (Some(600_000), Some(400_000)));
}

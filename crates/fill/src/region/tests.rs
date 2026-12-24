use std::f64::consts::PI;

use ecad_model::Point;

use super::*;
use crate::outline::{TOLERANCE, circle};

fn square(x: i64, y: i64, side: i64) -> Ring {
    [(0, 0), (side, 0), (side, side), (0, side)]
        .map(|(a, b)| Point::new(x + a, y + b))
        .to_vec()
}

fn with_hole() -> Region {
    Region::union(&[square(0, 0, 10_000_000)]).without(&[square(2_000_000, 3_000_000, 4_000_000)])
}

#[test]
fn a_hole_takes_its_area_away() {
    assert_eq!(with_hole().area(), 1e14 - 1.6e13);
}

#[test]
fn rings_of_either_turn_add_up() {
    let mut other = square(5_000_000, 0, 10_000_000);
    other.reverse();
    let joined = Region::union(&turned_out([square(0, 0, 10_000_000), other]));
    assert_eq!((joined.rings.len(), joined.area()), (1, 1.5e14));
}

#[test]
fn growing_rounds_corners_and_shrinking_undoes_it() {
    let start = Region::union(&[square(0, 0, 10_000_000)]);
    let grown = start.grown(1_000_000, Corner::Round, TOLERANCE);
    let exact = 1e14 + 4e13 + PI * 1e12;
    assert!(
        (grown.area() - exact).abs() < 4.0 * 1.6e6 * 5e3 * 2.0,
        "{}",
        grown.area() - exact
    );
    let back = grown.grown(-1_000_000, Corner::Cut, TOLERANCE);
    assert!((back.area() - 1e14).abs() < 1e11);
}

#[test]
fn holes_go_with_the_outline_round_them() {
    // An island with a hole of its own inside the hole of another.
    let outer = Region::union(&[square(0, 0, 20_000_000)]).without(&[square(2_000_000, 2_000_000, 16_000_000)]);
    let inner = Region::union(&[square(5_000_000, 5_000_000, 8_000_000)]);
    let both = outer.with(&inner.without(&[square(7_000_000, 7_000_000, 2_000_000)]));
    let mut areas: Vec<f64> = both
        .pieces()
        .iter()
        .map(|p| {
            assert_eq!(p.rings.len(), 2);
            p.rings.iter().map(|r| ring_area(r)).sum()
        })
        .collect();
    areas.sort_by(f64::total_cmp);
    assert_eq!(areas, [6e13, 1.44e14]);
}

#[test]
fn a_piece_cut_open_is_one_ring_of_the_same_area() {
    let holes = [
        square(1_000_000, 1_000_000, 2_000_000),
        square(5_000_000, 1_500_000, 2_000_000),
        square(1_000_000, 5_000_000, 1_000_000),
        circle(Point::new(6_000_000, 6_000_000), 1_200_000.0, 0),
    ];
    let region = Region::union(&[square(0, 0, 10_000_000)]).without(&holes);
    let pieces = region.pieces();
    assert_eq!((pieces.len(), pieces[0].rings.len()), (1, 5));
    let ring = cut_open(&pieces[0]);
    assert_eq!(ring_area(&ring), region.area());
    // Two new points for the cut, and the corner of the hole a second time.
    let corners: usize = region.rings.iter().map(Vec::len).sum();
    assert_eq!(ring.len(), corners + 3 * 4);
    // Filling it again gives the same copper, so the walk never leaves it.
    let again = Region::union(&[ring]);
    assert_eq!(again.area(), region.area());
}

#[test]
fn a_neck_just_wide_enough_is_kept() {
    // Two diamonds whose tips are 0.1 mm apart.
    let diamond = |x: i64| {
        [(-1, 0), (0, -1), (1, 0), (0, 1)]
            .map(|(a, b)| Point::new(x + a * 1_000_000, b * 1_000_000))
            .to_vec()
    };
    let apart = Region {
        rings: vec![diamond(0), diamond(2_100_000)],
    };
    let joined = |reach| apart.bridged(reach).grown(20_000, Corner::Round, TOLERANCE).rings.len();
    assert_eq!((joined(90_000), joined(110_000)), (2, 1));
}

#[test]
fn a_blunt_end_is_not_bridged_to_itself() {
    let blunt = [
        (-1_000_000, 0),
        (0, -10_000),
        (6_000, -5_000),
        (6_000, 5_000),
        (0, 10_000),
    ];
    let region = Region {
        rings: vec![blunt.map(|(x, y)| Point::new(x, y)).to_vec()],
    };
    assert_eq!(region.bridged(100_000).rings, region.rings);
}

#[test]
fn smoothing_takes_the_right_area_off() {
    let start = Region::union(&[square(0, 0, 10_000_000)]);
    assert_eq!(start.chamfered(1_000_000).area(), 1e14 - 2e12);
    let missing = 1e14 - start.filleted(1_000_000, 100).area();
    assert!((missing - (4.0 - PI) * 1e12).abs() < 1e9, "{missing}");
    // A radius that does not fit leaves a circle.
    let round = start.filleted(90_000_000, 100).area();
    assert!((round - PI * 2.5e13).abs() < 1e10, "{round}");
}

#[test]
fn points_are_found_on_copper_and_in_holes() {
    let region = with_hole();
    let find = Locator::new(&region.rings);
    let on = |x, y| find.contains(Point::new(x, y));
    assert!(on(1_000_000, 5_000_000) && on(9_999_999, 1));
    assert!(!on(4_000_000, 5_000_000) && !on(-1, 5_000_000) && !on(5_000_000, 10_000_001));
    let near = |x, reach| find.touches(Point::new(x, 5_000_000), reach);
    assert!(near(2_000_100, 100.0) && !near(2_000_100, 99.0));
    assert!(near(10_000_100, 100.0) && !near(10_000_100, 99.0));
}

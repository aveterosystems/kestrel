//! What the ways of a net join, and which places are in an area.

use ecad_model::{LayerId, NetId, Point, Rect, mm};

use super::brushes::Own;
use super::grid::{Grid, Place};
use super::pieces::{groups, trim};
use super::pours::{Pours, rows};
use super::prices::Prices;
use super::task::{Line, Piece};
use super::way::{Step, Way};

/// Two layers of 10 by 10 mm.
fn grid() -> Grid {
    let bounds = Rect::around([Point::default(), Point::new(mm(10.0), mm(10.0))]);
    Grid::new(bounds, 0, &[], vec![LayerId(0), LayerId(31)])
}

fn way(grid: &Grid, steps: &[(usize, i32, i32)]) -> Way {
    let steps = steps.iter().map(|&(layer, x, y)| grid.place(layer, x, y));
    Way(steps.map(|place| Step::new(place, false)).collect())
}

/// A net with a piece at each of some places.
fn line(places: &[Place]) -> Line {
    let piece = |&place| Piece {
        has_pad: true,
        places: vec![place],
        ..Piece::default()
    };
    Line {
        own: Own {
            net: NetId(1),
            wide: 0,
            narrow: None,
            via: 0,
            small_via: None,
        },
        pieces: places.iter().map(piece).collect(),
        narrow: Vec::new(),
        priority: 0,
        spread: 0,
    }
}

#[test]
fn ways_join_the_pieces_that_they_end_on_and_each_other() {
    let grid = grid();
    let at = |x, y| grid.place(0, x, y);
    let line = line(&[at(1, 1), at(4, 1), at(3, 4), at(9, 9)]);
    // The second branches off the middle of the first.
    let ways = [
        way(&grid, &[(0, 1, 1), (0, 2, 1), (0, 3, 1), (0, 4, 1)]),
        way(&grid, &[(0, 3, 1), (0, 3, 2), (0, 3, 3), (0, 3, 4)]),
    ];
    let groups = groups(&line, &ways, &Pours::default());
    let pieces: Vec<_> = groups.iter().map(|group| group.pieces.clone()).collect();
    assert_eq!(pieces, [vec![0, 1, 2], vec![3]]);
    assert_eq!(groups[0].ways, [0, 1]);
}

#[test]
fn ends_that_lead_to_nothing_are_cut_off() {
    let grid = grid();
    let line = line(&[grid.place(0, 1, 1), grid.place(0, 3, 1)]);
    let mut ways = vec![
        way(&grid, &[(0, 1, 1), (0, 2, 1), (0, 3, 1), (0, 4, 1), (0, 5, 1)]),
        // It hung on what is cut off, so it goes as well.
        way(&grid, &[(0, 5, 1), (0, 6, 1), (0, 7, 1)]),
    ];
    trim(&line, &mut ways, &Pours::default());
    assert_eq!(ways, [way(&grid, &[(0, 1, 1), (0, 2, 1), (0, 3, 1)])]);
}

#[test]
fn a_way_costs_its_length_its_turns_and_its_vias() {
    let grid = grid();
    let prices = Prices {
        via: 10.0,
        layers: vec![1.0, 2.0],
        turn: 0.5,
        narrow: 2.0,
        change: 6.0,
    };
    // Two steps, a turn and a slanted step, a via, and a step on the dearer layer.
    let way = way(
        &grid,
        &[(0, 1, 1), (0, 2, 1), (0, 3, 1), (0, 4, 2), (1, 4, 2), (1, 5, 2)],
    );
    let price = 2.0 + 0.5 + std::f32::consts::SQRT_2 + 10.0 + 2.0;
    assert!((prices.of(&way, &grid) - price).abs() < 1e-4);

    // Down through a small via, narrow for a step, and wide again.
    let at = |layer, x, y, is_narrow| Step::new(grid.place(layer, x, y), is_narrow);
    let steps = [
        at(0, 1, 1, true),
        at(1, 1, 1, true).through_small(),
        at(1, 2, 1, true),
        at(1, 2, 1, false),
    ];
    let price = (10.0 + 6.0) + 2.0 * 2.0 + 6.0;
    assert!((prices.of(&Way(steps.to_vec()), &grid) - price).abs() < 1e-4);
}

#[test]
fn an_area_has_the_places_inside_its_outline() {
    let grid = grid();
    // A U that is open to the top.
    let ring = [
        (1., 1.),
        (3., 1.),
        (3., 7.),
        (7., 7.),
        (7., 1.),
        (9., 1.),
        (9., 9.),
        (1., 9.),
    ];
    let ring = ring.map(|(x, y)| Point::new(mm(x), mm(y)));
    let mut inside = std::collections::HashSet::new();
    rows(&grid, &ring, |x, y| assert!(inside.insert((x, y))));
    let is_in = |x: f64, y: f64| {
        let window = grid.window(Rect::around([Point::new(mm(x), mm(y))]));
        inside.contains(&(window.left, window.top))
    };
    assert!(is_in(2.0, 5.0) && is_in(8.0, 5.0) && is_in(5.0, 8.0));
    assert!(!is_in(5.0, 5.0) && !is_in(0.5, 5.0) && !is_in(5.0, 9.5));
}

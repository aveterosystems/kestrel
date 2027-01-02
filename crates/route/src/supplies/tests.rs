//! Areas for the supplies of small boards: 40 mm by 20 mm, with parts of one or two pads.

use std::sync::Arc;

use ecad_model::{Board, DesignSettings, Footprint, LayerId, NetId, Pad, Point, Polygon, Property, mm};
use ecad_rules::Rules;
use ecad_rules::shape::{Area, Strokes, twice_area};

use super::cells::Cells;
use super::free::Layout;
use super::plan::Plan;
use super::{SupplyArea, SupplyNet, SupplyRoom, supply_areas};
use crate::{sketch, world::World};

const SUPPLY: u32 = 1;
const OTHER: u32 = 2;
const GROUND: u32 = 3;

/// A part with pads of 1 mm by 1 mm for some nets, 2 mm apart from top to bottom.
fn part(reference: &str, place: sketch::At, nets: &[u32]) -> Arc<Footprint> {
    let pad = |(n, &net): (usize, &u32)| Pad {
        number: (n + 1).to_string().into(),
        ..sketch::pad(net, (0., 2. * n as f64))
    };
    let reference = Property {
        name: "Reference".into(),
        value: reference.into(),
        text: None,
    };
    Arc::new(Footprint {
        properties: vec![reference],
        ..sketch::part(place, nets.iter().enumerate().map(pad).collect())
    })
}

fn board(parts: Vec<Arc<Footprint>>) -> Board {
    Board {
        footprints: Arc::new(parts),
        ..sketch::board(2, 3)
    }
}

/// A supply of `amps` from the first pad of the first part to the first pad of each other part that has it.
fn supply(board: &Board, amps: f64) -> SupplyNet {
    let parts = (0..).zip(board.footprints.iter());
    let on_it = parts.filter(|(_, part)| part.pads[0].net == NetId(SUPPLY));
    SupplyNet {
        net: NetId(SUPPLY),
        amps,
        carrying: on_it.map(|(part, _)| (part, 0)).collect(),
    }
}

fn corners(from: sketch::At, to: sketch::At) -> Polygon {
    vec![[from, (to.0, from.1), to, (from.0, to.1)].map(sketch::at).to_vec()]
}

fn world(board: &Board) -> World {
    let rules = Rules::new(board, &DesignSettings::default(), |_, _, _| Strokes::default());
    World::new(Arc::new(rules))
}

fn areas(board: &Board, nets: &[SupplyNet], keep_off: &[Polygon]) -> Vec<Option<SupplyArea>> {
    let world = world(board);
    let room = SupplyRoom {
        layer: LayerId(0),
        over_all: &corners((0., 0.), (40., 20.)),
        keep_off,
        clearance: mm(0.2),
    };
    supply_areas(&world, &room, nets)
}

/// The area of the one supply of a board.
fn area(board: &Board, amps: f64) -> Option<SupplyArea> {
    areas(board, &[supply(board, amps)], &[]).remove(0)
}

fn has(area: &SupplyArea, place: sketch::At) -> bool {
    Area::new(area.outline.clone()).contains(sketch::at(place))
}

/// In square millimetres.
fn size(area: &SupplyArea) -> f64 {
    twice_area(&area.outline[0]).abs() / 2e12
}

/// How wide the area is there, from top to bottom, in steps of 0.1 mm.
fn width_at(area: &SupplyArea, x: f64) -> f64 {
    (0..200).filter(|n| has(area, (x, f64::from(*n) * 0.1 + 0.05))).count() as f64 / 10.
}

#[test]
fn an_area_is_one_even_strip_on_the_grid_where_nothing_is_in_the_way() {
    let board = board(vec![
        part("J1", (5., 10.), &[SUPPLY]),
        part("U1", (35., 10.), &[SUPPLY]),
    ]);
    let area = area(&board, 0.5).unwrap();
    assert!(has(&area, (5., 10.)) && has(&area, (35., 10.)));
    let on_grid = |at: &Point| at.x % mm(0.5) == 0 && at.y % mm(0.5) == 0;
    assert!(area.outline[0].iter().all(on_grid));
    assert_eq!(area.outline[0].len(), 4, "a plain box: {:?}", area.outline);
    assert!((1.5..=3.).contains(&width_at(&area, 20.)), "{}", width_at(&area, 20.));
}

#[test]
fn more_current_makes_it_wider() {
    let board = board(vec![
        part("J1", (5., 10.), &[SUPPLY]),
        part("U1", (35., 10.), &[SUPPLY]),
    ]);
    let width = |amps| width_at(&area(&board, amps).unwrap(), 20.);
    assert!(width(4.) > width(0.5) + 1., "{} and {}", width(4.), width(0.5));
    assert_eq!((width(5.), width(6.)), (6., 6.), "no wider than is useful");
    assert!(width(12.) > 9., "but as wide as it has to be: {}", width(12.));
}

#[test]
fn it_goes_round_the_pads_of_others_and_keeps_its_least_width() {
    let wall = [8., 12.].map(|y| part("U2", (20., y), &[OTHER, OTHER]));
    let ends = [part("J1", (5., 10.), &[SUPPLY]), part("U1", (35., 10.), &[SUPPLY])];
    let board = board(ends.into_iter().chain(wall).collect());
    let area = area(&board, 2.).unwrap();
    for y in [8., 10., 12., 14.] {
        for (dx, dy) in [(0., 0.), (0.69, 0.), (0., 0.69), (-0.69, 0.), (0., -0.69)] {
            assert!(!has(&area, (20. + dx, y + dy)), "too close to the pad at {y}");
        }
    }
    // 2 A need 0.78 mm of 35 µm copper by IPC-2221B.
    let narrowest = (60..340).map(|x| width_at(&area, f64::from(x) / 10.));
    assert!(narrowest.fold(f64::MAX, f64::min) >= 0.9);
}

#[test]
fn a_long_way_round_is_left_to_tracks() {
    let wall = (0..9).map(|n| part("U2", (20., 1.5 + 2. * f64::from(n)), &[OTHER]));
    let ends = [part("J1", (17., 3.), &[SUPPLY]), part("U1", (23., 3.), &[SUPPLY])];
    let board = board(ends.into_iter().chain(wall).collect());
    assert_eq!(area(&board, 1.), None);
}

#[test]
fn it_stays_off_what_it_is_told_to() {
    let board = board(vec![
        part("J1", (5., 10.), &[SUPPLY]),
        part("U1", (35., 10.), &[SUPPLY]),
    ]);
    let antenna = corners((18., 8.), (22., 12.));
    let area = areas(&board, &[supply(&board, 1.)], &[antenna]).remove(0).unwrap();
    assert!(!has(&area, (20., 10.)) && !has(&area, (18.1, 8.1)));
    assert!(width_at(&area, 20.) >= 1., "it goes round");
}

#[test]
fn two_supplies_do_not_touch() {
    let mut board = board(vec![
        part("J1", (5., 10.), &[SUPPLY]),
        part("U1", (35., 10.), &[SUPPLY]),
        part("J2", (20., 2.), &[OTHER]),
        part("U2", (20., 18.), &[OTHER]),
    ]);
    // The second has to give way: there is no way through the first.
    let first = supply(&board, 2.);
    let second = SupplyNet {
        net: NetId(OTHER),
        amps: 1.,
        carrying: vec![(2, 0), (3, 0)],
    };
    let both = areas(&board, &[first.clone(), second.clone()], &[]);
    assert!(both[0].is_some());
    assert_eq!(both[1], None, "it would cross the first");
    // Beside each other there is room for both.
    Arc::make_mut(&mut board.footprints)[2] = part("J2", (5., 13.), &[OTHER]);
    Arc::make_mut(&mut board.footprints)[3] = part("U2", (35., 13.), &[OTHER]);
    let both = areas(&board, &[first, second], &[]);
    let [Some(first), Some(second)] = &both[..] else {
        panic!("{both:?}");
    };
    let apart = (0..200).map(|n| f64::from(n) * 0.1 + 0.05);
    let shared = apart.filter(|&y| has(first, (20., y)) && has(second, (20., y)));
    assert_eq!(shared.count(), 0);
}

#[test]
fn a_capacitor_in_its_way_or_at_its_end_is_joined_solid_and_one_well_inside_is_not() {
    // Walls leave a way of 3 mm, with the pad of a capacitor in the middle of it.
    let wall = |y: f64| (0..20).map(move |n| part("U2", (10. + f64::from(n), y), &[OTHER]));
    let with = |capacitor: sketch::At| {
        let ends = [
            part("J1", (5., 10.), &[SUPPLY]),
            part("U1", (35., 10.), &[SUPPLY]),
            part("C1", capacitor, &[SUPPLY, OTHER]),
        ];
        let board = board(ends.into_iter().chain(wall(7.8)).chain(wall(12.2)).collect());
        let ends = SupplyNet {
            carrying: vec![(0, 0), (1, 0)],
            ..supply(&board, 2.)
        };
        areas(&board, &[ends], &[]).remove(0).unwrap()
    };
    assert_eq!(with((20., 10.)).solid, [(2, 0)]);
    assert_eq!(with((37., 10.)).solid, [(2, 0)]);

    let board = board(vec![
        part("J1", (5., 10.), &[SUPPLY]),
        part("U1", (35., 10.), &[SUPPLY]),
        part("C1", (20., 10.), &[SUPPLY]),
        part("C2", (20., 17.), &[OTHER, OTHER]),
    ]);
    let ends = SupplyNet {
        carrying: vec![(0, 0), (1, 0)],
        ..supply(&board, 8.)
    };
    assert_eq!(areas(&board, &[ends], &[]).remove(0).unwrap().solid, []);
}

#[test]
fn pads_close_together_share_a_plain_box() {
    let board = board(vec![
        part("D1", (10., 10.), &[SUPPLY]),
        part("D2", (10., 13.), &[SUPPLY]),
        part("C1", (7., 13.), &[SUPPLY]),
    ]);
    let area = area(&board, 0.5).unwrap();
    assert_eq!(
        area.outline[0].len(),
        4,
        "no step beside the pad above: {:?}",
        area.outline
    );
}

#[test]
fn a_diode_between_two_areas_is_joined_solid() {
    let board = board(vec![
        part("J1", (5., 5.), &[SUPPLY]),
        part("D1", (20., 5.), &[SUPPLY, OTHER]),
        part("U1", (30., 7.), &[OTHER]),
    ]);
    let nets = [SUPPLY, OTHER].map(|net| SupplyNet {
        net: NetId(net),
        amps: 1.,
        carrying: match net {
            SUPPLY => vec![(0, 0), (1, 0)],
            _ => vec![(1, 1), (2, 0)],
        },
    });
    let solid: Vec<_> = areas(&board, &nets, &[])
        .into_iter()
        .flatten()
        .map(|area| area.solid)
        .collect();
    assert_eq!(solid, [vec![(1, 0)], vec![(1, 1)]]);
}

#[test]
fn what_lies_beside_the_source_gets_an_area_where_the_load_is_out_of_reach() {
    let wall = (0..10).map(|n| part("U2", (20., 1. + 2. * f64::from(n)), &[OTHER]));
    let ends = [
        part("U1", (10., 10.), &[SUPPLY]),
        part("U3", (35., 10.), &[SUPPLY]),
        part("C1", (12.5, 10.), &[SUPPLY, GROUND]),
    ];
    let board = board(ends.into_iter().chain(wall).collect());
    let ends = SupplyNet {
        carrying: vec![(0, 0), (1, 0)],
        ..supply(&board, 1.)
    };
    let area = areas(&board, &[ends], &[]).remove(0).unwrap();
    assert!(has(&area, (10., 10.)) && has(&area, (12.5, 10.)) && !has(&area, (35., 10.)));
    assert!(size(&area) < 30., "{}", size(&area));
}

/// Between two parts so close together that a speck is near both.
#[test]
fn a_speck_that_is_left_of_an_area_is_none() {
    let board = board(vec![
        part("J1", (10., 10.), &[SUPPLY]),
        part("U1", (12., 10.), &[SUPPLY]),
    ]);
    let (world, net) = (world(&board), supply(&board, 0.5));
    let room = SupplyRoom {
        layer: LayerId(0),
        over_all: &corners((0., 0.), (40., 20.)),
        keep_off: &[],
        clearance: mm(0.2),
    };
    let layout = Layout::new(&world, &room, std::slice::from_ref(&net));
    let mut plan = Plan::new(&layout, &net, &Cells::none(layout.sheet()));
    assert!(plan.area(LayerId(0)).is_some());
    plan.shape = Cells::none(layout.sheet());
    plan.shape.set((22, 20), true);
    assert_eq!(plan.area(LayerId(0)), None);
}

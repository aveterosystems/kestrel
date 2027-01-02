//! Searches of a whole net on small boards.

use std::ops::Range;
use std::sync::Arc;

use ecad_model::{DesignSettings, LayerId, NetId};
use ecad_rules::Rules;
use ecad_rules::shape::Strokes;

use crate::many::bargain::known::Known;
use crate::many::bargain::rounds::{Most, Try};
use crate::many::bargain::tries;
use crate::many::board::ground::{Asked, Ground};
use crate::many::board::now::Now;
use crate::many::search::join::Limits;
use crate::many::{Laid, Watch, World};
use crate::sketch;

#[test]
fn a_way_is_found_again_when_it_may_cost_just_what_it_costs() {
    // What is still to pay is never put too high, or the way would be given up before it is done.
    for (x, y) in [(6.0, 0.0), (6.0, 2.0), (4.0, 4.0), (1.0, 7.0)] {
        for layer in [0, 1] {
            let mut board = sketch::board(2, 1);
            let mut far = sketch::pad(1, (x, y));
            far.layers = [LayerId(layer)].into_iter().collect();
            let part = sketch::part((0.0, 0.0), vec![sketch::pad(1, (0.0, 0.0)), far]);
            board.footprints = Arc::new(vec![Arc::new(part)]);
            let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
            let world = Arc::new(World::new(Arc::new(rules)));
            let now = Now::new(&world, &Laid::default(), &Watch::default()).unwrap();
            let layers = vec![LayerId(0), LayerId(1)];
            let ground = Ground::new(
                &world,
                &now.joined,
                &[NetId(1)],
                layers,
                Default::default(),
                &Default::default(),
            );
            let prices = tries::prices_of(&world, &ground, (12.0, 2.5), 10.0);
            let mut one = Try::new(&ground, prices, Most::ANY);
            let first = one.search().whole(0, Limits::default());
            let most = one.price_of(0, &first.ways) + 0.1;
            let again = one.search().whole(
                0,
                Limits {
                    most,
                    ..Limits::default()
                },
            );
            assert_eq!((first.ways.len(), again.ways.len()), (1, 1), "{x}, {y} on {layer}");
        }
    }
}

/// A task with pads of the first net on a board of two layers, and tracks of the second.
fn between(pads: &[(f64, f64)], walls: &[ecad_model::Track]) -> (Arc<World>, Ground) {
    with_areas(pads, walls, &[])
}

/// The same with filled areas of the first net from one corner to another on the upper layer.
fn with_areas(
    pads: &[(f64, f64)],
    walls: &[ecad_model::Track],
    areas: &[(sketch::At, sketch::At)],
) -> (Arc<World>, Ground) {
    asked(pads, walls, (1, 0..1, areas), Asked::default())
}

/// With the areas of any net on any layers.
fn asked(
    pads: &[(f64, f64)],
    walls: &[ecad_model::Track],
    (owner, on, areas): (u32, Range<u8>, &[(sketch::At, sketch::At)]),
    asked: Asked,
) -> (Arc<World>, Ground) {
    let mut board = sketch::board(2, 2);
    let zone = |layer| {
        let mut zone = sketch::zone(owner, layer, areas);
        // Without an outline that of another net counts as a whole plane.
        if owner != 1 {
            zone.outline = zone.fills.iter().map(|fill| fill.outline.clone()).collect();
        }
        Arc::new(zone)
    };
    let zones = on.filter(|_| !areas.is_empty()).map(zone);
    board.zones = Arc::new(zones.collect());
    let pads = pads.iter().map(|&at| sketch::pad(1, at)).collect();
    board.footprints = Arc::new(vec![Arc::new(sketch::part((0.0, 0.0), pads))]);
    board.tracks = Arc::new(walls.to_vec());
    let rules = Rules::new(&board, &DesignSettings::default(), |_, _, _| Strokes::default());
    let world = Arc::new(World::new(Arc::new(rules)));
    let now = Now::new(&world, &Laid::default(), &Watch::default()).unwrap();
    let layers = vec![LayerId(0), LayerId(1)];
    let ground = Ground::new(&world, &now.joined, &[NetId(1)], layers, asked, &Default::default());
    (world, ground)
}

#[test]
fn a_pad_in_a_pocket_is_given_up_without_a_look_at_the_whole_board() {
    // The pocket is larger than the windows that are looked at first, and the board much larger than the pocket.
    let corners = [
        (-15.0, -15.0),
        (15.0, -15.0),
        (15.0, 15.0),
        (-15.0, 15.0),
        (-15.0, -15.0),
    ];
    let side = |ends: &[(f64, f64)]| [0, 1].map(|layer| sketch::track(2, layer, ends[0], ends[1]));
    let walls: Vec<_> = corners.windows(2).flat_map(side).collect();
    let (world, ground) = between(&[(17.0, 0.0), (0.0, 0.0), (120.0, 100.0)], &walls);
    let mut one = Try::new(&ground, tries::prices_of(&world, &ground, (12.0, 2.5), 10.0), Most::ANY);
    let net = one.search().whole(0, Limits::default());
    assert_eq!((net.ways.len(), net.open.len()), (1, 1));
    let share = one.work() as f64 / ground.grid.len() as f64;
    assert!(share < 0.5, "{share}");
}

#[test]
fn a_pad_far_from_an_area_is_looked_for_towards_it() {
    let (world, ground) = with_areas(&[(0.0, 0.0), (62.0, 0.0)], &[], &[((60.0, -10.0), (80.0, 30.0))]);
    let mut one = Try::new(&ground, tries::prices_of(&world, &ground, (12.0, 2.5), 10.0), Most::ANY);
    let limits = Limits {
        pressure: Some(0.5),
        ..Limits::default()
    };
    let net = one.search().whole(0, limits);
    assert_eq!((net.ways.len(), net.open.len()), (1, 0));
    let steps = net.ways[0].0.len() as u64;
    assert!(one.work() < 40 * steps, "{} for {steps} steps", one.work());
}

#[test]
fn a_first_round_is_not_done_again_for_more_freedom() {
    let (world, ground) = between(&[(0.0, 0.0), (10.0, 4.0), (3.0, 9.0)], &[]);
    let prices = || tries::prices_of(&world, &ground, (12.0, 2.5), 10.0);
    let mut one = Try::new(&ground, prices(), Most::ANY);
    assert!(one.start(&Known::default(), &Watch::default()));
    let mut again = Try::new(&ground, prices(), Most::ANY);
    assert!(again.start(&Known::rough(&ground, &one.nets), &Watch::default()));
    assert_eq!(
        (again.nets[0].ways.clone(), again.work()),
        (one.nets[0].ways.clone(), 0)
    );
}

#[test]
fn a_net_of_a_bundle_is_led_to_its_goal_though_it_runs_alone() {
    let groups = [vec![NetId(1), NetId(2)]];
    let asked_for = Asked {
        groups: &groups,
        ..Asked::default()
    };
    let (world, ground) = asked(&[(0.0, 0.0), (40.0, 20.0)], &[], (1, 0..1, &[]), asked_for);
    let mut one = Try::new(&ground, tries::prices_of(&world, &ground, (12.0, 2.5), 10.0), Most::ANY);
    let limits = Limits {
        pressure: Some(0.5),
        ..Limits::default()
    };
    let net = one.search().whole(0, limits);
    assert_eq!((net.ways.len(), net.open.len()), (1, 0));
    let steps = net.ways[0].0.len() as u64;
    assert!(one.work() < 40 * steps, "{} for {steps} steps", one.work());
}

#[test]
fn a_net_is_led_round_the_area_of_another() {
    let area = [((25.0, -12.0), (35.0, 12.0))];
    let (world, ground) = asked(&[(0.0, 0.0), (60.0, 0.0)], &[], (2, 0..2, &area), Asked::default());
    let mut one = Try::new(&ground, tries::prices_of(&world, &ground, (12.0, 2.5), 10.0), Most::ANY);
    let limits = Limits {
        pressure: Some(0.5),
        ..Limits::default()
    };
    let net = one.search().whole(0, limits);
    assert_eq!((net.ways.len(), net.open.len()), (1, 0));
    let steps = net.ways[0].0.len() as u64;
    assert!(one.work() < 40 * steps, "{} for {steps} steps", one.work());
}

#[test]
fn a_way_is_found_where_that_of_the_guide_is_shut() {
    // To the guide a thin wall is dear, but not as dear as the long way round it.
    let wall = [0, 1].map(|layer| sketch::track(2, layer, (30.0, -25.0), (30.0, 25.0)));
    let (world, ground) = between(&[(0.0, 0.0), (60.0, 0.0), (30.0, 40.0), (30.0, -40.0)], &wall);
    let mut one = Try::new(&ground, tries::prices_of(&world, &ground, (12.0, 2.5), 10.0), Most::ANY);
    let limits = Limits {
        pressure: Some(0.5),
        ..Limits::default()
    };
    let net = one.search().some(0, vec![0, 1], limits);
    assert_eq!((net.ways.len(), net.open.len()), (1, 0));
    let steps = net.ways[0].0.len();
    assert!(steps > 1500, "{steps} steps are not round the wall");
}

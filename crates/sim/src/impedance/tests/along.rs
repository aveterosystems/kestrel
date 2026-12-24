//! Impedance along tracks on a small board, and on KiCad's own demo boards.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use ecad_model::{
    Board, LayerId, Net, NetId, PadJoin, Point, Rect, Track, TrackShape, Via, ViaKind, Zone, ZoneFill, mm,
};

use super::Sheet::{Copper, Core, Mask, Prepreg};
use super::{board, compare};
use crate::impedance::{Follower, Line, Piece, Return, Stackup, is_line, solve};
use crate::{Control, Failure};

const TOP: LayerId = LayerId(0);
const SECOND: LayerId = LayerId(1);
const THIRD: LayerId = LayerId(2);
const GROUND: NetId = NetId(1);
const SIGNAL: NetId = NetId(2);
const OTHER: NetId = NetId(3);

pub(super) fn area(net: NetId, layer: LayerId, from: (f64, f64), to: (f64, f64)) -> Arc<Zone> {
    let r = Rect::around([Point::mm(from.0, from.1), Point::mm(to.0, to.1)]);
    let outline = vec![r.min, Point::new(r.max.x, r.min.y), r.max, Point::new(r.min.x, r.max.y)];
    Arc::new(Zone {
        name: None,
        net,
        layers: [layer].into_iter().collect(),
        outline: vec![outline.clone()],
        fills: vec![ZoneFill {
            layer,
            outline,
            island: false,
        }],
        priority: 0,
        clearance: 0,
        min_width: 0,
        join: PadJoin::Solid,
        spoke_gap: 0,
        spoke_width: 0,
        pour: Default::default(),
        keepout: None,
        teardrop: false,
        locked: false,
        uuid: 0,
        src: None,
    })
}

pub(super) fn track(net: NetId, layer: LayerId, from: (f64, f64), to: (f64, f64)) -> Track {
    Track {
        shape: TrackShape::Line {
            start: Point::mm(from.0, from.1),
            end: Point::mm(to.0, to.1),
        },
        width: mm(0.15),
        layer,
        net,
        locked: false,
        src: None,
    }
}

fn sheets() -> Board {
    let mut board = board(&[
        Mask(10.0, 3.3),
        Copper(35.0, 0.0),
        Prepreg(100.0, 4.1, 0.02),
        Copper(18.0, 0.0),
        Core(1200.0, 4.5, 0.02),
        Copper(35.0, 0.0),
        Mask(10.0, 3.3),
    ]);
    board.nets = Arc::new(
        ["", "GND", "D+", "D-"]
            .map(|name| Net {
                name: name.into(),
                class: 0,
            })
            .to_vec(),
    );
    board
}

fn pieces(board: &Board, partner: Option<NetId>) -> Vec<Piece> {
    let mut follower = Follower::new(Stackup::new(board).unwrap());
    let found = follower.along_net(board, SIGNAL, partner, &Control::default()).unwrap();
    for p in &found.pieces {
        println!(
            "{:6.2} {:6.2} to {:6.2} {:6.2}  {:?} {:?} {:?} {:?}",
            p.from.x as f64 * 1e-6,
            p.from.y as f64 * 1e-6,
            p.to.x as f64 * 1e-6,
            p.to.y as f64 * 1e-6,
            p.impedance,
            p.differential,
            p.path,
            p.planes
        );
    }
    found.pieces
}

#[test]
fn a_track_over_a_plane_is_one_piece() {
    let mut board = sheets();
    board.zones = Arc::new(vec![area(GROUND, SECOND, (-20.0, -20.0), (40.0, 20.0))]);
    // At an angle, so that nothing hangs on the axes.
    board.tracks = Arc::new(vec![track(SIGNAL, TOP, (0.0, 0.0), (12.0, 5.0))]);
    let found = pieces(&board, None);
    assert_eq!(found.len(), 1);
    assert_eq!((found[0].path, found[0].planes), (Return::Whole, [None, Some(SECOND)]));
    assert_eq!((found[0].from, found[0].to), (Point::ZERO, Point::mm(12.0, 5.0)));
    let line = Line::single(TOP, mm(0.15), &[SECOND]);
    let alone = solve(&Stackup::new(&board).unwrap(), &line.section()).unwrap();
    compare(
        "Track on a board against its line",
        found[0].impedance.unwrap(),
        alone.main().impedance,
        0.5,
    );
}

#[test]
fn a_slot_in_the_plane_is_found() {
    let mut board = sheets();
    board.zones = Arc::new(vec![
        area(GROUND, SECOND, (-20.0, -20.0), (5.0, 20.0)),
        area(GROUND, SECOND, (6.0, -20.0), (40.0, 20.0)),
    ]);
    board.tracks = Arc::new(vec![track(SIGNAL, TOP, (0.0, 0.0), (12.0, 0.0))]);
    let found = pieces(&board, None);
    let paths: Vec<Return> = found.iter().map(|p| p.path).collect();
    assert_eq!(paths, [Return::Whole, Return::Missing, Return::Whole]);
    assert_eq!(found[1].impedance, None);
    assert!((found[1].from.x - mm(5.0)).abs() <= mm(0.25) && (found[1].to.x - mm(6.0)).abs() <= mm(0.25));

    // With a plane further down the current has a way back, but a poor one.
    Arc::make_mut(&mut board.zones).push(area(GROUND, THIRD, (-20.0, -20.0), (40.0, 20.0)));
    let found = pieces(&board, None);
    assert_eq!(found[1].planes, [None, Some(THIRD)]);
    assert!(found[1].impedance.unwrap() > 1.8 * found[0].impedance.unwrap());

    // Beside one of the net's own holes an opening is no fault.
    board.zones = Arc::new(vec![area(GROUND, SECOND, (0.4, -20.0), (40.0, 20.0))]);
    board.vias = Arc::new(vec![Via {
        at: Point::ZERO,
        size: mm(0.5),
        drill: mm(0.3),
        kind: ViaKind::Through,
        span: (TOP, THIRD),
        pads: Default::default(),
        net: SIGNAL,
        locked: false,
        src: None,
    }]);
    let found = pieces(&board, None);
    assert_eq!(found[0].path, Return::AtHole);
    assert_eq!(found[1].path, Return::Whole);
}

#[test]
fn the_edge_of_a_plane_and_copper_beside_are_told_apart() {
    let mut board = sheets();
    board.tracks = Arc::new(vec![track(SIGNAL, TOP, (0.0, 0.0), (5.0, 0.0))]);
    let mut get = |zones| {
        board.zones = Arc::new(zones);
        pieces(&board, None)[0]
    };
    let whole = get(vec![area(GROUND, SECOND, (-9.0, -9.0), (9.0, 9.0))]);
    let edge = get(vec![area(GROUND, SECOND, (-9.0, 0.0), (9.0, 9.0))]);
    let beside = get(vec![area(GROUND, TOP, (-9.0, 0.275), (9.0, 9.0))]);
    let own = get(vec![area(SIGNAL, TOP, (-0.1, -0.1), (1.0, 0.1))]);
    assert_eq!(
        [whole, edge, beside, own].map(|p| p.path),
        [Return::Whole, Return::Partial, Return::Beside, Return::Inside]
    );
    assert!(edge.impedance > whole.impedance && beside.impedance > edge.impedance);
}

#[test]
fn a_pair_is_solved_together() {
    let mut board = sheets();
    board.zones = Arc::new(vec![area(GROUND, SECOND, (-20.0, -20.0), (40.0, 20.0))]);
    board.tracks = Arc::new(vec![
        track(SIGNAL, TOP, (0.0, 0.0), (8.0, 0.0)),
        track(OTHER, TOP, (4.0, 0.25), (12.0, 0.25)),
    ]);
    let found = pieces(&board, Some(OTHER));
    assert_eq!(found.len(), 2);
    assert_eq!([found[0].apart, found[1].apart], [true, false]);
    let line = |gap| Line::pair(TOP, mm(0.15), mm(gap), &[SECOND]);
    // Without the partner it is as a pair so wide apart that neither knows of the other.
    let wide = solve(&Stackup::new(&board).unwrap(), &line(3.0).section()).unwrap();
    compare(
        "One track of a pair on its own against a very wide pair",
        found[0].differential.unwrap(),
        wide.main().impedance,
        0.5,
    );
    let alone = solve(&Stackup::new(&board).unwrap(), &line(0.1).section()).unwrap();
    compare(
        "Pair on a board against its line",
        found[1].differential.unwrap(),
        alone.main().impedance,
        0.5,
    );
    // Without being told, the other track is a neighbour and nothing more.
    let found = pieces(&board, None);
    assert!(found.iter().all(|p| p.differential.is_none()));
}

#[test]
fn a_pair_keeps_its_figure_around_a_bend() {
    let mut board = sheets();
    board.zones = Arc::new(vec![area(GROUND, SECOND, (-20.0, -20.0), (40.0, 20.0))]);
    // Both turn by 45 degrees, 0.25 mm apart before and after.
    let turn = 0.25 * (std::f64::consts::PI / 8.0).tan();
    let bent = |net, corner: (f64, f64)| {
        [
            track(net, TOP, (0.0, corner.1), corner),
            track(net, TOP, corner, (corner.0 + 5.0, corner.1 + 5.0)),
        ]
    };
    board.tracks = Arc::new([bent(SIGNAL, (6.0 + turn, 0.0)), bent(OTHER, (6.0, 0.25))].concat());
    let found = pieces(&board, Some(OTHER));
    let figures: Vec<f64> = found.iter().map(|p| p.differential.unwrap()).collect();
    let [low, high] = [f64::min, f64::max].map(|of| figures.iter().copied().reduce(of).unwrap());
    assert!(high / low < 1.02 && found.iter().all(|p| !p.apart), "{figures:?}");
}

#[test]
fn a_mostly_filled_net_is_turned_down() {
    let mut board = sheets();
    board.tracks = Arc::new(vec![track(SIGNAL, TOP, (0.0, 0.0), (8.0, 0.0))]);
    // The track has 1.2 mm² of copper.
    board.zones = Arc::new(vec![area(SIGNAL, TOP, (8.0, 0.0), (9.0, 1.1))]);
    assert!(is_line(&board, SIGNAL));
    board.zones = Arc::new(vec![area(SIGNAL, TOP, (8.0, 0.0), (9.0, 1.3))]);
    assert!(!is_line(&board, SIGNAL));
    let mut follower = Follower::new(Stackup::new(&board).unwrap());
    let said = follower.along_net(&board, SIGNAL, None, &Control::default());
    assert!(matches!(said, Err(Failure::Problems(p)) if p[0].text.starts_with("D+ is mostly filled copper")));
}

#[test]
fn what_was_solved_is_kept() {
    let mut board = sheets();
    board.zones = Arc::new(vec![area(GROUND, SECOND, (-20.0, -20.0), (40.0, 20.0))]);
    board.tracks = Arc::new(vec![
        track(SIGNAL, TOP, (0.0, 0.0), (8.0, 0.0)),
        track(OTHER, TOP, (4.0, 0.25), (12.0, 0.25)),
    ]);
    let mut follower = Follower::new(Stackup::new(&board).unwrap());
    let mut follow = |net| {
        follower.along_net(&board, net, None, &Control::default()).unwrap();
        follower.solved()
    };
    // One by itself, and one beside the other, which is the same seen from the other net.
    assert_eq!([follow(SIGNAL), follow(SIGNAL), follow(OTHER)], [2, 2, 2]);
}

#[test]
fn it_can_be_followed_and_stopped() {
    let mut board = sheets();
    board.zones = Arc::new(vec![area(GROUND, SECOND, (-20.0, -20.0), (40.0, 20.0))]);
    board.tracks = Arc::new(vec![track(SIGNAL, TOP, (0.0, 0.0), (8.0, 0.0))]);
    let mut follower = Follower::new(Stackup::new(&board).unwrap());
    let stop = AtomicBool::new(false);
    let steps = Mutex::new(Vec::new());
    let last = "Solving the cross-sections";
    let tell = |step: &'static str| {
        steps.lock().unwrap().push(step);
        stop.store(step == last, Ordering::Relaxed);
    };
    let control = Control {
        stop: Some(&stop),
        progress: Some(&tell),
    };
    let said = follower.along_net(&board, SIGNAL, None, &control);
    assert_eq!(said.unwrap_err(), Failure::Stopped);
    assert_eq!(
        *steps.lock().unwrap(),
        ["Reading the copper", "Cutting across the tracks", last]
    );
    assert_eq!(follower.solved(), 0);
}

pub(super) fn demo(file: &str) -> Board {
    let cache = std::env::var_os("ECAD_CORPUS")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap()).join(".cache/ecad-corpus"));
    ecad_kicad::load_board(&cache.join("kicad/demos").join(file))
        .unwrap()
        .board
}

#[test]
#[ignore = "needs the corpus"]
fn demo_boards_have_sensible_impedances() {
    for (file, one, other) in [
        ("cm5_minima/CM5_MINIMA_3.kicad_pcb", "/CM5/USB2P.D_P", "/CM5/USB2P.D_N"),
        (
            "cm5_minima/CM5_MINIMA_3.kicad_pcb",
            "/CM5/ETH_PI.TRD0_P",
            "/CM5/ETH_PI.TRD0_N",
        ),
        (
            "cm5_minima/CM5_MINIMA_3.kicad_pcb",
            "/CM5/PCIE_PI.TX_P",
            "/CM5/PCIE_PI.TX_N",
        ),
    ] {
        let board = demo(file);
        let stack = Stackup::new(&board).unwrap();
        let [net, partner] = [one, other].map(|n| board.net(n).unwrap());
        let start = Instant::now();
        let mut follower = Follower::new(stack);
        let found = follower
            .along_net(&board, net, Some(partner), &Control::default())
            .unwrap();
        println!(
            "\n{one}: {} pieces in {:.0} ms, {} doubts",
            found.pieces.len(),
            start.elapsed().as_secs_f64() * 1e3,
            found.doubts.len()
        );
        let mut lengths = std::collections::BTreeMap::<String, f64>::new();
        let (mut weighed, mut whole) = (0.0, 0.0);
        for p in &found.pieces {
            let length = p.from.distance(p.to) * 1e-6;
            *lengths.entry(format!("{:?}", p.path)).or_default() += length;
            if let (Some(z), Return::Whole) = (p.differential, p.path) {
                weighed += z * length;
                whole += length;
            }
        }
        println!(
            "mm by return: {lengths:.2?}; mean differential {:.1} ohms over {whole:.1} mm",
            weighed / whole
        );
        assert!((70.0..130.0).contains(&(weighed / whole)));
    }
}

#[test]
fn a_closer_look_gives_the_same_figure_and_names_the_neighbour() {
    let mut board = sheets();
    board.zones = Arc::new(vec![area(GROUND, SECOND, (-20.0, -20.0), (40.0, 20.0))]);
    let nets = Arc::make_mut(&mut board.nets);
    let near = NetId(nets.len() as u32);
    nets.extend(["NEAR", "FAR"].map(|name| Net {
        name: name.into(),
        class: 0,
    }));
    // A pair with a neighbour on each side. The nearer one is on the side of the partner.
    let at = |net, y: f64| track(net, TOP, (0.0, y), (10.0, y));
    let far = NetId(near.0 + 1);
    board.tracks = Arc::new(vec![at(SIGNAL, 0.0), at(OTHER, 0.3), at(near, 0.7), at(far, -0.5)]);
    for turned in [false, true] {
        if turned {
            // The same as its mirror image, which the solver turns back.
            for (t, y) in Arc::make_mut(&mut board.tracks).iter_mut().zip([0.0, -0.3, -0.7, 0.5]) {
                *t = at(t.net, y);
            }
        }
        let stack = Stackup::new(&board).unwrap();
        let mut follower = Follower::new(stack.clone());
        let along = follower
            .along_net(&board, SIGNAL, Some(OTHER), &Control::default())
            .unwrap();
        let longest = along
            .pieces
            .iter()
            .max_by_key(|p| p.from.distance(p.to) as i64)
            .unwrap();
        let cross = follower
            .cross_sections(&board, Some(OTHER), &[*longest])
            .remove(0)
            .unwrap();
        let (place, net, gap) = cross.neighbour.unwrap();
        assert_eq!((cross.section.tracks.len(), cross.has_partner, net), (4, true, near));
        assert!((gap - mm(0.25)).abs() < mm(0.005), "{gap}");
        let answer = solve(&stack, &cross.section).unwrap();
        let z = &answer.impedance;
        let pair = z[0][0] + z[1][1] - z[0][1] - z[1][0];
        compare("A pair looked at closely", longest.differential.unwrap(), pair, 0.5);
        // It hears more from the nearer one, and on its nearer track.
        let noise = |quiet, loud| answer.crosstalk(quiet, loud).unwrap().near;
        let other = 5 - place;
        assert!(noise(1, place) > noise(0, other) && noise(1, place) > noise(0, place));
    }
}

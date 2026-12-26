//! The order in which the pads of a net are joined, and the order of the nets that are left.

mod common;

use std::sync::Arc;

use common::sketch::*;
use ecad_connect::{Connectivity, ItemId};
use ecad_model::*;

/// One pad for each place, all of net 1, each on a part of its own.
fn pads(places: &[At]) -> Board {
    let part = |(n, &place): (usize, &At)| {
        Arc::new(Footprint {
            uuid: n.to_string().into(),
            ..part(place, vec![pad(1, (0.0, 0.0))])
        })
    };
    Board {
        footprints: Arc::new(places.iter().enumerate().map(part).collect()),
        ..board(2, 3)
    }
}

fn first_pad(of: usize) -> PadName {
    PadName {
        footprint: of.to_string().into(),
        number: "1".into(),
    }
}

fn ask(board: &mut Board, net: &str, routing: NetRouting) {
    Arc::make_mut(&mut board.net_routing).insert(net.into(), routing);
}

fn order(board: &mut Board, topology: Topology) {
    let routing = NetRouting {
        topology,
        ..NetRouting::default()
    };
    ask(board, "1", routing);
}

/// The parts that the lines of net 1 join, each pair with the lower number first.
fn lines(board: &Board) -> Vec<(usize, usize)> {
    let state = Connectivity::new(board);
    let part = |item| match item {
        ItemId::Pad { footprint, .. } => footprint,
        _ => usize::MAX,
    };
    let ends = state.lines_of(NetId(1)).map(|l| (part(l.from.item), part(l.to.item)));
    ends.map(|(a, b)| (a.min(b), a.max(b))).collect()
}

/// A long row with a pad beside its middle, where the shortest tree has a branch.
const TEE: [At; 4] = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (10.0, 5.0)];

#[test]
fn a_chain_runs_through_every_pad_once_from_its_start() {
    let mut board = pads(&TEE);
    let mut shortest = lines(&board);
    shortest.sort_unstable();
    assert_eq!(shortest, [(0, 1), (1, 2), (1, 3)]);
    order(&mut board, Topology::DaisyChain(first_pad(0)));
    // 0, 3, 1, 2 is 26.2 mm and 0, 1, 3, 2 is 26.2 mm too, while 0, 1, 2, 3 is 31.2 mm.
    let chain = lines(&board);
    assert_eq!(chain.len(), 3);
    assert!(
        !chain.contains(&(0, 2)) && chain != [(0, 1), (1, 2), (2, 3)],
        "{chain:?}"
    );
    order(&mut board, Topology::DaisyChain(first_pad(3)));
    let chain = lines(&board);
    assert!(
        chain.iter().filter(|(a, b)| *a == 3 || *b == 3).count() == 1,
        "{chain:?}"
    );
}

/// The shortest chain from the first place by trying every order.
fn shortest_chain(from: At, left: &[At]) -> f64 {
    let rest = |n: usize| [&left[..n], &left[n + 1..]].concat();
    let ways = (0..left.len()).map(|n| at(from).distance(at(left[n])) + shortest_chain(left[n], &rest(n)));
    ways.min_by(f64::total_cmp).unwrap_or(0.0)
}

#[test]
fn chains_are_about_as_short_as_they_can_be() {
    let mut state = 11u64;
    let mut random = || {
        state = state
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((state >> 33) % 400) as f64 * 2.0
    };
    let (mut worst, mut sum) = (1.0f64, 0.0);
    for _ in 0..60 {
        let places: Vec<At> = (0..7).map(|_| (random(), random())).collect();
        let mut board = pads(&places);
        order(&mut board, Topology::DaisyChain(first_pad(0)));
        let state = Connectivity::new(&board);
        let length: f64 = state.lines_of(NetId(1)).map(|l| l.from.at.distance(l.to.at)).sum();
        let over = length / shortest_chain(places[0], &places[1..]);
        assert!(over > 1.0 - 1e-6);
        (worst, sum) = (worst.max(over), sum + over);
    }
    assert!(worst < 1.25 && sum / 60.0 < 1.03, "{worst} {}", sum / 60.0);
}

#[test]
fn a_star_leaves_from_one_pad() {
    let mut board = pads(&TEE);
    order(&mut board, Topology::Star(first_pad(2)));
    assert_eq!(lines(&board), [(1, 2), (2, 3), (0, 2)]);
}

#[test]
fn copper_that_is_there_takes_its_line_away() {
    let mut board = pads(&TEE);
    order(&mut board, Topology::Star(first_pad(0)));
    board.tracks = Arc::new(vec![track(1, 0, TEE[1], TEE[2])]);
    // Pads 1 and 2 hang together, so one line to the nearer of them is enough.
    assert_eq!(lines(&board), [(0, 1), (0, 3)]);
    // A track on its way to a pad goes on from its end.
    board.tracks = Arc::new(vec![track(1, 0, TEE[0], (4.0, 0.0))]);
    let state = Connectivity::new(&board);
    let line = state.lines_of(NetId(1)).next().unwrap();
    assert_eq!([line.from.at, line.to.at], [(4.0, 0.0), TEE[1]].map(at));
    // Everything joined, in whatever order.
    let through = |a: usize, b: usize| track(1, 0, TEE[a], TEE[b]);
    board.tracks = Arc::new(vec![through(0, 1), through(1, 2), through(1, 3)]);
    assert!(lines(&board).is_empty());
}

#[test]
fn small_nets_and_a_start_that_is_gone_are_as_without_an_order() {
    for count in [1, 2] {
        let mut board = pads(&TEE[..count]);
        let plain = lines(&board);
        order(&mut board, Topology::DaisyChain(first_pad(0)));
        assert_eq!(lines(&board), plain);
    }
    let mut board = pads(&TEE);
    let plain = lines(&board);
    order(&mut board, Topology::Star(first_pad(9)));
    assert_eq!(lines(&board), plain);
}

#[test]
fn another_order_is_seen_by_an_update() {
    let mut board = pads(&TEE);
    let mut state = Connectivity::new(&board);
    for topology in [
        Topology::Star(first_pad(2)),
        Topology::DaisyChain(first_pad(2)),
        Topology::Shortest,
    ] {
        order(&mut board, topology);
        assert_eq!(state.update(&board), [NetId(1)]);
        assert!(
            state
                .lines_of(NetId(1))
                .eq(Connectivity::new(&board).lines_of(NetId(1)))
        );
        assert!(state.update(&board).is_empty());
    }
}

fn to_route(board: &Board) -> Vec<NetId> {
    Connectivity::new(board).nets_to_route((0..4).map(NetId))
}

#[test]
fn nets_of_a_higher_priority_come_first() {
    let mut board = pads(&[(0.0, 0.0), (5.0, 0.0), (0.0, 5.0), (5.0, 5.0), (0.0, 9.0), (5.0, 9.0)]);
    for (n, part) in Arc::make_mut(&mut board.footprints).iter_mut().enumerate() {
        Arc::make_mut(part).pads[0].net = NetId(n as u32 / 2 + 1);
    }
    assert_eq!(to_route(&board), [1, 2, 3].map(NetId));
    for (net, priority) in [("3", 100), ("2", 0)] {
        let routing = NetRouting {
            priority,
            ..NetRouting::default()
        };
        ask(&mut board, net, routing);
    }
    assert_eq!(to_route(&board), [3, 1, 2].map(NetId));
    board.tracks = Arc::new(vec![track(3, 0, (0.0, 9.0), (5.0, 9.0))]);
    assert_eq!(to_route(&board), [1, 2].map(NetId));
}

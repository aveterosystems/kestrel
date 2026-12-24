//! Whatever changes on a board, an update must come to the same as looking at all of it again.

mod common;

use std::sync::Arc;

use common::sketch::*;
use common::{boards, load};
use ecad_connect::{Connectivity, ItemId};
use ecad_model::*;

/// Numbers that look random and are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % below.max(1) as u64) as usize
    }

    fn place(&mut self) -> At {
        (self.roll(80) as f64 / 4.0, self.roll(80) as f64 / 4.0)
    }

    fn step(&mut self) -> Point {
        let mut steps = || (self.roll(9) as Nm - 4) * mm(0.25);
        Point::new(steps(), steps())
    }
}

/// Everything that can be asked of a state.
fn assert_same(updated: &Connectivity, board: &Board, what: &str) {
    let fresh = Connectivity::new(board);
    assert_eq!(updated.loose_ends(), fresh.loose_ends(), "{what}");
    assert_eq!(updated.shorts(), fresh.shorts(), "{what}");
    assert_eq!(updated.missing(), fresh.missing(), "{what}");
    for net in (0..board.nets.len() as u32).map(NetId) {
        assert!(updated.clusters(net).eq(fresh.clusters(net)), "{what}, net {}", net.0);
        assert!(updated.lines_of(net).eq(fresh.lines_of(net)), "{what}, net {}", net.0);
        assert_eq!(updated.length_of(net), fresh.length_of(net), "{what}");
    }
    for item in (0..board.tracks.len())
        .map(ItemId::Track)
        .chain((0..board.vias.len()).map(ItemId::Via))
    {
        assert_eq!(updated.net_of(item), fresh.net_of(item), "{what}");
        assert_eq!(updated.joined_to(item), fresh.joined_to(item), "{what}");
    }
}

/// One change of the kind that somebody makes by hand, and what it was.
fn change(board: &mut Board, dice: &mut Dice) -> String {
    let nets = board.nets.len();
    let net = NetId(dice.roll(nets) as u32);
    let kind = dice.roll(13);
    match kind {
        0..=4 => change_tracks(Arc::make_mut(&mut board.tracks), kind, net, dice),
        5..=7 => {
            let vias = Arc::make_mut(&mut board.vias);
            let i = dice.roll(vias.len());
            match (vias.get_mut(i), kind) {
                (Some(via), 5) => via.at = via.at + dice.step(),
                (Some(via), 6) => via.net = net,
                (Some(_), _) => drop(vias.remove(i)),
                _ => {}
            }
        }
        8..=9 => {
            let parts = Arc::make_mut(&mut board.footprints);
            let i = dice.roll(parts.len());
            match (parts.get_mut(i), kind) {
                (Some(part), 8) => {
                    let part = Arc::make_mut(part);
                    part.place.at = part.place.at + dice.step();
                }
                (Some(_), _) if dice.roll(3) == 0 => drop(parts.swap_remove(i)),
                _ => {}
            }
        }
        10..=11 => {
            let zones = Arc::make_mut(&mut board.zones);
            let i = dice.roll(zones.len());
            match (zones.get_mut(i), kind) {
                (Some(zone), 10) => Arc::make_mut(zone).net = net,
                (Some(zone), _) => drop(Arc::make_mut(zone).fills.pop()),
                _ => {}
            }
        }
        _ => {
            let shapes = Arc::make_mut(&mut board.shapes);
            let i = dice.roll(shapes.len());
            shapes.get_mut(i).into_iter().for_each(|shape| shape.net = net);
        }
    }
    format!("after change {kind} to net {}", net.0)
}

fn change_tracks(tracks: &mut Vec<Track>, kind: usize, net: NetId, dice: &mut Dice) {
    let i = dice.roll(tracks.len());
    let Some(&track) = tracks.get(i) else { return };
    match kind {
        0 => tracks[i].net = net,
        1 => drop(tracks.remove(i)),
        2 => drop(tracks.swap_remove(i)),
        _ => {
            let by = dice.step();
            let shape = match track.shape {
                TrackShape::Line { start, end } => TrackShape::Line { start, end: end + by },
                TrackShape::Arc(arc) => TrackShape::Line {
                    start: arc.start + by,
                    end: arc.end,
                },
            };
            let new = Track { shape, ..track };
            if kind == 3 {
                tracks[i] = new;
            } else {
                tracks.insert(dice.roll(i), new);
            }
        }
    }
}

/// Copper strewn over a small board, so that most of it touches something.
fn strewn(dice: &mut Dice) -> Board {
    let mut board = board(3, 4);
    let mut tracks = Vec::new();
    for _ in 0..40 {
        let ((x, y), across, long) = (dice.place(), dice.roll(2) == 0, dice.roll(12) as f64 / 4.0);
        let end = if across { (x + long, y) } else { (x, y + long) };
        tracks.push(track(dice.roll(5) as u32, dice.roll(3) as u8, (x, y), end));
    }
    let vias = (0..12).map(|_| {
        via(
            dice.roll(5) as u32,
            [(0, 2), (0, 1), (1, 2)][dice.roll(3)],
            dice.place(),
        )
    });
    board.vias = Arc::new(vias.collect());
    let parts = (0..10).map(|_| {
        let pads = (0..3).map(|i| pad(dice.roll(5) as u32, (i as f64, 0.0))).collect();
        Arc::new(part(dice.place(), pads))
    });
    board.footprints = Arc::new(parts.collect());
    let zones = (0..5).map(|_| {
        let boxes = [(); 2].map(|_| {
            let (x, y) = dice.place();
            ((x, y), (x + 3.0, y + 2.0))
        });
        Arc::new(zone(dice.roll(5) as u32, dice.roll(3) as u8, &boxes))
    });
    board.zones = Arc::new(zones.collect());
    board.shapes = Arc::new(
        (0..5)
            .map(|_| line(dice.roll(3) as u8, dice.roll(5) as u32, dice.place(), dice.place()))
            .collect(),
    );
    board.tracks = Arc::new(tracks);
    board
}

#[test]
fn an_update_equals_a_new_look() {
    for seed in 1..=60 {
        let mut dice = Dice(seed * 0x9E37_79B9_7F4A_7C15);
        let mut board = strewn(&mut dice);
        let first = board.clone();
        let mut state = Connectivity::new(&board);
        for step in 0..30 {
            let mut what = format!("seed {seed}, step {step}");
            for _ in 0..=dice.roll(3) {
                what += &change(&mut board, &mut dice);
            }
            state.update(&board);
            assert_same(&state, &board, &what);
        }
        state.update(&first);
        assert_same(&state, &first, "back at the start");
        assert!(state.update(&first).is_empty());
    }
}

#[test]
#[ignore = "needs the corpus"]
fn an_update_equals_a_new_look_on_real_boards() {
    for name in boards(&["demos"]) {
        let mut board = load(&name).board;
        let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
        let mut state = Connectivity::new(&board);
        for step in 0..15 {
            let what = change(&mut board, &mut dice);
            state.update(&board);
            assert_same(&state, &board, &format!("{name}, step {step} {what}"));
        }
    }
}

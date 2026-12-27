//! Teardrops added to pads and vias and taken away again, on small boards.

mod common;

use std::sync::Arc;

use common::sketch::{self, at};
use common::*;
use ecad_edit::{Anchor, Command, History, Item, New};
use ecad_model::*;
use ecad_route::{Attached, Mode, add_teardrops, remove_teardrops, renew_teardrops};

/// A via of net 1 at the origin with a track out to the right, and a rectangular pad with a track up from it.
fn board_with_both() -> Board {
    let via = sketch::via(1, (0, 3), (0.0, 0.0));
    let pad = Pad {
        shape: PadShape::Rect,
        size: (mm(1.5), mm(1.0)),
        net: NetId(2),
        ..sketch::pad(2, (0.0, 0.0))
    };
    Board {
        vias: Arc::new(vec![via]),
        footprints: Arc::new(vec![Arc::new(sketch::part((10.0, 0.0), vec![pad]))]),
        tracks: Arc::new(vec![
            sketch::track(1, 0, (0.0, 0.0), (3.0, 0.0)),
            sketch::track(2, 0, (10.0, 0.0), (10.0, -3.0)),
        ]),
        ..board()
    }
}

fn teardrops(board: &Board) -> Vec<&Zone> {
    board.zones.iter().filter(|z| z.teardrop).map(|z| &**z).collect()
}

#[test]
fn every_pad_and_via_gets_one_teardrop_for_each_track_out_of_it() {
    let board = board_with_both();
    let work = add_teardrops(&board, None, &TeardropSetup::default());
    assert_eq!((work.spots, work.added, work.removed), (2, 2, 0));
    let mut history = History::new(board);
    history.apply(&work.command).unwrap();
    let after = history.board();
    let drops = teardrops(after);
    assert_eq!(drops.len(), 2);
    assert!(drops.iter().all(|z| z.priority >= 30_000 && z.fills.len() == 1));
    // The larger, on the pad, comes first, as KiCad gives it the first priority.
    assert_eq!(
        drops.iter().map(|z| (z.net, z.priority)).collect::<Vec<_>>(),
        [(NetId(2), 30_000), (NetId(1), 30_001)]
    );
    assert!(after.vias[0].teardrop.enabled);
    assert!(after.footprints[0].pads[0].teardrop.enabled);
    // The one on the via reaches 0.3 mm along the track from its edge, half its width.
    let via_drop = drops.iter().find(|z| z.net == NetId(1)).unwrap();
    let furthest = via_drop.outline[0].iter().map(|p| p.x).max().unwrap();
    assert_eq!(furthest, mm(0.3 + 0.3));
    // The one on the pad runs up the track, a track's width wide where it meets it.
    let pad_drop = drops.iter().find(|z| z.net == NetId(2)).unwrap();
    let ring = &pad_drop.outline[0];
    assert!(
        ring.contains(&at((9.9, -1.0))) && ring.contains(&at((10.1, -1.0))),
        "{ring:?}"
    );
}

#[test]
fn adding_again_makes_them_anew_and_removing_takes_them_all() {
    let board = board_with_both();
    let mut history = History::new(board);
    let first = add_teardrops(history.board(), None, &TeardropSetup::default());
    history.apply(&first.command).unwrap();
    let again = add_teardrops(history.board(), None, &TeardropSetup::default());
    assert_eq!((again.added, again.removed), (2, 2));
    history.apply(&again.command).unwrap();
    assert_eq!(teardrops(history.board()).len(), 2);
    let gone = remove_teardrops(history.board(), None);
    assert_eq!(gone.removed, 2);
    history.apply(&gone.command).unwrap();
    let after = history.board();
    assert!(teardrops(after).is_empty() && !after.vias[0].teardrop.enabled);
    // They keep their shapes, only switched off.
    assert_eq!(after.vias[0].teardrop.length_ratio, 0.5);
    history.undo();
    assert_eq!(teardrops(history.board()).len(), 2);
}

/// The board with teardrops after a command, and after those have been renewed.
fn with_renewed(command: &Command) -> (Board, Option<Board>) {
    let mut history = History::new(board_with_both());
    let all = add_teardrops(history.board(), None, &TeardropSetup::default());
    history.apply(&all.command).unwrap();
    let step = command.on(history.board()).unwrap();
    let renewed = renew_teardrops(history.board(), &step).map(|c| c.on(&step.board).unwrap().board);
    (step.board, renewed)
}

/// Around the outline of the only teardrop of a net.
fn extent(board: &Board, net: u32) -> [Nm; 4] {
    let of_net: Vec<&Zone> = teardrops(board).into_iter().filter(|z| z.net == NetId(net)).collect();
    let [zone] = of_net[..] else {
        panic!("{} teardrops", of_net.len())
    };
    let (xs, ys) = (zone.outline[0].iter().map(|p| p.x), zone.outline[0].iter().map(|p| p.y));
    [xs.clone().min(), ys.clone().min(), xs.max(), ys.max()].map(Option::unwrap)
}

#[test]
fn teardrops_go_where_their_copper_goes() {
    let items = vec![Item::Footprint(0), Item::Track(1)];
    let by = at((2.0, 1.0));
    let (moved, renewed) = with_renewed(&Command::Move { items, by });
    let renewed = renewed.unwrap();
    let was = extent(&moved, 2);
    assert_eq!(
        extent(&renewed, 2),
        [was[0] + by.x, was[1] + by.y, was[2] + by.x, was[3] + by.y]
    );
    assert_eq!(extent(&renewed, 1), extent(&moved, 1));
}

#[test]
fn a_part_without_its_track_loses_its_teardrop() {
    let items = vec![Item::Footprint(0)];
    let (_, renewed) = with_renewed(&Command::Move {
        items,
        by: at((5.0, 0.0)),
    });
    let renewed = renewed.unwrap();
    assert!(teardrops(&renewed).iter().all(|z| z.net == NetId(1)));
    // It still asks for one, for the next track.
    assert!(renewed.footprints[0].pads[0].teardrop.enabled);
}

#[test]
fn a_track_takes_its_teardrops_away_and_a_new_one_gets_some() {
    let gone = vec![Item::Track(0)];
    let (_, renewed) = with_renewed(&Command::Delete { items: gone });
    assert!(teardrops(&renewed.unwrap()).iter().all(|z| z.net == NetId(2)));
    let new = New::Track(sketch::track(1, 0, (0.0, 0.0), (0.0, 3.0)));
    let (_, renewed) = with_renewed(&Command::Add(vec![new]));
    assert_eq!(teardrops(&renewed.unwrap()).len(), 3);
}

#[test]
fn teardrops_stay_as_they_are_when_their_copper_does() {
    let (_, renewed) = with_renewed(&Command::Lock {
        items: vec![Item::Footprint(0)],
        locked: true,
    });
    assert!(renewed.is_none());
    // One that is deleted by itself stays away.
    let (_, renewed) = with_renewed(&Command::Delete {
        items: vec![Item::Zone(0)],
    });
    assert!(renewed.is_none());
    // A board that has none and asks for none gets none.
    let board = board_with_both();
    let items = vec![Item::Footprint(0)];
    let step = Command::Move {
        items,
        by: at((2.0, 0.0)),
    }
    .on(&board)
    .unwrap();
    assert!(renew_teardrops(&board, &step).is_none());
}

#[test]
fn teardrops_go_with_the_tracks_that_are_laid_again() {
    let mut history = History::new(board_with_both());
    let all = add_teardrops(history.board(), None, &TeardropSetup::default());
    history.apply(&all.command).unwrap();
    let board = history.board();
    let on_the_pad = board.zones.iter().position(|z| z.net == NetId(2)).unwrap();
    let mut attached = Attached::to(world(board), &[Item::Footprint(0)], Mode::default()).unwrap();
    let brought = attached.move_to(board, at((1.0, 0.0)));
    assert_eq!(brought.replaced, [Item::Track(1), Item::Zone(on_the_pad as u32)]);
    assert!(attached.move_to(board, Point::ZERO).replaced.is_empty());
}

#[test]
fn only_what_is_chosen_gets_them_and_loses_them() {
    let board = board_with_both();
    let mut history = History::new(board);
    let via_only = add_teardrops(history.board(), Some(&[Item::Via(0)]), &TeardropSetup::default());
    assert_eq!((via_only.spots, via_only.added), (1, 1));
    history.apply(&via_only.command).unwrap();
    // Choosing the track up from the pad is choosing the pad.
    let by_track = add_teardrops(history.board(), Some(&[Item::Track(1)]), &TeardropSetup::default());
    assert_eq!((by_track.spots, by_track.added, by_track.removed), (1, 1, 0));
    history.apply(&by_track.command).unwrap();
    let part = remove_teardrops(history.board(), Some(&[Item::Footprint(0)]));
    assert_eq!(part.removed, 1);
    let Command::Teardrops { set, .. } = &part.command else {
        panic!()
    };
    assert_eq!(set[0].0, Anchor::Pad(0, 0));
    history.apply(&part.command).unwrap();
    assert_eq!(teardrops(history.board())[0].net, NetId(1));
}

#[test]
fn the_board_setup_says_what_gets_them_and_how_long() {
    let board = board_with_both();
    let setup = TeardropSetup {
        vias: false,
        ..TeardropSetup::default()
    };
    assert_eq!(add_teardrops(&board, None, &setup).spots, 1);
    let round_only = TeardropSetup {
        round_only: true,
        ..TeardropSetup::default()
    };
    assert_eq!(add_teardrops(&board, None, &round_only).spots, 1);
    // A track as wide as the via is too wide for one.
    let mut wide = board.clone();
    Arc::make_mut(&mut wide.tracks)[0].width = mm(0.6);
    assert_eq!(add_teardrops(&wide, None, &TeardropSetup::default()).added, 1);
}

#[test]
fn a_track_wholly_inside_or_beside_gets_none() {
    let mut board = board_with_both();
    Arc::make_mut(&mut board.tracks)[0] = sketch::track(1, 0, (0.0, 0.0), (0.1, 0.0));
    Arc::make_mut(&mut board.tracks).push(sketch::track(1, 0, (0.0, 2.0), (3.0, 2.0)));
    assert_eq!(
        add_teardrops(&board, Some(&[Item::Via(0)]), &TeardropSetup::default()).added,
        0
    );
}

#[test]
fn choosing_a_teardrop_itself_removes_it() {
    let mut history = History::new(board_with_both());
    let added = add_teardrops(history.board(), None, &TeardropSetup::default());
    history.apply(&added.command).unwrap();
    let on_via = history
        .board()
        .zones
        .iter()
        .position(|z| z.teardrop && z.net == NetId(1))
        .unwrap();
    let gone = remove_teardrops(history.board(), Some(&[Item::Zone(on_via as u32)]));
    assert_eq!(gone.removed, 1);
    history.apply(&gone.command).unwrap();
    assert_eq!(teardrops(history.board()).len(), 1);
    assert!(!history.board().vias[0].teardrop.enabled);
}

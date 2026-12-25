//! Areas and outlines drawn by clicks, and their corners moved, added and taken away, as far as the saved file.

mod common;

use common::*;
use ecad_edit::outline::{Bend, Drawing, Grip, Leg, drag_grip, grips, remove_corner};
use ecad_edit::*;
use ecad_kicad::write_board;
use ecad_model::*;

fn p(x: f64, y: f64) -> Point {
    Point::mm(x, y)
}

/// What the file holds after the board is saved and read again.
fn saved(loaded: &ecad_kicad::LoadedBoard, board: &Board) -> Board {
    let written = write_board(loaded, board).unwrap();
    let text = written.to_bytes();
    let folder = Folder::new("corners");
    let path = folder.0.join("saved.kicad_pcb");
    std::fs::write(&path, text).unwrap();
    load(&path).board
}

fn area_of(board: &Board) -> usize {
    board.zones.iter().position(|z| z.keepout.is_none()).unwrap()
}

#[test]
fn a_drawn_rule_area_is_saved_as_kicad_has_it() {
    let loaded = load(&small());
    let mut drawing = Drawing::new(p(110., 90.), Bend::FortyFive);
    drawing.add(p(120., 94.));
    drawing.add(p(110., 100.));
    let ring = drawing.ring().unwrap();
    assert_eq!(
        ring,
        [p(110., 90.), p(116., 90.), p(120., 94.), p(116., 94.), p(110., 100.)]
    );
    let forbids = Keepout {
        tracks: true,
        vias: true,
        copper: true,
        ..Keepout::default()
    };
    let layer = loaded.board.copper().next().unwrap();
    let new = New::area(
        std::iter::once(layer).collect(),
        NetId::NONE,
        ring.clone(),
        Some(forbids),
    );
    let mut history = History::new(loaded.board.clone());
    history.apply(&Command::Add(vec![new])).unwrap();
    let back = saved(&loaded, history.board());
    let rule = back.zones.iter().find(|z| z.keepout.is_some()).unwrap();
    assert_eq!((rule.outline.clone(), rule.keepout), (vec![ring], Some(forbids)));
    // It may forbid other things afterwards, and that is saved too.
    let n = history.board().zones.iter().position(|z| z.keepout.is_some()).unwrap() as u32;
    let everything = Keepout {
        pads: true,
        footprints: true,
        ..forbids
    };
    let to = Setting::Area(AreaSetting::Forbids(everything));
    history
        .apply(&Command::Set {
            items: vec![Item::Zone(n)],
            to,
        })
        .unwrap();
    let back = saved(&loaded, history.board());
    assert_eq!(back.zones.iter().find_map(|z| z.keepout), Some(everything));
}

#[test]
fn a_copper_area_forbids_nothing() {
    let loaded = load(&small());
    let area = area_of(&loaded.board) as u32;
    let to = Setting::Area(AreaSetting::Forbids(Keepout::default()));
    let refused = Command::Set {
        items: vec![Item::Zone(area)],
        to,
    }
    .on(&loaded.board);
    assert!(refused.is_err());
}

#[test]
fn the_corners_of_an_area_move_come_and_go() {
    let loaded = load(&small());
    let item = Item::Zone(area_of(&loaded.board) as u32);
    let ring = loaded.board.zones[area_of(&loaded.board)].outline[0].clone();
    let corners = grips(&loaded.board, item);
    assert_eq!(corners.len(), 2 * ring.len());
    let mut history = History::new(loaded.board.clone());
    let to = ring[0] + Point::mm(1., 1.);
    history
        .apply(&drag_grip(history.board(), item, Grip::Corner(ring[0]), to).unwrap())
        .unwrap();
    let middle = Grip::Middle(to, ring[1]);
    let added = middle.at() + Point::mm(0., -2.);
    history
        .apply(&drag_grip(history.board(), item, middle, added).unwrap())
        .unwrap();
    let outline = &history.board().zones[area_of(history.board())].outline[0];
    assert_eq!(outline[..3], [to, added, ring[1]]);
    assert_eq!(outline.len(), ring.len() + 1);
    let back = saved(&loaded, history.board());
    assert_eq!(&back.zones[area_of(&back)].outline[0], outline);
    history
        .apply(&remove_corner(history.board(), item, added).unwrap())
        .unwrap();
    assert_eq!(
        history.board().zones[area_of(history.board())].outline[0].len(),
        ring.len()
    );
    history.undo();
    assert_eq!(
        history.board().zones[area_of(history.board())].outline[0].len(),
        ring.len() + 1
    );
}

#[test]
fn an_area_keeps_three_corners() {
    let loaded = load(&small());
    let new = New::area(
        std::iter::once(LayerId(0)).collect(),
        NetId::NONE,
        vec![p(0., 0.), p(5., 0.), p(0., 5.)],
        None,
    );
    let board = Command::Add(vec![new]).on(&loaded.board).unwrap().board;
    let item = Item::Zone(board.zones.len() as u32 - 1);
    assert!(remove_corner(&board, item, p(5., 0.)).is_err());
}

/// The board's edge, which is a box in the small board.
fn edge(board: &Board) -> (Item, [Point; 4]) {
    let n = board
        .shapes
        .iter()
        .position(|s| matches!(s.kind, ShapeKind::Rect { .. }))
        .unwrap();
    let corners = [p(100., 80.), p(150., 80.), p(150., 120.), p(100., 120.)];
    (Item::Shape(n as u32), corners)
}

#[test]
fn a_box_keeps_square_until_it_gets_another_corner() {
    let loaded = load(&small());
    let (item, corners) = edge(&loaded.board);
    let mut history = History::new(loaded.board.clone());
    history
        .apply(&drag_grip(history.board(), item, Grip::Corner(corners[2]), p(160., 125.)).unwrap())
        .unwrap();
    let (Item::Shape(n), _) = edge(history.board()) else {
        unreachable!()
    };
    assert_eq!(
        history.board().shapes[n as usize].kind,
        ShapeKind::Rect {
            a: p(160., 125.),
            b: corners[0],
            radius: 0
        }
    );
    history.undo();
    let done = history.apply(
        &drag_grip(
            history.board(),
            item,
            Grip::Middle(corners[0], corners[1]),
            p(125., 70.),
        )
        .unwrap(),
    );
    let added = done.unwrap().change.added;
    let Item::Shape(n) = added[0] else {
        panic!("a new outline")
    };
    let ring = vec![corners[0], p(125., 70.), corners[1], corners[2], corners[3]];
    assert_eq!(
        history.board().shapes[n as usize].kind,
        ShapeKind::Polygon(vec![ring.clone()])
    );
    let back = saved(&loaded, history.board());
    assert!(
        back.shapes
            .iter()
            .any(|s| s.kind == ShapeKind::Polygon(vec![ring.clone()]))
    );
}

#[test]
fn lines_that_meet_move_together_and_join_when_their_corner_goes() {
    let loaded = load(&small());
    let legs = [Leg::Line(p(0., 0.), p(10., 0.)), Leg::Line(p(10., 0.), p(10., 10.))];
    let lines: Vec<New> = legs
        .iter()
        .map(|leg| match *leg {
            Leg::Line(start, end) => New::outline(&loaded.board, ShapeKind::Line { start, end }).unwrap(),
            Leg::Arc(arc) => New::outline(&loaded.board, ShapeKind::Arc(arc)).unwrap(),
        })
        .collect();
    let mut history = History::new(loaded.board.clone());
    let added = history.apply(&Command::Add(lines)).unwrap().change.added;
    let first = added[0];
    let kind = |h: &History, item: Item| {
        let Item::Shape(n) = item else { unreachable!() };
        h.board().shapes[n as usize].kind.clone()
    };
    history
        .apply(&drag_grip(history.board(), first, Grip::Corner(p(10., 0.)), p(12., 1.)).unwrap())
        .unwrap();
    assert_eq!(
        kind(&history, added[1]),
        ShapeKind::Line {
            start: p(12., 1.),
            end: p(10., 10.)
        }
    );
    history
        .apply(&remove_corner(history.board(), first, p(12., 1.)).unwrap())
        .unwrap();
    let count = history.board().shapes.len();
    assert_eq!(count, loaded.board.shapes.len() + 1);
    let last = Item::Shape(count as u32 - 1);
    assert_eq!(
        kind(&history, last),
        ShapeKind::Line {
            start: p(0., 0.),
            end: p(10., 10.)
        }
    );
    let split = drag_grip(history.board(), last, Grip::Middle(p(0., 0.), p(10., 10.)), p(3., 7.)).unwrap();
    history.apply(&split).unwrap();
    assert_eq!(history.board().shapes.len(), count + 1);
}

#[test]
fn the_end_of_an_arc_moves_and_the_arc_keeps_its_shape() {
    let loaded = load(&small());
    let half = Arc3 {
        start: p(0., 0.),
        mid: p(1., 1.),
        end: p(2., 0.),
    };
    let new = New::outline(&loaded.board, ShapeKind::Arc(half)).unwrap();
    let mut history = History::new(loaded.board.clone());
    let item = history.apply(&Command::Add(vec![new])).unwrap().change.added[0];
    history
        .apply(&drag_grip(history.board(), item, Grip::Corner(p(2., 0.)), p(0., 4.)).unwrap())
        .unwrap();
    let Item::Shape(n) = item else { unreachable!() };
    let ShapeKind::Arc(arc) = history.board().shapes[n as usize].kind else {
        panic!("an arc")
    };
    assert_eq!((arc.start, arc.end, arc.mid), (p(0., 0.), p(0., 4.), p(-2., 2.)));
}

/// KiCad reads what was drawn, and finds the new outline whole. Its checks of 10.0.0 never report what a rule area
/// forbids, not even on a board of its own making, so that is left to `ecad-check`. Needs KiCad:
/// `cargo test -p ecad-edit --test corners -- --ignored`.
#[test]
#[ignore]
fn kicad_reads_what_was_drawn() {
    let loaded = load(&small());
    let top = loaded.board.copper().next().unwrap();
    let on_top = || std::iter::once(top).collect();
    let gnd = loaded.board.net("GND").unwrap();
    let copper = New::area(
        on_top(),
        gnd,
        vec![p(102., 82.), p(108., 82.), p(108., 88.), p(102., 88.)],
        None,
    );
    let forbids = Keepout {
        tracks: true,
        ..Keepout::default()
    };
    let rule = New::area(
        on_top(),
        NetId::NONE,
        vec![p(113., 98.), p(116., 98.), p(116., 102.)],
        Some(forbids),
    );
    let mut drawing = Drawing::new(p(160., 80.), Bend::Arc);
    for at in [p(170., 80.), p(170., 100.)] {
        drawing.add(at);
    }
    let mut outline: Vec<New> = drawing
        .closed()
        .unwrap()
        .into_iter()
        .map(|leg| match leg {
            Leg::Line(start, end) => New::outline(&loaded.board, ShapeKind::Line { start, end }).unwrap(),
            Leg::Arc(arc) => New::outline(&loaded.board, ShapeKind::Arc(arc)).unwrap(),
        })
        .collect();
    outline.extend([copper, rule]);
    let board = Command::Add(outline).on(&loaded.board).unwrap().board;
    let (folder, path) = copy_of(&small());
    let written = write_board(&loaded, &board).unwrap();
    let text = String::from_utf8_lossy(&written.to_bytes()).into_owned();
    let known: Vec<&str> = text.lines().filter(|l| !l.contains("(future_word")).collect();
    std::fs::write(&path, known.join("\n")).unwrap();
    let report = folder.0.join("drc.json");
    let asked = ["pcb", "drc", "--format", "json", "--severity-all", "--refill-zones"];
    assert!(kicad(&[&asked[..], &["-o", &shown(&report), &shown(&path)]].concat()));
    let report = std::fs::read_to_string(report).unwrap();
    assert!(!report.contains("\"invalid_outline\""), "{report}");
    let back = load(&path).board;
    assert_eq!(back.zones.len(), loaded.board.zones.len() + 2);
    assert_eq!(back.shapes.len(), loaded.board.shapes.len() + 3);
}

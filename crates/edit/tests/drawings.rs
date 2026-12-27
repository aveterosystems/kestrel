//! Lines, shapes, texts, mounting holes and arrays drawn on a board, as far as the saved file and KiCad's own reading
//! of it.

mod common;

use std::sync::Arc;

use common::*;
use ecad_edit::outline::{Grip, ShapeTool, drag_grip};
use ecad_edit::*;
use ecad_kicad::{LoadedBoard, write_board};
use ecad_model::*;

fn p(x: f64, y: f64) -> Point {
    Point::mm(x, y)
}

/// Writes the board beside a copy of the small board's project, and gives the path.
fn written(loaded: &LoadedBoard, board: &Board, folder: &Folder) -> std::path::PathBuf {
    let path = folder.0.join("saved.kicad_pcb");
    std::fs::write(&path, write_board(loaded, board).unwrap().to_bytes()).unwrap();
    path
}

fn drawing(board: &Board, kind: ShapeKind, layer: &str, fill: Fill) -> New {
    New::Shape(Shape {
        kind,
        width: MM / 10,
        style: LineStyle::Solid,
        fill,
        layer: board.layer(layer).unwrap(),
        net: NetId::NONE,
        src: None,
    })
}

fn text(board: &Board, words: &str, at: Point) -> New {
    New::Text(Text {
        text: words.into(),
        at,
        angle: 0.0,
        style: TextStyle {
            size: (MM, MM),
            thickness: Some(MM * 15 / 100),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Centre,
            v: VAlign::Middle,
            face: None,
        },
        layer: board.layer("F.SilkS").unwrap(),
        knockout: false,
        outlines: None,
        visible: true,
        room: None,
        src: None,
    })
}

#[test]
fn every_kind_of_drawing_is_saved_and_read_back() {
    let loaded = load(&small());
    let b = &loaded.board;
    let kinds = [
        ShapeTool::Circle.shape(&[p(120., 90.), p(122., 90.)]).unwrap(),
        ShapeTool::Rectangle.shape(&[p(125., 88.), p(130., 92.)]).unwrap(),
        ShapeTool::Arc
            .shape(&[p(132., 90.), p(134., 88.), p(136., 90.)])
            .unwrap(),
        ShapeKind::Line {
            start: p(120., 95.),
            end: p(130., 95.),
        },
        ShapeKind::Polygon(vec![vec![p(132., 94.), p(136., 94.), p(134., 97.)]]),
    ];
    let new: Vec<New> = kinds
        .iter()
        .map(|k| drawing(b, k.clone(), "F.SilkS", Fill::None))
        .chain([drawing(b, kinds[4].clone(), "F.Cu", Fill::Solid)])
        .collect();
    let board = Command::Add(new).on(b).unwrap().board;
    let folder = Folder::new("drawings");
    let back = load(&written(&loaded, &board, &folder)).board;
    let added = &back.shapes[b.shapes.len()..];
    assert_eq!(added.iter().map(|s| s.kind.clone()).collect::<Vec<_>>()[..5], kinds);
    assert_eq!(added[5].fill, Fill::Solid);
}

#[test]
fn a_drawing_refuses_what_has_no_room() {
    assert!(ShapeTool::Circle.shape(&[p(1., 1.), p(1., 1.)]).is_err());
    let b = load(&small()).board;
    let empty = drawing(
        &b,
        ShapeKind::Polygon(vec![vec![p(0., 0.), p(1., 1.)]]),
        "F.SilkS",
        Fill::None,
    );
    assert!(Command::Add(vec![empty]).on(&b).is_err());
}

#[test]
fn a_filled_circle_can_be_grown_and_emptied_again() {
    let loaded = load(&small());
    let circle = ShapeTool::Circle.shape(&[p(120., 90.), p(121., 90.)]).unwrap();
    let mut h = History::new(loaded.board.clone());
    let new = drawing(h.board(), circle, "F.SilkS", Fill::Solid);
    let added = step(&mut h, Command::Add(vec![new]));
    let item = added.change.added[0];
    let grow = drag_grip(h.board(), item, Grip::Corner(p(121., 90.)), p(123., 90.)).unwrap();
    step(&mut h, grow);
    let to = Setting::Fill(Fill::None);
    step(&mut h, Command::Set { items: vec![item], to });
    let folder = Folder::new("circle");
    let back = load(&written(&loaded, h.board(), &folder)).board;
    let saved = back.shapes.last().unwrap();
    let wanted = ShapeKind::Circle {
        centre: p(120., 90.),
        radius: 3 * MM,
    };
    assert_eq!((&saved.kind, saved.fill), (&wanted, Fill::None));
    // A line has no inside to fill.
    let line = ShapeKind::Line {
        start: p(120., 95.),
        end: p(130., 95.),
    };
    let line = Command::Add(vec![drawing(h.board(), line, "F.SilkS", Fill::None)])
        .on(h.board())
        .unwrap();
    let to = Setting::Fill(Fill::Solid);
    let items = line.change.added.clone();
    assert!(Command::Set { items, to }.on(&line.board).is_err());
}

#[test]
fn how_a_text_looks_is_saved() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    let new = text(h.board(), "${LAYER}", p(120., 80.));
    let added = step(&mut h, Command::Add(vec![new]));
    let item = added.change.added[0];
    let settings = [
        TextSetting::Words("On ${LAYER}".into()),
        TextSetting::Height(2 * MM),
        TextSetting::Thickness(MM / 4),
        TextSetting::Bold(true),
        TextSetting::Italic(true),
        TextSetting::Align(HAlign::Left),
    ];
    for to in settings {
        step(
            &mut h,
            Command::Set {
                items: vec![item],
                to: Setting::Text(to),
            },
        );
    }
    let bottom = h.board().layer("B.SilkS").unwrap();
    step(
        &mut h,
        Command::Set {
            items: vec![item],
            to: Setting::Layer(bottom),
        },
    );
    let folder = Folder::new("texts");
    let back = load(&written(&loaded, h.board(), &folder)).board;
    let saved = back.texts.last().unwrap();
    assert_eq!(&*saved.text, "On ${LAYER}");
    let style = &saved.style;
    assert_eq!((style.size, style.thickness), ((2 * MM, 2 * MM), Some(MM / 4)));
    assert_eq!((style.bold, style.italic, style.h), (true, true, HAlign::Left));
    assert!(style.mirrored, "a text on the bottom is read from below");
    let too_thick = Setting::Text(TextSetting::Thickness(2 * MM));
    assert!(
        Command::Set {
            items: vec![item],
            to: too_thick
        }
        .on(h.board())
        .is_err()
    );
    let nothing = Setting::Text(TextSetting::Words(" ".into()));
    assert!(
        Command::Set {
            items: vec![item],
            to: nothing
        }
        .on(h.board())
        .is_err()
    );
}

#[test]
fn mounting_holes_are_saved_with_the_next_reference() {
    let loaded = load(&small());
    let b = &loaded.board;
    let kinds = [HoleKind::Unplated, HoleKind::Plated, HoleKind::PlatedWithRing];
    let mut board = b.clone();
    for (n, kind) in kinds.into_iter().enumerate() {
        let hole = MountingHole { drill: 3_200_000, kind };
        let new = New::mounting_hole(&board, hole, p(100. + 10. * n as f64, 80.)).unwrap();
        board = Command::Add(vec![new]).on(&board).unwrap().board;
    }
    let too_small = MountingHole {
        drill: 0,
        kind: HoleKind::Plated,
    };
    assert!(New::mounting_hole(b, too_small, p(0., 0.)).is_err());
    let folder = Folder::new("holes");
    let back = load(&written(&loaded, &board, &folder)).board;
    let holes = &back.footprints[b.footprints.len()..];
    let names: Vec<_> = holes.iter().map(|f| (f.reference(), &*f.library)).collect();
    assert_eq!(
        names,
        [
            ("H1", "MountingHole:MountingHole_3.2mm_M3"),
            ("H2", "MountingHole:MountingHole_3.2mm_M3_Plated"),
            ("H3", "MountingHole:MountingHole_3.2mm_M3_Pad")
        ]
    );
    let pads: Vec<_> = holes.iter().map(|f| (f.pads[0].kind, f.pads[0].size.0)).collect();
    assert_eq!(
        pads,
        [
            (PadKind::Unplated, 3_200_000),
            (PadKind::Through, 3_200_000),
            (PadKind::Through, 6_400_000)
        ]
    );
    assert!(holes.iter().all(|f| f.flags.not_in_bom && f.flags.not_in_positions));
}

#[test]
fn test_points_are_made_as_the_library_has_them() {
    let loaded = load(&small());
    let b = &loaded.board;
    let net = b.tracks[0].net;
    let pad = TestPoint { size: MM, hole: None };
    let through = TestPoint {
        size: 3 * MM / 2,
        hole: Some(7 * MM / 10),
    };
    let mut board = b.clone();
    for (n, (point, side)) in [(pad, Side::Top), (pad, Side::Bottom), (through, Side::Top)]
        .into_iter()
        .enumerate()
    {
        let new = New::test_point(&board, point, net, side, p(100. + 10. * n as f64, 80.)).unwrap();
        board = Command::Add(vec![new]).on(&board).unwrap().board;
    }
    for wrong in [(0, None), (30 * MM, None), (MM, Some(MM)), (MM, Some(0))] {
        let wrong = TestPoint {
            size: wrong.0,
            hole: wrong.1,
        };
        assert!(
            New::test_point(b, wrong, net, Side::Top, Point::ZERO).is_err(),
            "{wrong:?}"
        );
    }
    let folder = Folder::new("test-points");
    let back = load(&written(&loaded, &board, &folder)).board;
    let made = &back.footprints[b.footprints.len()..];
    let names: Vec<_> = made.iter().map(|f| (f.reference(), &*f.library, f.side)).collect();
    assert_eq!(
        names,
        [
            ("TP1", "TestPoint:TestPoint_Pad_D1.0mm", Side::Top),
            ("TP2", "TestPoint:TestPoint_Pad_D1.0mm", Side::Bottom),
            ("TP3", "TestPoint:TestPoint_THTPad_D1.5mm_Drill0.7mm", Side::Top)
        ]
    );
    let layer = |name: &str| back.layer(name).unwrap();
    let on = |n: usize| made[n].pads[0].layers;
    assert_eq!(on(0), [layer("F.Cu"), layer("F.Mask")].into_iter().collect());
    assert_eq!(on(1), [layer("B.Cu"), layer("B.Mask")].into_iter().collect());
    assert!(on(2).contains(layer("F.Cu")) && on(2).contains(layer("B.Cu")) && on(2).contains(layer("B.Mask")));
    for part in made {
        let pad = &part.pads[0];
        assert_eq!((pad.net, pad.used_as), (net, PadUse::TestPoint));
        assert!(part.flags.board_only && part.flags.not_in_bom && part.flags.not_in_positions);
    }
}

#[test]
fn an_array_is_pasted_with_new_references() {
    let b = load(&small()).board;
    let clipboard = Arc::new(Clipboard::copy(&b, &[R1]).unwrap());
    let grid = Array::Grid {
        rows: 2,
        columns: 3,
        pitch: p(5., 4.),
    };
    let command = Command::PasteArray {
        clipboard: clipboard.clone(),
        by: p(0., 10.),
        array: grid,
        renumber: true,
    };
    let mut h = History::new(b.clone());
    let pasted = step(&mut h, command).board;
    let copies = &pasted.footprints[b.footprints.len()..];
    let refs: Vec<_> = copies.iter().map(|f| f.reference()).collect();
    assert_eq!(refs, ["R2", "R3", "R4", "R5", "R6", "R7"]);
    let from = b.footprints[0].place.at;
    assert_eq!(copies[5].place.at, from + p(10., 14.));
    let circle = Array::Circle {
        count: 4,
        angle: 90.,
        centre: from + p(10., 0.),
    };
    let command = Command::PasteArray {
        clipboard,
        by: Point::ZERO,
        array: circle,
        renumber: false,
    };
    let round = command.on(&b).unwrap().board;
    let copies = &round.footprints[b.footprints.len()..];
    assert_eq!(copies[2].place.at, from + p(20., 0.));
    assert_eq!(copies[1].place.angle.rem_euclid(360.), 90.);
    assert!(copies.iter().all(|f| f.reference() == "R1"));
    let none = Array::Grid {
        rows: 0,
        columns: 3,
        pitch: p(1., 1.),
    };
    assert!(none.places().is_err());
    let stacked = Array::Circle {
        count: 3,
        angle: 360.,
        centre: Point::ZERO,
    };
    assert!(stacked.places().is_err());
}

/// What KiCad itself makes of new drawings, texts and holes: it reads every one, and its checks find nothing wrong
/// with how they are written.
#[test]
#[ignore]
fn kicad_reads_every_new_drawing() {
    let loaded = load(&small());
    let b = &loaded.board;
    let circle = ShapeTool::Circle.shape(&[p(120., 90.), p(122., 90.)]).unwrap();
    let mut new = vec![
        drawing(b, circle, "Dwgs.User", Fill::Solid),
        text(b, "${LAYER}", p(120., 80.)),
    ];
    for (n, kind) in [HoleKind::Unplated, HoleKind::PlatedWithRing].into_iter().enumerate() {
        let hole = MountingHole { drill: 2_700_000, kind };
        let board = Command::Add(new.clone()).on(b).unwrap().board;
        new.push(New::mounting_hole(&board, hole, p(100. + 10. * n as f64, 75.)).unwrap());
    }
    let board = Command::Add(new).on(b).unwrap().board;
    let (folder, path) = copy_of(&small());
    let written = write_board(&loaded, &board).unwrap();
    let text = String::from_utf8_lossy(&written.to_bytes()).into_owned();
    // The small board has a word from a later KiCad on purpose, which this one would refuse.
    let known: Vec<&str> = text.lines().filter(|l| !l.contains("(future_word")).collect();
    std::fs::write(&path, known.join("\n")).unwrap();
    if let Ok(keep) = std::env::var("KEEP_DRAWN") {
        std::fs::copy(&path, keep).unwrap();
    }
    let report = folder.0.join("drc.json");
    let asked = ["pcb", "drc", "--format", "json", "--severity-all"];
    assert!(kicad(&[&asked[..], &["-o", &shown(&report), &shown(&path)]].concat()));
    let report = std::fs::read_to_string(report).unwrap();
    assert!(!report.contains("parse"), "{report}");
    let upgraded = folder.0.join("upgraded.kicad_pcb");
    std::fs::copy(&path, &upgraded).unwrap();
    assert!(kicad(&["pcb", "upgrade", "--force", &shown(&upgraded)]));
    let back = load(&upgraded).board;
    assert_eq!(back.footprints.len(), b.footprints.len() + 2);
    assert_eq!(back.texts.len(), b.texts.len() + 1);
}

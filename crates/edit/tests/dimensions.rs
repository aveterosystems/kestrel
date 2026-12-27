//! Dimensions put on a board and changed, as far as the saved file and KiCad's own reading of it.

mod common;

use std::sync::Arc;

use common::compare::*;
use common::*;
use ecad_dimension::settle;
use ecad_edit::*;
use ecad_kicad::{Tree, write_board};
use ecad_model::*;

fn p(x: f64, y: f64) -> Point {
    Point::mm(x, y)
}

fn dimension(board: &Board, kind: DimensionKind) -> Dimension {
    let mut text = board.dimensions.values().next().unwrap().text.clone().unwrap();
    (text.at, text.src) = (p(135.0, 88.0), None);
    let mut new = Dimension {
        kind,
        start: p(110.0, 85.0),
        end: p(120.0, 88.0),
        height: mm(6.0),
        layer: board.layer("Dwgs.User").unwrap(),
        style: DimensionStyle {
            line_width: mm(0.1),
            arrow: mm(1.27),
            is_inward: false,
            gap: mm(0.5),
            past: mm(0.6),
        },
        value: DimensionValue {
            said: None,
            prefix: "about \"".into(),
            suffix: "\"".into(),
            unit: Some(DimensionUnit::Millimetres),
            unit_shown: UnitShown::InBrackets,
            precision: 2,
            is_short: true,
        },
        text_place: TextPlace::Outside,
        is_aligned: true,
        text: (kind != DimensionKind::Centre).then_some(text),
    };
    settle(&mut new, DimensionUnit::Millimetres);
    new
}

/// One of each kind, with every setting used by one of them.
fn all_kinds(board: &Board) -> Vec<Dimension> {
    let of = |kind| dimension(board, kind);
    let frame = TextBorder::Circle;
    let mut all = vec![
        of(DimensionKind::Aligned),
        of(DimensionKind::Orthogonal { is_upright: false }),
        of(DimensionKind::Orthogonal { is_upright: true }),
        of(DimensionKind::Radial { on: mm(3.81) }),
        of(DimensionKind::Leader { frame }),
        of(DimensionKind::Centre),
    ];
    all[0].text_place = TextPlace::Inline;
    all[0].value.unit = Some(DimensionUnit::Mils);
    all[1].style.is_inward = true;
    all[2].is_aligned = false;
    all[2].value.unit = Some(DimensionUnit::Inches);
    all[4].value.said = Some("see \\ note".into());
    all[4].value.unit_shown = UnitShown::No;
    // A file has these for the kinds with a crossbar only, and a mark of a centre says nothing.
    for d in &mut all[3..] {
        (d.height, d.style.past) = (0, ecad_dimension::usual_past(d.style.arrow));
    }
    all[5].value = DimensionValue {
        said: None,
        prefix: "".into(),
        suffix: "".into(),
        unit: None,
        unit_shown: UnitShown::Plain,
        precision: 4,
        is_short: false,
    };
    all.iter_mut().for_each(|d| settle(d, DimensionUnit::Millimetres));
    all
}

fn put(of: Option<Item>, to: &Dimension) -> Command {
    let to = Box::new(to.clone());
    Command::Dimension { of, to }
}

fn again(tree: &Tree) -> Board {
    let folder = Folder::new("dimensions");
    let path = folder.0.join("a.kicad_pcb");
    std::fs::write(&path, tree.to_bytes()).unwrap();
    load(&path).board
}

/// A line of the dimension that the small board has.
fn line_of_small(board: &Board) -> Item {
    let src = *board.dimensions.keys().next().unwrap();
    Item::Shape(board.shapes.iter().position(|s| s.src == Some(src)).unwrap() as u32)
}

#[test]
fn every_kind_is_read_back_as_it_was_put() {
    let loaded = load(&small());
    let mut h = History::new(loaded.board.clone());
    for d in all_kinds(&loaded.board) {
        let done = step(&mut h, put(None, &d));
        assert!(done.change.changed.is_empty() && done.change.added.len() > 1);
    }
    assert_eq!(h.board().dimensions.len(), 7);
    let tree = write_board(&loaded, h.board()).unwrap();
    let read = again(&tree);
    assert_same_but_names(&read, h.board());
    // As with KiCad, a dimension and its text have one name.
    assert_eq!(read.dimensions.len(), 7);
}

#[test]
fn a_change_keeps_the_name_and_the_rest_of_the_file() {
    let loaded = load(&small());
    let old = written(&loaded, &loaded.board);
    let item = line_of_small(&loaded.board);
    let mut to = loaded.board.dimensions.values().next().unwrap().clone();
    to.value.prefix = "W ".into();
    to.text_place = TextPlace::Inline;
    settle(&mut to, DimensionUnit::Millimetres);
    let mut h = History::new(loaded.board.clone());
    let done = step(&mut h, put(Some(item), &to));
    // The text now stands in a gap of the crossbar.
    assert_eq!(done.change.added.len(), done.change.removed.len() + 1);
    let new = written(&loaded, h.board());
    let around = |text: &str| {
        let (before, rest) = text.split_once("\t(dimension").unwrap();
        let end = rest.find("\n\t)\n").unwrap();
        (before.to_owned(), rest[end..].to_owned(), rest[..end].to_owned())
    };
    let ((before, after, _), (new_before, new_after, now)) = (around(&old), around(&new));
    assert_eq!((before, after), (new_before, new_after));
    assert_eq!(now.matches("30000000-0000-4000-8000-000000000004").count(), 2);
    assert!(
        now.contains("(prefix \"W \")") && now.contains("\"W 50.0000 mm\""),
        "{now}"
    );
    let tree = write_board(&loaded, h.board()).unwrap();
    assert_same_but_names(&again(&tree), h.board());
}

#[test]
fn a_setting_that_draws_nothing_else_is_saved() {
    let loaded = load(&small());
    let mut to = loaded.board.dimensions.values().next().unwrap().clone();
    to.text_place = TextPlace::Free;
    let board = edited(&loaded, &[put(Some(line_of_small(&loaded.board)), &to)]);
    assert!(written(&loaded, &board).contains("(text_position_mode 2)"));
}

#[test]
fn what_is_measured_moves_with_the_lines() {
    let loaded = load(&small());
    let new: Vec<_> = all_kinds(&loaded.board).iter().map(|d| put(None, d)).collect();
    let board = edited(&loaded, &new);
    let items: Vec<Item> = (0..board.shapes.len() as u32).map(Item::Shape).collect();
    let about = Pivot::Point(p(120.0, 80.0));
    let motions = [
        Command::Move {
            items: items.clone(),
            by: p(3.0, -2.0),
        },
        Command::Rotate {
            items: items.clone(),
            angle: 90.0,
            about,
        },
        Command::TurnOver { items, about },
    ];
    for motion in motions {
        let moved = motion.on(&board).unwrap().board;
        for (src, d) in &*moved.dimensions {
            let drawn = ecad_dimension::drawn(d, Some(*src));
            let on_board = moved.texts.iter().find(|t| t.src == Some(*src));
            assert_eq!(drawn.text.as_ref(), on_board, "{motion:?}");
            let ends = |shapes: &mut dyn Iterator<Item = &Shape>| {
                Rect::around(
                    shapes
                        .filter_map(|s| match s.kind {
                            ShapeKind::Line { start, end } => Some([start, end]),
                            _ => None,
                        })
                        .flatten(),
                )
            };
            let (a, b) = (
                ends(&mut drawn.shapes.iter()),
                ends(&mut moved.shapes.iter().filter(|s| s.src == Some(*src))),
            );
            let is_near = |a: Point, b: Point| a.distance(b) < 10.0;
            assert!(
                is_near(a.min, b.min) && is_near(a.max, b.max),
                "{motion:?} {d:?}\n{a:?}\n{b:?}"
            );
        }
    }
}

#[test]
fn a_layer_and_a_width_go_for_the_whole_dimension() {
    let mut h = history();
    let item = line_of_small(h.board());
    let layer = h.board().layer("F.SilkS").unwrap();
    for to in [Setting::Layer(layer), Setting::Width(mm(0.3))] {
        let items = vec![item];
        step(&mut h, Command::Set { items, to });
    }
    let d = h.board().dimensions.values().next().unwrap();
    assert_eq!((d.layer, d.style.line_width), (layer, mm(0.3)));
    assert_eq!(d.text.as_ref().unwrap().layer, layer);
}

#[test]
fn a_copy_on_another_board_is_still_a_dimension() {
    let from = load(&small()).board;
    let to = load(&rare());
    let clipboard = Arc::new(Clipboard::copy(&from, &[line_of_small(&from)]).unwrap());
    let count = to.board.dimensions.len();
    let by = p(0.0, 10.0);
    let board = edited(&to, &[Command::Paste { clipboard, by }]);
    assert_eq!(board.dimensions.len(), count + 1);
    let (old, new) = (
        from.dimensions.values().next().unwrap(),
        board.dimensions.values().last().unwrap(),
    );
    assert_eq!((new.start, new.end), (old.start + by, old.end + by));
    assert!(written(&to, &board).matches("(dimension").count() > count);
}

#[test]
fn a_deleted_dimension_is_forgotten_until_it_comes_back() {
    let mut h = history();
    let items = vec![line_of_small(h.board())];
    step(&mut h, Command::Delete { items });
    assert!(h.board().dimensions.is_empty());
    h.undo();
    assert_eq!(h.board().dimensions.len(), 1);
}

#[test]
fn what_cannot_be_drawn_is_refused() {
    let board = load(&small()).board;
    let good = dimension(&board, DimensionKind::Aligned);
    let refused = |change: fn(&mut Dimension)| {
        let mut d = good.clone();
        change(&mut d);
        put(None, &d).on(&board).is_err()
    };
    assert!(!refused(|_| {}));
    assert!(refused(|d| d.end = d.start));
    assert!(refused(|d| d.style.line_width = 0));
    assert!(refused(|d| d.style.arrow = 0));
    assert!(refused(|d| d.text.as_mut().unwrap().style.size.0 = 0));
    assert!(put(Some(R1), &good).on(&board).is_err());
}

/// Needs KiCad, which works out the texts anew when it saves the board.
#[test]
#[ignore]
fn kicad_reads_every_new_dimension_as_it_was_put() {
    let loaded = load(&small());
    let new: Vec<_> = all_kinds(&loaded.board).iter().map(|d| put(None, d)).collect();
    let board = edited(&loaded, &new);
    let (folder, _) = copy_of(&small());
    let path = folder.0.join("saved.kicad_pcb");
    let text = written(&loaded, &board);
    // The small board has a word from a later KiCad on purpose, which this one would refuse.
    let known: Vec<&str> = text.lines().filter(|l| !l.contains("(future_word")).collect();
    std::fs::write(&path, known.join("\n")).unwrap();
    assert!(kicad(&["pcb", "upgrade", "--force", &shown(&path)]));
    let read = load(&path).board;
    assert_eq!(read.dimensions.len(), 7);
    let words = |b: &Board| {
        let mut all: Vec<String> = b
            .dimensions
            .values()
            .map(|d| {
                let text = d.text.clone().map(|text| Text { src: None, ..text });
                format!("{:?}", Dimension { text, ..d.clone() })
            })
            .collect();
        all.sort();
        all
    };
    for (read, put) in words(&read).iter().zip(&words(&board)) {
        assert_eq!(read, put);
    }
}

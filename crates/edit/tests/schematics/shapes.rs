//! The corners of lines and shapes on a sheet, moved, added and taken away, as far as the saved file.

use ecad_edit::outline::Grip;
use ecad_edit::schematic::*;
use ecad_kicad::load_schematic;
use ecad_model::*;
use ecad_nets::Item;

use super::common::Folder;
use super::saved::saved;
use super::small::{STEP, at, on, text};

const EMPTY: &str = "(kicad_sch\n\t(version 20250114)\n\t(generator \"eeschema\")\n\t(uuid \
                     \"11111111-1111-1111-1111-111111111111\")\n\t(paper \"A4\")\n\t(lib_symbols)\n\t(sheet_instances\
                     \n\t\t(path \"/\"\n\t\t\t(page \"1\")\n\t\t)\n\t)\n)\n";

fn drawing(kinds: Vec<ShapeKind>) -> New {
    let shape = |kind| SchShape {
        kind,
        width: 254_000,
        style: LineStyle::Dash,
        fill: SchFill::None,
        colour: Some([229, 72, 77, 255]),
        src: None,
    };
    New::Drawing(kinds.into_iter().map(shape).collect())
}

fn set(shape: u32, kinds: Vec<ShapeKind>) -> Command {
    Command::Set {
        items: vec![on(Item::Shape(shape))],
        to: Setting::Shape(kinds),
    }
}

/// Drags a corner of a drawing as one step.
fn drag(history: &mut History, shape: u32, grip: Grip, to: Point) {
    let to = drag_drawing(&history.schematic().sheets[0], Item::Shape(shape), grip, to).unwrap();
    history
        .apply(&Command::Set {
            items: vec![on(Item::Shape(shape))],
            to,
        })
        .unwrap();
}

#[test]
fn lines_and_shapes_change_their_corners_and_are_saved() {
    let folder = Folder::new("sheet-shapes");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, EMPTY).unwrap();
    let loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let rect = ShapeKind::Rect {
        a: at(20, 0),
        b: at(30, 10),
        radius: 0,
    };
    let circle = ShapeKind::Circle {
        centre: at(40, 0),
        radius: 2 * STEP,
    };
    let new = vec![
        drawing(row(vec![at(0, 0), at(5, 0), at(5, 5)])),
        drawing(vec![rect]),
        drawing(vec![circle]),
    ];
    history.apply(&Command::Add { sheet: 0, new }).unwrap();
    let shapes = |history: &History| history.schematic().sheets[0].shapes.to_vec();
    let sheet = |history: &History| history.schematic().sheets[0].clone();
    assert_eq!(shapes(&history).len(), 4);
    assert_eq!(drawing_of(&sheet(&history), 1), [0, 1], "two lines are one drawing");
    assert_eq!(drawing_grips(&sheet(&history), Item::Shape(0)).len(), 5);

    // A corner that is added, and one end that is brought to the other, which closes it.
    drag(&mut history, 0, Grip::Middle(at(0, 0), at(5, 0)), at(2, -3));
    assert_eq!(drawing_of(&sheet(&history), 0), [0, 1, 2]);
    drag(&mut history, 2, Grip::Corner(at(5, 5)), at(0, 0));
    let closed = ShapeKind::Polygon(vec![vec![at(0, 0), at(2, -3), at(5, 0), at(0, 0)]]);
    assert_eq!(shapes(&history)[0].kind, closed);
    assert_eq!(drawing_grips(&sheet(&history), Item::Shape(0)).len(), 6);
    assert!(
        without_corner(&sheet(&history), Item::Shape(0), at(0, 0)).is_err(),
        "three corners at least"
    );
    history.undo().unwrap();
    assert_eq!(shapes(&history).len(), 5);
    history.redo().unwrap();

    drag(&mut history, 1, Grip::Corner(at(30, 0)), at(35, -5));
    drag(&mut history, 2, Grip::Corner(at(42, 0)), at(40, 5));
    let [_, rect, circle] = &shapes(&history)[..] else {
        panic!("three drawings")
    };
    let mut corners = vec![];
    rect.kind.clone().each_point(|p| corners.push(*p));
    assert_eq!(Rect::around(corners), Rect::around([at(20, 10), at(35, -5)]));
    assert!(matches!(circle.kind, ShapeKind::Circle { radius, .. } if radius == 5 * STEP));
    assert_eq!((rect.width, rect.style), (254_000, LineStyle::Dash), "its looks stay");
    assert!(history.apply(&set(1, vec![circle.kind.clone()])).is_err());

    let (_folder, copy) = saved(&top, &loaded, history.schematic()).unwrap();
    let again = load_schematic(&copy).unwrap().schematic;
    let plain = |shapes: Vec<SchShape>| {
        shapes
            .into_iter()
            .map(|s| SchShape { src: None, ..s })
            .collect::<Vec<_>>()
    };
    assert_eq!(plain(again.sheets[0].shapes.to_vec()), plain(shapes(&history)));

    // The same on the file that was saved, which is changed in place.
    let loaded = load_schematic(&copy).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    drag(&mut history, 0, Grip::Middle(at(2, -3), at(5, 0)), at(9, -9));
    let kinds = without_corner(&sheet(&history), Item::Shape(0), at(0, 0)).unwrap();
    history.apply(&set(0, kinds)).unwrap();
    let (_folder, copy) = saved(&copy, &loaded, history.schematic()).unwrap();
    let again = load_schematic(&copy).unwrap().schematic;
    let left = ShapeKind::Polygon(vec![vec![at(2, -3), at(9, -9), at(5, 0), at(2, -3)]]);
    assert_eq!(again.sheets[0].shapes[0].kind, left);
}

#[test]
fn a_text_box_is_drawn_and_saved_with_its_outline() {
    let folder = Folder::new("sheet-text-box");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, EMPTY).unwrap();
    let loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let New::Drawing(outline) = drawing(vec![ShapeKind::Bezier([Point::ZERO; 4])]) else {
        unreachable!()
    };
    let new = |size| New::TextBox {
        text: SchText {
            boxed: Some(size),
            ..text("Keep short\nand \"wide\"", at(3, 2))
        },
        outline: outline[0].clone(),
    };
    let add = |size| Command::Add {
        sheet: 0,
        new: vec![new(size)],
    };
    assert!(history.apply(&add((0, STEP))).is_err());
    history.apply(&add((10 * STEP, 4 * STEP))).unwrap();
    let sheet = &history.schematic().sheets[0];
    assert_eq!(text_in_box(sheet, 0), Some(0));
    assert_eq!(drawing_grips(sheet, Item::Text(0))[2], Grip::Corner(at(13, 6)));

    let (_folder, copy) = saved(&top, &loaded, history.schematic()).unwrap();
    let again = load_schematic(&copy).unwrap().schematic;
    let sheet = &again.sheets[0];
    let (text, shape) = (&sheet.texts[0], &sheet.shapes[0]);
    assert_eq!(&*text.text, "Keep short\nand \"wide\"");
    assert_eq!((text.at, text.boxed), (at(3, 2), Some((10 * STEP, 4 * STEP))));
    let around = ShapeKind::Rect {
        a: at(3, 2),
        b: at(13, 6),
        radius: 0,
    };
    assert_eq!(
        (&shape.kind, shape.width, shape.style),
        (&around, 254_000, LineStyle::Dash)
    );
}

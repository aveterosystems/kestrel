//! Pictures on a sheet: placed, stretched, turned and saved.

use std::sync::Arc;

use ecad_edit::schematic::*;
use ecad_edit::{Axis, outline::Grip};
use ecad_kicad::load_schematic;
use ecad_model::*;
use ecad_nets::Item;

use super::common::Folder;
use super::saved::saved;
use super::small::{at, on};

/// A picture of 40 by 20 pixels, ten times as large as at 100 pixels a centimetre, with its top left quarter red
/// and the rest blue.
const SHEET: &str = include_str!("../../../kicad/tests/files/picture.kicad_sch");
const PICTURE: Item = Item::Picture(0);
const MM: Nm = 1_000_000;

fn picture(history: &History) -> Picture {
    history.schematic().sheets[0].pictures[0].clone()
}

/// Where the red quarter of a picture is.
fn red_corner(picture: &Picture) -> (bool, bool) {
    let (wide, _) = picture.file.pixels;
    let pixels = ecad_picture::colours(&picture.file).unwrap();
    let n = pixels.chunks(4).position(|p| p[0] > 200).unwrap() as u32;
    (n.is_multiple_of(wide), n / wide == 0)
}

#[test]
fn a_picture_is_changed_and_comes_back_from_its_file() {
    let folder = Folder::new("sheet-picture");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, SHEET).unwrap();
    let loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let first = picture(&history);
    assert_eq!((first.at, first.size()), (at(40, 20), (4 * 10 * MM, 2 * 10 * MM)));
    assert_eq!(red_corner(&first), (true, true));

    // Dragging a corner keeps the proportions and the corner across from it.
    let sheet = &history.schematic().sheets[0];
    let area = first.area();
    let kinds = drag_drawing(
        sheet,
        PICTURE,
        Grip::Corner(area.max),
        area.max + Point::new(40 * MM, 0),
    )
    .unwrap();
    let set = |to| Command::Set {
        items: vec![on(PICTURE)],
        to,
    };
    history.apply(&set(Setting::Shape(kinds))).unwrap();
    let larger = picture(&history);
    assert_eq!((larger.area().min, larger.size()), (area.min, (80 * MM, 40 * MM)));

    // A quarter turn turns the pixels, as KiCad files hold no angle.
    history
        .apply(&Command::Turn {
            items: vec![on(PICTURE)],
            clockwise: false,
            about: Pivot::Point(larger.at),
            wires: Wires::Leave,
        })
        .unwrap();
    let turned = picture(&history);
    let near = |size: Nm, wanted: Nm| (size - wanted).abs() < 100;
    let ((wide, high), at_middle) = (turned.size(), turned.at == larger.at);
    assert!(at_middle && near(wide, 40 * MM) && near(high, 80 * MM), "{turned:?}");
    assert_eq!(red_corner(&turned), (true, false));

    // A size about the middle, and sizes that are refused.
    history.apply(&set(Setting::Scale(turned.scale / 4.0))).unwrap();
    let smaller = picture(&history);
    assert!(
        smaller.at == larger.at && near(smaller.size().0, 10 * MM),
        "{smaller:?}"
    );
    assert!(history.apply(&set(Setting::Scale(0.01))).is_err());
    assert!(history.apply(&set(Setting::Scale(10_000.0))).is_err());
    assert!(history.apply(&set(Setting::Scale(f64::NAN))).is_err());

    let new = Picture {
        at: at(100, 50),
        src: None,
        ..first.clone()
    };
    history
        .apply(&Command::Add {
            sheet: 0,
            new: vec![New::Picture(new.clone())],
        })
        .unwrap();

    let (_folder, copy) = saved(&top, &loaded, history.schematic()).unwrap();
    let again = load_schematic(&copy).unwrap().schematic;
    // Files hold nine places of a scale.
    let plain = |p: &Picture| Picture {
        scale: (p.scale * 1e8).round() / 1e8,
        src: None,
        ..p.clone()
    };
    let pictures = |s: &Schematic| s.sheets[0].pictures.iter().map(plain).collect::<Vec<_>>();
    assert_eq!(pictures(&again), pictures(history.schematic()));
    assert_eq!(pictures(&again)[1], new);

    for _ in 0..4 {
        history.undo().unwrap();
    }
    assert_eq!(picture(&history), first);
    assert!(Arc::ptr_eq(&picture(&history).file, &first.file));
}

#[test]
fn mirrored_pictures_and_copies() {
    let folder = Folder::new("sheet-picture-copy");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, SHEET).unwrap();
    let mut history = History::new(load_schematic(&top).unwrap().schematic);
    let mirror = |along| Command::Mirror {
        items: vec![on(PICTURE)],
        along,
        about: Pivot::Each,
        wires: Wires::Leave,
    };
    history.apply(&mirror(Axis::X)).unwrap();
    assert_eq!(red_corner(&picture(&history)), (false, true));
    history.apply(&mirror(Axis::Y)).unwrap();
    assert_eq!(red_corner(&picture(&history)), (false, false));
    history
        .apply(&Command::Duplicate {
            items: vec![on(PICTURE)],
            by: at(1, 2),
            references: References::Keep,
        })
        .unwrap();
    let all = &history.schematic().sheets[0].pictures;
    assert_eq!((all.len(), all[1].at), (2, all[0].at + at(1, 2)));
    history
        .apply(&Command::Delete {
            items: vec![on(PICTURE)],
        })
        .unwrap();
    assert_eq!(history.schematic().sheets[0].pictures.len(), 1);
}

/// Older versions of KiCad took every picture to have 300 pixels for an inch.
#[test]
fn pictures_in_old_files_have_the_same_size() {
    let folder = Folder::new("sheet-picture-old");
    let top = folder.0.join("top.kicad_sch");
    std::fs::write(&top, SHEET.replace("20250114", "20230121")).unwrap();
    let loaded = load_schematic(&top).unwrap();
    let mut history = History::new(loaded.schematic.clone());
    let (wide, _) = picture(&history).size();
    // 400 pixels at 300 for an inch.
    assert!((wide - 400 * 25_400_000 / 300).abs() < 1000, "{wide}");
    history
        .apply(&Command::Set {
            items: vec![on(PICTURE)],
            to: Setting::Scale(7.0),
        })
        .unwrap();
    let (_folder, copy) = saved(&top, &loaded, history.schematic()).unwrap();
    let again = load_schematic(&copy).unwrap().schematic;
    assert!((again.sheets[0].pictures[0].scale - 7.0).abs() < 1e-4);
}

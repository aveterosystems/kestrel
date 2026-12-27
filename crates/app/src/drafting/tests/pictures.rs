//! Pictures on a sheet: from a file and from another program, their size before and after they are placed, and saving.

use ecad_model::Picture;
use gpui::{ClipboardEntry, ClipboardItem, Image, ImageFormat};

use super::*;

/// A PNG of 40 by 20 pixels, 100 to a centimetre.
fn png() -> Vec<u8> {
    let sheet = concat!(env!("CARGO_MANIFEST_DIR"), "/../kicad/tests/files/picture.kicad_sch");
    let sheet = ecad_kicad::load_schematic(sheet.as_ref()).unwrap().schematic;
    sheet.sheets[0].pictures[0].file.bytes.clone()
}

/// Opens a file as if it were dropped on the window.
fn drop_file(project: &Project, view: &Entity<Workspace>, cx: &mut VisualTestContext, name: &str, bytes: &[u8]) {
    let path = project.0.join(name);
    std::fs::write(&path, bytes).unwrap();
    view.update_in(cx, |this, window, cx| this.open_file(path, window, cx));
    cx.run_until_parked();
}

fn pictures(view: &Entity<Workspace>, cx: &VisualTestContext) -> Vec<Picture> {
    sheet(view, cx).pictures.to_vec()
}

/// Its middle and its size, in millimetres.
fn measures(picture: &Picture) -> ((f64, f64), (f64, f64)) {
    let (wide, high) = picture.size();
    (millimetres(picture.at), millimetres(Point::new(wide, high)))
}

#[gpui::test]
fn a_picture_is_dropped_sized_placed_and_saved(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    cx.update(|window, _| window.activate_window());
    see_free_space(&view, cx);
    drop_file(&project, &view, cx, "wrong.png", b"not a picture");
    assert_eq!(said(&view, cx), "Couldn't read wrong.png. Use a PNG or JPEG file.");

    drop_file(&project, &view, cx, "Logo.PNG", &png());
    hover(&view, cx, (150., 70.));
    // Its size can be changed before it is put down.
    fill(cx, "box Picture width", "20");
    assert_eq!(steps(&view, cx), 0);
    press(cx, "space space");
    click(&view, cx, (152.4, 63.5));
    assert_eq!(measures(&pictures(&view, cx)[0]), ((152.4, 63.5), (20., 10.)));
    assert_eq!((steps(&view, cx), said(&view, cx)), (1, "Placed the picture.".into()));
    assert_eq!(selected(&view, cx), [Item::Picture(0)]);

    // And afterwards, about its middle, by either side.
    fill(cx, "box Picture height", "20");
    assert_eq!(measures(&pictures(&view, cx)[0]), ((152.4, 63.5), (40., 20.)));
    fill(cx, "box Picture height", "0.1");
    assert_eq!(measures(&pictures(&view, cx)[0]), ((152.4, 63.5), (40., 20.)));
    assert_eq!(steps(&view, cx), 2);
    press(cx, "escape escape");

    // Its corner is dragged, and the one across from it stays.
    click(&view, cx, (152.4, 63.5));
    assert_eq!(selected(&view, cx), [Item::Picture(0)]);
    drag(&view, cx, &[(172.4, 73.5), (180., 75.), (190.5, 76.2)], NONE);
    let_go(cx);
    let stretched = pictures(&view, cx)[0].clone();
    assert_eq!(millimetres(stretched.area().min), (132.4, 53.5));
    assert!(stretched.scale > 10. && steps(&view, cx) == 3, "{stretched:?}");

    // Moved as anything else is.
    drag(&view, cx, &[(152.4, 63.5), (160., 63.5), (165.1, 63.5)], NONE);
    let_go(cx);
    assert_eq!(pictures(&view, cx)[0].at, stretched.at + Point::mm(12.7, 0.));

    run(&view, cx, "save");
    let saved = &project.saved().sheets[0].pictures[0];
    assert_eq!((saved.at, saved.size()), (pictures(&view, cx)[0].at, stretched.size()));
    for _ in 0..4 {
        run(&view, cx, "undo");
    }
    assert!(pictures(&view, cx).is_empty());
}

#[gpui::test]
fn a_picture_copied_elsewhere_is_pasted_until_something_is_copied_here(cx: &mut TestAppContext) {
    let project = Project::new();
    let (view, cx) = window(&project, cx);
    see_free_space(&view, cx);
    let image = Image::from_bytes(ImageFormat::Png, png());
    cx.write_to_clipboard(ClipboardItem {
        entries: vec![ClipboardEntry::Image(image)],
    });
    run(&view, cx, "paste");
    click(&view, cx, (152.4, 63.5));
    assert_eq!(measures(&pictures(&view, cx)[0]), ((152.4, 63.5), (4., 2.)));

    // A copy of it, and of a wire with it, is pasted from here.
    run(&view, cx, "copy");
    run(&view, cx, "paste");
    click(&view, cx, (165.1, 63.5));
    assert_eq!(pictures(&view, cx).len(), 2);
    assert_eq!(steps(&view, cx), 2);

    // Escape puts a new one away.
    run(&view, cx, "paste");
    press(cx, "escape");
    assert_eq!((pictures(&view, cx).len(), steps(&view, cx)), (2, 2));
}

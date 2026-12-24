//! Draws small sheets and compares them with the stored pictures in `tests/pictures`, then clicks on them.
//! See `pictures.rs` for how to store new ones.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Nets};
use ecad_render::*;
use gpu::{compare, with_gpu};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/sheets.rs"]
mod sheets;

fn scene(text: &str) -> SheetScene {
    let schematic = sheets::load(text);
    let nets = Arc::new(Nets::build(&schematic));
    SheetScene::build(&schematic, 0, &nets).unwrap()
}

fn check(name: &str, text: &str, size: [u32; 2], change: impl FnOnce(&SheetScene, &mut SheetView)) {
    with_gpu(|gpu| {
        let sheet = gpu.upload_sheet(scene(text));
        let mut view = SheetView::new(Camera::fit(sheet.scene.bounds, size, 8.0, false));
        change(&sheet.scene, &mut view);
        compare(&format!("sheet-{name}"), &gpu.draw_sheet(&sheet, &view, size));
    });
}

#[test]
fn symbols_in_all_eight_orientations() {
    check("symbols", &sheets::turned(), [880, 480], |_, _| {});
}

#[test]
fn every_pin_shape() {
    check("pins", &sheets::pins(), [880, 420], |_, _| {});
}

#[test]
fn every_label_shape_and_direction() {
    check("labels", &sheets::labels(), [880, 560], |_, _| {});
    check("labels-light", &sheets::labels(), [440, 280], |_, v| {
        v.theme = Arc::new(SheetTheme::light());
    });
}

#[test]
fn buses_overbars_boxes_and_crosses() {
    check("buses", &sheets::buses(), [800, 320], |_, _| {});
}

#[test]
fn a_child_sheet() {
    check("child", &sheets::child(), [440, 360], |_, _| {});
}

#[test]
fn the_frame_and_the_grid() {
    check("frame", &sheets::net(), [600, 480], |scene, v| {
        v.camera = Camera::fit(scene.page, [600, 480], 8.0, false);
        v.grid = Some(Grid {
            step: mm(5.0),
            origin: Point::ZERO,
            lines: false,
        });
    });
}

#[test]
fn light_on_its_way_and_arrived() {
    let lit = |scene: &SheetScene, v: &mut SheetView| {
        let net = scene.nets.named("/IN").unwrap();
        v.light = Some(Arc::new(scene.light(&[net], Some(Point::mm(20.0, 20.0)))));
        v.selected = Arc::new(vec![Item::Symbol(1)]);
        v.hovered = Some(Item::Symbol(2));
    };
    check("lit", &sheets::net(), [440, 300], lit);
    with_gpu(|gpu| {
        let sheet = gpu.upload_sheet(scene(&sheets::net()));
        let mut view = SheetView::new(Camera::fit(sheet.scene.bounds, [440, 300], 8.0, false));
        lit(&sheet.scene, &mut view);
        view.time = Some(5.0);
        gpu.draw_sheet(&sheet, &view, [440, 300]);
        view.time = Some(5.25);
        compare("sheet-lighting", &gpu.draw_sheet(&sheet, &view, [440, 300]));
    });
}

#[test]
fn light_stays_on_its_own_sheet() {
    with_gpu(|gpu| {
        let (lit, other) = (
            gpu.upload_sheet(scene(&sheets::net())),
            gpu.upload_sheet(scene(&sheets::child())),
        );
        let mut view = SheetView::new(Camera::fit(lit.scene.page, [200, 160], 0.0, false));
        view.time = Some(9.0);
        let net = lit.scene.nets.named("/IN").unwrap();
        view.light = Some(Arc::new(lit.scene.light(&[net], None)));
        gpu.draw_sheet(&lit, &view, [200, 160]);
        view.light = None;
        let after = gpu.draw_sheet(&other, &view, [200, 160]);
        let fresh = gpu.draw_sheet(&other, &SheetView { time: None, ..view }, [200, 160]);
        assert!(after.data == fresh.data);
    });
}

#[test]
fn a_click_finds_what_was_meant() {
    let scene = scene(&sheets::net());
    let view = SheetView::new(Camera::fit(scene.page, [1600, 1200], 0.0, false));
    let first = |x, y| scene.pick(&view, Point::mm(x, y), 5.0).first().copied();
    // The pin runs from the wire at 20 to the body at 17.46.
    assert_eq!(first(18.7, 20.1), Some(Item::Pin(0, 1)));
    assert_eq!(first(14.92, 20.5), Some(Item::Symbol(0)));
    assert_eq!(first(14.92, 17.0), Some(Item::Field(0, 0)));
    assert_eq!(first(24.8, 19.0), Some(Item::Label(0)));
    assert_eq!(first(33.0, 20.3), Some(Item::Wire(0)));
    // A label's outline is part of it.
    assert_eq!(first(55.5, 30.0), Some(Item::Label(1)));
    assert_eq!(first(30.0, 30.0), None);
    assert_eq!(scene.net(Item::Wire(0)), scene.nets.named("/IN"));
    // A power symbol is on the net it names.
    assert_eq!(scene.net(Item::Symbol(3)), scene.nets.named("GND"));
    assert_eq!(scene.net(Item::Symbol(0)), None);
}

#[test]
fn a_box_takes_what_is_inside_or_what_it_touches() {
    let scene = scene(&sheets::net());
    let area = Rect::around([Point::mm(59.0, 18.0), Point::mm(71.0, 22.0)]);
    let inside = scene.pick_box(area, false);
    assert!(inside.contains(&Item::Symbol(1)) && !inside.contains(&Item::Wire(0)));
    let touched = scene.pick_box(area, true);
    assert!(touched.contains(&Item::Symbol(1)) && touched.contains(&Item::Wire(0)));
    assert!(!touched.contains(&Item::Symbol(0)));
}

#[test]
fn light_goes_along_the_wires() {
    let scene = scene(&sheets::net());
    let net = scene.nets.named("/IN").unwrap();
    // From the end of a pin, by the junction, to the far end of another: 20 mm, 20 mm and a pin of 2.54 mm.
    let reach = |x, y| scene.light(&[net], Some(Point::mm(x, y))).reach;
    assert!((reach(20.0, 20.0) - 42.54e6).abs() < 2.0, "{}", reach(20.0, 20.0));
    // Half way down the branch, a little beside it.
    assert!((reach(40.2, 30.0) - 32.54e6).abs() < 2.0, "{}", reach(40.2, 30.0));
}

#[test]
fn each_use_of_a_sheet_has_its_own_references() {
    let folder = sheets::Folder::new("twice");
    let child = |name: &str, y: f64| {
        format!(
            "(sheet (at 20 {y}) (size 10 10) (uuid \"{name}\") (property \"Sheetname\" \"{name}\" (at 0 0 0))
              (property \"Sheetfile\" \"b.kicad_sch\" (at 0 0 0)))"
        )
    };
    let part = "(symbol (lib_id \"t:R\") (at 50 50 0) (unit 1) (uuid \"r\") (property \"Reference\" \"R?\" (at 50 45 0))
        (instances (project \"t\" (path \"/top/a\" (reference \"R1\") (unit 1)) (path \"/top/b\" (reference \"R1000\") (unit 1)))))";
    let top = folder.0.join("t.kicad_sch");
    std::fs::write(&top, sheets::file("top", &(child("a", 20.0) + &child("b", 40.0)))).unwrap();
    std::fs::write(folder.0.join("b.kicad_sch"), sheets::file("below", part)).unwrap();
    let schematic = ecad_kicad::load_schematic(&top).unwrap().schematic;
    let nets = Arc::new(Nets::build(&schematic));
    let wide = |i| {
        let scene = SheetScene::build(&schematic, i, &nets).unwrap();
        let r = scene.item_bounds(Item::Field(0, 0));
        r.max.x - r.min.x
    };
    assert!(wide(2) > 2 * wide(1), "{} {}", wide(1), wide(2));
    assert!(SheetScene::build(&schematic, 3, &nets).is_none());
}

#[test]
fn an_empty_or_broken_sheet_is_no_trouble() {
    let odd = [
        "",
        "(symbol (lib_id \"no:where\") (at 50 50 45) (unit 9) (uuid \"a\") (dnp yes))",
        "(polyline (pts (xy 1 1)) (stroke (width 0) (type dash)) (fill (type background)) (uuid \"a\"))
         (polyline (pts) (stroke (width -1) (type dot)) (fill (type outline)) (uuid \"b\"))
         (arc (start 5 5) (mid 5 5) (end 5 5) (stroke (width 0) (type dash)) (fill (type outline)) (uuid \"c\"))",
        "(wire (pts (xy 5 5) (xy 5 5)) (uuid \"a\")) (wire (pts (xy -9000000 0) (xy 9000000 1)) (uuid \"b\"))",
        "(text \"\" (at 0 0 0) (effects (font (size 0 0))) (uuid \"a\")) (global_label \"~{\" (shape input) (at 9 9 30) (uuid \"b\"))",
        "(sheet (at 9 9) (size -4 0) (uuid \"a\") (pin \"x\" input (at 9 9 77) (uuid \"b\")))",
    ];
    for text in odd {
        let scene = scene(&sheets::file("top", text));
        let nets: Vec<_> = scene.nets.all().collect();
        let light = Arc::new(scene.light(&nets, Some(Point::mm(5.0, 5.0))));
        with_gpu(|gpu| {
            let mut view = SheetView::new(Camera::fit(scene.bounds, [64, 64], 2.0, false));
            view.light = Some(light);
            view.selected = Arc::new(vec![Item::Symbol(7), Item::Wire(0)]);
            scene.pick(&view, Point::mm(5.0, 5.0), 5.0);
            let sheet = gpu.upload_sheet(scene);
            gpu.draw_sheet(&sheet, &view, [64, 64]);
        });
    }
}

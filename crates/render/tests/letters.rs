//! Draws single letters of a sheet and checks how much of the picture they cover, and where.

use std::sync::Arc;

use ecad_nets::Nets;
use ecad_render::*;
use gpu::{Gpu, with_gpu};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/sheets.rs"]
mod sheets;

/// How much of each pixel a text covers when a millimetre is `scale` pixels, and how wide the picture is.
fn covered(gpu: &mut Gpu, text: &str, angle: f64, lettering: Lettering, scale: f64) -> (Vec<f64>, usize) {
    let effects = "(effects (font (size 2 2)) (justify left bottom))";
    let mut schematic = sheets::load(&sheets::file(
        "top",
        &format!("(text \"{text}\" (at 50 50 0) {effects} (uuid \"t\"))"),
    ));
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    Arc::make_mut(&mut sheet.texts)[0].angle = angle;
    let nets = Arc::new(Nets::build(&schematic));
    let style = SheetStyle {
        lettering,
        ..Default::default()
    };
    let scene = SheetScene::styled(&schematic, 0, &nets, style).unwrap();
    let side = (scale * 6.0) as u32;
    let mut view = SheetView::new(Camera::fit(scene.page, [side; 2], 0.0, false));
    view.camera.centre = [50.3e6, 49.1e6];
    view.camera.scale = scale / 1e6;
    let (ground, ink) = (rgb(0), rgb(0xffffff));
    view.theme = Arc::new(SheetTheme {
        ground,
        quiet: ink,
        ..SheetTheme::dark()
    });
    let sheet = gpu.upload_sheet(scene);
    let picture = gpu.draw_sheet(&sheet, &view, [side; 2]);
    let pixels = picture.data.as_chunks::<4>().0;
    (pixels.iter().map(|p| f64::from(p[0]) / 255.0).collect(), side as usize)
}

/// What is inside the outline of a letter of the regular weight, in parts of its size.
fn area(c: char) -> f64 {
    let curves = &ecad_text::plex::weight(false).letter(c).unwrap().curves;
    let cross = |a: [f64; 2], b: [f64; 2]| (a[0] * b[1] - a[1] * b[0]) / 1e6;
    // The triangle under each curve, and the two thirds of the one beside it that the curve cuts off.
    let one = |&[a, p, b]: &[[f64; 2]; 3]| {
        let beside = cross([p[0] - a[0], p[1] - a[1]], [b[0] - p[0], b[1] - p[1]]);
        cross(a, b) / 2.0 + beside / 3.0
    };
    curves.iter().map(one).sum::<f64>().abs()
}

#[test]
fn a_letter_covers_its_outline_at_every_size_and_angle() {
    with_gpu(|gpu| {
        // Capitals are as high as KiCad's with the pen it draws them with.
        let em = (2.0 + 0.1524) / 0.698;
        for c in ['H', 'O', 'S', '8'] {
            for scale in [5.0, 12.0, 60.0, 300.0] {
                for angle in [0.0, 90.0, 37.0] {
                    let (picture, _) = covered(gpu, &c.to_string(), angle, Lettering::Plex, scale);
                    let (drawn, wanted) = (picture.iter().sum::<f64>(), area(c) * (em * scale).powi(2));
                    assert!(
                        (drawn / wanted - 1.0).abs() < 0.02,
                        "{c} at {scale}, {angle}: {drawn} for {wanted}"
                    );
                }
            }
        }
    });
}

#[test]
fn capitals_stand_where_kicads_do() {
    with_gpu(|gpu| {
        let mut rows = |lettering| {
            let (picture, side) = covered(gpu, "H", 0.0, lettering, 200.0);
            let inked: Vec<bool> = picture.chunks(side).map(|row| row.iter().any(|&v| v > 0.5)).collect();
            let count = inked.iter().filter(|&&ink| ink).count();
            (inked.iter().position(|&ink| ink).unwrap(), count)
        };
        let (ours, kicad) = (rows(Lettering::Plex), rows(Lettering::KiCad));
        assert!(
            ours.0.abs_diff(kicad.0) <= 1 && ours.1.abs_diff(kicad.1) <= 1,
            "{ours:?} {kicad:?}"
        );
    });
}

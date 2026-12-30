use ecad_model::Point;

use super::{build::short, tracks::clip, writer::Taken};
use crate::{
    board::{Scene, View},
    camera::Camera,
    flat::palette::Palette,
};

#[test]
fn names_are_shortened_as_people_say_them() {
    assert_eq!(short("/power/VDD_3V3"), "VDD_3V3");
    assert_eq!(short("Net-(U1-A{slash}B)"), "Net-(U1-A/B)");
    assert_eq!(short("unconnected-(U5-Pad21)"), "NC");
}

#[test]
fn lines_are_clipped_to_the_picture() {
    assert_eq!(clip([-20.0, 0.0], [40.0, 0.0], [10.0, 10.0]), Some((0.25, 0.75)));
    assert_eq!(clip([-20.0, 11.0], [40.0, 0.0], [10.0, 10.0]), None);
}

#[test]
fn words_do_not_share_room() {
    let mut t = Taken::new([100.0, 100.0]);
    assert!(t.take([0.0, 0.0], [1.0, 0.0], 60.0, 10.0));
    assert!(!t.take([20.0, 5.0], [0.0, -1.0], 60.0, 10.0));
    assert!(t.take([0.0, 20.0], [1.0, 0.0], 60.0, 10.0));
    // Beyond the picture nothing is taken, and nothing breaks.
    assert!(t.take([1e6, 0.0], [1.0, 0.0], 60.0, 10.0));
}

/// A chip of 6 mm with a pad of 3.6 mm in its middle, and its name not printed.
fn chip() -> Scene {
    let lead = |i: i32| {
        let (x, y) = (f64::from(i % 4) * 0.6 - 0.9, if i < 4 { -2.9 } else { 2.9 });
        format!("(pad \"{i}\" smd rect (at {x} {y}) (size 0.3 0.6) (layers \"F.Cu\"))")
    };
    let leads: String = (0..8).map(lead).collect();
    let text = format!(
        "(kicad_pcb (version 20241229) (layers (0 \"F.Cu\" signal) (2 \"B.Cu\" signal)) (net 0 \"\") (net 1 \"GND\")
            (footprint \"chip\" (layer \"F.Cu\") (at 10 10)
                (property \"Reference\" \"U2\" (at 0 0) (layer \"F.Cu\") (hide yes)) {leads}
                (pad \"33\" smd rect (at 0 0) (size 3.6 3.6) (layers \"F.Cu\") (net 1 \"GND\"))))"
    );
    let path = std::env::temp_dir().join(format!("ecad-labels-{}.kicad_pcb", std::process::id()));
    std::fs::write(&path, text).unwrap();
    let board = ecad_kicad::load_board(&path).unwrap().board;
    std::fs::remove_file(&path).unwrap();
    Scene::build(&board)
}

#[test]
fn a_middle_pad_is_not_written_on_round_the_name_of_its_part() {
    let scene = chip();
    let size = [600, 600];
    let mut view = View::new(&scene.board, Camera::fit(scene.bounds, size, 0.0, false));
    view.camera.centre = [Point::mm(10.0, 10.0)].map(|p| [p.x as f64, p.y as f64])[0];
    // How many letters of the part's name and of the pad's words lie on the middle pad.
    let mut on_pad = |part_names: bool, pixels: u32| {
        view.part_names = part_names;
        view.camera.scale = f64::from(pixels) / 1e6;
        let (mut letters, mut bars) = (vec![], vec![]);
        scene
            .labels
            .frame(&scene, &view, size, Point::ZERO, None, &mut letters, &mut bars);
        letters.retain(|l| l.at.iter().all(|v| v.abs() < pixels as f32 * 1.8));
        let of_part = letters.iter().filter(|l| l.colour == Palette::Name as u32).count();
        (of_part, letters.len() - of_part)
    };
    for pixels in 10..=40 {
        assert_eq!(on_pad(true, pixels), (2, 0), "at {pixels} pixels to a millimetre");
        let alone = on_pad(false, pixels);
        assert!(
            alone.0 == 0 && alone.1 >= 2,
            "{alone:?} at {pixels} pixels to a millimetre"
        );
    }
    // Close up the name stands above the part, and the pad has its number and net.
    assert_eq!(on_pad(true, 60), (0, 6));
}

//! Parts that are marked "Do not place", seen from straight above.
//!
//! `PICTURES=write cargo test -p ecad-render --test not_placed` stores new pictures. Look at them before committing.

use std::sync::Arc;

use ecad_model::*;
use ecad_render::*;
use gpu::{Picture, compare, with_gpu};

#[path = "support/gpu.rs"]
mod gpu;
#[path = "support/reader.rs"]
#[allow(dead_code)]
mod reader;

const SIZE: [u32; 2] = [440, 220];

/// A turned part, one that is placed, one on the other side, and one without an assembly drawing.
fn board() -> Board {
    let part = |name: &str, side: &str, x: f64, turn: f64, drawn: &str| {
        let line = |(a, b): (&str, &str)| {
            format!(
                r#"(fp_line (start {a}) (end {b}) (stroke (width 0.3) (type solid)) (layer "{side}.{drawn}"))
                   (fp_line (start {a}) (end {b}) (stroke (width 0.1) (type solid)) (layer "{side}.SilkS"))"#
            )
        };
        let corners = ["-2.5 -3", "2.5 -3", "2.5 3", "-2.5 3"];
        let lines: String = (0..4).map(|i| line((corners[i], corners[(i + 1) % 4]))).collect();
        format!(
            r#"(footprint "{name}" (layer "{side}.Cu") (at {x} 8 {turn}) {lines}
              (property "Reference" "{name}" (at 0 -4.4 {turn}) (layer "{side}.SilkS") (effects (font (size 1.4 1.4) (thickness 0.2))))
              (pad "1" smd rect (at -3 0 {turn}) (size 2 3) (layers "{side}.Cu" "{side}.Mask"))
              (pad "2" smd rect (at 3 0 {turn}) (size 2 3) (layers "{side}.Cu" "{side}.Mask")))"#
        )
    };
    let parts = [
        part("R1", "F", 6.0, 30.0, "Fab"),
        part("R2", "F", 17.0, 0.0, "Fab"),
        part("R3", "B", 28.0, 0.0, "Fab"),
        part("R4", "F", 38.0, 0.0, "SilkS"),
    ];
    let mut board = reader::parse_board(&format!(
        r#"(kicad_pcb (version 20241229)
        (layers (0 "F.Cu" signal) (2 "B.Cu" signal) (5 "F.SilkS" user) (7 "B.SilkS" user) (1 "F.Mask" user) (3 "B.Mask" user)
          (25 "Edge.Cuts" user) (35 "F.Fab" user) (37 "B.Fab" user))
        (gr_rect (start 0 0) (end 44 16) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts")) {})"#,
        parts.concat()
    ));
    let parts = Arc::make_mut(&mut board.footprints);
    for n in [0, 2, 3] {
        Arc::make_mut(&mut parts[n]).flags.do_not_fit = true;
    }
    board
}

fn placed(board: &Board) -> Board {
    let mut out = board.clone();
    for part in Arc::make_mut(&mut out.footprints) {
        Arc::make_mut(part).flags.do_not_fit = false;
    }
    out
}

fn view(board: &Board) -> View {
    let area = Rect::around([Point::ZERO, Point::mm(44.0, 16.0)]);
    let mut view = View::new(board, Camera::fit(area, SIZE, 6.0, false));
    view.part_names = false;
    view.names = false;
    let shown = ["F.Cu", "B.Cu", "F.SilkS", "B.SilkS", "F.Fab", "B.Fab", "Edge.Cuts"];
    view.visible = shown.iter().map(|name| board.layer(name).unwrap()).collect();
    view
}

fn pixel(picture: &Picture, view: &View, x: f64, y: f64) -> [i32; 3] {
    let [x, y] = view.camera.to_pixel(Point::mm(x, y), picture.size).map(|v| v as usize);
    let at = (y * picture.size[0] as usize + x) * 4;
    [0, 1, 2].map(|k| i32::from(picture.data[at + k]))
}

/// How far two colours are apart.
fn apart(a: [i32; 3], b: [i32; 3]) -> i32 {
    a.iter().zip(b).map(|(a, b)| (a - b).abs()).max().unwrap()
}

#[test]
fn a_cross_lies_over_the_body_and_the_drawing_steps_back() {
    with_gpu(|gpu| {
        let board = board();
        let marked = gpu.upload(Scene::build(&board));
        let plain = gpu.upload(Scene::build(&placed(&board)));
        for (name, theme) in [
            ("not-placed", Theme::dark(&board)),
            ("not-placed-light", Theme::light(&board)),
        ] {
            let mut v = view(&board);
            let ink = [0, 1, 2].map(|k| (theme.ink[k] * 255.0).round() as i32);
            v.theme = Arc::new(theme);
            let is = gpu.draw(&marked, &v, SIZE);
            let was = gpu.draw(&plain, &v, SIZE);
            compare(name, &is);
            // The middle of the cross, in the parts on this side.
            for x in [6.0, 38.0] {
                assert!(apart(pixel(&is, &v, x, 8.0), ink) < 60, "{name} at {x}");
            }
            // Almost at its corners, turned with the part: the body is 8 by 6 mm with its pads.
            for (x, y) in [(3.6, 2.7), (-3.6, 2.7)] {
                let at = board.footprints[0].place.apply(Point::mm(x, y));
                let [is, was] = [&is, &was].map(|p| pixel(p, &v, to_mm(at.x), to_mm(at.y)));
                assert!(apart(is, was) > 80, "{name}: {is:?} and {was:?}");
            }
            assert_eq!(pixel(&is, &v, 17.0, 8.0), pixel(&was, &v, 17.0, 8.0));
            // The far one steps back with its side.
            let far = apart(pixel(&is, &v, 28.0, 8.0), pixel(&was, &v, 28.0, 8.0));
            assert!(far > 10 && far < 120, "{name}: {far}");
            // Copper stays as strong as it was, and a line of the drawing does not.
            assert_eq!(pixel(&is, &v, 34.6, 8.0), pixel(&was, &v, 34.6, 8.0));
            let ground = pixel(&was, &v, 23.0, 8.0);
            let [now, before] = [&is, &was].map(|p| apart(pixel(p, &v, 38.0, 5.0), ground));
            assert!(now * 2 < before && now > 10, "{name}: {now} of {before}");
        }
    });
}

#[test]
fn a_cross_is_as_wide_at_any_zoom_and_goes_with_its_side() {
    with_gpu(|gpu| {
        let board = board();
        let marked = gpu.upload(Scene::build(&board));
        let plain = gpu.upload(Scene::build(&placed(&board)));
        // Only the outer copper of one side: nothing is drawn but pads and crosses.
        let mut crossed = |zoom: f64, ratio: f32, layer: &str| {
            let mut v = view(&board);
            v.active = board.layer(layer).unwrap();
            v.visible = [v.active].into_iter().collect();
            v.camera.scale *= zoom;
            v.camera.centre = [38e6, 8e6];
            v.pixel_ratio = ratio;
            let [is, was] = [&marked, &plain].map(|scene| gpu.draw(scene, &v, SIZE));
            // Along a level line below the middle, both arms are crossed. How much light they add there is their width.
            let y = SIZE[1] as usize / 2 + (4.0 * zoom) as usize;
            let row = |p: &Picture| p.data[y * SIZE[0] as usize * 4..][..SIZE[0] as usize * 4].to_vec();
            let light: i32 = row(&is)
                .iter()
                .zip(row(&was))
                .map(|(a, b)| i32::from(a.abs_diff(b)))
                .sum();
            f64::from(light) / 100.0
        };
        let near = crossed(1.0, 1.0, "F.Cu");
        let close = crossed(6.0, 1.0, "F.Cu");
        assert!(
            near > 5.0 && (0.8..1.25).contains(&(close / near)),
            "{near} and {close}"
        );
        let fine = crossed(6.0, 2.0, "F.Cu");
        assert!((1.7..2.3).contains(&(fine / close)), "{close} and {fine}");
        assert_eq!(crossed(6.0, 1.0, "B.Cu"), 0.0);
    });
}

#[test]
fn a_mark_that_was_just_set_looks_as_in_a_scene_made_anew() {
    with_gpu(|gpu| {
        let (old, new) = (placed(&board()), board());
        let v = view(&old);
        for (from, to) in [(&old, &new), (&new, &old)] {
            let still = gpu.upload(Scene::build(from));
            let whole = gpu.upload(Scene::build(to));
            let all: Vec<Item> = (0..4).map(Item::Footprint).collect();
            let patch = Patch::new(&still.scene, to, &all, &all, &[]);
            let mut patched = v.clone();
            patched.patch = Some(Arc::new(
                GpuPatch::new(&gpu.device, &gpu.queue, Arc::new(patch)).unwrap(),
            ));
            let (is, wanted) = (gpu.draw(&still, &patched, SIZE), gpu.draw(&whole, &v, SIZE));
            let off = is
                .data
                .iter()
                .zip(&wanted.data)
                .filter(|(a, b)| a.abs_diff(**b) > 24)
                .count();
            assert!(off < 40, "{off} differ");
        }
    });
}

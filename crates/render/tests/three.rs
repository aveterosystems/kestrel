//! The 3D view on small boards where the right answer can be worked out by hand, and its stored pictures.
//!
//! `PICTURES=write cargo test -p ecad-render --test three` stores new ones. Look at them before committing.

use std::{
    f64::consts::PI,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use ecad_model::*;
use ecad_render::{Item, LayerMode, RAMP, Square, Through, three::*};
use gpu::{Gpu, Picture};

#[path = "support/gpu.rs"]
mod gpu;

/// One card for all tests, since some drivers dislike many at once.
fn with_gpu(f: impl FnOnce(&mut Gpu)) {
    static GPU: Mutex<Option<Option<Gpu>>> = Mutex::new(None);
    let mut gpu = GPU.lock().unwrap_or_else(PoisonError::into_inner);
    match gpu.get_or_insert_with(Gpu::open) {
        Some(gpu) => f(gpu),
        None => eprintln!("There is no graphics card here, so nothing was drawn."),
    }
}

/// Copper at known heights from the middle of the laminate, which is 1.5 mm thick with its inner copper.
const STACK: &str = r#"(stackup
    (layer "F.Mask" (type "Top Solder Mask") (thickness 0.02) (color "Blue"))
    (layer "F.Cu" (type "copper") (thickness 0.05))
    (layer "dielectric 1" (type "prepreg") (thickness 0.2))
    (layer "In1.Cu" (type "copper") (thickness 0.04))
    (layer "dielectric 2" (type "core") (thickness 0.92))
    (layer "In2.Cu" (type "copper") (thickness 0.04))
    (layer "dielectric 3" (type "prepreg") (thickness 0.3))
    (layer "B.Cu" (type "copper") (thickness 0.05))
    (layer "B.Mask" (type "Bottom Solder Mask") (thickness 0.02) (color "Green"))
    (copper_finish "ENIG"))"#;

/// A can 2 mm wide and 3 mm high.
const CAN: &str = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n\
    #1=DIRECTION('',(0.,0.,1.));\n#2=DIRECTION('',(1.,0.,0.));\n#3=CARTESIAN_POINT('',(0.,0.,0.));\n\
    #4=AXIS2_PLACEMENT_3D('',#3,#1,#2);\n#5=CARTESIAN_POINT('',(0.,0.,3.));\n#6=AXIS2_PLACEMENT_3D('',#5,#1,#2);\n\
    #10=CARTESIAN_POINT('',(1.,0.,0.));\n#11=VERTEX_POINT('',#10);\n\
    #12=CARTESIAN_POINT('',(1.,0.,3.));\n#13=VERTEX_POINT('',#12);\n\
    #20=CIRCLE('',#4,1.);\n#21=EDGE_CURVE('',#11,#11,#20,.T.);\n\
    #22=CIRCLE('',#6,1.);\n#23=EDGE_CURVE('',#13,#13,#22,.T.);\n\
    #24=VECTOR('',#1,1.);\n#25=LINE('',#10,#24);\n#26=EDGE_CURVE('',#11,#13,#25,.T.);\n\
    #30=ORIENTED_EDGE('',*,*,#21,.T.);\n#31=ORIENTED_EDGE('',*,*,#26,.T.);\n\
    #32=ORIENTED_EDGE('',*,*,#23,.F.);\n#33=ORIENTED_EDGE('',*,*,#26,.F.);\n\
    #34=EDGE_LOOP('',(#30,#31,#32,#33));\n#35=FACE_BOUND('',#34,.T.);\n\
    #36=CYLINDRICAL_SURFACE('',#4,1.);\n#37=ADVANCED_FACE('',(#35),#36,.T.);\n\
    #40=ORIENTED_EDGE('',*,*,#21,.F.);\n#41=EDGE_LOOP('',(#40));\n#42=FACE_BOUND('',#41,.T.);\n\
    #43=PLANE('',#4);\n#44=ADVANCED_FACE('',(#42),#43,.F.);\n\
    #50=ORIENTED_EDGE('',*,*,#23,.T.);\n#51=EDGE_LOOP('',(#50));\n#52=FACE_BOUND('',#51,.T.);\n\
    #53=PLANE('',#6);\n#54=ADVANCED_FACE('',(#52),#53,.T.);\n\
    #60=CLOSED_SHELL('',(#37,#44,#54));\n#61=MANIFOLD_SOLID_BREP('',#60);\nENDSEC;\nEND-ISO-10303-21;\n";

fn zone(layer: &str, points: &str) -> String {
    format!(
        r#"(zone (net 1) (net_name "GND") (layer "{layer}") (hatch edge 0.5) (polygon (pts {points})) (filled_polygon (layer "{layer}") (pts {points})))"#
    )
}

/// 20 by 12 mm with a cut-out, a part on each side, holes, vias, printing and copper on every layer.
fn board() -> Board {
    let all = "(xy 1 7) (xy 19 7) (xy 19 11) (xy 1 11)";
    let planes: String = ["F.Cu", "In1.Cu", "In2.Cu", "B.Cu"].map(|l| zone(l, all)).concat();
    let text = format!(
        r#"(kicad_pcb (version 20241229) (generator "test") (general (thickness 1.69))
        (layers (0 "F.Cu" signal) (4 "In1.Cu" signal) (6 "In2.Cu" signal) (2 "B.Cu" signal) (13 "F.Paste" user) (5 "F.SilkS" user)
          (1 "F.Mask" user) (3 "B.Mask" user) (25 "Edge.Cuts" user) (31 "F.CrtYd" user))
        (setup {STACK}) (net 0 "") (net 1 "GND") (net 2 "A")
        (gr_rect (start 0 0) (end 20 12) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        (gr_rect (start 15 1) (end 18 3) (stroke (width 0.1) (type solid)) (fill no) (layer "Edge.Cuts"))
        (gr_text "Top" (at 9.5 1.6 0) (layer "F.SilkS") (effects (font (size 1.4 1.4) (thickness 0.25))))
        (footprint "t:can" (layer "F.Cu") (at 4 3) (property "Reference" "C1" (at 0 0 0) (layer "F.SilkS") (hide yes))
          (pad "1" smd roundrect (at -1.6 0) (size 1.4 2) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25) (net 2 "A"))
          (pad "2" smd roundrect (at 1.6 0) (size 1.4 2) (layers "F.Cu" "F.Mask" "F.Paste") (roundrect_rratio 0.25) (net 1 "GND"))
          (model "kicad-embed://can.step" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))
        (footprint "t:below" (layer "B.Cu") (at 14 5) (property "Reference" "C2" (at 0 0 0) (layer "F.SilkS") (hide yes))
          (pad "1" smd rect (at 0 0) (size 2 2) (layers "B.Cu" "B.Mask"))
          (model "kicad-embed://can.step" (offset (xyz 0 0 0)) (scale (xyz 0.5 0.5 0.5)) (rotate (xyz 0 0 0))))
        (footprint "t:holes" (layer "F.Cu") (at 9 5) (property "Reference" "J1" (at 0 0 0) (layer "F.SilkS") (hide yes))
          (pad "1" thru_hole circle (at 0 0) (size 1.6 1.6) (drill 0.9) (layers "*.Cu" "*.Mask") (net 2 "A"))
          (pad "" np_thru_hole circle (at 3 0) (size 1 1) (drill 1) (layers "*.Cu" "*.Mask")))
        (segment (start 5.6 3) (end 5.6 9) (width 0.4) (layer "F.Cu") (net 1))
        (segment (start 9 5) (end 2.4 5) (width 0.3) (layer "B.Cu") (net 2))
        (via (at 10 9) (size 1) (drill 0.5) (layers "F.Cu" "B.Cu") (net 1)) {planes})"#
    );
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let name = format!(
        "ecad-three-{}-{}.kicad_pcb",
        std::process::id(),
        NEXT.fetch_add(1, Relaxed)
    );
    let path = std::env::temp_dir().join(name);
    std::fs::write(&path, text).unwrap();
    let board = ecad_kicad::load_board(&path).unwrap().board;
    std::fs::remove_file(&path).unwrap();
    board
}

fn ready(gpu: &Gpu) -> (Arc<Scene>, GpuScene) {
    let flat = Arc::new(ecad_render::Scene::build(&board()));
    let scene = Arc::new(Scene::build(flat.clone()));
    let flat = Arc::new(ecad_render::GpuScene::new(&gpu.device, &gpu.queue, flat).unwrap());
    let mut on_card = GpuScene::new(&gpu.device, scene.clone(), flat);
    let inside = [(Arc::from("can.step"), Arc::from(CAN.as_bytes()))].into();
    on_card.load(
        &gpu.device,
        Library {
            inside,
            ..Default::default()
        },
        || {},
    );
    while on_card.progress().waiting > 0 {
        std::thread::yield_now();
    }
    assert_eq!(
        on_card.progress(),
        Progress {
            loaded: 1,
            waiting: 0,
            failed: vec![]
        }
    );
    (scene, on_card)
}

fn pixel(p: &Picture, x: usize, y: usize) -> [i32; 3] {
    let at = (y * p.size[0] as usize + x) * 4;
    [0, 1, 2].map(|i| p.data[at + i] as i32)
}

#[test]
fn straight_down_everything_is_where_the_2d_canvas_draws_it() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let board = &scene.flat.board;
        let size = [600, 400];
        // Only printing, so that both pictures show the same thing on something even.
        let silk = board.layer("F.SilkS").unwrap();
        let only: LayerSet = [silk].into_iter().collect();
        let mut renderer = gpu.renderer_3d();
        for lens in [0.0, LENS] {
            let camera = ecad_render::Camera {
                centre: [9.37e6, 2.11e6],
                scale: 8.13e-5,
                flipped: false,
            };
            let flat = gpu.upload(ecad_render::Scene::build(board));
            let mut two = ecad_render::View::new(board, camera);
            (two.visible, two.active, two.names) = (only, silk, false);
            let two = gpu.draw(&flat, &two, size);
            let mut three = View::new(&scene, Camera::over(&camera, scene.faces()[0], lens));
            (three.visible, three.parts) = (only, 0.0);
            let three = gpu.draw_3d(&mut renderer, &on_card, &three, size);
            // The middle of the letters, and how many pixels they have. 2D mixes colours as they are written, 3D as light.
            let letters = |p: &Picture, power: f64| {
                let value = |x: usize, y: usize| (pixel(p, x, y)[2] as f64 / 255.0).powf(power);
                let [plain, white] = [value(100, 250), value(207, 150)];
                let mut sum = [0.0; 3];
                for (x, y) in (60..280).flat_map(|y| (0..size[0] as usize).map(move |x| (x, y))) {
                    let w = (value(x, y) - plain) / (white - plain);
                    // The board is not lit quite evenly in 3D.
                    let w = ((w - 0.1) / 0.8).clamp(0.0, 1.0);
                    sum = [sum[0] + w, sum[1] + w * x as f64, sum[2] + w * y as f64];
                }
                [sum[0], sum[1] / sum[0], sum[2] / sum[0]]
            };
            let (a, b) = (letters(&two, 1.0), letters(&three, 2.2));
            assert!(a[0] > 10_000.0 && (a[0] / b[0] - 1.0).abs() < 0.02, "{a:?} {b:?}");
            assert!((a[1] - b[1]).abs() < 0.1 && (a[2] - b[2]).abs() < 0.1, "{a:?} {b:?}");
        }
    });
}

#[test]
fn a_cut_shows_every_layer_at_its_depth() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let size = [900, 720];
        // From the front, 400 pixels to the millimetre, through the middle of the via.
        let mut camera = Camera::fit(&scene.volume(), Face::Front, size, 0.0, 0.0);
        camera.scale = 4e-4;
        camera.centre = [10.4e6, 9e6, 0.0];
        let mut view = View::new(&scene, camera);
        view.cut = Some(Cut {
            axis: Axis::Y,
            at: mm(9.0),
        });
        let p = gpu.draw_3d(&mut gpu.renderer_3d(), &on_card, &view, size);
        // Copper is much redder than laminate, mask or shadow.
        let copper = |x: usize, y: usize| {
            let [r, g, _] = pixel(&p, x, y);
            r > 120 && r * 10 > g * 13
        };
        let runs = |x: usize| {
            let mut out: Vec<[f64; 2]> = vec![];
            for y in 1..size[1] as usize {
                match (copper(x, y - 1), copper(x, y)) {
                    (false, true) => out.push([360.0 - y as f64, 0.0].map(|v| v / 400.0)),
                    (true, false) => {
                        if let Some(l) = out.last_mut() {
                            l[1] = (360.0 - y as f64) / 400.0;
                        }
                    }
                    _ => {}
                }
            }
            out
        };
        // Laminate with inner copper is 1.5 mm thick, and its middle is at zero.
        let want = [[0.8, 0.75], [0.55, 0.51], [-0.41, -0.45], [-0.75, -0.8]];
        let got = runs(700);
        assert_eq!(got.len(), 4, "{got:?}");
        for (a, b) in got.iter().zip(want) {
            assert!((a[0] - b[0]).abs() < 0.004 && (a[1] - b[1]).abs() < 0.004, "{got:?}");
        }
        // Half way down only the barrel is copper: 25 um on both sides of a hole 0.5 mm wide.
        let across: Vec<usize> = (0..size[0] as usize).filter(|x| copper(*x, 360)).collect();
        let edges: Vec<f64> = across
            .iter()
            .enumerate()
            .filter(|(i, x)| *i == 0 || across[i - 1] + 1 != **x)
            .map(|(_, x)| (*x as f64 - 450.0) / 400.0 + 10.4)
            .collect();
        assert_eq!(edges.len(), 2, "{edges:?}");
        assert!(
            (edges[0] - 9.725).abs() < 0.004 && (edges[1] - 10.25).abs() < 0.004,
            "{edges:?}"
        );
        assert!((across.len() as i32 - 20).abs() <= 2, "{}", across.len());

        // With its net lit the same copper turns to gold, the barrel too, and a net that is not cut leaves it alone.
        let gold = |net: u32, x: usize, y: usize| {
            let mut view = view.clone();
            view.light = Some(Arc::new(scene.flat.light(&[NetId(net)], None)));
            let p = gpu.draw_3d(&mut gpu.renderer_3d(), &on_card, &view, size);
            let gold = view.theme.gold.map(|v| (v * 255.0) as i32);
            (0..3).all(|k| (pixel(&p, x, y)[k] - gold[k]).abs() < 12)
        };
        let copper = (360.0 - 0.53 * 400.0) as usize;
        assert!(gold(1, 700, copper) && gold(1, across[4], 360) && !gold(1, 700, 360));
        assert!(!gold(2, 700, copper) && !gold(2, across[4], 360));
    });
}

#[test]
fn the_pointer_finds_parts_pads_tracks_vias_and_the_board() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let size = [1000, 800];
        let top = scene.faces()[0];
        let view = |face, lens| View::new(&scene, Camera::fit(&scene.volume(), face, size, 40.0, lens));
        for (face, lens) in [(Face::Top, 0.0), (Face::Corner, LENS), (Face::Corner, 0.0)] {
            let mut v = view(face, lens);
            let at = |v: &View, x: f64, y: f64, z: f64| {
                let pixel = v.camera.to_pixel([x * 1e6, y * 1e6, z * 1e6], size).unwrap();
                on_card.pick(v, pixel, size, 3.0)
            };
            let top = top / 1e6;
            let on = |h: Option<Hit>, item: Option<Item>, z: f64| {
                let h = h.unwrap_or_else(|| panic!("nothing for {item:?}"));
                assert_eq!(h.item, item);
                assert!((h.at[2] / 1e6 - z).abs() < 0.01, "{h:?}");
            };
            on(at(&v, 2.0, 3.0, top), Some(Item::Pad(0, 0)), top);
            // The can stands on copper, below the mask, and is 3 mm high.
            on(at(&v, 4.0, 3.0, 3.8), Some(Item::Footprint(0)), 3.8);
            on(at(&v, 5.6, 6.0, top), Some(Item::Track(0)), top);
            on(at(&v, 10.0, 9.3, top), Some(Item::Via(0)), top);
            on(at(&v, 19.5, 4.5, top), None, top);
            assert_eq!(at(&v, 40.0, 4.5, top), None);
            v.parts = 0.0;
            on(at(&v, 4.0, 3.0, top), Some(Item::Footprint(0)), top);
            // Pulled apart by 2 mm for each layer, the track below shows through the glass.
            v.spread = 2e6;
            on(at(&v, 7.0, 5.0, -3.8), Some(Item::Track(1)), -3.75);
        }
        // The can is 3 mm high and stands on copper, 20 um below the mask. The one below is half as large.
        for (part, high) in [(0, Some(2.98)), (1, Some(1.48)), (2, None), (99, None)] {
            let is = on_card.height(part).map(|h| (h / 1e4).round() / 100.0);
            assert_eq!(is, high, "part {part}");
        }
        // From the side it is the edge of the board, and with a cut the layers.
        let mut v = view(Face::Front, 0.0);
        let hit = |v: &View, x: f64, z: f64| {
            let pixel = v.camera.to_pixel([x * 1e6, 0.0, z * 1e6], size).unwrap();
            on_card.pick(v, pixel, size, 0.0).unwrap()
        };
        let edge = hit(&v, 7.0, 0.2);
        assert!(edge.item.is_none() && (edge.at[1] - 12e6).abs() < 1.0, "{edge:?}");
        v.cut = Some(Cut {
            axis: Axis::Y,
            at: mm(9.0),
        });
        v.camera.scale = 1e-4;
        let cut = hit(&v, 7.0, 0.53);
        assert!(
            cut.item == Some(Item::Zone(1)) && (cut.at[1] - 9e6).abs() < 1.0,
            "{cut:?}"
        );
        assert_eq!(hit(&v, 7.0, 0.2).item, None);
        assert_eq!(hit(&v, 9.74, 0.2).item, Some(Item::Via(0)));
    });
}

/// Even squares of 1 mm over the board, with a value for each place as a share of its width and height.
fn squares(value: impl Fn(f64, f64) -> f64) -> Vec<Square> {
    let one = |i: usize| {
        let (x, y) = ((i % 20) as f64, (i / 20) as f64);
        let at = |dx: f64, dy: f64| value((x + dx) / 20.0, (y + dy) / 12.0) as f32;
        Square {
            min: [x * 1e6, y * 1e6],
            side: 1e6,
            values: [at(0., 0.), at(1., 0.), at(0., 1.), at(1., 1.)],
        }
    };
    (0..240).map(one).collect()
}

#[test]
fn results_have_the_colours_of_their_scale_and_of_the_2d_canvas() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let board = &scene.flat.board;
        let size = [800, 480];
        let layer = |name: &str| board.layer(name).unwrap();
        let [top, inner, bottom] = ["F.Cu", "In1.Cu", "B.Cu"].map(layer);
        let paint = |nets: &[NetId], layers, contour| Some(Arc::new(scene.flat.paint(nets, layers, contour)));
        let near = |a: [i32; 3], b: [i32; 3], by: i32| (0..3).all(|k| (a[k] - b[k]).abs() <= by);
        let ramp = |i: usize| [0, 1, 2].map(|k| (RAMP[i][k] * 255.0).round() as i32);
        let flat = gpu.upload(ecad_render::Scene::build(board));
        let camera = |flipped| ecad_render::Camera {
            centre: [10e6, 6e6],
            scale: 3.6e-5,
            flipped,
        };
        let mut renderer = gpu.renderer_3d();

        let slope = || squares(|x, y| x * 0.8 + y * 0.2);
        let warm = |by: f64| squares(move |x, y| by - ((x - 0.4).powi(2) + (y - 0.6).powi(2)).sqrt());
        let heat = |l| vec![(l, Through::Board, warm(0.9)), (l, Through::Copper, warm(1.0))];
        // In 2D a tenth of what lies below shows through temperature, and for copper alone that is its own colour.
        for (l, nets, painting, by) in [
            (
                top,
                true,
                paint(&[NetId(1)], vec![(top, Through::Nets, slope())], 0.0),
                3,
            ),
            (
                bottom,
                true,
                paint(&[NetId(1)], vec![(bottom, Through::Nets, slope())], 0.0),
                3,
            ),
            (top, false, paint(&[], heat(top), 0.0), 3),
            (bottom, false, paint(&[], heat(bottom), 0.0), 3),
            (top, true, paint(&[], vec![(top, Through::Copper, slope())], 0.0), 26),
        ] {
            let below = l == bottom;
            let camera = camera(below);
            let mut two = ecad_render::View::new(board, camera);
            (two.visible, two.active, two.names) = ([l].into_iter().collect(), l, false);
            two.part_names = false;
            two.painting = painting.clone();
            let two_d = gpu.draw(&flat, &two, size);
            let mut three = View::new(&scene, Camera::over(&camera, scene.faces()[below as usize], 0.0));
            (three.visible, three.parts, three.active) = (two.visible, 0.0, l);
            three.painting = painting;
            for mode in [LayerMode::All, LayerMode::Only] {
                three.mode = mode;
                let three_d = gpu.draw_3d(&mut renderer, &on_card, &three, size);
                // All of the plane, or with heat all of the board, but for holes, their rings and the edges of copper.
                let rows = if nets { 15..22 } else { 1..22 };
                let clear = |x: i32, y: i32| {
                    ![(10., 9., 0.8), (9., 5., 1.1), (12., 5., 0.8)].iter().any(|h| {
                        let (x, y) = (x as f64 / 2.0 - h.0, y as f64 / 2.0 - h.1);
                        x.hypot(y) < h.2
                    })
                };
                let cut_out = |x: i32, y: i32| (29..=37).contains(&x) && (1..=7).contains(&y);
                for (x, y) in rows.flat_map(|y| (3..37).map(move |x| (x, y))) {
                    if !clear(x, y) || cut_out(x, y) {
                        continue;
                    }
                    let p = Point::mm(x as f64 / 2.0 + 0.13, y as f64 / 2.0 + 0.13);
                    let [px, py] = camera.to_pixel(p, size).map(|v| v as usize);
                    let (a, b) = (pixel(&two_d, px, py), pixel(&three_d, px, py));
                    assert!(near(a, b, by), "{mode:?} {p:?} in 2D {a:?}, in 3D {b:?}");
                }
            }
        }

        // At an angle, pulled apart or not, and with parts, a quarter of the way is still the second colour.
        let across = || {
            vec![
                (top, Through::Nets, squares(|x, _| x)),
                (inner, Through::Nets, squares(|x, _| 1.0 - x)),
            ]
        };
        let mut v = View::new(&scene, Camera::fit(&scene.volume(), Face::Corner, size, 20.0, LENS));
        v.painting = paint(&[NetId(1)], across(), 0.0);
        let at = |v: &View, l: LayerId, x: f64, y: f64| {
            let z = scene.height_of(l, v.spread).unwrap();
            let p = v.camera.to_pixel([x * 1e6, y * 1e6, z], size).unwrap();
            [p[0] as usize, p[1] as usize]
        };
        for spread in [0.0, 1e6] {
            v.spread = spread;
            let p = gpu.draw_3d(&mut renderer, &on_card, &v, size);
            for i in 1..4 {
                let [x, y] = at(&v, top, i as f64 * 5.0, 10.0);
                assert!(near(pixel(&p, x, y), ramp(i), 3), "{:?} {:?}", pixel(&p, x, y), ramp(i));
            }
        }
        // The part has turned to glass: the pad below it, which is of the net, can be seen and picked.
        v.spread = 0.0;
        let p = at(&v, top, 5.2, 3.0);
        let hit = on_card.pick(&v, p.map(|v| v as f64 + 0.5), size, 0.0).unwrap();
        assert_eq!(hit.item, Some(Item::Pad(0, 1)));

        // One layer alone shows its own results, and one without any shows none.
        v.mode = LayerMode::Only;
        v.active = inner;
        let p = gpu.draw_3d(&mut renderer, &on_card, &v, size);
        let [x, y] = at(&v, inner, 5.0, 10.0);
        assert!(near(pixel(&p, x, y), ramp(3), 3), "{:?}", pixel(&p, x, y));
        v.active = bottom;
        let p = gpu.draw_3d(&mut renderer, &on_card, &v, size);
        assert!(!near(pixel(&p, x, y), ramp(3), 40), "{:?}", pixel(&p, x, y));

        // It comes softly, another takes its place at once, and it leaves nothing behind.
        (v.mode, v.painting, v.time) = (LayerMode::All, None, Some(0.0));
        let plain = gpu.draw_3d(&mut renderer, &on_card, &v, size);
        let [x, y] = at(&v, top, 5.0, 10.0);
        let mut later = |painting, time| {
            (v.painting, v.time) = (painting, Some(time));
            pixel(&gpu.draw_3d(&mut renderer, &on_card, &v, size), x, y)
        };
        let first = paint(&[NetId(1)], across(), 0.0);
        let coming = later(first.clone(), 0.02);
        assert!(
            !near(coming, ramp(1), 8) && !near(coming, pixel(&plain, x, y), 8),
            "{coming:?}"
        );
        assert!(near(later(first, 1.0), ramp(1), 3));
        let turned = paint(&[NetId(1)], vec![(top, Through::Nets, squares(|x, _| 1.0 - x))], 0.0);
        let turned = later(turned, 1.001);
        assert!(near(turned, ramp(3), 3), "{turned:?}");
        let going = later(None, 1.02);
        assert!(!near(going, pixel(&plain, x, y), 8), "{going:?}");
        assert_eq!(later(None, 3.0), pixel(&plain, x, y));
    });
}

/// Cards round differently, so a pixel may differ a little anywhere, and a lot in a few places along edges.
fn compare(name: &str, new: &Picture) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/pictures")
        .join(name)
        .with_extension("png");
    if std::env::var("PICTURES").is_ok_and(|v| v == "write") {
        new.save(&path);
        return;
    }
    let old = Picture::load(&path).unwrap_or_else(|| panic!("{} is missing", path.display()));
    assert_eq!(old.size, new.size, "{name}");
    let far = |i: usize| {
        old.data[i * 4..][..4]
            .iter()
            .zip(&new.data[i * 4..][..4])
            .map(|(a, b)| a.abs_diff(*b))
            .max()
    };
    let all: Vec<u8> = (0..old.data.len() / 4).filter_map(far).collect();
    let share = |least: u8| all.iter().filter(|d| **d > least).count() as f64 / all.len() as f64;
    if share(10) > 0.02 || share(60) > 0.003 {
        let out = std::env::temp_dir().join(format!("{name}.png"));
        new.save(&out);
        let [some, much] = [share(10), share(60)].map(|s| s * 100.0);
        panic!(
            "{name}: {some:.2}% of pixels differ, {much:.2}% by a lot. The new one is {}",
            out.display()
        );
    }
}

#[test]
fn pictures() {
    with_gpu(|gpu| {
        let (scene, on_card) = ready(gpu);
        let size = [420, 280];
        let mut renderer = gpu.renderer_3d();
        let mut check = |name: &str, face: Face, change: &dyn Fn(&mut View)| {
            let mut v = View::new(&scene, Camera::fit(&scene.volume(), face, size, 24.0, LENS));
            change(&mut v);
            compare(name, &gpu.draw_3d(&mut renderer, &on_card, &v, size));
        };
        check("3d-corner", Face::Corner, &|v| {
            v.selected = Arc::new(vec![Item::Footprint(0)])
        });
        check("3d-below", Face::Bottom, &|v| {
            v.camera.orbit(0.3, -0.6, v.camera.centre);
            v.camera.scale *= 0.8;
        });
        check("3d-cut", Face::Corner, &|v| {
            v.cut = Some(Cut {
                axis: Axis::Y,
                at: mm(9.0),
            })
        });
        check("3d-apart", Face::Corner, &|v| {
            v.spread = 1.5e6;
            v.camera.look(-0.5, PI / 3.0, v.camera.centre);
            v.camera.scale *= 0.8;
        });
        check("3d-light", Face::Corner, &|v| {
            v.light = Some(Arc::new(scene.flat.light(&[NetId(2)], None)));
        });
        let warm = |by: f64| squares(move |x, y| by - ((x - 0.4).powi(2) + (y - 0.6).powi(2)).sqrt());
        let top = LayerId(0);
        let heat = vec![(top, Through::Board, warm(0.9)), (top, Through::Copper, warm(1.0))];
        let heat = Arc::new(scene.flat.paint(&[], heat, 0.1));
        check("3d-results", Face::Corner, &|v| v.painting = Some(heat.clone()));
        check("3d-only", Face::Corner, &|v| {
            v.mode = LayerMode::Only;
            v.active = scene.flat.board.layer("In1.Cu").unwrap();
        });
        check("3d-low", Face::Corner, &|v| {
            v.quality = Quality::Low;
            v.pixel_ratio = 2.0;
            v.paste = true;
            v.mask = Some([0.1, 0.1, 0.1, 1.0]);
        });
    });
}

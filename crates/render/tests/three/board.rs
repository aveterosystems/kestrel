//! A small board with known sizes, and what the tests need of it.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering::Relaxed},
};

use ecad_model::*;
use ecad_render::{
    Square,
    three::{Library, *},
};

use crate::gpu::{Gpu, Picture};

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
pub fn board() -> Board {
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

/// The board on the graphics card, with its models loaded.
pub fn ready(gpu: &Gpu) -> (Arc<Scene>, GpuScene) {
    ready_as(gpu, &board())
}

/// The same for a board that was changed.
pub fn ready_as(gpu: &Gpu, board: &Board) -> (Arc<Scene>, GpuScene) {
    let flat = Arc::new(ecad_render::Scene::build(board));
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

/// Red, green and blue.
pub fn pixel(p: &Picture, x: usize, y: usize) -> [i32; 3] {
    let at = (y * p.size[0] as usize + x) * 4;
    [0, 1, 2].map(|i| p.data[at + i] as i32)
}

/// Even squares of 1 mm over the board, with a value for each place as a share of its width and height.
pub fn squares(value: impl Fn(f64, f64) -> f64) -> Vec<Square> {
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

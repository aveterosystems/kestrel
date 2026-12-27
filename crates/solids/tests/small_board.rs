//! A small board made into a STEP file and read back as the 3D view reads models.

use ecad_fab::Progress;
use ecad_model::Point;
use ecad_render::three::Library;
use ecad_solids::{Choice, step};

const BOARD: &str = r#"(kicad_pcb (version 20240108) (generator "test")
  (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (37 "F.SilkS" user) (44 "Edge.Cuts" user) (49 "F.Fab" user))
  (gr_rect (start 100 50) (end 120 60) (layer "Edge.Cuts") (stroke (width 0.1)))
  (gr_line (start 102 52) (end 110 52) (layer "F.SilkS") (stroke (width 0.2)))
  (segment (start 101 55) (end 119 55) (width 0.5) (layer "F.Cu") (net 0))
  (footprint "Resistor_SMD:R_0603_1608Metric" (layer "F.Cu") (at 105 57 90)
    (property "Reference" "R1")
    (pad "1" smd rect (at -0.8 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask"))
    (pad "2" smd rect (at 0.8 0) (size 0.8 0.9) (layers "F.Cu" "F.Mask"))
    (model "${KIPRJMOD}/missing/R_0603_1608Metric.step"))
  (footprint "Relay_THT:Relay_SPST_Omron_G2RL-1A" (layer "F.Cu") (at 112 52)
    (property "Reference" "K1")
    (fp_rect (start -2.5 -2.3) (end 10 26.5) (stroke (width 0.1)) (layer "F.Fab"))
    (pad "A1" thru_hole rect (at 0 0) (size 2 2) (drill 1.3) (layers "*.Cu" "*.Mask"))
    (pad "A2" thru_hole circle (at 7.5 0) (size 2 2) (drill 1.3) (layers "*.Cu" "*.Mask"))
    (model "${KIPRJMOD}/missing/G2RL-1A.step"))
  (footprint "MountingHole" (layer "F.Cu") (at 115 52)
    (property "Reference" "H1")
    (pad "" np_thru_hole circle (at 0 0) (size 3 3) (drill 3) (layers "*.Cu"))))
"#;

fn choice(copper: bool, silk: bool) -> Choice {
    Choice {
        copper,
        silk,
        parts: true,
        origin: Point::mm(100.0, 50.0),
        name: "small".into(),
        program: "Test".into(),
    }
}

fn made(choice: &Choice) -> ecad_solids::Made {
    // Tests run side by side, so each needs a file of its own.
    static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("ecad-solids-small-{}-{n}.kicad_pcb", std::process::id()));
    std::fs::write(&path, BOARD).unwrap();
    let board = ecad_kicad::load_board(&path).unwrap().board;
    let _ = std::fs::remove_file(&path);
    let library = Library {
        project: std::env::temp_dir(),
        ..Library::default()
    };
    step(&board, choice, &library, &Progress::default()).unwrap()
}

/// The lowest and highest corner of every triangle.
fn extent(text: &str) -> ([f32; 3], [f32; 3]) {
    let mesh = ecad_step::Model::new(text.as_bytes()).unwrap().mesh(0.01);
    assert_eq!(mesh.failed, 0);
    let mut low = [f32::MAX; 3];
    let mut high = [f32::MIN; 3];
    for v in mesh.pieces.iter().flat_map(|p| &p.vertices) {
        for k in 0..3 {
            low[k] = low[k].min(v.at[k]);
            high[k] = high[k].max(v.at[k]);
        }
    }
    (low, high)
}

#[test]
fn the_body_is_the_outline_from_the_origin_with_y_up() {
    let made = made(&Choice {
        parts: false,
        ..choice(false, false)
    });
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    let (low, high) = extent(&made.text);
    let near = |a: f32, b: f32| (a - b).abs() < 1e-3;
    assert!(near(low[0], 0.0) && near(high[0], 20.0), "{low:?} {high:?}");
    assert!(near(low[1], -10.0) && near(high[1], 0.0), "{low:?} {high:?}");
    // An even stack of 1.6 mm less two layers of mask and two of copper is the laminate.
    assert!(
        near(low[2], 0.0) && near(high[2], 1.6 - 0.02 - 0.07),
        "{low:?} {high:?}"
    );
    // The hole of H1 is a ring of the body: ten faces at least are on its wall.
    assert!(made.text.matches("ADVANCED_FACE").count() > 6 + 10);
}

#[test]
fn a_missing_model_is_replaced_by_kestrels_own() {
    let made = made(&choice(true, true));
    assert!(made.notes.is_empty(), "{:?}", made.notes);
    assert!(made.text.contains("NEXT_ASSEMBLY_USAGE_OCCURRENCE('2','R1'"));
    assert!(made.text.contains("PRODUCT('Chip resistor'"));
    let (low, high) = extent(&made.text);
    // The resistor stands on the copper; the silkscreen and copper lie on the faces.
    assert!(high[2] > 1.6 && low[2] < 0.0 + 1e-3, "{low:?} {high:?}");
    // A relay is as large as its outline, and 15.7 mm high by its datasheet.
    assert!(made.text.contains("PRODUCT('Relay'"));
    let near = |a: f32, b: f32| (a - b).abs() < 0.1;
    assert!(
        near(high[0], 22.0) && near(low[1], -28.5) && near(high[2], 1.6 + 15.7),
        "{low:?} {high:?}"
    );
}

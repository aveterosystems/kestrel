use std::sync::Arc;

use ecad_model::*;

use super::*;

/// Two pads, silkscreen clear of them, and a courtyard round all of it.
const PART: &str = r#"(footprint "Two" (version 20260206) (layer "F.Cu") (attr smd)
    (fp_line (start -0.5 -1) (end 0.5 -1) (stroke (width 0.12) (type solid)) (layer "F.SilkS"))
    (fp_rect (start -2 -1.5) (end 2 1.5) (stroke (width 0.05) (type solid)) (fill no) (layer "F.CrtYd"))
    (pad "1" smd rect (at -1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste"))
    (pad "2" smd rect (at 1 0) (size 1 1) (layers "F.Cu" "F.Mask" "F.Paste")))"#;

fn read() -> (Footprint, Vec<Layer>) {
    // Once for all the tests, as they run side by side and would write the file over each other.
    static LAYERS: std::sync::OnceLock<Vec<Layer>> = std::sync::OnceLock::new();
    let layers = LAYERS
        .get_or_init(|| {
            let folder = std::env::temp_dir().join(format!("footprint-checks-{}", std::process::id()));
            std::fs::create_dir_all(&folder).unwrap();
            let board = folder.join("b.kicad_pcb");
            std::fs::write(&board, "(kicad_pcb (version 20260206))").unwrap();
            Arc::unwrap_or_clone(ecad_kicad::load_board(&board).unwrap().board.layers)
        })
        .clone();
    let read = ecad_kicad::parse_footprint(PART.into(), "Two.kicad_mod".as_ref(), &layers).unwrap();
    (read.footprint, layers)
}

fn texts(f: &Footprint, layers: &[Layer]) -> Vec<String> {
    check(f, layers).into_iter().map(|finding| finding.text).collect()
}

#[test]
fn a_tidy_footprint_has_nothing_wrong() {
    let (f, layers) = read();
    assert_eq!(texts(&f, &layers), Vec::<String>::new());
}

#[test]
fn a_missing_or_open_courtyard_is_found() {
    let (mut f, layers) = read();
    let rect = f.shapes.remove(1);
    assert_eq!(texts(&f, &layers), ["There is no courtyard on F.CrtYd."]);
    let ShapeKind::Rect { a, b, .. } = rect.kind else {
        panic!()
    };
    // Three sides of the box.
    for (start, end) in [
        (a, Point::new(b.x, a.y)),
        (Point::new(b.x, a.y), b),
        (b, Point::new(a.x, b.y)),
    ] {
        f.shapes.push(Shape {
            kind: ShapeKind::Line { start, end },
            ..rect.clone()
        });
    }
    let found = check(&f, &layers);
    assert!(
        !found.is_empty() && found.iter().all(|f| f.text == "The courtyard is not closed here."),
        "{found:?}"
    );
}

#[test]
fn pads_of_other_numbers_that_touch_overlap() {
    let (mut f, layers) = read();
    f.pads[1].at = Point::mm(-0.2, 0.0);
    let found = check(&f, &layers);
    assert_eq!(found.len(), 1);
    assert_eq!(
        (found[0].text.as_str(), &found[0].subjects[..]),
        ("Pads 1 and 2 overlap.", &[Subject::Pad(0), Subject::Pad(1)][..])
    );
    f.pads[1].number = "1".into();
    assert!(check(&f, &layers).is_empty(), "pads of one pin may overlap");
    // Just apart.
    f.pads[1].number = "2".into();
    f.pads[1].at = Point::new(mm(0.0) + 1, 0);
    assert!(check(&f, &layers).is_empty());
}

#[test]
fn silkscreen_over_a_pad_is_found() {
    let (mut f, layers) = read();
    let ShapeKind::Line { start, end } = &mut f.shapes[0].kind else {
        panic!()
    };
    (start.x, end.x) = (mm(-2.0), mm(2.0));
    (start.y, end.y) = (mm(-0.55), mm(-0.55));
    // Pads 1 mm high reach 0.5 mm up, and the stroke 0.06 mm down from the line.
    assert_eq!(
        texts(&f, &layers),
        ["Silkscreen runs over pad 1.", "Silkscreen runs over pad 2."]
    );
    let fab = layers.iter().position(|l| &*l.name == "F.Fab").unwrap();
    f.shapes[0].layer = LayerId(fab as u8);
    assert!(check(&f, &layers).is_empty(), "the fabrication layer may cross pads");
}

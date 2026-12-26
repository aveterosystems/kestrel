use ecad_model::{PinDef, PinKind, PinShape, Point, UnitDef};

use super::*;
use crate::plain_layers;

/// Two rows of two pads, and a hole and pads for holding the part.
const FOOTPRINT: &str = r#"(footprint "SO-4" (version 20241229) (layer "F.Cu")
    (pad "1" smd rect (at -2 -1) (size 1 0.6) (layers "F.Cu")) (pad "2" smd rect (at -2 1) (size 1 0.6) (layers "F.Cu"))
    (pad "3" smd rect (at 2 1) (size 1 0.6) (layers "F.Cu")) (pad "4" thru_hole circle (at 2 -1) (size 1 1) (drill 0.6) (layers "*.Cu"))
    (pad "" np_thru_hole circle (at 0 5) (size 1 1) (drill 1) (layers "*.Cu")) (pad "MP" smd rect (at 0 9) (size 1 1) (layers "F.Cu"))
    (model "a.step" (offset (xyz 0 0 0)) (scale (xyz 1 1 1)) (rotate (xyz 0 0 0))))"#;

fn footprint(text: &str) -> Footprint {
    let read = ecad_kicad::parse_footprint(text.into(), "SO-4.kicad_mod".as_ref(), &plain_layers());
    read.unwrap().footprint
}

fn symbol(pins: &[(&str, PinKind)]) -> SymbolDef {
    let pin = |(n, (number, kind)): (usize, &(&str, PinKind))| PinDef {
        number: (*number).into(),
        kind: *kind,
        shape: PinShape::Line,
        at: Point::new(n as i64, 0),
        angle: 0.0,
        length: 0,
        name: "".into(),
        name_size: 0,
        number_size: 0,
        visible: true,
    };
    SymbolDef {
        units: vec![UnitDef {
            pins: pins.iter().enumerate().map(pin).collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn texts(checks: &[Check]) -> Vec<(Weight, &str)> {
    checks.iter().map(|check| (check.weight, &*check.text)).collect()
}

/// A leg through the board at each place.
fn feet(places: [[f32; 2]; 4]) -> Vec<Triangle> {
    places
        .map(|[x, y]| [[x, y, 3.0], [x + 0.1, y, 3.0], [x, y, -2.0]])
        .into()
}

#[test]
fn pins_and_pads_are_matched_by_number() {
    use PinKind::{Input, NoConnect, PowerIn};
    let footprint = footprint(FOOTPRINT);
    let check = |pins: &[(&str, PinKind)]| pins::check(&symbol(pins), &footprint);
    let good = check(&[("1", Input), ("[2-3]", PowerIn), ("4", Input), ("4", Input)]);
    assert_eq!(texts(&good), [(Weight::Good, "All 4 pins have a pad.")]);
    let one = check(&[("1", Input), ("2", Input), ("5", Input), ("9", NoConnect)]);
    let wanted = [
        (Weight::Bad, "Pin 5 has no pad on this footprint."),
        (
            Weight::Note,
            "Pads 3, 4 have no pin on the symbol and won't be connected.",
        ),
    ];
    assert_eq!(texts(&one), wanted);
    let free = check(&[("1", Input), ("2", Input), ("3", Input), ("4", Input), ("9", NoConnect)]);
    assert_eq!(texts(&free), [(Weight::Good, "Every connected pin has a pad.")]);
    let mut tab = symbol(&[("1", Input), ("2", Input), ("3", Input), ("4", Input), ("5", Input)]);
    tab.units[0].pins[4].at = Point::new(3, 0);
    let joined = [(Weight::Note, "Pin 5 has no pad, but is connected to a pin that does.")];
    assert_eq!(texts(&pins::check(&tab, &footprint)), joined);
    let pins: Vec<_> = ["A1", "A2", "A3", "A4", "A5", "A6", "A7", "A8"]
        .map(|n| (n, Input))
        .into();
    assert_eq!(
        check(&pins)[0].text,
        "Pins A1, A2, A3, A4, A5, A6 and 2 more have no pad on this footprint."
    );
}

#[test]
fn legs_are_found_flat_on_pads_and_through_holes() {
    let footprint = footprint(FOOTPRINT);
    let places = [[-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [2.0, -1.0]];
    let model = feet(places);
    assert_eq!(legs(&footprint, &model, 0), Legs { on: 4, of: 4 });
    assert_eq!(legs(&footprint, &model, 1), Legs { on: 0, of: 4 });
    assert_eq!(legs(&footprint, &model, 2), Legs { on: 4, of: 4 });
    // Lying over all pads without a corner on any.
    let plate = [[[-9.0, -9.0, 0.0], [9.0, -9.0, 0.0], [0.0, 20.0, 0.0]]];
    assert_eq!(legs(&footprint, &plate, 0), Legs { on: 4, of: 4 });
    let above = plate.map(|t| t.map(|[x, y, _]| [x, y, 0.3]));
    assert_eq!(legs(&footprint, &above, 0), Legs { on: 0, of: 4 });
}

#[test]
fn only_a_model_that_fits_another_way_round_is_called_wrong() {
    let footprint = footprint(FOOTPRINT);
    let check = |model: &[Triangle]| check_model(&footprint, Ok(model)).unwrap();
    let right = [[-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [2.0, -1.0]];
    assert_eq!(check(&feet(right)).weight, Weight::Good);
    let turned = right.map(|[x, y]| [y, -x]);
    let found = check(&feet(turned));
    assert_eq!((found.weight, found.turn), (Weight::Bad, Some(1)));
    assert_eq!(
        found.text,
        "The 3D model looks rotated. 4 of 4 pads have no lead on them."
    );
    let short = [[-2.0, -1.0], [-2.0, 1.0], [2.0, 1.0], [9.0, 9.0]];
    let found = check(&feet(short));
    assert_eq!(
        texts(&[found]),
        [(Weight::Note, "The 3D model lines up with 3 of 4 pads.")]
    );
    let missing = check_model(&footprint, Err("a.step wasn't found."));
    assert_eq!(missing.unwrap().text, "The 3D model is missing: a.step wasn't found.");
}

#[test]
fn a_turned_model_is_put_right_by_what_is_written_for_it() {
    assert_eq!(
        turned([1.0, 2.0, 3.0], [0.0, 0.0, 0.0], 1),
        ([2.0, -1.0, 3.0], [0.0, 0.0, 90.0])
    );
    let (offset, rotate) = (0..4).fold(([1.0, 2.0, 3.0], [5.0, 0.0, 270.0]), |(o, r), _| turned(o, r, 1));
    assert_eq!((offset, rotate), ([1.0, 2.0, 3.0], [5.0, 0.0, 270.0]));
}

use ecad_model::*;

use super::*;

fn pin(number: &str, name: &str, x: f64, y: f64) -> PinDef {
    PinDef {
        kind: PinKind::Input,
        shape: PinShape::Line,
        at: Point::mm(x, y),
        angle: 0.0,
        length: 2_540_000,
        name: name.into(),
        number: number.into(),
        name_size: 1_270_000,
        number_size: 1_270_000,
        visible: true,
    }
}

fn field(name: &str, text: &str) -> SchProperty {
    SchProperty {
        name: name.into(),
        text: SchText {
            text: text.into(),
            at: Point::mm(0., -5.08),
            angle: 0.0,
            style: TextStyle {
                size: (1_270_000, 1_270_000),
                thickness: None,
                bold: false,
                italic: false,
                mirrored: false,
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            visible: true,
            boxed: None,
            src: None,
        },
    }
}

fn unit(unit: u32, body: u32, pins: Vec<PinDef>) -> UnitDef {
    UnitDef {
        unit,
        body,
        pins,
        ..UnitDef::default()
    }
}

fn symbol(units: Vec<UnitDef>) -> SymbolDef {
    SymbolDef {
        properties: vec![field("Reference", "U"), field("Value", "X")],
        units,
        ..SymbolDef::default()
    }
}

fn texts(s: &SymbolDef) -> Vec<String> {
    check(s).into_iter().map(|f| f.text).collect()
}

#[test]
fn a_tidy_symbol_has_nothing_wrong() {
    let s = symbol(vec![unit(
        1,
        1,
        vec![pin("1", "A", -7.62, 0.), pin("2", "VCC", 0., -7.62)],
    )]);
    let mut s = s;
    s.units[0].pins[1].kind = PinKind::PowerIn;
    assert_eq!(texts(&s), Vec::<String>::new());
}

#[test]
fn pins_on_top_of_each_other_are_found_unless_they_are_one_supply_stacked() {
    let s = symbol(vec![unit(1, 1, vec![pin("1", "A", 0., 0.), pin("2", "B", 0., 0.)])]);
    let found = check(&s);
    assert_eq!(found[0].text, "Pins 1 and 2 are on top of each other.");
    assert_eq!(found[0].subjects, [Subject::Pin(0, 0), Subject::Pin(0, 1)]);
    let mut stacked = symbol(vec![unit(1, 1, vec![pin("1", "GND", 0., 0.), pin("2", "GND", 0., 0.)])]);
    stacked.units[0].pins.iter_mut().for_each(|p| p.kind = PinKind::PowerIn);
    assert!(check(&stacked).is_empty());
    // Pins of other units are never on show together.
    let apart = symbol(vec![
        unit(1, 1, vec![pin("1", "A", 0., 0.)]),
        unit(2, 1, vec![pin("2", "B", 0., 0.)]),
    ]);
    assert!(check(&apart).is_empty());
}

#[test]
fn a_pin_off_the_grid_is_found_on_either_axis() {
    let s = symbol(vec![unit(1, 1, vec![pin("1", "A", 0.635, 0.), pin("2", "B", 0., 1.)])]);
    assert_eq!(
        texts(&s),
        ["Pin 1 is off the 50 mil grid.", "Pin 2 is off the 50 mil grid."]
    );
}

#[test]
fn a_number_used_twice_is_found_but_not_in_the_other_body_style_or_as_jumpers() {
    let twice = symbol(vec![
        unit(1, 1, vec![pin("1", "A", 0., 0.)]),
        unit(2, 1, vec![pin("1", "B", 2.54, 0.)]),
    ]);
    assert_eq!(texts(&twice), ["Pin number 1 is used twice."]);
    let styles = symbol(vec![
        unit(1, 1, vec![pin("1", "A", 0., 0.)]),
        unit(1, 2, vec![pin("1", "A", 0., 0.)]),
    ]);
    assert!(check(&styles).is_empty());
    let jumpers = SymbolDef {
        same_numbers_join: true,
        ..twice
    };
    assert!(check(&jumpers).is_empty());
}

#[test]
fn a_supply_pin_that_is_no_power_pin_is_found() {
    let s = symbol(vec![unit(
        1,
        1,
        vec![pin("8", "VDD", 0., 0.), pin("4", "~{GND}", 2.54, 0.)],
    )]);
    assert_eq!(
        texts(&s),
        [
            "Pin 8 (VDD) is a supply but is not a power pin.",
            "Pin 4 (~{GND}) is a supply but is not a power pin."
        ]
    );
    let mut hidden = s.clone();
    hidden.units[0].pins.iter_mut().for_each(|p| p.visible = false);
    assert!(check(&hidden).is_empty());
    let mut passive = s.clone();
    passive.units[0].pins.iter_mut().for_each(|p| p.kind = PinKind::Passive);
    assert!(check(&passive).is_empty());
}

#[test]
fn a_missing_reference_or_value_is_found_at_its_field() {
    let mut s = symbol(vec![unit(1, 1, vec![])]);
    s.properties[1].text.text = " ".into();
    let found = check(&s);
    assert_eq!(found[0].text, "The symbol has no value.");
    assert_eq!(
        (found[0].subjects.clone(), found[0].at),
        (vec![Subject::Field(1)], Point::mm(0., -5.08))
    );
    s.properties.clear();
    assert_eq!(texts(&s), ["The symbol has no reference.", "The symbol has no value."]);
}

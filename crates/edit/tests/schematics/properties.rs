//! Fields and other properties.

use std::sync::Arc;

use ecad_edit::Axis;
use ecad_edit::schematic::*;
use ecad_model::*;
use ecad_nets::Item;

use super::small::*;

fn set(items: &[Item], to: Setting) -> Command {
    Command::Set {
        items: items.iter().map(|&i| on(i)).collect(),
        to,
    }
}

fn value(name: &str, value: &str) -> Setting {
    Setting::Field {
        name: name.into(),
        to: FieldSetting::Value(value.into()),
    }
}

fn said<'h>(h: &'h History, symbol: usize, name: &str) -> Option<&'h str> {
    ecad_nets::property(&h.schematic().sheets[0].symbols[symbol].properties, name)
}

#[test]
fn many_parts_are_changed_at_once() {
    let parts = Small::default()
        .part(resistor(), "R1", 0, 0)
        .part(resistor(), "R2", 9, 0);
    let mut h = parts.label("A", 3, 3).open();
    let all = [Item::Symbol(0), Item::Symbol(1), Item::Label(0)];
    h.apply(&set(&all, value("Value", "10k"))).unwrap();
    h.apply(&set(&all, value("Maker", "Somebody"))).unwrap();
    h.apply(&set(&all, Setting::DoNotFit(true))).unwrap();
    for n in 0..2 {
        assert_eq!(
            (said(&h, n, "Value"), said(&h, n, "Maker")),
            (Some("10k"), Some("Somebody"))
        );
        assert!(h.schematic().sheets[0].symbols[n].do_not_fit);
    }
    let renamed = Setting::Field {
        name: "Maker".into(),
        to: FieldSetting::Name("Brand".into()),
    };
    h.apply(&set(&all, renamed)).unwrap();
    assert_eq!(said(&h, 1, "Brand"), Some("Somebody"));
    let removed = |name: &str| Setting::Field {
        name: name.into(),
        to: FieldSetting::Remove,
    };
    h.apply(&set(&all, removed("Brand"))).unwrap();
    assert_eq!(said(&h, 1, "Brand"), None);
    assert!(h.apply(&set(&all, removed("Value"))).is_err());
    assert!(h.schematic().sheets[0].labels[0].properties.is_empty());
}

#[test]
fn a_reference_is_changed_in_the_file_and_in_its_use() {
    let mut h = Small::default().part(resistor(), "R1", 0, 0).open();
    h.apply(&set(
        &[Item::Symbol(0)],
        Setting::Reference {
            to: "R7".into(),
            on: Some(0),
        },
    ))
    .unwrap();
    assert_eq!(said(&h, 0, "Reference"), Some("R7"));
    assert_eq!(&*h.schematic().sheets[0].symbols[0].instances[0].reference, "R7");
    h.apply(&set(&[Item::Symbol(0)], value("Reference", "R8"))).unwrap();
    assert_eq!(&*h.schematic().sheets[0].symbols[0].instances[0].reference, "R8");
}

#[test]
fn all_units_of_a_part_have_one_value_and_the_same_marks() {
    let mut two = resistor();
    let mut second = two.units[0].clone();
    second.unit = 2;
    two.units.push(second);
    let small = Small::default()
        .part(two.clone(), "U1", 0, 0)
        .part(two.clone(), "U1", 9, 0)
        .part(two, "U2", 18, 0);
    let mut h = small.open();
    h.apply(&set(&[Item::Symbol(0)], value("Value", "LM358"))).unwrap();
    let values = [0, 1, 2].map(|n| said(&h, n, "Value").unwrap());
    assert_eq!(values, ["LM358", "LM358", "R"]);
    h.apply(&set(&[Item::Symbol(1)], Setting::DoNotFit(true))).unwrap();
    let marked = [0, 1, 2].map(|n| h.schematic().sheets[0].symbols[n].do_not_fit);
    assert_eq!(marked, [true, true, false]);
}

#[test]
fn pins_take_another_function_and_give_it_back() {
    let mut chip = def("Device:U", &[("1", 0, 0), ("2", 0, 2)]);
    let serial = PinFunction {
        pin: "2".into(),
        name: "TX".into(),
        kind: PinKind::Output,
        shape: PinShape::Line,
    };
    chip.functions = vec![serial];
    let mut h = Small::default().part(chip, "U1", 0, 0).open();
    let function = |name: Option<&str>| Setting::Function {
        pin: "2".into(),
        name: name.map(Into::into),
    };
    let shown = |h: &History| {
        let sheet = &h.schematic().sheets[0];
        let pin = sheet.library[sheet.symbols[0].def.unwrap()].units[0].pins[1].clone();
        (pin.name.to_string(), pin.kind)
    };
    h.apply(&set(&[Item::Symbol(0)], function(Some("TX")))).unwrap();
    assert_eq!(shown(&h), ("TX".into(), PinKind::Output));
    h.apply(&set(&[Item::Symbol(0)], function(None))).unwrap();
    assert_eq!(shown(&h), ("~".into(), PinKind::Passive));
    assert!(h.apply(&set(&[Item::Symbol(0)], function(Some("RX")))).is_err());
}

#[test]
fn deleting_a_field_hides_it() {
    let mut h = Small::default().part(resistor(), "R1", 0, 0).open();
    h.apply(&Command::Delete {
        items: vec![on(Item::Field(0, 1))],
    })
    .unwrap();
    let symbol: &Arc<Vec<Symbol>> = &h.schematic().sheets[0].symbols;
    assert_eq!(
        (symbol[0].properties.len(), symbol[0].properties[1].text.visible),
        (2, false)
    );
}

/// A box with a text in it, which are one thing with one number.
#[test]
fn a_text_box_and_its_outline_have_one_size() {
    let outline = |a: Point, b: Point| SchShape {
        kind: ShapeKind::Rect { a, b, radius: 0 },
        width: 0,
        style: LineStyle::Solid,
        fill: SchFill::None,
        colour: None,
        src: Some(3),
    };
    let boxed = SchText {
        boxed: Some((4 * STEP, 2 * STEP)),
        src: Some(3),
        ..text("A", at(1, 1))
    };
    let mut small = Small::default();
    small.0.shapes = Arc::new(vec![outline(at(1, 1), at(5, 3))]);
    small.0.texts = Arc::new(vec![boxed.clone()]);
    let mut h = small.open();
    h.apply(&set(&[Item::Text(0)], Setting::Size(6 * STEP, 3 * STEP)))
        .unwrap();
    let kind = |h: &History| h.schematic().sheets[0].shapes[0].kind.clone();
    assert_eq!(kind(&h), outline(at(1, 1), at(7, 4)).kind);
    let mirror = Command::Mirror {
        items: vec![on(Item::Text(0))],
        along: Axis::X,
        about: Pivot::Point(at(0, 0)),
        wires: Wires::Leave,
    };
    h.apply(&mirror).unwrap();
    assert_eq!(kind(&h), outline(at(-7, 1), at(-1, 4)).kind);
    let area = |b| {
        vec![ShapeKind::Rect {
            a: at(4, 4),
            b,
            radius: 0,
        }]
    };
    // From any corner, as one is dragged past the others.
    h.apply(&set(&[Item::Text(0)], Setting::Shape(area(at(2, 1))))).unwrap();
    assert_eq!(kind(&h), outline(at(2, 1), at(4, 4)).kind);
    let now = &h.schematic().sheets[0].texts[0];
    assert_eq!((now.at, now.boxed), (at(2, 1), Some((2 * STEP, 3 * STEP))));
    assert!(h.apply(&set(&[Item::Text(0)], Setting::Shape(area(at(4, 1))))).is_err());
    let circle = ShapeKind::Circle {
        centre: at(0, 0),
        radius: STEP,
    };
    assert!(h.apply(&set(&[Item::Text(0)], Setting::Shape(vec![circle]))).is_err());

    // With a second text it is a table, whose cells cannot be changed yet.
    let mut table = Small::default();
    table.0.texts = Arc::new(vec![boxed.clone(), boxed]);
    let mut h = table.open();
    assert_eq!(text_box(&h.schematic().sheets[0], 0), None);
    assert!(h.apply(&set(&[Item::Text(0)], Setting::Text("B".into()))).is_err());
    let aside = Command::Move {
        items: vec![on(Item::Text(0))],
        by: at(1, 0),
        wires: Wires::Leave,
    };
    h.apply(&aside).unwrap();
    assert_eq!(h.schematic().sheets[0].texts[1].at, at(2, 1));
}

#[test]
fn a_symbol_differs_in_a_variant_until_it_says_nothing() {
    let mut h = Small::default().part(resistor(), "R1", 0, 0).open();
    let variants = |h: &History| h.schematic().sheets[0].symbols[0].instances[0].variants.clone();
    let cheap = |do_not_fit| PartVariant {
        name: "Cheap".into(),
        do_not_fit,
        ..Default::default()
    };
    h.apply(&set(
        &[Item::Symbol(0)],
        Setting::Variant {
            to: cheap(Some(true)),
            on: Some(0),
        },
    ))
    .unwrap();
    assert_eq!(variants(&h), [cheap(Some(true))]);
    let renamed = Setting::RenameVariant {
        from: "Cheap".into(),
        to: Some("Low cost".into()),
    };
    h.apply(&set(&[Item::Symbol(0)], renamed)).unwrap();
    assert_eq!(&*variants(&h)[0].name, "Low cost");
    h.undo().unwrap();
    // Settings that change nothing take the variant away.
    h.apply(&set(
        &[Item::Symbol(0)],
        Setting::Variant {
            to: cheap(None),
            on: None,
        },
    ))
    .unwrap();
    assert!(variants(&h).is_empty());
    h.undo().unwrap();
    assert_eq!(variants(&h), [cheap(Some(true))]);
}

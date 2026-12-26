use std::sync::Arc;

use ecad_model::*;

use super::*;

fn pin(number: &str, name: &str, at: Point, angle: f64) -> PinDef {
    PinDef {
        kind: PinKind::Input,
        shape: PinShape::Line,
        at,
        angle,
        length: 2_540_000,
        name: name.into(),
        number: number.into(),
        name_size: 1_270_000,
        number_size: 1_270_000,
        visible: true,
    }
}

fn field(name: &str, text: &str) -> SchProperty {
    let mut symbol = SymbolDef::default();
    super::whole::add_field(&mut symbol, name).unwrap();
    let mut field = symbol.properties.remove(0);
    field.text.text = text.into();
    field
}

/// Unit A of an op-amp: a triangle and three pins.
fn op_amp() -> SymbolDef {
    let triangle = SchShape {
        kind: ShapeKind::Polygon(vec![vec![Point::mm(-5., -5.), Point::mm(5., 0.), Point::mm(-5., 5.)]]),
        width: 254_000,
        style: LineStyle::Solid,
        fill: SchFill::Background,
        colour: None,
        src: Some(9),
    };
    SymbolDef {
        id: "Mine:OPAMP".into(),
        properties: vec![field("Reference", "U"), field("Value", "OPAMP"), field("Footprint", "")],
        units: vec![UnitDef {
            unit: 1,
            body: 1,
            shapes: vec![triangle],
            texts: vec![],
            pins: vec![
                pin("3", "+", Point::mm(-7.62, 2.54), 0.0),
                pin("2", "-", Point::mm(-7.62, -2.54), 0.0),
                pin("1", "", Point::mm(7.62, 0.), 180.0),
            ],
        }],
        ..SymbolDef::default()
    }
}

fn run(s: &SymbolDef, command: Command) -> Result<Outcome, crate::Error> {
    command.on(s)
}

#[test]
fn a_quarter_turn_turns_pins_and_their_ends_about_a_point() {
    let s = op_amp();
    let done = run(
        &s,
        Command::Rotate {
            items: vec![Item::Pin(0, 2)],
            about: Point::ZERO,
        },
    )
    .unwrap();
    let turned = &done.symbol.units[0].pins[2];
    // Right of the origin goes up, which is less y.
    assert_eq!((turned.at, turned.angle), (Point::mm(0., -7.62), 270.0));
}

#[test]
fn the_mandatory_fields_stay_when_deleted_and_others_go() {
    let mut s = op_amp();
    s.properties.push(field("MPN", "TL072"));
    let items = vec![Item::Field(0), Item::Field(3), Item::Pin(0, 1)];
    let done = run(&s, Command::Delete { items }).unwrap().symbol;
    let names: Vec<&str> = done.properties.iter().map(|p| &*p.name).collect();
    assert_eq!(names, ["Reference", "Value", "Footprint"]);
    assert_eq!(done.units[0].pins.len(), 2);
}

#[test]
fn a_copied_pin_takes_the_next_free_number() {
    let s = op_amp();
    let done = run(
        &s,
        Command::Duplicate {
            items: vec![Item::Pin(0, 0)],
            by: Point::mm(0., 2.54),
        },
    )
    .unwrap();
    assert_eq!(done.selected, [Item::Pin(0, 3)]);
    assert_eq!(&*done.symbol.units[0].pins[3].number, "4");
}

#[test]
fn a_row_of_pins_counts_numbers_and_names_on() {
    let mut s = op_amp();
    s.units[0].pins[0].name = "D0".into();
    let done = run(
        &s,
        Command::PinRow {
            pin: Item::Pin(0, 0),
            count: 4,
            step: Point::mm(0., 2.54),
            numbers: 2,
        },
    )
    .unwrap();
    let pins = &done.symbol.units[0].pins[3..];
    let said: Vec<(&str, &str)> = pins.iter().map(|p| (&*p.number, &*p.name)).collect();
    assert_eq!(said, [("5", "D1"), ("7", "D2"), ("9", "D3")]);
    assert_eq!(pins[2].at, Point::mm(-7.62, 2.54 + 3. * 2.54));
    assert_eq!(done.selected.len(), 4);
    // Counting down below zero, or with no step, is refused.
    let down = Command::PinRow {
        pin: Item::Pin(0, 2),
        count: 3,
        step: Point::mm(0., 2.54),
        numbers: -1,
    };
    assert!(run(&s, down).is_err());
    let still = Command::PinRow {
        pin: Item::Pin(0, 0),
        count: 2,
        step: Point::ZERO,
        numbers: 1,
    };
    assert!(run(&s, still).is_err());
}

#[test]
fn numbers_count_on_keeping_their_width() {
    assert_eq!(counted("A9", 1).as_deref(), Some("A10"));
    assert_eq!(counted("07", 1).as_deref(), Some("08"));
    assert_eq!(counted("10", -3).as_deref(), Some("7"));
    assert_eq!(counted("1", -2), None);
    assert_eq!(counted("GND", 1), None);
}

#[test]
fn a_copied_unit_numbers_its_pins_on_and_is_interchangeable() {
    let s = op_amp();
    assert!(!is_interchangeable(&s));
    let done = run(&s, Command::AddUnit { copy: Some(1) }).unwrap();
    let s = done.symbol;
    assert_eq!((unit_count(&s), done.selected.len()), (2, 3));
    let numbers: Vec<&str> = s.units[1].pins.iter().map(|p| &*p.number).collect();
    assert_eq!(numbers, ["4", "5", "6"]);
    assert!(is_interchangeable(&s));
    let locked = run(&s, Command::Symbol(SymbolSetting::Interchangeable(false)))
        .unwrap()
        .symbol;
    assert!(!is_interchangeable(&locked));
    assert_eq!(&*locked.properties[3].name, LOCKED);
    let free = run(&locked, Command::Symbol(SymbolSetting::Interchangeable(true)))
        .unwrap()
        .symbol;
    assert_eq!(free.properties, s.properties);
    assert_eq!(unit_letters(3), "C");
    assert_eq!(unit_letters(27), "AA");
}

#[test]
fn removing_a_unit_moves_the_later_ones_up() {
    let s = run(&op_amp(), Command::AddUnit { copy: Some(1) }).unwrap().symbol;
    let s = run(&s, Command::AddUnit { copy: None }).unwrap().symbol;
    let s = run(&s, Command::RemoveUnit(2)).unwrap().symbol;
    let units: Vec<u32> = s.units.iter().map(|u| u.unit).collect();
    assert_eq!(units, [1, 2]);
    let one = run(&op_amp(), Command::RemoveUnit(1));
    assert!(one.is_err());
}

#[test]
fn the_alternate_body_style_is_a_copy_and_a_power_symbol_has_none() {
    let s = run(&op_amp(), Command::BodyStyles(true)).unwrap().symbol;
    assert_eq!(s.units.len(), 2);
    assert_eq!((s.units[1].body, s.units[1].shapes[0].src), (2, None));
    assert_eq!(s.units[1].pins, s.units[0].pins);
    let power = run(&s, Command::Symbol(SymbolSetting::Power(true)));
    assert!(power.is_err());
    let s = run(&s, Command::BodyStyles(false)).unwrap().symbol;
    assert_eq!(s.units.len(), 1);
}

#[test]
fn pins_go_to_every_unit_and_back() {
    let s = run(
        &op_amp(),
        Command::Set {
            items: vec![Item::Pin(0, 1), Item::Shape(0, 0)],
            to: Setting::Unit(0),
        },
    )
    .unwrap();
    let shared = &s.symbol.units[1];
    assert_eq!((shared.unit, shared.pins.len(), shared.shapes.len()), (0, 1, 1));
    assert_eq!(s.symbol.units[0].pins.len(), 2);
    let mut selected = s.selected.clone();
    selected.sort();
    assert_eq!(selected, [Item::Pin(1, 0), Item::Shape(1, 0)]);
}

#[test]
fn a_renumbered_pin_takes_its_functions_along() {
    let mut s = op_amp();
    s = run(&s, Command::AddAlternate("3".into())).unwrap().symbol;
    assert_eq!(&*s.functions[0].name, "ALT1");
    let s = run(
        &s,
        Command::Set {
            items: vec![Item::Pin(0, 0)],
            to: Setting::Number("5".into()),
        },
    )
    .unwrap()
    .symbol;
    assert_eq!(&*s.functions[0].pin, "5");
    let two = Command::Set {
        items: vec![Item::Pin(0, 0), Item::Pin(0, 1)],
        to: Setting::Number("9".into()),
    };
    assert!(run(&s, two).is_err());
    let empty = Command::Set {
        items: vec![Item::Pin(0, 0)],
        to: Setting::Number(" ".into()),
    };
    assert!(run(&s, empty).is_err());
}

#[test]
fn functions_keep_names_of_their_own() {
    let s = run(&op_amp(), Command::AddAlternate("1".into())).unwrap().symbol;
    let s = run(&s, Command::AddAlternate("1".into())).unwrap().symbol;
    assert_eq!(&*s.functions[1].name, "ALT2");
    let same = PinFunction {
        name: "ALT1".into(),
        ..s.functions[1].clone()
    };
    assert!(run(&s, Command::SetAlternate(1, same)).is_err());
    let moved = PinFunction {
        pin: "2".into(),
        ..s.functions[1].clone()
    };
    assert!(run(&s, Command::SetAlternate(1, moved)).is_err());
    assert!(run(&op_amp(), Command::AddAlternate("99".into())).is_err());
    let s = run(&s, Command::RemoveAlternate(0)).unwrap().symbol;
    assert_eq!(&*s.functions[0].name, "ALT2");
}

#[test]
fn renaming_takes_the_value_along_and_refuses_what_a_name_cannot_hold() {
    let s = run(&op_amp(), Command::Symbol(SymbolSetting::Name("TL072".into())))
        .unwrap()
        .symbol;
    assert_eq!((&*s.id, &*s.properties[1].text.text), ("Mine:TL072", "TL072"));
    assert!(run(&s, Command::Symbol(SymbolSetting::Name("a:b".into()))).is_err());
    assert!(run(&s, Command::Symbol(SymbolSetting::Name(" ".into()))).is_err());
}

#[test]
fn fields_have_names_of_their_own_and_the_mandatory_ones_keep_theirs() {
    let s = run(&op_amp(), Command::AddField("MPN".into())).unwrap();
    assert_eq!(s.selected, [Item::Field(3)]);
    assert!(run(&s.symbol, Command::AddField("mpn".into())).is_err());
    let rename = |k, name: &str| Command::Set {
        items: vec![Item::Field(k)],
        to: Setting::FieldName(name.into()),
    };
    assert!(run(&s.symbol, rename(0, "Ref")).is_err());
    let renamed = run(&s.symbol, rename(3, "Maker")).unwrap().symbol;
    assert_eq!(&*renamed.properties[3].name, "Maker");
}

#[test]
fn refused_settings_leave_the_symbol_as_it_was() {
    let s = op_amp();
    let set = |to| Command::Set {
        items: vec![Item::Pin(0, 0)],
        to,
    };
    assert!(run(&s, set(Setting::Length(-1))).is_err());
    assert!(run(&s, set(Setting::Orientation(45.0))).is_err());
    let size = Command::Set {
        items: vec![Item::Field(0)],
        to: Setting::TextSize(0),
    };
    assert!(run(&s, size).is_err());
    let gone = Command::Move {
        items: vec![Item::Pin(0, 7)],
        by: Point::ZERO,
    };
    assert!(run(&s, gone).is_err());
}

#[test]
fn a_moved_drawing_starts_where_it_is_put() {
    let s = run(
        &op_amp(),
        Command::Set {
            items: vec![Item::Shape(0, 0)],
            to: Setting::X(0),
        },
    )
    .unwrap()
    .symbol;
    let ShapeKind::Polygon(rings) = &s.units[0].shapes[0].kind else {
        panic!()
    };
    assert_eq!(rings[0], [Point::mm(0., -5.), Point::mm(10., 0.), Point::mm(0., 5.)]);
}

#[test]
fn the_history_undoes_and_redoes_steps() {
    let mut history = History::new(op_amp());
    let by = Point::mm(1.27, 0.);
    history
        .apply(&Command::Move {
            items: vec![Item::Pin(0, 0)],
            by,
        })
        .unwrap();
    assert_eq!((history.version(), history.to_undo()), (1, Some("Move")));
    assert!(history.undo());
    assert_eq!(history.symbol().units[0].pins[0].at, Point::mm(-7.62, 2.54));
    assert!(history.redo());
    assert_eq!(history.symbol().units[0].pins[0].at, Point::mm(-6.35, 2.54));
    let unchanged: Arc<str> = history.symbol().id.clone();
    assert_eq!(&*unchanged, "Mine:OPAMP");
}

/// A new symbol has KiCad's five fields, the reference shown above the origin and the value below, and one unit.
#[test]
fn a_new_symbol_is_as_kicad_makes_one() {
    let s = super::new_symbol("Mine:Amp");
    let names: Vec<_> = s.properties.iter().map(|p| &*p.name).collect();
    assert_eq!(names, super::MANDATORY);
    let (reference, value) = (&s.properties[0].text, &s.properties[1].text);
    assert_eq!(
        (&*reference.text, reference.at.y < 0, reference.visible),
        ("U", true, true)
    );
    assert_eq!(
        (&*value.text, value.at.y > 0, s.properties[2].text.visible),
        ("Amp", true, false)
    );
    assert_eq!((s.units.len(), s.units[0].unit, s.units[0].body), (1, 1, 1));
}

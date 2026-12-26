//! Symbols in the European and the American style on a sheet: drawn, turned, clicked and lit.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Nets};
use ecad_render::{
    SymbolStyle::{self, *},
    *,
};

#[path = "support/sheets.rs"]
mod sheets;

/// A small resistor under a name of the project's own. Its box is narrower than a zigzag, and its pins are longer then.
const RESISTOR: &str = r#"(symbol "own:Rs" (property "Reference" "R" (at 0 0 0))
    (symbol "Rs_0_1" (rectangle (start -0.762 1.778) (end 0.762 -1.778) (stroke (width 0.2) (type default))
        (fill (type none))))
    (symbol "Rs_1_1" (pin passive line (at 0 2.54 270) (length 0.762) (name "~") (number "1"))
        (pin passive line (at 0 -2.54 90) (length 0.762) (name "~") (number "2"))))"#;

/// One in each of the eight ways it can lie, with a wire that leads off its first pin.
fn turned(more: &str) -> Schematic {
    let mut body = String::new();
    for i in 0..8 {
        let (x, y) = (20.0 + 20.0 * f64::from(i), 30.0);
        let mirror = if i < 4 { "" } else { "(mirror x)" };
        body += &sheets::symbol("Rs", &format!("R{i}"), (x, y), i % 4 * 90, &format!("{mirror} {more}"));
    }
    body += &sheets::wire("wire", (20.0, 20.0), (20.0, 27.46));
    let text = sheets::file("top", &body).replace("t:Rs", "own:Rs");
    sheets::load(&text.replace("(lib_symbols ", &format!("(lib_symbols {RESISTOR} ")))
}

fn scene(schematic: &Schematic, symbols: SymbolStyle) -> SheetScene {
    lettered(schematic, symbols, Lettering::default())
}

fn lettered(schematic: &Schematic, symbols: SymbolStyle, lettering: Lettering) -> SheetScene {
    let nets = Arc::new(Nets::build(schematic));
    let style = SheetStyle {
        lettering,
        symbols,
        variant: None,
        net_colours: None,
    };
    SheetScene::styled(schematic, 0, &nets, style).unwrap()
}

#[test]
fn clicks_and_outlines_follow_what_is_drawn_whichever_way_it_lies() {
    let schematic = turned("");
    let (own, european, american) = (
        scene(&schematic, AsDrawn),
        scene(&schematic, European),
        scene(&schematic, American),
    );
    assert_eq!(own.counts(), european.counts());
    let view = SheetView::new(Camera::fit(own.page, [6400, 5120], 0.0, false));
    for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
        // Beside the box, but between the corners of a zigzag.
        let beside = symbol.apply(Point::mm(0.98, 0.0));
        let hit = |scene: &SheetScene| scene.pick(&view, beside, 0.0).contains(&Item::Symbol(i as u32));
        assert_eq!([&own, &european, &american].map(hit), [false, false, true], "R{i}");
        for pin in 0..2 {
            let item = Item::Pin(i as u32, pin);
            let end = symbol.apply(Point::mm(0.0, if pin == 0 { -2.54 } else { 2.54 }));
            assert_eq!(american.pick(&view, end, 0.0).first(), Some(&item), "R{i}");
            assert_eq!(american.net(item), own.net(item));
            let length = |scene: &SheetScene| {
                let area = scene.item_bounds(item);
                (area.max.x - area.min.x).max(area.max.y - area.min.y)
            };
            assert_eq!((length(&own), length(&american)), (mm(0.762), mm(1.016)));
        }
    }
}

#[test]
fn light_reaches_the_end_of_the_longer_pin() {
    let schematic = turned("");
    let reach = |style| {
        let scene = scene(&schematic, style);
        let net = scene.net(Item::Wire(0)).unwrap();
        scene.light(&[net], Some(Point::mm(20.0, 20.0))).reach
    };
    assert!((reach(AsDrawn) - 8.222e6).abs() < 2.0, "{}", reach(AsDrawn));
    assert!((reach(American) - 8.476e6).abs() < 2.0, "{}", reach(American));
}

#[test]
fn a_part_that_is_not_fitted_keeps_its_cross() {
    let (fitted, not) = (turned(""), turned("(dnp yes)"));
    for style in [AsDrawn, European, American] {
        let more = scene(&not, style).counts().0 - scene(&fitted, style).counts().0;
        assert_eq!(more, 16, "two lines for each of the eight");
    }
}

#[test]
fn the_schematic_itself_stays_as_it_was_read() {
    let schematic = turned("");
    let american = scene(&schematic, American);
    assert!(Arc::ptr_eq(&american.schematic.sheets, &schematic.sheets));
    assert!(!Arc::ptr_eq(&american.sheet().library, &schematic.sheets[0].library));
    // Nothing is copied when there is nothing to change.
    let european = scene(&schematic, European);
    assert!(std::ptr::eq(european.sheet(), &*schematic.sheets[0]));
}

/// Its value stands in the box, and its reference on the right or, if `below`, at the end of the lower pin.
fn with_value(below: bool) -> Schematic {
    let place = if below { (0.0, 4.0) } else { (3.0, 0.0) };
    let mut schematic = turned("");
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    for symbol in Arc::make_mut(&mut sheet.symbols) {
        let turned = (symbol.apply(Point::mm(1.0, 0.0)) - symbol.place.at).x == 0;
        let texts = [place, (0.0, 0.0)].map(|(x, y)| symbol.apply(Point::mm(x, y)));
        for (name, at) in ["Reference", "Value"].into_iter().zip(texts) {
            let field = symbol.properties.iter_mut().find(|p| &*p.name == name).unwrap();
            field.text.visible = true;
            field.text.at = at;
            field.text.angle = if turned { 0.0 } else { 90.0 };
            field.text.style.size = (mm(1.0), mm(1.0));
            (field.text.style.h, field.text.style.v) = (HAlign::Centre, VAlign::Middle);
        }
    }
    schematic
}

#[test]
fn a_value_in_the_box_makes_room_for_a_zigzag_whichever_way_it_lies() {
    for below in [false, true] {
        let schematic = with_value(below);
        let (own, american) = (scene(&schematic, AsDrawn), scene(&schematic, American));
        for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
            let field = |name: &str| {
                let k = symbol.properties.iter().position(|p| &*p.name == name).unwrap();
                Item::Field(i as u32, k as u32)
            };
            let (reference, value) = (field("Reference"), field("Value"));
            assert_eq!(american.text_shift(reference), Point::ZERO);
            assert_eq!(american.item_bounds(reference), own.item_bounds(reference));
            let by = american.text_shift(value);
            let (was, is) = (own.item_bounds(value), american.item_bounds(value));
            assert_eq!((was.min + by, was.max + by), (is.min, is.max), "R{i}");
            // Off the body, across the way its pins lead, and away from the reference if that is on one side.
            let side = symbol.apply(Point::mm(1.0, 0.0)) - symbol.place.at;
            let along = (by.x * side.x + by.y * side.y) as f64 / 1e12;
            assert_eq!(by.x * side.y - by.y * side.x, 0, "R{i}");
            assert!(along.abs() > 1.016 && (below || along < 0.0), "R{i}: {along} mm");
            // It is clicked where it is seen.
            let view = SheetView::new(Camera::fit(own.page, [6400, 5120], 0.0, false));
            let middle = symbol.apply(Point::ZERO) + by;
            assert!(american.pick(&view, middle, 0.0).contains(&value), "R{i}");
            assert_eq!(own.text_shift(value), Point::ZERO);
        }
        assert!(Arc::ptr_eq(&schematic.sheets, &american.schematic.sheets));
    }
}

#[test]
fn a_value_keeps_off_the_other_texts_of_its_symbol() {
    let mut schematic = with_value(false);
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    let symbols = Arc::make_mut(&mut sheet.symbols);
    for symbol in symbols.iter_mut() {
        let mut taken = symbol.properties[0].clone();
        taken.name = "Rating".into();
        taken.text.text = "1W".into();
        taken.text.at = symbol.apply(Point::mm(-2.0, 0.0));
        symbol.properties.push(taken);
    }
    let american = scene(&schematic, American);
    for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
        let value = value_of(symbol, i);
        assert_eq!(under(&american, value), [], "R{i}");
        let by = american.text_shift(value).distance(Point::ZERO);
        assert!(by > 1.0e6 && by < 5.0e6, "R{i} stays near its symbol: {by}");
    }
}

#[test]
fn a_value_beside_the_symbol_only_steps_back() {
    let mut schematic = with_value(false);
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    // Its middle is outside a zigzag, but it reaches over one.
    for symbol in Arc::make_mut(&mut sheet.symbols) {
        for (name, x) in [("Reference", 5.0), ("Value", 1.2)] {
            let place = symbol.apply(Point::mm(x, 0.0));
            let field = symbol.properties.iter_mut().find(|p| &*p.name == name).unwrap();
            field.text.at = place;
        }
    }
    let american = scene(&schematic, American);
    for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
        let k = symbol.properties.iter().position(|p| &*p.name == "Value").unwrap();
        let by = american.text_shift(Item::Field(i as u32, k as u32));
        let side = symbol.apply(Point::mm(1.0, 0.0)) - symbol.place.at;
        let along = (by.x * side.x + by.y * side.y) as f64 / 1e12;
        assert!(along > 0.0 && along < 1.5, "R{i}: {along} mm");
    }
}

#[test]
fn a_value_goes_as_far_as_its_letters_are_wide() {
    let mut schematic = with_value(false);
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    for symbol in Arc::make_mut(&mut sheet.symbols) {
        let value = symbol.properties.iter_mut().find(|p| &*p.name == "Value").unwrap();
        value.text.text = "mmmmmmmmmm".into();
        // Along the symbol, so that its width is what it has to clear.
        value.text.angle = 90.0 - value.text.angle;
    }
    for lettering in [Lettering::Plex, Lettering::KiCad] {
        let american = lettered(&schematic, American, lettering);
        for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
            let (text, body) = (
                american.item_bounds(value_of(symbol, i)),
                american.item_bounds(Item::Symbol(i as u32)),
            );
            let gap = [
                body.min.x - text.max.x,
                text.min.x - body.max.x,
                body.min.y - text.max.y,
                text.min.y - body.max.y,
            ];
            // 10 mil and one step of 25, whatever the letters.
            assert_eq!(gap.into_iter().max(), Some(mm(0.889)), "R{i}, {lettering:?}");
        }
    }
}

fn value_of(symbol: &Symbol, i: usize) -> Item {
    let k = symbol.properties.iter().position(|p| &*p.name == "Value").unwrap();
    Item::Field(i as u32, k as u32)
}

/// Wires along a symbol, so far to its side.
fn wires_beside(symbol: &Symbol, far: impl Iterator<Item = f64>) -> impl Iterator<Item = Wire> {
    far.map(|x| {
        let [start, end] = [-9.0, 9.0].map(|y| symbol.apply(Point::mm(x, y)));
        Wire {
            kind: WireKind::Wire,
            start,
            end,
            width: 0,
            style: LineStyle::Solid,
            colour: None,
            src: None,
        }
    })
}

/// What is drawn where a text is, but for itself.
fn under(scene: &SheetScene, text: Item) -> Vec<Item> {
    let mut there = scene.pick_box(scene.item_bounds(text), true);
    there.retain(|item| *item != text);
    there
}

#[test]
fn a_moved_text_keeps_off_everything_else_on_the_sheet() {
    let mut schematic = with_value(false);
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    let clear = scene(&with_value(false), American);
    for (i, symbol) in sheet.symbols.iter().enumerate() {
        assert!(clear.text_shift(value_of(symbol, i)) != Point::ZERO);
        Arc::make_mut(&mut sheet.wires).extend(wires_beside(symbol, [-1.8].into_iter()));
    }
    // A frame round everything is not in the way.
    Arc::make_mut(&mut sheet.shapes).push(SchShape {
        kind: ShapeKind::Rect {
            a: Point::mm(1.0, 1.0),
            b: Point::mm(200.0, 100.0),
            radius: 0,
        },
        width: 0,
        style: LineStyle::Solid,
        colour: None,
        fill: SchFill::Background,
        src: None,
    });
    let american = scene(&schematic, American);
    for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
        let value = value_of(symbol, i);
        assert_eq!(under(&american, value), [Item::Shape(0)], "R{i}");
        let by = american.text_shift(value).distance(Point::ZERO);
        assert!(by < 7.0e6, "R{i} stays near its symbol: {by}");
    }
}

#[test]
fn a_moved_text_without_a_free_place_lies_on_lines_but_never_on_a_text() {
    let mut schematic = with_value(false);
    let first = scene(&schematic, American);
    let sheet = Arc::make_mut(&mut Arc::make_mut(&mut schematic.sheets)[0]);
    for (i, symbol) in sheet.symbols.iter().enumerate() {
        let far = (3..30).flat_map(|n| [f64::from(n) * 0.5, f64::from(n) * -0.5]);
        Arc::make_mut(&mut sheet.wires).extend(wires_beside(symbol, far));
        // Where it would go otherwise there is a note.
        let mut note = symbol
            .properties
            .iter()
            .find(|p| &*p.name == "Value")
            .unwrap()
            .text
            .clone();
        note.at = note.at + first.text_shift(value_of(symbol, i));
        Arc::make_mut(&mut sheet.texts).push(note);
    }
    let american = scene(&schematic, American);
    for (i, symbol) in schematic.sheets[0].symbols.iter().enumerate() {
        let there = under(&american, value_of(symbol, i));
        assert!(!there.is_empty(), "R{i}");
        assert!(
            there.iter().all(|item| matches!(item, Item::Wire(_))),
            "R{i}: {there:?}"
        );
    }
}

use ecad_model::*;

use super::{
    SymbolStyle::{self, *},
    kinds::KINDS,
    matching::find,
    strokes::Stroke,
};

/// A symbol with nothing but these shapes, and a pin at each place.
fn symbol(reference: &str, shapes: Vec<SchShape>, pins: &[(Point, f64)]) -> SymbolDef {
    let text = |text: &str| SchText {
        text: text.into(),
        at: Point::ZERO,
        angle: 0.0,
        style: TextStyle {
            size: (mm(1.27), mm(1.27)),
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
    };
    let pin = |(i, &(at, angle)): (usize, &(Point, f64))| PinDef {
        kind: PinKind::Passive,
        shape: PinShape::Line,
        at,
        angle,
        length: mm(1.27),
        name: "~".into(),
        number: (i + 1).to_string().into(),
        name_size: 0,
        number_size: 0,
        visible: true,
    };
    SymbolDef {
        id: "own:thing".into(),
        properties: vec![SchProperty {
            name: "Reference".into(),
            text: text(reference),
        }],
        units: vec![UnitDef {
            unit: 1,
            body: 1,
            shapes,
            pins: pins.iter().enumerate().map(pin).collect(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

const ENDS: [(Point, f64); 2] = [(Point::new(0, -3_810_000), 270.0), (Point::new(0, 3_810_000), 90.0)];

fn line(points: &[(f64, f64)]) -> SchShape {
    super::strokes::path(points).shape()
}

fn shapes(body: &[Stroke]) -> Vec<SchShape> {
    body.iter().map(Stroke::shape).collect()
}

fn resistor() -> SymbolDef {
    symbol("R", shapes(&KINDS[0].bodies[0]), &ENDS)
}

impl SymbolStyle {
    /// The symbol in this style, or `None` when it stays as it is.
    pub(super) fn redraw(self, def: &SymbolDef) -> Option<SymbolDef> {
        self.other(def).map(|found| self.swapped(def, &found))
    }
}

pub(super) fn style(def: &SymbolDef) -> Option<SymbolStyle> {
    find(def).map(|found| found.style)
}

pub(super) fn pin_ends(def: &SymbolDef) -> Vec<Point> {
    def.units.iter().flat_map(|unit| &unit.pins).map(|pin| pin.at).collect()
}

#[test]
fn a_resistor_goes_over_to_a_zigzag_and_back() {
    let own = resistor();
    assert_eq!(style(&own), Some(European));
    assert_eq!((AsDrawn.redraw(&own), European.redraw(&own)), (None, None));
    let there = American.redraw(&own).unwrap();
    assert_eq!(style(&there), Some(American));
    assert_eq!(pin_ends(&there), pin_ends(&own));
    assert_eq!(European.redraw(&there), Some(own));
}

#[test]
fn lines_may_be_cut_up_turned_round_and_a_little_off() {
    let mut own = resistor();
    let old = 1.0151;
    own.units[0].shapes = vec![
        SchShape {
            width: mm(0.4),
            ..line(&[(old, 2.54), (-old, 2.54), (-old, 0.0)])
        },
        line(&[(-old, 0.5), (-old, -2.54), (0.3, -2.54)]),
        line(&[(old, 2.54), (old, -2.54), (0.3, -2.54), (0.3, -2.54)]),
    ];
    assert_eq!(style(&own), Some(European));
    // The last side of the box is missing.
    own.units[0].shapes.pop();
    assert_eq!(style(&own), None);
}

#[test]
fn a_plain_one_of_any_size_goes_over_lying_down_as_well() {
    let ends = |[from, to]: [f64; 2]| [(Point::mm(from, 0.0), 0.0), (Point::mm(to, 0.0), 180.0)];
    // A box beside its first pin, and plates with lines that lead to them.
    let mut wide = symbol(
        "R1",
        vec![line(&[
            (1.27, 1.0),
            (6.35, 1.0),
            (6.35, -1.0),
            (1.27, -1.0),
            (1.27, 1.0),
        ])],
        &ends([0.0, 7.62]),
    );
    let plates = [
        line(&[(-1.27, 0.0), (-0.51, 0.0)]),
        line(&[(-0.51, 2.03), (-0.51, -2.03)]),
        line(&[(0.51, 2.03), (0.51, -2.03)]),
        line(&[(0.51, 0.0), (1.27, 0.0)]),
    ];
    let mut flat = symbol("C?", plates.to_vec(), &ends([-2.54, 2.54]));
    for own in [&wide, &flat] {
        let there = American.redraw(own).expect("it is plain");
        assert_eq!(pin_ends(&there), pin_ends(own));
        assert_eq!((style(own), European.redraw(own)), (Some(European), None));
        let area = |def: &SymbolDef| Rect::around(dots(def));
        assert_eq!(area(&there), area(own));
    }
    // With the first pin on the right the bent plate is on the left.
    let bend = |def: &SymbolDef| {
        let shapes = American.redraw(def).unwrap().units[0].shapes.clone();
        shapes.iter().find_map(|shape| match shape.kind {
            ShapeKind::Arc(arc) => Some(arc.mid.x),
            _ => None,
        })
    };
    assert_eq!(bend(&flat), Some(382_500));
    flat.units[0]
        .pins
        .iter_mut()
        .zip(["2", "1"])
        .for_each(|(pin, number)| pin.number = number.into());
    assert_eq!(bend(&flat), Some(-382_500));
    // Not at its pins, not even, and too thick to be a resistor.
    wide.units[0].pins[0].length = mm(1.0);
    assert_eq!(style(&wide), None);
    flat.units[0].shapes[1] = line(&[(-0.51, 2.03), (-0.51, -1.5)]);
    assert_eq!(style(&flat), None);
    let square = line(&[(1.27, 2.54), (6.35, 2.54), (6.35, -2.54), (1.27, -2.54), (1.27, 2.54)]);
    assert_eq!(style(&symbol("R", vec![square], &ends([0.0, 7.62]))), None);
}

#[test]
fn thick_plates_and_the_arrows_of_others_are_measured_as_well() {
    let filled = |half: f64, from: f64, to: f64| SchShape {
        fill: SchFill::Outline,
        ..line(&[(-half, from), (half, from), (half, to), (-half, to), (-half, from)])
    };
    // Each pin ends at the near side of its plate.
    let mut thick = symbol("C1", vec![filled(1.4, 0.25, 0.51), filled(1.4, -0.51, -0.25)], &ENDS);
    thick.units[0].pins.iter_mut().for_each(|pin| pin.length = mm(3.56));
    let there = American.redraw(&thick).expect("they are plates");
    assert_eq!((style(&thick), there.units[0].shapes.len()), (Some(European), 2));
    assert_eq!(pin_ends(&there), pin_ends(&thick));
    thick.units[0].pins[1].length = mm(3.0);
    assert_eq!(style(&thick), None);

    // The wiper comes in from above, or as here from below.
    let pins = [
        (Point::mm(-6.35, 0.0), 0.0),
        (Point::mm(0.0, 3.81), 90.0),
        (Point::mm(6.35, 0.0), 180.0),
    ];
    let bar = line(&[
        (-3.81, -1.27),
        (3.81, -1.27),
        (3.81, 1.27),
        (-3.81, 1.27),
        (-3.81, -1.27),
    ]);
    let arrow = line(&[(0.0, 1.27), (-0.5, 1.78), (0.5, 1.78)]);
    let mut own = symbol("RV1", vec![bar, arrow.clone()], &pins);
    own.units[0]
        .pins
        .iter_mut()
        .zip([2.54, 2.032, 2.54])
        .for_each(|(pin, length)| pin.length = mm(length));
    let there = American.redraw(&own).expect("it is a potentiometer");
    assert_eq!((pin_ends(&there), &there.units[0].shapes[0]), (pin_ends(&own), &arrow));
    for other in [
        // On the far side, through the box, and none at all.
        Some(line(&[(0.0, -1.27), (-0.5, -1.78), (0.5, -1.78)])),
        Some(line(&[(-2.0, 1.27), (2.0, -1.27)])),
        None,
    ] {
        own.units[0].shapes.truncate(1);
        own.units[0].shapes.extend(other);
        assert_eq!(style(&own), None);
    }
}

type Change = fn(&mut SymbolDef);

#[test]
fn whatever_is_not_just_a_resistor_stays_as_drawn() {
    let change = |how: Change| {
        let mut own = resistor();
        how(&mut own);
        (American.redraw(&own), style(&own))
    };
    let changes: [(&str, Change); 12] = [
        ("a fuse", |s| s.units[0].shapes.push(line(&[(0.0, -2.54), (0.0, 2.54)]))),
        ("a coil", |s| s.properties[0].text.text = "L".into()),
        ("a filled box", |s| s.units[0].shapes[0].fill = SchFill::Outline),
        ("a dashed box", |s| s.units[0].shapes[0].style = LineStyle::Dash),
        ("a red box", |s| s.units[0].shapes[0].colour = Some([255, 0, 0, 255])),
        ("a wider box", |s| {
            s.units[0].shapes[0] = line(&[(-1.2, -2.54), (1.2, 2.54)])
        }),
        ("a pin moved", |s| s.units[0].pins[0].at.y -= mm(1.27)),
        ("a third pin", |s| {
            let mut pin = s.units[0].pins[0].clone();
            pin.at.x = mm(2.54);
            s.units[0].pins.push(pin);
        }),
        ("a text", |s| {
            let text = s.properties[0].text.clone();
            s.units[0].texts.push(text);
        }),
        ("a second unit", |s| {
            let unit = UnitDef {
                unit: 2,
                ..s.units[0].clone()
            };
            s.units.push(unit);
        }),
        ("another body", |s| {
            let unit = UnitDef {
                body: 2,
                ..s.units[0].clone()
            };
            s.units.push(unit);
        }),
        ("a power symbol", |s| s.power = true),
    ];
    for (what, how) in changes {
        assert_eq!(change(how), (None, None), "{what}");
    }
}

/// Points along everything a symbol shows, its pins as well.
pub(super) fn dots(def: &SymbolDef) -> Vec<Point> {
    let mut out = vec![];
    let mut add = |a: Point, b: Point| {
        let steps = (a.distance(b) / 50_000.0).ceil().max(1.0);
        let at = |i: f64| {
            Point::new(
                a.x + ((b.x - a.x) as f64 * i / steps) as Nm,
                a.y + ((b.y - a.y) as f64 * i / steps) as Nm,
            )
        };
        out.extend((0..=steps as u32).map(|i| at(f64::from(i))));
    };
    for unit in &def.units {
        for pin in &unit.pins {
            add(pin.at, pin.at + Point::new(pin.length, 0).rotated(pin.angle));
        }
        for shape in &unit.shapes {
            let points = match &shape.kind {
                ShapeKind::Line { start, end } => vec![*start, *end],
                ShapeKind::Arc(arc) => arc.flatten(1000),
                &ShapeKind::Circle { centre, radius } => {
                    let (start, mid) = (centre + Point::new(radius, 0), centre - Point::new(radius, 0));
                    Arc3 { start, mid, end: start }.flatten(1000)
                }
                &ShapeKind::Rect { a, b, .. } => vec![a, Point::new(b.x, a.y), b, Point::new(a.x, b.y), a],
                ShapeKind::Polygon(rings) => rings.concat(),
                ShapeKind::Bezier(points) => points.to_vec(),
            };
            points.windows(2).for_each(|pair| add(pair[0], pair[1]));
        }
    }
    out
}

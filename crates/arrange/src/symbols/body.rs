//! The drawing of a symbol as it stands on the sheet.

use std::collections::BTreeSet;

use ecad_model::*;

use crate::squares::Way;

/// The room between a pin and its number, and the height of the number.
const NUMBER: Nm = 1_700_000;
/// Half the room that a pin without a number takes.
const PIN: Nm = 300_000;

/// The body of a symbol and its pins, on the sheet.
#[derive(Clone, Debug)]
pub(crate) struct Body {
    /// Around its shapes alone.
    pub shapes: Rect,
    /// In the order of [`ecad_nets::pins`].
    pub pins: Vec<BodyPin>,
}

#[derive(Clone, Debug)]
pub(crate) struct BodyPin {
    /// Where a wire joins it.
    pub at: Point,
    /// Where a wire leads away.
    pub way: Way,
    /// The room its line and its number take.
    pub room: Rect,
}

impl Body {
    /// Measures a symbol with one of its units.
    pub fn of(symbol: &Symbol, def: &SymbolDef, unit: u32) -> Self {
        let here = def
            .units
            .iter()
            .filter(|u| [0, unit].contains(&u.unit) && [0, symbol.body].contains(&u.body));
        let shapes = here.clone().flat_map(|u| &u.shapes);
        let shapes = shapes.fold(Rect::EMPTY, |r, s| r.union(around(&s.kind, symbol)));
        let pins = here.flat_map(|u| &u.pins).map(|pin| measure(symbol, def, pin));
        Self {
            shapes,
            pins: pins.collect(),
        }
    }

    /// Everything that is drawn, without the fields.
    pub fn whole(&self) -> Rect {
        self.pins.iter().fold(self.shapes, |r, pin| r.union(pin.room))
    }

    /// The ways that pins lead out.
    pub fn ways(&self) -> BTreeSet<Way> {
        self.pins.iter().map(|pin| pin.way).collect()
    }
}

/// A symbol that is nowhere, to ask how its drawing would lie.
pub(crate) fn stand_in(at: Point, angle: f64, mirror: Mirror, body: u32) -> Symbol {
    Symbol {
        uuid: "".into(),
        def: None,
        id: "".into(),
        place: Placement { at, angle },
        mirror,
        unit: 1,
        body,
        in_bom: true,
        on_board: true,
        in_positions: true,
        in_simulation: true,
        do_not_fit: false,
        properties: Vec::new(),
        instances: Vec::new(),
        src: None,
    }
}

fn around(shape: &ShapeKind, symbol: &Symbol) -> Rect {
    if let ShapeKind::Circle { centre, radius } = shape {
        return Rect::around([symbol.apply(*centre)]).grown(*radius);
    }
    if let ShapeKind::Arc(arc) = shape {
        return Rect::around(arc.flatten(MM / 10).into_iter().map(|p| symbol.apply(p)));
    }
    let mut r = Rect::EMPTY;
    shape.clone().each_point(|p| r.add(symbol.apply(*p)));
    r
}

fn measure(symbol: &Symbol, def: &SymbolDef, pin: &PinDef) -> BodyPin {
    let (at, inner) = (pin.at, pin.at + Point::new(pin.length, 0).rotated(pin.angle));
    let out = symbol.turn(Point::new(-MM, 0).rotated(pin.angle));
    let (at, inner, way) = (symbol.apply(at), symbol.apply(inner), Way::towards(out));
    if !pin.visible || pin.length == 0 {
        return BodyPin {
            at,
            way,
            room: Rect::EMPTY,
        };
    }
    let line = Rect::around([at, inner]);
    let above = if def.show_pin_numbers && pin.length > 0 {
        NUMBER
    } else {
        PIN
    };
    // Above a level pin is to the left of one that stands.
    let room = if way.is_level() {
        [line.min - Point::new(0, above), line.max + Point::new(0, PIN)]
    } else {
        [line.min - Point::new(above, 0), line.max + Point::new(PIN, 0)]
    };
    BodyPin {
        at,
        way,
        room: Rect::around(room),
    }
}

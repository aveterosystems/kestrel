//! How a symbol and its fields lie on the sheet.
//!
//! How fields turn with their symbol is ported from KiCad's `eeschema/sch_field.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use crate::{HAlign, Mirror, Nm, Point, Symbol, VAlign};

/// How a field lies: its angle, and which side of its place it is on.
pub type FieldLook = (f64, HAlign, VAlign);

impl Symbol {
    /// From the symbol's own coordinates to the sheet: turned first, then mirrored, then moved.
    pub fn apply(&self, p: Point) -> Point {
        self.turn(p) + self.place.at
    }

    /// The part of [`Self::apply`] that leaves the symbol where it is.
    pub fn turn(&self, p: Point) -> Point {
        let p = p.rotated(self.place.angle);
        match self.mirror {
            Mirror::None => p,
            Mirror::X => Point::new(p.x, -p.y),
            Mirror::Y => Point::new(-p.x, p.y),
        }
    }

    /// From a place on the sheet to the symbol's own coordinates.
    pub fn unapply(&self, p: Point) -> Point {
        let p = p - self.place.at;
        let p = match self.mirror {
            Mirror::None => p,
            Mirror::X => Point::new(p.x, -p.y),
            Mirror::Y => Point::new(-p.x, p.y),
        };
        p.rotated(-self.place.angle)
    }

    /// How a field is drawn on the sheet, from how it lies in the symbol's own coordinates. It turns with the
    /// symbol, but KiCad keeps it readable.
    pub fn field_on_sheet(&self, (angle, h, v): FieldLook) -> FieldLook {
        const FAR: Nm = 1_000_000;
        let steps = (angle / 90.0).round() * 90.0;
        let along = self.turn(Point::new(FAR, 0).rotated(steps));
        let down = self.turn(Point::new(0, FAR).rotated(steps));
        let upward = along.x == 0;
        let backwards = if upward { along.y > 0 } else { along.x < 0 };
        let over = if upward { down.x < 0 } else { down.y < 0 };
        let h = match h {
            HAlign::Left if backwards => HAlign::Right,
            HAlign::Right if backwards => HAlign::Left,
            h => h,
        };
        let v = match v {
            VAlign::Top if over => VAlign::Bottom,
            VAlign::Bottom if over => VAlign::Top,
            v => v,
        };
        (if upward { 90.0 } else { 0.0 }, h, v)
    }

    /// How a field lies in the symbol's own coordinates, which is how files have it, from how it is drawn.
    pub fn field_in_symbol(&self, (angle, h, v): FieldLook) -> FieldLook {
        let turned = self.turn(Point::new(1, 0)).x == 0;
        let angle = if turned == (angle == 0.0) { 90.0 } else { 0.0 };
        // Drawing it turns it over in the same directions again, so doing it twice gives it back.
        let (_, h, v) = self.field_on_sheet((angle, h, v));
        (angle, h, v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Placement;

    fn symbol(place: Placement, mirror: Mirror) -> Symbol {
        Symbol {
            uuid: "".into(),
            def: None,
            id: "".into(),
            place,
            mirror,
            unit: 1,
            body: 1,
            in_bom: true,
            on_board: true,
            in_positions: true,
            in_simulation: true,
            do_not_fit: false,
            properties: vec![],
            instances: vec![],
            src: None,
        }
    }

    #[test]
    fn fields_go_from_the_symbol_to_the_sheet_and_back() {
        for angle in [0.0, 90.0, 180.0, 270.0] {
            for mirror in [Mirror::None, Mirror::X, Mirror::Y] {
                let at = Point::new(3, 5);
                let symbol = symbol(Placement { at, angle }, mirror);
                let place = Point::new(7, -2);
                assert_eq!(symbol.unapply(symbol.apply(place)), place);
                for own in [0.0, 90.0] {
                    for h in [HAlign::Left, HAlign::Centre, HAlign::Right] {
                        for v in [VAlign::Top, VAlign::Middle, VAlign::Bottom] {
                            let drawn = symbol.field_on_sheet((own, h, v));
                            assert_eq!(symbol.field_in_symbol(drawn), (own, h, v), "{angle} {mirror:?} {own}");
                        }
                    }
                }
            }
        }
    }
}

//! Which pin of a diode is its cathode. Most symbols name their pins for it. KiCad's TVS diodes call them A1 and A2 also
//! where only one way round is right, and then the drawing says it.

use ecad_model::{PinDef, PinKind, Point, SchShape, ShapeKind, SymbolDef};

use crate::property;

/// The anode and the cathode of a part that is one diode. `None` for other parts, and for diodes that work either way
/// round.
pub fn diode_ends(symbol: &SymbolDef) -> Option<(&PinDef, &PinDef)> {
    let units = || symbol.units.iter().filter(|unit| unit.body < 2);
    let mut pins = units()
        .flat_map(|unit| &unit.pins)
        .filter(|pin| pin.kind != PinKind::NoConnect);
    let (Some(one), Some(other), None) = (pins.next(), pins.next(), pins.next()) else {
        return None;
    };
    let is_named = |pin: &PinDef, names: [&str; 2]| names.iter().any(|name| pin.name.eq_ignore_ascii_case(name));
    for (anode, cathode) in [(one, other), (other, one)] {
        if is_named(anode, ["A", "ANODE"]) && is_named(cathode, ["K", "CATHODE"]) {
            return Some((anode, cathode));
        }
    }
    let reference = property(&symbol.properties, "Reference")?;
    let mut triangles = units().flat_map(|unit| &unit.shapes).filter_map(triangle);
    let (true, Some(triangle), None) = (reference.starts_with('D'), triangles.next(), triangles.next()) else {
        return None;
    };
    match points_to(triangle, one.at, other.at)? {
        true => Some((one, other)),
        false => Some((other, one)),
    }
}

fn triangle(shape: &SchShape) -> Option<[Point; 3]> {
    let ShapeKind::Polygon(rings) = &shape.kind else {
        return None;
    };
    let [corners] = &rings[..] else { return None };
    match corners[..] {
        [a, b, c] => Some([a, b, c]),
        [a, b, c, end] if a == end => Some([a, b, c]),
        _ => None,
    }
}

/// Whether the tip of a triangle is on the side of `to` rather than of `from`.
fn points_to(triangle: [Point; 3], from: Point, to: Point) -> Option<bool> {
    let along = |p: Point| {
        i128::from(p.x - from.x) * i128::from(to.x - from.x) + i128::from(p.y - from.y) * i128::from(to.y - from.y)
    };
    let mut places = triangle.map(along);
    places.sort_unstable();
    let [first, middle, last] = places;
    match (middle - first).cmp(&(last - middle)) {
        std::cmp::Ordering::Less => Some(true),
        std::cmp::Ordering::Equal => None,
        std::cmp::Ordering::Greater => Some(false),
    }
}

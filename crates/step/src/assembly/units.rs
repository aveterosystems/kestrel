//! What the numbers in a file count in.

use crate::file::{File, Value};

/// Millimetres in one unit of length, from a representation's context.
pub(super) fn unit(file: &File, context: Option<u32>) -> f64 {
    let find = || {
        let units = file.get(context?, "GLOBAL_UNIT_ASSIGNED_CONTEXT")?;
        units
            .first()?
            .ids()
            .find(|&u| file.is(u, "LENGTH_UNIT"))
            .and_then(|u| length(file, u, 0))
    };
    find().filter(|u| *u > 0.0).unwrap_or(1.0)
}

/// Radians in one unit of an angle. Some programs count in degrees.
pub fn angle(file: &File) -> f64 {
    let context = file.all(|n| n == "GLOBAL_UNIT_ASSIGNED_CONTEXT");
    let units = context
        .iter()
        .filter_map(|&c| file.get(c, "GLOBAL_UNIT_ASSIGNED_CONTEXT")?.first().cloned());
    let one = |u: u32| {
        let factor = file.get(u, "CONVERSION_BASED_UNIT")?.get(1)?.id()?;
        file.any(factor).first()?.number()
    };
    let units: Vec<u32> = units.flat_map(|v| v.ids().collect::<Vec<_>>()).collect();
    let found = units
        .into_iter()
        .find(|&u| file.is(u, "PLANE_ANGLE_UNIT"))
        .and_then(one);
    found.filter(|a| *a > 0.0).unwrap_or(1.0)
}

/// Millimetres in one unit, which may be so many of another.
fn length(file: &File, id: u32, depth: usize) -> Option<f64> {
    if let Some(v) = file.get(id, "SI_UNIT") {
        let Some(Value::Word(b"METRE")) = v.last() else {
            return None;
        };
        return Some(match v.len().checked_sub(2).map(|i| &v[i]) {
            Some(Value::Word(b"MILLI")) => 1.0,
            Some(Value::Word(b"CENTI")) => 10.0,
            Some(Value::Word(b"MICRO")) => 1e-3,
            Some(Value::Word(b"NANO")) => 1e-6,
            Some(Value::Word(b"KILO")) => 1e6,
            _ => 1000.0,
        });
    }
    let factor = file.get(id, "CONVERSION_BASED_UNIT")?.get(1)?.id()?;
    let measure = file.any(factor);
    let of = measure.get(1)?.id().filter(|_| depth < 4)?;
    Some(measure.first()?.number()? * length(file, of, depth + 1)?)
}

//! The colours a file gives to solids, faces and whole parts.

use std::collections::HashMap;

use crate::file::{File, Value};
use crate::mesh::Colour;

/// How far a style may refer to others. More is a file that loops.
const DEEPEST: usize = 10;

/// The colour of each solid, face or whole part that has one.
pub(super) fn colours(file: &File) -> HashMap<u32, Colour> {
    let mut styles: HashMap<Vec<u32>, Option<Colour>> = HashMap::new();
    let mut out = HashMap::new();
    let mut over = vec![];
    for id in file.all(|n| n == "STYLED_ITEM" || n.ends_with("OVER_RIDING_STYLED_ITEM")) {
        let v = file.any(id);
        let (Some(names), Some(item)) = (v.get(1), v.get(2).and_then(Value::id)) else {
            continue;
        };
        let names: Vec<u32> = names.ids().collect();
        let colour = *styles.entry(names).or_insert_with_key(|names| {
            let mut clear = None;
            let rgb = names.iter().find_map(|&s| style(file, s, DEEPEST, &mut clear))?;
            let [r, g, b] = rgb.map(|c| c.clamp(0.0, 1.0) as f32);
            Some([r, g, b, 1.0 - clear.unwrap_or(0.0).clamp(0.0, 1.0) as f32])
        });
        let Some(colour) = colour else { continue };
        if file.is(id, "STYLED_ITEM") {
            out.insert(item, colour);
        } else {
            over.push((item, colour));
        }
    }
    out.extend(over);
    out
}

/// The colour a style gives to surfaces, looking through everything it refers to.
fn style(file: &File, id: u32, depth: usize, clear: &mut Option<f64>) -> Option<[f64; 3]> {
    if depth == 0 {
        return None;
    }
    let v = match file.name(id) {
        "CURVE_STYLE" | "POINT_STYLE" | "TEXT_STYLE" | "" => return None,
        "COLOUR_RGB" => {
            let v = file.any(id);
            let n = |i: usize| v.get(i).and_then(Value::number);
            return Some([n(1)?, n(2)?, n(3)?]);
        }
        "DRAUGHTING_PRE_DEFINED_COLOUR" | "PRE_DEFINED_COLOUR" => {
            return Some(match file.any(id).first()? {
                Value::Text(b"red") => [1.0, 0.0, 0.0],
                Value::Text(b"green") => [0.0, 1.0, 0.0],
                Value::Text(b"blue") => [0.0, 0.0, 1.0],
                Value::Text(b"yellow") => [1.0, 1.0, 0.0],
                Value::Text(b"magenta") => [1.0, 0.0, 1.0],
                Value::Text(b"cyan") => [0.0, 1.0, 1.0],
                Value::Text(b"black") => [0.0; 3],
                _ => [1.0; 3],
            });
        }
        "SURFACE_STYLE_TRANSPARENT" => {
            *clear = file.any(id).first().and_then(Value::number);
            return None;
        }
        _ => file.any(id),
    };
    let mut out = None;
    for v in &v {
        let ids: Vec<u32> = v.id().into_iter().chain(v.ids()).collect();
        for id in ids {
            let found = style(file, id, depth - 1, clear);
            out = out.or(found);
        }
    }
    out
}

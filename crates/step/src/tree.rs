//! What is in the file: solids, where each stands in the assembly, and their colours.

use std::collections::{HashMap, HashSet};

use glam::{DAffine3, DMat3};

use crate::{
    Body, Colour,
    curve::Frame,
    parse::{File, Value},
};

/// How deep an assembly may go, and how many places one solid may have. More is a file that loops.
const DEEPEST: usize = 24;
const PLACES: usize = 100_000;

fn matrix(f: &Frame) -> DAffine3 {
    DAffine3::from_mat3_translation(DMat3::from_cols(f.x, f.y, f.z), f.at)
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

/// The colour of each solid, face or whole part that has one.
fn colours(file: &File) -> HashMap<u32, Colour> {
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
            let rgb = names.iter().find_map(|&s| style(file, s, 10, &mut clear))?;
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

/// Millimetres in one unit of length, from a representation's context.
fn unit(file: &File, context: Option<u32>) -> f64 {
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

fn is_shape(name: &str) -> bool {
    name.ends_with("SHAPE_REPRESENTATION") && !name.starts_with("CONTEXT_DEPENDENT")
}

fn faces(file: &File, id: u32, depth: usize, out: &mut Vec<u32>) {
    let v = file.any(id);
    let lists = match file.name(id) {
        _ if depth > 6 => return,
        "ADVANCED_FACE" | "FACE_SURFACE" => return out.push(id),
        "MANIFOLD_SOLID_BREP" | "FACETED_BREP" => &v[1.min(v.len())..2.min(v.len())],
        // The shells after the first are the hollows inside.
        "BREP_WITH_VOIDS" => &v[1.min(v.len())..],
        "CLOSED_SHELL"
        | "OPEN_SHELL"
        | "CONNECTED_FACE_SET"
        | "SHELL_BASED_SURFACE_MODEL"
        | "FACE_BASED_SURFACE_MODEL"
        | "ORIENTED_CLOSED_SHELL"
        | "ORIENTED_OPEN_SHELL" => &v[1.min(v.len())..],
        _ => return,
    };
    for v in lists {
        for id in v.id().into_iter().chain(v.ids()) {
            faces(file, id, depth + 1, out);
        }
    }
}

/// Shapes that are the same thing under several numbers, by the lowest of them.
struct Same(HashMap<u32, u32>);

impl Same {
    fn find(&self, mut id: u32) -> u32 {
        while let Some(&up) = self.0.get(&id) {
            id = up;
        }
        id
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.find(a), self.find(b));
        if a != b {
            self.0.insert(a.max(b), a.min(b));
        }
    }
}

pub fn bodies(file: &File) -> (Vec<Body>, HashMap<u32, Colour>) {
    let colours = colours(file);
    let shapes = file.all(is_shape);
    let mut same = Same(HashMap::new());
    // Placed relationships, and which product each shape belongs to.
    let mut placed = vec![];
    for id in file.all(|n| n == "REPRESENTATION_RELATIONSHIP" || n == "SHAPE_REPRESENTATION_RELATIONSHIP") {
        let both = file.get(id, "REPRESENTATION_RELATIONSHIP").filter(|v| v.len() > 3);
        let Some(v) = both.or_else(|| file.get(id, "SHAPE_REPRESENTATION_RELATIONSHIP")) else {
            continue;
        };
        let (Some(a), Some(b)) = (v.get(2).and_then(Value::id), v.get(3).and_then(Value::id)) else {
            continue;
        };
        match file.get(id, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION") {
            Some(how) => placed.push((id, a, b, how.first().and_then(Value::id))),
            None => same.join(a, b),
        }
    }
    let mut product: HashMap<u32, u32> = HashMap::new();
    for id in file.all(|n| n == "SHAPE_DEFINITION_REPRESENTATION") {
        let v = file.any(id);
        let of = v.first().and_then(Value::id).and_then(|d| file.any(d).get(2)?.id());
        if let (Some(of), Some(shape)) = (of, v.get(1).and_then(Value::id)) {
            product.insert(of, shape);
        }
    }
    // Which relationships put the first shape into the second, as the file's list of parts says.
    let mut child: HashMap<u32, u32> = HashMap::new();
    for id in file.all(|n| n == "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
        let v = file.any(id);
        let of = || {
            let use_ = file.any(v.get(1)?.id()?).get(2)?.id()?;
            product.get(&file.any(use_).get(4)?.id()?).copied()
        };
        if let (Some(link), Some(shape)) = (v.first().and_then(Value::id), of()) {
            child.insert(link, shape);
        }
    }
    let mut inside: HashMap<u32, Vec<(u32, DAffine3)>> = HashMap::new();
    let mut held = HashSet::new();
    for (link, a, b, how) in placed {
        let turn = || {
            let v = file.get(how?, "ITEM_DEFINED_TRANSFORMATION")?;
            let frame = |i: usize| file.frame(v.get(i)?.id()?);
            Some((matrix(&frame(2)?), matrix(&frame(3)?)))
        };
        let (from, to) = turn().unwrap_or((DAffine3::IDENTITY, DAffine3::IDENTITY));
        let (a, b) = (same.find(a), same.find(b));
        let swapped = child.get(&link).is_some_and(|c| same.find(*c) == b && a != b);
        let (part, whole, at) = if swapped {
            (b, a, from * to.inverse())
        } else {
            (a, b, to * from.inverse())
        };
        if part != whole {
            inside.entry(whole).or_default().push((part, at));
            held.insert(part);
        }
    }

    let mut members: HashMap<u32, Vec<u32>> = HashMap::new();
    for &s in &shapes {
        members.entry(same.find(s)).or_default().push(s);
    }
    let mut roots: Vec<u32> = members.keys().copied().filter(|r| !held.contains(r)).collect();
    roots.sort_unstable();
    let mut list: Vec<(u32, u32, Vec<DAffine3>, Option<Colour>)> = vec![];
    let mut slot: HashMap<u32, usize> = HashMap::new();
    let mut todo: Vec<(u32, DAffine3, usize)> = roots.into_iter().rev().map(|r| (r, DAffine3::IDENTITY, 0)).collect();
    let mut done = 0;
    while let Some((group, at, depth)) = todo.pop() {
        done += 1;
        if depth > DEEPEST || done > PLACES {
            continue;
        }
        for &shape in members.get(&group).into_iter().flatten() {
            let v = file.any(shape);
            let context = v.get(2).and_then(Value::id).unwrap_or(0);
            for item in v.get(1).into_iter().flat_map(Value::ids) {
                if let Some(v) = file.get(item, "MAPPED_ITEM") {
                    let map = || {
                        let source = file.any(v.get(1)?.id()?);
                        let from = matrix(&file.frame(source.first()?.id()?)?);
                        let to = matrix(&file.frame(v.get(2)?.id()?)?);
                        Some((same.find(source.get(1)?.id()?), at * to * from.inverse()))
                    };
                    todo.extend(map().map(|(g, m)| (g, m, depth + 1)));
                    continue;
                }
                let i = *slot.entry(item).or_insert_with(|| {
                    list.push((item, context, vec![], colours.get(&shape).copied()));
                    list.len() - 1
                });
                list[i].2.push(at);
            }
        }
        todo.extend(
            inside
                .get(&group)
                .into_iter()
                .flatten()
                .map(|(p, m)| (*p, at * *m, depth + 1)),
        );
    }

    let solid = |n: &str| {
        matches!(
            n,
            "MANIFOLD_SOLID_BREP" | "BREP_WITH_VOIDS" | "FACETED_BREP" | "SHELL_BASED_SURFACE_MODEL"
        )
    };
    if !list.iter().any(|l| solid(file.name(l.0))) {
        // No assembly leads to a solid, so take every solid there is.
        list = file
            .all(solid)
            .into_iter()
            .map(|s| (s, 0, vec![DAffine3::IDENTITY], None))
            .collect();
    }
    let mut units: HashMap<u32, f64> = HashMap::new();
    let mut out = vec![];
    for (item, context, places, colour) in list {
        let mut all = vec![];
        faces(file, item, 0, &mut all);
        if all.is_empty() {
            continue;
        }
        // A shell can have the colour as well as the solid around it.
        let shells = file.any(item).into_iter().filter_map(|v| v.id());
        let own = [item].into_iter().chain(shells).find_map(|i| colours.get(&i).copied());
        out.push(Body {
            faces: all,
            colour: own.or(colour),
            unit: *units.entry(context).or_insert_with(|| unit(file, Some(context))),
            places,
        });
    }
    (out, colours)
}

//! Every place each solid stands in, from the outermost shapes down.

use std::collections::HashMap;

use glam::DAffine3;

use super::relations::Relations;
use crate::file::{File, Value};
use crate::mesh::Colour;

/// How deep an assembly may go, and how many places one solid may have. More is a file that loops.
const DEEPEST: usize = 24;
const PLACES: usize = 100_000;

/// Something that stands in a shape.
pub(super) struct Placed {
    pub item: u32,
    /// The record that says what its numbers count in.
    pub context: u32,
    pub places: Vec<DAffine3>,
    /// That of the shape it stands in.
    pub colour: Option<Colour>,
}

impl Placed {
    /// A solid that nothing in the file puts anywhere.
    pub fn alone(item: u32) -> Self {
        Self {
            item,
            context: 0,
            places: vec![DAffine3::IDENTITY],
            colour: None,
        }
    }
}

/// Everything that stands in a shape, in the order it is met.
pub(super) fn place_all(file: &File, relations: &Relations, colours: &HashMap<u32, Colour>) -> Vec<Placed> {
    let mut members: HashMap<u32, Vec<u32>> = HashMap::new();
    for shape in file.all(is_shape) {
        members.entry(relations.same.find(shape)).or_default().push(shape);
    }
    let outermost = members.keys().copied().filter(|r| !relations.held.contains(r));
    let mut roots: Vec<u32> = outermost.collect();
    roots.sort_unstable();
    let mut placed: Vec<Placed> = vec![];
    let mut known: HashMap<u32, usize> = HashMap::new();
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
                    todo.extend(mapped(file, relations, &v, at).map(|(g, at)| (g, at, depth + 1)));
                    continue;
                }
                let i = *known.entry(item).or_insert_with(|| {
                    placed.push(Placed {
                        item,
                        context,
                        places: vec![],
                        colour: colours.get(&shape).copied(),
                    });
                    placed.len() - 1
                });
                placed[i].places.push(at);
            }
        }
        let parts = relations.inside.get(&group).into_iter().flatten();
        todo.extend(parts.map(|(part, within)| (*part, at * *within, depth + 1)));
    }
    placed
}

fn is_shape(name: &str) -> bool {
    name.ends_with("SHAPE_REPRESENTATION") && !name.starts_with("CONTEXT_DEPENDENT")
}

/// The shape that a mapped item stands for, and where it puts it.
fn mapped(file: &File, relations: &Relations, item: &[Value], at: DAffine3) -> Option<(u32, DAffine3)> {
    let source = file.any(item.get(1)?.id()?);
    let from = file.frame(source.first()?.id()?)?.matrix();
    let to = file.frame(item.get(2)?.id()?)?.matrix();
    Some((relations.same.find(source.get(1)?.id()?), at * to * from.inverse()))
}

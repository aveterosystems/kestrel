//! Which shapes are the same thing, and which are part of another.

use std::collections::{HashMap, HashSet};

use glam::DAffine3;

use crate::file::{File, Value};

/// How the shapes of a file hang together. Each is known by the lowest number it has.
pub(super) struct Relations {
    pub same: Same,
    /// The parts of each shape, and where they stand in it.
    pub inside: HashMap<u32, Vec<(u32, DAffine3)>>,
    /// Those that are part of another.
    pub held: HashSet<u32>,
}

/// Shapes that are the same thing under several numbers, by the lowest of them.
pub(super) struct Same(HashMap<u32, u32>);

impl Same {
    pub fn find(&self, mut id: u32) -> u32 {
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

/// A relationship that puts one shape into another.
struct Link {
    id: u32,
    shapes: [u32; 2],
    /// The record that says where.
    how: Option<u32>,
}

impl Relations {
    pub fn read(file: &File) -> Self {
        let (same, links) = links(file);
        let children = children(file);
        let mut inside: HashMap<u32, Vec<(u32, DAffine3)>> = HashMap::new();
        let mut held = HashSet::new();
        for link in links {
            let (from, to) = link.frames(file).unwrap_or((DAffine3::IDENTITY, DAffine3::IDENTITY));
            let [a, b] = link.shapes.map(|s| same.find(s));
            let swapped = children.get(&link.id).is_some_and(|c| same.find(*c) == b && a != b);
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
        Self { same, inside, held }
    }
}

impl Link {
    /// The frame in the first shape, and the one in the second that it meets.
    fn frames(&self, file: &File) -> Option<(DAffine3, DAffine3)> {
        let v = file.get(self.how?, "ITEM_DEFINED_TRANSFORMATION")?;
        let frame = |i: usize| file.frame(v.get(i)?.id()?);
        Some((frame(2)?.matrix(), frame(3)?.matrix()))
    }
}

/// Relationships that say where, and shapes that are the same because theirs do not.
fn links(file: &File) -> (Same, Vec<Link>) {
    let mut same = Same(HashMap::new());
    let mut links = vec![];
    for id in file.all(|n| n == "REPRESENTATION_RELATIONSHIP" || n == "SHAPE_REPRESENTATION_RELATIONSHIP") {
        let both = file.get(id, "REPRESENTATION_RELATIONSHIP").filter(|v| v.len() > 3);
        let Some(v) = both.or_else(|| file.get(id, "SHAPE_REPRESENTATION_RELATIONSHIP")) else {
            continue;
        };
        let (Some(a), Some(b)) = (v.get(2).and_then(Value::id), v.get(3).and_then(Value::id)) else {
            continue;
        };
        match file.get(id, "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION") {
            Some(how) => links.push(Link {
                id,
                shapes: [a, b],
                how: how.first().and_then(Value::id),
            }),
            None => same.join(a, b),
        }
    }
    (same, links)
}

/// The shape each relationship puts into the other, as the file's list of parts says.
fn children(file: &File) -> HashMap<u32, u32> {
    let products = products(file);
    let mut children = HashMap::new();
    for id in file.all(|n| n == "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
        let v = file.any(id);
        let shape = || {
            let usage = file.any(v.get(1)?.id()?).get(2)?.id()?;
            products.get(&file.any(usage).get(4)?.id()?).copied()
        };
        if let (Some(link), Some(shape)) = (v.first().and_then(Value::id), shape()) {
            children.insert(link, shape);
        }
    }
    children
}

/// The shape of each product.
fn products(file: &File) -> HashMap<u32, u32> {
    let mut products = HashMap::new();
    for id in file.all(|n| n == "SHAPE_DEFINITION_REPRESENTATION") {
        let v = file.any(id);
        let of = v.first().and_then(Value::id).and_then(|d| file.any(d).get(2)?.id());
        if let (Some(of), Some(shape)) = (of, v.get(1).and_then(Value::id)) {
            products.insert(of, shape);
        }
    }
    products
}

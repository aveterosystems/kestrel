//! What is selected or hovered: parts as they stand, and the outlines of the rest.

use std::{collections::HashMap, ops::Range, sync::Arc};

use ecad_model::*;

use super::Renderer;
use crate::{
    board::{self, Item, items::solids},
    flat::prims::{Class, Prim},
    geometry::{self, Solid},
    serial::Serial,
    three::{scene::Scene, view::View},
};

/// What marks were last made from: how many shapes there were, what is selected and hovered, and whether parts show and
/// whether some are lit.
type Key = ((Serial, usize), Arc<Vec<Item>>, Option<Item>, [bool; 3]);

pub(super) struct Marked {
    key: Key,
    /// Parts drawn as such, and whether they are selected.
    pub parts: HashMap<u32, bool>,
    pub flat: Vec<Mark>,
}

/// Marks that lie at one height.
pub(super) struct Mark {
    /// The copper layers they are on, or none, and then they are on a side.
    pub copper: u32,
    pub side: Side,
    pub selected: bool,
    /// Their place in the buffer of marks.
    pub run: Range<u32>,
}

impl Renderer {
    pub(super) fn write_marks(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, scene: &Scene, view: &View) {
        let solid = self.parts > 0.0;
        // Arcs are compared by what they point to first, so this is cheap.
        let lights_parts = view.light.as_ref().is_some_and(|light| !light.parts.is_empty());
        let key = (
            self.standing.key,
            view.selected.clone(),
            view.hovered,
            [solid, view.not_placed, lights_parts],
        );
        if self.marked.as_ref().is_some_and(|m| m.key == key) {
            return;
        }
        let stands = |i: u32| {
            let mut all = self.standing.all.iter();
            solid && all.any(|s| s.part == i && s.shows(view))
        };
        // On a lit part all pads are gold, so one that is marked needs the other colour.
        let selected = view
            .selected
            .iter()
            .map(|i| (*i, !(lights_parts && matches!(i, Item::Pad(..)))));
        let hovered = view.hovered.filter(|h| !view.selected.contains(h)).map(|i| (i, false));
        let mut parts = HashMap::new();
        let mut prims: HashMap<(u32, bool, bool), Vec<Prim>> = HashMap::new();
        for (item, selected) in selected.chain(hovered) {
            match item {
                Item::Footprint(i) if stands(i) => {
                    parts.insert(i, selected);
                }
                _ => {
                    let at = (scene.flat.copper_of(item), is_below(&scene.flat.board, item), selected);
                    outline(&scene.flat, item, prims.entry(at).or_default());
                }
            }
        }
        let (mut list, mut flat) = (vec![], vec![]);
        for ((copper, below, selected), mut own) in prims {
            let first = list.len() as u32;
            list.append(&mut own);
            flat.push(Mark {
                copper,
                side: if below { Side::Bottom } else { Side::Top },
                selected,
                run: first..list.len() as u32,
            });
        }
        self.marks.write(device, queue, &list);
        self.marked = Some(Marked { key, parts, flat });
    }
}

/// Whether something belongs to a part on the bottom.
fn is_below(board: &Board, item: Item) -> bool {
    let part = match item {
        Item::Footprint(i) | Item::Pad(i, _) | Item::Property(i, _) | Item::PartText(i, _) => i,
        _ => return false,
    };
    let part = board.footprints.get(part as usize);
    part.is_some_and(|f| f.side == Side::Bottom)
}

fn outline(scene: &board::Scene, item: Item, out: &mut Vec<Prim>) {
    for solid in solids(&scene.board, item) {
        let Solid::Poly(rings) = &solid else {
            out.extend(Prim::new(&solid, Class::Graphic, 0, scene.origin));
            continue;
        };
        // Odd shapes show their edge.
        let line = |(a, b)| Prim::new(&Solid::Line { a, b, r: 50_000.0 }, Class::Graphic, 0, scene.origin);
        out.extend(rings.iter().flat_map(|r| geometry::edges(r)).filter_map(line));
    }
}

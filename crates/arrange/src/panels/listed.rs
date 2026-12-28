//! Which parts are in each framed block of a schematic.

use std::collections::BTreeMap;
use std::sync::Arc;

use ecad_model::Schematic;
use ecad_nets::{Item, Page};

use super::found;

/// A framed block of one use of a sheet, with the references of the parts in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub title: Arc<str>,
    pub parts: Vec<Arc<str>>,
}

/// The framed blocks of all sheets, in the order of the sheets. A part whose units are in several is in the one that
/// has its first unit.
pub fn blocks(schematic: &Schematic) -> Vec<Block> {
    let mut blocks = Vec::new();
    // By reference: the unit, and the block that has it.
    let mut place: BTreeMap<Arc<str>, (u32, usize)> = BTreeMap::new();
    for page in (0..schematic.instances.len()).filter_map(|instance| Page::new(schematic, instance)) {
        for panel in found(&page).panels {
            let symbols = panel.items.iter().filter_map(|item| match item {
                Item::Symbol(n) => page.sheet().symbols.get(*n as usize),
                _ => None,
            });
            for symbol in symbols {
                let here = (page.unit(symbol), blocks.len());
                let first = place.entry(page.reference(symbol).into()).or_insert(here);
                *first = here.min(*first);
            }
            blocks.push(Block {
                title: panel.name,
                parts: Vec::new(),
            });
        }
    }
    for (part, (_, block)) in place {
        blocks[block].parts.push(part);
    }
    blocks.retain(|block| !block.parts.is_empty());
    blocks
}

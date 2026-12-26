//! The pieces of wire that go on from each other, which a click takes together.

use ecad_model::WireKind;

use super::touching::Ends;
use crate::{Item, page::Page};

/// The wire that a piece belongs to, as places in [`ecad_model::Sheet::wires`]. It goes on round every corner, and
/// ends where a dot, a pin, a bus entry or a third piece stands.
pub fn whole_wire(page: Page, piece: u32) -> Vec<u32> {
    let wires = &page.sheet().wires;
    let kind = |n: u32| wires.get(n as usize).map(|w| w.kind == WireKind::Bus);
    let Some(is_bus) = kind(piece) else { return vec![] };
    let ends = Ends::of(page);
    let mut run = vec![piece];
    let mut next = 0;
    while let Some(&at) = run.get(next) {
        next += 1;
        let wire = &wires[at as usize];
        for end in [wire.start, wire.end] {
            // A label names a wire without ending it.
            let mut here: Vec<Item> = ends.items_at(end).filter(|i| !matches!(i, Item::Label(_))).collect();
            here.dedup();
            let [Item::Wire(a), Item::Wire(b)] = here[..] else {
                continue;
            };
            let other = if a == at { b } else { a };
            if kind(other) == Some(is_bus) && !run.contains(&other) {
                run.push(other);
            }
        }
    }
    run.sort_unstable();
    run
}

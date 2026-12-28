//! A sheet that was just edited, with only what changed drawn anew.
//!
//! What was drawn as a whole stays on the graphics card, without the things that changed, and those are drawn over
//! it. That takes a fraction of a frame, so it can be done for every step of a drag.

use std::{collections::HashSet, sync::Arc};

use ecad_model::*;
use ecad_nets::{Item, Page};

use super::{SheetScene, draw, hops, painter::Painter, scene::pictures, symbol_style::follow};

impl SheetScene {
    /// The scene that was drawn as a whole: this one, or the one it is a patch of.
    pub fn whole(self: &Arc<Self>) -> &Arc<Self> {
        self.whole.as_ref().unwrap_or(self)
    }

    /// This sheet as it is in `schematic`, which is an edited version of that of the [whole](Self::whole) scene.
    /// `instance` is the use of the sheet there.
    /// `fresh` is what is new or not as it was, by the numbers it has now, and `now` gives those numbers for the
    /// things in the whole scene. `None` when the sheet is gone.
    pub fn patched(
        self: &Arc<Self>,
        schematic: &Schematic,
        instance: usize,
        fresh: &HashSet<Item>,
        now: impl Fn(Item) -> Option<Item>,
    ) -> Option<Self> {
        let whole = self.whole();
        // The nets are not known until they have been worked out again.
        let drawn = follow(whole, schematic, instance, fresh, &now);
        let page = Page::new(&drawn, instance)?;
        let was = (whole.sheet(), whole.schematic.wire_hops);
        let fresh = &hops::with_crossed(fresh, was, (page.sheet(), schematic.wire_hops), &now);
        let mut painter = Painter::new(whole.origin, whole.style.lettering);
        // Until the nets are known, what was moved keeps its colour.
        let moved = |(item, colour): (&Item, &u32)| Some((now(*item)?, *colour));
        painter.colours = whole.colours.iter().filter_map(moved).collect();
        let mut ordered: Vec<Item> = fresh.iter().copied().collect();
        ordered.sort_unstable();
        ordered.iter().for_each(|item| draw::one(&mut painter, &page, *item));
        let colours = std::mem::take(&mut painter.colours);
        let (over, new) = painter.finish();
        let still = |item: Item| now(item).filter(|now| !fresh.contains(&owner(*now)));
        let kept = whole
            .hits
            .iter()
            .filter_map(|(item, solid)| Some((still(*item)?, solid.clone())));
        let mut hits: Vec<_> = kept.chain(new).collect();
        hits.sort_by_key(|hit| hit.0);
        Some(Self {
            schematic: schematic.clone(),
            instance,
            style: whole.style.clone(),
            nets: Arc::default(),
            page: whole.page,
            bounds: over_all(&hits).unwrap_or(whole.page),
            origin: whole.origin,
            drawing: whole.drawing.clone(),
            hidden: whole.drawing.without(|item| still(item).is_none()),
            over,
            hits,
            colours,
            pictures: pictures(&drawn, instance),
            whole: Some(whole.clone()),
            drawn,
        })
    }
}

fn over_all(hits: &[(Item, crate::geometry::Solid)]) -> Option<Rect> {
    let all = hits.iter().fold(Rect::EMPTY, |r, h| r.union(h.1.bounds()));
    (!all.is_empty()).then_some(all)
}

/// The thing on the sheet that something is part of.
fn owner(item: Item) -> Item {
    match item {
        Item::Pin(n, _) | Item::Field(n, _) => Item::Symbol(n),
        Item::SheetPin(n, _) => Item::Sheet(n),
        Item::Cell(n, _) => Item::Table(n),
        item => item,
    }
}

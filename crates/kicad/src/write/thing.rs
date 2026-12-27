//! What is on a board, or in a part, sorted by where it stands in the file.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ecad_model::*;

/// Everything that comes from one place in the file.
#[derive(Default)]
pub(super) struct Thing<'a> {
    pub tracks: Vec<&'a Track>,
    pub vias: Vec<&'a Via>,
    pub zones: Vec<&'a Arc<Zone>>,
    pub parts: Vec<&'a Arc<Footprint>>,
    pub pads: Vec<&'a Pad>,
    /// More than one for a dimension, a table or something that opens the mask above it.
    pub shapes: Vec<&'a Shape>,
    pub texts: Vec<&'a Text>,
    /// What the drawings and the text measure, if they are a dimension on the board.
    pub dimension: Option<&'a Dimension>,
    /// Of drawings and texts only, as the rest say so themselves.
    pub locked: bool,
}

impl<'a> Thing<'a> {
    /// The part, if it is to be written from its library's file.
    pub fn with_template(&self) -> Option<&'a Arc<Footprint>> {
        self.parts.first().copied().filter(|f| f.template.is_some())
    }

    pub fn counts(&self) -> [usize; 7] {
        [
            self.tracks.len(),
            self.vias.len(),
            self.zones.len(),
            self.parts.len(),
            self.pads.len(),
            self.shapes.len(),
            self.texts.len(),
        ]
    }
}

impl PartialEq for Thing<'_> {
    fn eq(&self, other: &Self) -> bool {
        // Most parts and zones are still the very same ones.
        fn same<T: PartialEq>(a: &[&Arc<T>], b: &[&Arc<T>]) -> bool {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b) || a == b)
        }
        self.locked == other.locked
            && self.tracks == other.tracks
            && self.vias == other.vias
            && self.pads == other.pads
            && self.shapes == other.shapes
            && self.texts == other.texts
            && self.dimension == other.dimension
            && same(&self.zones, &other.zones)
            && same(&self.parts, &other.parts)
    }
}

/// Things by their `src`, and those numbers in the order of the lists. What has no number stands alone.
#[derive(Default)]
pub(super) struct Things<'a> {
    pub by_src: HashMap<u32, Thing<'a>>,
    pub order: Vec<u32>,
    pub unnumbered: Vec<Thing<'a>>,
}

impl<'a> Things<'a> {
    pub fn on(board: &'a Board) -> Self {
        let mut things = Self::default();
        board.footprints.iter().for_each(|f| things.at(f.src).parts.push(f));
        board.shapes.iter().for_each(|s| things.at(s.src).shapes.push(s));
        board.texts.iter().for_each(|t| things.at(t.src).texts.push(t));
        board.tracks.iter().for_each(|t| things.at(t.src).tracks.push(t));
        board.vias.iter().for_each(|v| things.at(v.src).vias.push(v));
        board.zones.iter().for_each(|z| things.at(z.src).zones.push(z));
        for (src, dimension) in &*board.dimensions {
            if let Some(thing) = things.by_src.get_mut(src) {
                thing.dimension = Some(dimension);
            }
        }
        things.mark(&board.locked);
        things
    }

    /// What is in a part goes by its place in the file it starts from, which `origin` gives.
    pub fn inside(part: &'a Footprint, board: &Board, origin: impl Fn(Source) -> Source) -> Self {
        let mut things = Self::default();
        let properties = part.properties.iter().filter_map(|p| p.text.as_ref());
        for t in properties.chain(&part.texts).chain(&part.private.texts) {
            let thing = things.at(origin(t.src));
            thing.texts.push(t);
            thing.locked = t.src.is_some_and(|n| board.locked.contains(&n));
        }
        for s in part.shapes.iter().chain(&part.private.shapes) {
            let thing = things.at(origin(s.src));
            thing.shapes.push(s);
            thing.locked = s.src.is_some_and(|n| board.locked.contains(&n));
        }
        part.pads.iter().for_each(|p| things.at(origin(p.src)).pads.push(p));
        part.zones.iter().for_each(|z| things.at(origin(z.src)).zones.push(z));
        things
    }

    fn mark(&mut self, locked: &HashSet<u32>) {
        for src in locked {
            if let Some(thing) = self.by_src.get_mut(src) {
                thing.locked = true;
            }
        }
    }

    fn at(&mut self, src: Source) -> &mut Thing<'a> {
        match src {
            Some(src) => self.by_src.entry(src).or_insert_with(|| {
                self.order.push(src);
                Thing::default()
            }),
            None => {
                self.unnumbered.push(Thing::default());
                let last = self.unnumbered.len() - 1;
                &mut self.unnumbered[last]
            }
        }
    }
}

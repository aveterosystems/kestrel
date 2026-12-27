//! Every item of a board, read on all cores and put together in file order.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use ecad_model::{Dimension, Footprint, Shape, Text, Track, Via, Zone};

use super::reader::Reader;
use super::rings::Rings;
use crate::Node;
use crate::notes::Notes;

/// Items as they are read, each list in file order.
#[derive(Default)]
pub(super) struct Items<'a> {
    pub tracks: Vec<Track>,
    pub vias: Vec<(Via, Rings)>,
    pub zones: Vec<Arc<Zone>>,
    /// With the rings of its pads.
    pub footprints: Vec<(Footprint, Vec<Rings>)>,
    pub shapes: Vec<Shape>,
    pub texts: Vec<Text>,
    /// Of the board itself, by their place in the file.
    pub dimensions: Vec<(u32, Dimension)>,
    pub notes: Notes<'a>,
}

impl Items<'_> {
    fn append(&mut self, mut later: Self) {
        self.tracks.append(&mut later.tracks);
        self.vias.append(&mut later.vias);
        self.zones.append(&mut later.zones);
        self.footprints.append(&mut later.footprints);
        self.shapes.append(&mut later.shapes);
        self.texts.append(&mut later.texts);
        self.dimensions.append(&mut later.dimensions);
        self.notes.merge(later.notes);
    }
}

pub(super) fn read_items<'a>(reader: &Reader<'a>, nodes: &[Node<'a>]) -> Items<'a> {
    const BLOCK: usize = 256;
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let n = next.fetch_add(1, Ordering::Relaxed);
            let Some(block) = nodes.chunks(BLOCK).nth(n) else {
                return done;
            };
            let mut items = Items::default();
            block.iter().for_each(|&node| reader.item(node, &mut items));
            done.push((n, items));
        }
    };
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let threads = cores.min(nodes.len().div_ceil(BLOCK)).max(1);
    let mut blocks = std::thread::scope(|scope| {
        let others: Vec<_> = (1..threads).map(|_| scope.spawn(work)).collect();
        let mut done = work();
        for other in others {
            match other.join() {
                Ok(more) => done.extend(more),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        done
    });
    blocks.sort_by_key(|(n, _)| *n);
    let mut all = Items::default();
    blocks.into_iter().for_each(|(_, items)| all.append(items));
    all
}

//! One use of a schematic sheet, drawn and picked the way a board is.

mod draw;
mod light;
mod view;

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page};
use rstar::{AABB, RTree, primitives::GeomWithData, primitives::Rectangle};

use crate::geometry::Solid;
use draw::Painter;
pub(crate) use draw::{Drawing, Shade};

pub use light::SheetLight;
pub use view::{SheetTheme, SheetView};

/// Everything on one use of a sheet, ready for the graphics card. Slow to make, so make it on a background thread.
pub struct SheetScene {
    pub schematic: Schematic,
    /// A place in [`Schematic::instances`].
    pub instance: usize,
    pub nets: Arc<Nets>,
    /// The sheet of paper.
    pub page: Rect,
    /// What is on it, without the frame. The whole page when there is nothing.
    pub bounds: Rect,
    pub(crate) origin: Point,
    pub(crate) drawing: Drawing,
    /// Where each item can be clicked, by item.
    hits: Vec<(Item, Solid)>,
    index: RTree<GeomWithData<Rectangle<[Nm; 2]>, u32>>,
}

impl SheetScene {
    /// `None` when there is no such use of a sheet. `nets` are those of the same schematic.
    pub fn build(schematic: &Schematic, instance: usize, nets: &Arc<Nets>) -> Option<Self> {
        let page = Page {
            nets: Some(nets),
            ..Page::new(schematic, instance)?
        };
        let (w, h) = draw::paper(&page.sheet().title.paper);
        let paper = Rect::around([Point::ZERO, Point::new(w, h)]);
        let mut p = Painter::new(Point::new(w / 2, h / 2));
        draw::sheet(&mut p, &page);
        let bounds = p.hits.iter().fold(Rect::EMPTY, |r, h| r.union(h.1.bounds()));
        draw::frame(&mut p, &page);
        let origin = p.origin;
        let (drawing, mut hits) = p.finish();
        hits.sort_by_key(|h| h.0);
        let boxes = hits.iter().enumerate().map(|(i, (_, s))| {
            let r = s.bounds();
            GeomWithData::new(
                Rectangle::from_corners([r.min.x, r.min.y], [r.max.x, r.max.y]),
                i as u32,
            )
        });
        Some(Self {
            schematic: schematic.clone(),
            instance,
            nets: nets.clone(),
            page: paper,
            bounds: if bounds.is_empty() { paper } else { bounds },
            origin,
            drawing,
            index: RTree::bulk_load(boxes.collect()),
            hits,
        })
    }

    fn paper(&self) -> Page<'_> {
        Page {
            schematic: &self.schematic,
            instance: self.instance,
            nets: Some(&self.nets),
        }
    }

    pub fn sheet(&self) -> &Sheet {
        self.paper().sheet()
    }

    /// How many solids and triangles there are.
    pub fn counts(&self) -> (usize, usize) {
        (self.drawing.inks.len(), self.drawing.indices.len() / 3)
    }

    /// The net or bus something is on. A symbol with one pin, such as a power symbol, is on that pin's.
    pub fn net(&self, item: Item) -> Option<Net> {
        let own = match item {
            Item::Symbol(i) => {
                let s = self.sheet().symbols.get(i as usize)?;
                let one = ecad_nets::pins(self.sheet(), s, self.paper().unit(s)).count() == 1;
                one.then_some(Item::Pin(i, 0))?
            }
            item => item,
        };
        self.nets.net(self.instance, own)
    }

    pub(crate) fn hits_of(&self, item: Item) -> &[(Item, Solid)] {
        let from = self.hits.partition_point(|h| h.0 < item);
        let to = self.hits.partition_point(|h| h.0 <= item);
        &self.hits[from..to]
    }

    /// The box around an item. That of a symbol has its pins in it, but not its texts.
    pub fn item_bounds(&self, item: Item) -> Rect {
        let around = |hits: &[(Item, Solid)]| hits.iter().fold(Rect::EMPTY, |r, h| r.union(h.1.bounds()));
        let own = around(self.hits_of(item));
        let Item::Symbol(i) = item else { return own };
        let from = self.hits.partition_point(|h| h.0 < Item::Pin(i, 0));
        let to = self.hits.partition_point(|h| h.0 <= Item::Pin(i, u32::MAX));
        own.union(around(&self.hits[from..to]))
    }

    fn near(&self, area: &Rect) -> impl Iterator<Item = &(Item, Solid)> {
        let area = AABB::from_corners([area.min.x, area.min.y], [area.max.x, area.max.y]);
        let found = self.index.locate_in_envelope_intersecting(area);
        found.map(|e| &self.hits[e.data as usize])
    }

    /// What can be clicked at a place, the likeliest first. `tolerance` is in pixels.
    pub fn pick(&self, view: &SheetView, at: Point, tolerance: f64) -> Vec<Item> {
        let slack = (tolerance / view.camera.scale).min(1e15);
        let mut found: Vec<(u32, f64, Item)> = self
            .near(&Rect::around([at]).grown(slack.ceil() as Nm))
            .filter_map(|(item, solid)| {
                let (rank, reach) = match item {
                    // A pin ends at its symbol, so it takes a little less than a wire does.
                    Item::Pin(..) => (0, 0.7 * slack),
                    Item::Symbol(_) => (1, 0.0),
                    Item::Label(_) | Item::SheetPin(..) => (2, 0.0),
                    Item::Wire(_) | Item::Junction(_) | Item::BusEntry(_) | Item::NoConnect(_) => (3, slack),
                    Item::Sheet(_) => (4, 0.0),
                    Item::Field(..) | Item::Text(_) => (5, 0.0),
                    Item::Shape(_) => (6, slack),
                };
                let miss = solid.distance(at).max(0.0);
                let size = solid.bounds().max - solid.bounds().min;
                // Of two things one inside the other, the smaller one is meant.
                let then = if reach > 0.0 && miss > 0.0 {
                    miss
                } else if rank == 3 || rank == 0 {
                    0.0
                } else {
                    size.x as f64 * size.y as f64
                };
                (miss <= reach).then_some((rank, then, *item))
            })
            .collect();
        found.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        let mut out: Vec<Item> = vec![];
        for (.., item) in found {
            if !out.contains(&item) {
                out.push(item);
            }
        }
        out
    }

    /// Everything that lies inside a box, or that it touches.
    pub fn pick_box(&self, area: Rect, touching: bool) -> Vec<Item> {
        let whole = |r: Rect| area.contains(r.min) && area.contains(r.max);
        let mut out: Vec<Item> = self
            .near(&area)
            .filter(|(item, solid)| whole(self.item_bounds(*item)) || touching && solid.touches(&area))
            .map(|h| h.0)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

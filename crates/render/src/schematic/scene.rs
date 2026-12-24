//! Everything on one use of a sheet, and where it can be clicked.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page};

use super::{
    draw,
    letters::Lettering,
    painter::Painter,
    steps::{Drawing, Hidden},
};
use crate::geometry::Solid;

/// Everything on one use of a sheet, ready for the graphics card. Slow to make, so make it on a background thread.
pub struct SheetScene {
    /// The whole schematic it belongs to.
    pub schematic: Schematic,
    /// A place in [`Schematic::instances`].
    pub instance: usize,
    /// The nets of the whole schematic. There are none in a [patch](Self::patched).
    pub nets: Arc<Nets>,
    /// The sheet of paper.
    pub page: Rect,
    /// What is on it, without the frame. The whole page when there is nothing.
    pub bounds: Rect,
    /// What its texts are drawn with.
    pub lettering: Lettering,
    pub(crate) origin: Point,
    /// Everything there was when it was drawn as a whole.
    pub(crate) drawing: Arc<Drawing>,
    /// What of that has changed since, and what is there instead.
    pub(super) hidden: Hidden,
    pub(super) over: Drawing,
    /// Where each item can be clicked, by item.
    pub(super) hits: Vec<(Item, Solid)>,
    /// The scene that was drawn as a whole, when this is a patch of it.
    pub(super) whole: Option<Arc<SheetScene>>,
}

impl SheetScene {
    /// `None` when there is no such use of a sheet. `nets` are those of the same schematic.
    pub fn build(schematic: &Schematic, instance: usize, nets: &Arc<Nets>) -> Option<Self> {
        Self::lettered(schematic, instance, nets, Lettering::default())
    }

    /// The same with its texts in other letters.
    pub fn lettered(schematic: &Schematic, instance: usize, nets: &Arc<Nets>, lettering: Lettering) -> Option<Self> {
        Self::make(schematic, instance, nets, lettering, true)
    }

    /// The same without the frame and the title block, for a symbol that is looked at by itself.
    pub fn without_frame(
        schematic: &Schematic,
        instance: usize,
        nets: &Arc<Nets>,
        lettering: Lettering,
    ) -> Option<Self> {
        Self::make(schematic, instance, nets, lettering, false)
    }

    fn make(
        schematic: &Schematic,
        instance: usize,
        nets: &Arc<Nets>,
        lettering: Lettering,
        framed: bool,
    ) -> Option<Self> {
        let page = Page {
            nets: Some(nets),
            ..Page::new(schematic, instance)?
        };
        let (w, h) = draw::paper(&page.sheet().title.paper);
        let paper = Rect::around([Point::ZERO, Point::new(w, h)]);
        let mut p = Painter::new(Point::new(w / 2, h / 2), lettering);
        draw::sheet(&mut p, &page);
        let bounds = p.hits.iter().fold(Rect::EMPTY, |r, h| r.union(h.1.bounds()));
        if framed {
            draw::frame(&mut p, &page);
        }
        let origin = p.origin;
        let (drawing, mut hits) = p.finish();
        hits.sort_by_key(|h| h.0);
        Some(Self {
            schematic: schematic.clone(),
            instance,
            nets: nets.clone(),
            page: paper,
            bounds: if bounds.is_empty() { paper } else { bounds },
            lettering,
            origin,
            drawing: Arc::new(drawing),
            hidden: Hidden::default(),
            over: Drawing::default(),
            hits,
            whole: None,
        })
    }

    /// The page it is, with its nets.
    pub(super) fn page(&self) -> Page<'_> {
        Page {
            schematic: &self.schematic,
            instance: self.instance,
            nets: Some(&self.nets),
        }
    }

    /// The sheet this is a use of.
    pub fn sheet(&self) -> &Sheet {
        self.page().sheet()
    }

    /// The same after a change to other sheets alone.
    pub fn with_nets(&self, schematic: &Schematic, nets: &Arc<Nets>) -> Self {
        Self {
            schematic: schematic.clone(),
            nets: nets.clone(),
            drawing: self.drawing.clone(),
            hidden: Hidden::default(),
            over: Drawing::default(),
            hits: self.hits.clone(),
            whole: None,
            ..*self
        }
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
                let one = ecad_nets::pins(self.sheet(), s, self.page().unit(s)).count() == 1;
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
}

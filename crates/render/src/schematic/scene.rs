//! Everything on one use of a sheet, and where it can be clicked.

use std::sync::Arc;

use ecad_model::*;
use ecad_nets::{Item, Net, Nets, Page};
use ecad_picture::Pixels;

use super::{
    draw,
    net_signs::NetSigns,
    painter::{Painter, Shade},
    steps::{Drawing, Hidden},
    style::SheetStyle,
};
use crate::geometry::Solid;

/// Everything on one use of a sheet, ready for the graphics card. Slow to make, so make it on a background thread.
pub struct SheetScene {
    /// The whole schematic it belongs to.
    pub schematic: Schematic,
    /// A place in [`Schematic::instances`].
    pub instance: usize,
    pub style: SheetStyle,
    /// The schematic with its symbols in that style and their texts out of the way, which is what is drawn and
    /// picked. It is of no use to anything that reads or saves a design.
    pub(super) drawn: Schematic,
    /// The nets of the whole schematic. There are none in a [patch](Self::patched).
    pub nets: Arc<Nets>,
    /// The sheet of paper.
    pub page: Rect,
    /// What is on it, without the frame. The whole page when there is nothing.
    pub bounds: Rect,
    pub(crate) origin: Point,
    /// Everything there was when it was drawn as a whole.
    pub(crate) drawing: Arc<Drawing>,
    /// What of that has changed since, and what is there instead.
    pub(super) hidden: Hidden,
    pub(super) over: Drawing,
    /// Where each item can be clicked, by item.
    pub(super) hits: Vec<(Item, Solid)>,
    /// What shows of the nets on it.
    pub(super) signs: NetSigns,
    /// The pictures on it, from the bottom up.
    pub(crate) pictures: Vec<(Rect, Arc<Pixels>)>,
    /// The scene that was drawn as a whole, when this is a patch of it.
    pub(super) whole: Option<Arc<SheetScene>>,
}

impl SheetScene {
    /// `None` when there is no such use of a sheet. `nets` are those of the same schematic.
    pub fn build(schematic: &Schematic, instance: usize, nets: &Arc<Nets>) -> Option<Self> {
        Self::styled(schematic, instance, nets, SheetStyle::default())
    }

    /// The same drawn in another style.
    pub fn styled(schematic: &Schematic, instance: usize, nets: &Arc<Nets>, style: SheetStyle) -> Option<Self> {
        Self::make(schematic, instance, nets, style, true)
    }

    /// The same without the frame and the title block, for a symbol that is looked at by itself.
    pub fn without_frame(schematic: &Schematic, instance: usize, nets: &Arc<Nets>) -> Option<Self> {
        Self::make(schematic, instance, nets, SheetStyle::default(), false)
    }

    fn make(schematic: &Schematic, instance: usize, nets: &Arc<Nets>, style: SheetStyle, framed: bool) -> Option<Self> {
        let drawn = style.apply(schematic, instance, Some(nets));
        let page = Page {
            nets: Some(nets),
            ..Page::new(&drawn, instance)?
        };
        let (w, h) = ecad_nets::paper(&page.sheet().title.paper);
        let paper = Rect::around([Point::ZERO, Point::new(w, h)]);
        let mut p = Painter::new(Point::new(w / 2, h / 2), style.lettering);
        p.signs = NetSigns::of(&style, &page);
        draw::sheet(&mut p, &page);
        let flags = draw::pair_flags(&mut p, &page);
        let bounds = p.hits.iter().fold(flags, |r, h| r.union(h.1.bounds()));
        if framed {
            draw::frame(&mut p, &page);
        }
        let origin = p.origin;
        let signs = std::mem::take(&mut p.signs);
        let (drawing, mut hits) = p.finish();
        hits.sort_by_key(|h| h.0);
        Some(Self {
            schematic: schematic.clone(),
            instance,
            style,
            nets: nets.clone(),
            page: paper,
            bounds: if bounds.is_empty() { paper } else { bounds },
            origin,
            drawing: Arc::new(drawing),
            hidden: Hidden::default(),
            over: Drawing::default(),
            hits,
            signs,
            pictures: pictures(&drawn, instance),
            whole: None,
            drawn,
        })
    }

    /// The page as it is drawn, with its nets.
    pub(super) fn page(&self) -> Page<'_> {
        Page {
            schematic: &self.drawn,
            instance: self.instance,
            nets: Some(&self.nets),
        }
    }

    /// The sheet this is a use of, as it is drawn.
    pub fn sheet(&self) -> &Sheet {
        self.page().sheet()
    }

    /// How far from its place in the design a text is drawn, which is nothing for most. Whoever moves a text on the
    /// sheet begins from there: it lands where it is seen to once this is added to the way it went.
    pub fn text_shift(&self, item: Item) -> Point {
        let at = |schematic: &Schematic| {
            let Item::Field(symbol, field) = item else { return None };
            let sheet = Page::new(schematic, self.instance)?.sheet();
            let field = sheet.symbols.get(symbol as usize)?.properties.get(field as usize)?;
            Some(field.text.at)
        };
        at(&self.drawn)
            .zip(at(&self.schematic))
            .map_or(Point::ZERO, |(drawn, own)| drawn - own)
    }

    /// The same after a change to other sheets alone. `None` if another drawing follows from the nets.
    pub fn with_nets(&self, schematic: &Schematic, nets: &Arc<Nets>) -> Option<Self> {
        let mut drawn = schematic.clone();
        let sheet = schematic.instances[self.instance].sheet;
        Arc::make_mut(&mut drawn.sheets)[sheet] = self.drawn.sheets[sheet].clone();
        let page = Page {
            nets: Some(nets),
            ..Page::new(&drawn, self.instance)?
        };
        if NetSigns::of(&self.style, &page) != self.signs {
            return None;
        }
        Some(Self {
            style: self.style.clone(),
            schematic: schematic.clone(),
            nets: nets.clone(),
            signs: self.signs.clone(),
            drawing: self.drawing.clone(),
            hidden: Hidden::default(),
            over: Drawing::default(),
            hits: self.hits.clone(),
            pictures: self.pictures.clone(),
            whole: None,
            drawn,
            ..*self
        })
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

    /// The colour that a wire or the slanted line to a bus is drawn in. `None` for anything else.
    pub(super) fn wire_colour(&self, item: Item) -> Option<u32> {
        let of_net = self.signs.colours.get(&item).copied();
        match item {
            Item::Wire(n) => Some(draw::wire_colour(self.sheet().wires.get(n as usize)?, of_net)),
            Item::BusEntry(_) => Some(of_net.unwrap_or(Shade::Wire as u32)),
            _ => None,
        }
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

/// Where the pictures on a use of a sheet are. Damaged ones are not among them.
pub(super) fn pictures(schematic: &Schematic, instance: usize) -> Vec<(Rect, Arc<Pixels>)> {
    let sheet = Page::new(schematic, instance).map(|page| page.sheet().pictures.clone());
    let all = sheet.iter().flat_map(|all| all.iter());
    all.filter_map(|p| Some((p.area(), ecad_picture::pixels(&p.file)?)))
        .collect()
}

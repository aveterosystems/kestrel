//! New items, checked so that nothing gets onto a board that a file cannot hold.

use std::collections::HashSet;
use std::sync::Arc;

use ecad_model::*;

use super::draft::Draft;
use super::{Error, check_angle};
use crate::Item;

/// Something to put on a board. Its `src` is given when it is added, and so are the pads of a via.
#[derive(Clone, Debug, PartialEq)]
pub enum New {
    Track(Track),
    Via(Via),
    Zone(Arc<Zone>),
    Footprint(Arc<Footprint>),
    Shape(Shape),
    Text(Text),
}

impl New {
    /// A piece of the board's outline or a cut-out in it, drawn as KiCad does.
    pub fn outline(board: &Board, kind: ShapeKind) -> Result<Self, Error> {
        let edge = board.layers.iter().position(|l| l.kind == LayerKind::Edge);
        Ok(Self::Shape(Shape {
            kind,
            width: MM / 20,
            style: LineStyle::Solid,
            fill: Fill::None,
            layer: LayerId(edge.ok_or_else(|| Error::NoLayer("Edge.Cuts".into()))? as u8),
            net: NetId::NONE,
            src: None,
        }))
    }

    /// A new area with the settings KiCad gives one: copper of a net, or with `keepout` a rule area that forbids that.
    pub fn area(layers: LayerSet, net: NetId, ring: Vec<Point>, keepout: Option<Keepout>) -> Self {
        // KiCad's defaults, from `pcbnew/zone_settings.cpp`.
        Self::Zone(Arc::new(Zone {
            name: None,
            net: if keepout.is_some() { NetId::NONE } else { net },
            layers,
            outline: vec![ring],
            fills: vec![],
            priority: 0,
            clearance: MM / 2,
            min_width: MM / 4,
            join: PadJoin::Spokes,
            spoke_gap: MM / 2,
            spoke_width: MM / 2,
            pour: Pour::default(),
            keepout,
            teardrop: false,
            locked: false,
            uuid: 0,
            src: None,
        }))
    }

    fn src(&self) -> Source {
        match self {
            Self::Track(t) => t.src,
            Self::Via(v) => v.src,
            Self::Zone(z) => z.src,
            Self::Footprint(f) => f.src,
            Self::Shape(s) => s.src,
            Self::Text(t) => t.src,
        }
    }

    pub(super) fn set_src(&mut self, src: Source) {
        match self {
            Self::Track(t) => t.src = src,
            Self::Via(v) => v.src = src,
            Self::Zone(z) => Arc::make_mut(z).src = src,
            Self::Footprint(f) => Arc::make_mut(f).src = src,
            Self::Shape(s) => s.src = src,
            Self::Text(t) => t.src = src,
        }
    }
}

/// Gives the numbers of what is added.
pub(super) fn add(draft: &mut Draft, items: &[New]) -> Result<Vec<u32>, Error> {
    add_in_place_of(draft, items, &[])
}

/// Like [`add`], but a new track or via that comes from one of `removed` keeps its number, so that the file changes
/// that item where it is instead of writing a new one. Only the first of several pieces made from one item keeps it.
pub(super) fn add_in_place_of(draft: &mut Draft, items: &[New], removed: &[Item]) -> Result<Vec<u32>, Error> {
    let mut free: HashSet<u32> = removed.iter().filter_map(|item| source(&draft.board, *item)).collect();
    let mut numbers = Vec::with_capacity(items.len());
    for new in items {
        let mut new = new.clone();
        settle(&draft.board, &mut new)?;
        let number = match new.src() {
            Some(kept) if free.remove(&kept) => kept,
            _ => draft.number(None),
        };
        new.set_src(Some(number));
        draft.add(new);
        numbers.push(number);
    }
    Ok(numbers)
}

/// Checks a new item, and fills in what follows from the rest of it.
fn settle(board: &Board, new: &mut New) -> Result<(), Error> {
    match new {
        New::Track(t) => {
            check_copper(board, t.layer)?;
            check_net(board, t.net)?;
            check_width(t.width)
        }
        New::Via(v) => {
            check_net(board, v.net)?;
            check_hole(v.size, v.drill)?;
            settle_span(board, v)
        }
        New::Zone(z) => {
            check_net(board, z.net)?;
            z.layers.iter().try_for_each(|l| check_layer(board, l))?;
            if z.layers == LayerSet::default() {
                return Err(Error::Unfit("A zone needs a layer."));
            }
            check_outline(&z.outline)
        }
        New::Shape(s) => {
            check_layer(board, s.layer)?;
            check_net(board, s.net)?;
            check_shape(s)
        }
        New::Text(t) => {
            check_layer(board, t.layer)?;
            check_angle(t.angle)?;
            match t.style.size {
                _ if t.text.is_empty() => Err(Error::Unfit("A text needs at least one letter.")),
                (w, h) if w <= 0 || h <= 0 => Err(Error::Unfit("A text needs a size above zero.")),
                _ => Ok(()),
            }
        }
        New::Footprint(f) => {
            check_angle(f.place.angle)?;
            f.pads.iter().try_for_each(|p| check_net(board, p.net))
        }
    }
}

/// A through via runs from one outer layer to the other whatever it says, and every via has all its pads.
pub(super) fn settle_span(board: &Board, v: &mut Via) -> Result<(), Error> {
    if v.kind == ViaKind::Through {
        let last = board.copper().last().ok_or(Error::Unfit("The board has no copper."))?;
        v.span = (LayerId(0), last);
    }
    check_copper(board, v.span.0)?;
    check_copper(board, v.span.1)?;
    if v.span.0 >= v.span.1 {
        return Err(Error::Unfit("A via runs from a layer to one further down."));
    }
    v.pads = board.copper().filter(|l| (v.span.0..=v.span.1).contains(l)).collect();
    Ok(())
}

pub(super) fn check_layer(board: &Board, layer: LayerId) -> Result<(), Error> {
    match board.layers.get(layer.0 as usize) {
        Some(_) => Ok(()),
        None => Err(Error::NoLayer(format!("number {}", layer.0).into())),
    }
}

pub(super) fn is_copper(board: &Board, layer: LayerId) -> bool {
    let found = board.layers.get(layer.0 as usize);
    found.is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
}

fn check_copper(board: &Board, layer: LayerId) -> Result<(), Error> {
    check_layer(board, layer)?;
    if is_copper(board, layer) {
        Ok(())
    } else {
        Err(Error::Unfit("Tracks and vias belong on copper."))
    }
}

pub(super) fn check_net(board: &Board, net: NetId) -> Result<(), Error> {
    if net == NetId::NONE || (net.0 as usize) < board.nets.len() {
        Ok(())
    } else {
        Err(Error::NoNet(net))
    }
}

pub(super) fn check_width(width: Nm) -> Result<(), Error> {
    if width > 0 {
        Ok(())
    } else {
        Err(Error::Unfit("The width has to be above zero."))
    }
}

pub(super) fn check_hole(size: Nm, drill: Nm) -> Result<(), Error> {
    if 0 < drill && drill < size {
        Ok(())
    } else {
        Err(Error::Unfit("The hole of a via has to be smaller than the via."))
    }
}

pub(super) fn check_outline(polygon: &Polygon) -> Result<(), Error> {
    if !polygon.is_empty() && polygon.iter().all(|ring| ring.len() >= 3) {
        Ok(())
    } else {
        Err(Error::Unfit("An outline needs at least three corners."))
    }
}

pub(super) fn check_shape(s: &Shape) -> Result<(), Error> {
    if s.width < 0 || (s.width == 0 && s.fill == Fill::None) {
        return Err(Error::Unfit("A drawing needs a line width or a filling."));
    }
    match &s.kind {
        // A file has one ring for each drawn outline.
        ShapeKind::Polygon(polygon) if polygon.len() > 1 => Err(Error::Unfit("A drawn outline cannot have holes.")),
        ShapeKind::Polygon(polygon) => check_outline(polygon),
        ShapeKind::Circle { radius, .. } if *radius <= 0 => Err(Error::Unfit("A circle needs a size above zero.")),
        _ => Ok(()),
    }
}

/// The number of a track or via of the board.
fn source(board: &Board, item: Item) -> Source {
    match item {
        Item::Track(n) => board.tracks.get(n as usize)?.src,
        Item::Via(n) => board.vias.get(n as usize)?.src,
        _ => None,
    }
}

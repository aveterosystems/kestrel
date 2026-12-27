//! The things rules are asked about.
//!
//! An [`Item`] borrows what it is about, so a router can ask about a track that is not on the board
//! yet. An [`ItemId`] says where an item is in a board, for keeping.

use ecad_model::{
    Board, Footprint, LayerId, LayerKind, LayerSet, NetId, Pad, Placement, Shape, Side, Source, Text, Track, Via,
    Whose, Zone,
};

/// Parts of a footprint come with the footprint they are in.
#[derive(Clone, Copy, Debug)]
pub enum Item<'a> {
    Track(&'a Track),
    Via(&'a Via),
    /// The hole alone, as rules may forbid holes where they allow copper.
    ViaHole(&'a Via),
    Pad(&'a Footprint, &'a Pad),
    PadHole(&'a Footprint, &'a Pad),
    Zone(&'a Zone, Option<&'a Footprint>),
    Shape(&'a Shape, Option<&'a Footprint>),
    Text(&'a Text, Option<&'a Footprint>),
    Footprint(&'a Footprint),
}

impl<'a> Item<'a> {
    /// The footprint it is a part of. A footprint is not a part of itself.
    pub fn footprint(self) -> Option<&'a Footprint> {
        match self {
            Self::Pad(f, _) | Self::PadHole(f, _) => Some(f),
            Self::Zone(_, f) | Self::Shape(_, f) | Self::Text(_, f) => f,
            Self::Track(_) | Self::Via(_) | Self::ViaHole(_) | Self::Footprint(_) => None,
        }
    }

    /// Where its own coordinates start. Zones are always in those of the board.
    pub fn placement(self) -> Placement {
        self.footprint().map(|f| f.place).unwrap_or_default()
    }

    /// The pad or via a hole is in. Anything else is itself.
    pub fn whole(self) -> Self {
        match self {
            Self::ViaHole(v) => Self::Via(v),
            Self::PadHole(f, p) => Self::Pad(f, p),
            other => other,
        }
    }

    pub fn source(self) -> Source {
        match self {
            Self::Track(t) => t.src,
            Self::Via(v) | Self::ViaHole(v) => v.src,
            Self::Pad(_, p) | Self::PadHole(_, p) => p.src,
            Self::Zone(z, _) => z.src,
            Self::Shape(s, _) => s.src,
            Self::Text(t, _) => t.src,
            Self::Footprint(f) => f.src,
        }
    }

    /// Where it is from, with the part it is in.
    pub fn whose(self) -> Whose {
        Whose {
            sheet: 0,
            part: self.footprint().and_then(|f| f.src),
            src: self.source(),
        }
    }

    /// Every layer it is on. A footprint is on the outer copper layer of its side, as in KiCad.
    pub fn layers(self, board: &Board) -> LayerSet {
        let one = |l: LayerId| std::iter::once(l).collect();
        match self {
            Self::Track(t) => one(t.layer),
            Self::Via(v) | Self::ViaHole(v) => {
                let within = |l: &LayerId| (v.span.0..=v.span.1).contains(l);
                board.copper().filter(within).collect()
            }
            Self::Pad(_, p) | Self::PadHole(_, p) => p.layers,
            Self::Zone(z, _) => z.layers,
            Self::Shape(s, _) => one(s.layer),
            Self::Text(t, _) => one(t.layer),
            Self::Footprint(f) => {
                let copper = match f.side {
                    Side::Bottom => board.copper().last(),
                    _ => board.copper().next(),
                };
                copper.into_iter().collect()
            }
        }
    }

    /// Its net, if it is something that can have one. Copper without a net has [`NetId::NONE`].
    pub fn net(self, board: &Board) -> Option<NetId> {
        match self {
            Self::Track(t) => Some(t.net),
            Self::Via(v) | Self::ViaHole(v) => Some(v.net),
            Self::Pad(_, p) | Self::PadHole(_, p) => Some(p.net),
            Self::Zone(z, _) => is_on_copper(board, z.layers).then_some(z.net),
            Self::Shape(s, _) => is_copper(board, s.layer).then_some(s.net),
            Self::Text(..) | Self::Footprint(_) => None,
        }
    }

    /// Whether it leaves copper on the board. A rule area does not, whatever layers it is on.
    pub fn has_copper(self, board: &Board) -> bool {
        match self {
            Self::Zone(z, _) if z.keepout.is_some() => false,
            Self::Footprint(_) => true,
            _ => is_on_copper(board, self.layers(board)),
        }
    }

    /// Whether the two are the same thing, seen through the same board or a copy that shares it.
    pub fn is_same(self, other: Self) -> bool {
        fn same<T>(a: &T, b: &T) -> bool {
            std::ptr::eq(a, b)
        }
        match (self.whole(), other.whole()) {
            (Self::Track(a), Self::Track(b)) => same(a, b),
            (Self::Via(a), Self::Via(b)) => same(a, b),
            (Self::Pad(_, a), Self::Pad(_, b)) => same(a, b),
            (Self::Zone(a, _), Self::Zone(b, _)) => same(a, b),
            (Self::Shape(a, _), Self::Shape(b, _)) => same(a, b),
            (Self::Text(a, _), Self::Text(b, _)) => same(a, b),
            (Self::Footprint(a), Self::Footprint(b)) => same(a, b),
            _ => false,
        }
    }
}

pub(crate) fn is_copper(board: &Board, layer: LayerId) -> bool {
    let layer = board.layers.get(layer.0 as usize);
    layer.is_some_and(|l| matches!(l.kind, LayerKind::Copper(_)))
}

pub(crate) fn is_on_copper(board: &Board, layers: LayerSet) -> bool {
    board.copper().any(|l| layers.contains(l))
}

/// Where an item is in a board. Parts of a footprint have its place first and then their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemId {
    Track(u32),
    Via(u32),
    Zone(u32),
    Shape(u32),
    Text(u32),
    Footprint(u32),
    Pad(u32, u32),
    FootprintZone(u32, u32),
    FootprintShape(u32, u32),
    FootprintText(u32, u32),
    /// The text of a property, such as the reference.
    PropertyText(u32, u32),
}

impl ItemId {
    /// Everything on a board, in the order of its lists. A footprint comes before its parts.
    pub fn all(board: &Board) -> impl Iterator<Item = Self> {
        fn count(n: usize) -> std::ops::Range<u32> {
            0..n as u32
        }
        let own = count(board.tracks.len()).map(Self::Track);
        let own = own.chain(count(board.vias.len()).map(Self::Via));
        let own = own.chain(count(board.zones.len()).map(Self::Zone));
        let own = own.chain(count(board.shapes.len()).map(Self::Shape));
        let own = own.chain(count(board.texts.len()).map(Self::Text));
        let parts = |(n, f): (usize, &std::sync::Arc<Footprint>)| {
            let n = n as u32;
            let drawn = f.properties.iter().enumerate().filter(|(_, p)| p.text.is_some());
            let drawn: Vec<u32> = drawn.map(|(at, _)| at as u32).collect();
            let parts = count(f.pads.len()).map(move |at| Self::Pad(n, at));
            let parts = parts.chain(count(f.zones.len()).map(move |at| Self::FootprintZone(n, at)));
            let parts = parts.chain(count(f.shapes.len()).map(move |at| Self::FootprintShape(n, at)));
            let parts = parts.chain(count(f.texts.len()).map(move |at| Self::FootprintText(n, at)));
            let texts = drawn.into_iter().map(move |at| Self::PropertyText(n, at));
            std::iter::once(Self::Footprint(n)).chain(parts).chain(texts)
        };
        own.chain(board.footprints.iter().enumerate().flat_map(parts))
    }

    /// The item, unless the board has changed and has none there now.
    pub fn find(self, board: &Board) -> Option<Item<'_>> {
        let footprint = |f: u32| board.footprints.get(f as usize).map(|f| &**f);
        Some(match self {
            Self::Track(n) => Item::Track(board.tracks.get(n as usize)?),
            Self::Via(n) => Item::Via(board.vias.get(n as usize)?),
            Self::Zone(n) => Item::Zone(board.zones.get(n as usize)?, None),
            Self::Shape(n) => Item::Shape(board.shapes.get(n as usize)?, None),
            Self::Text(n) => Item::Text(board.texts.get(n as usize)?, None),
            Self::Footprint(f) => Item::Footprint(footprint(f)?),
            Self::Pad(f, n) => Item::Pad(footprint(f)?, footprint(f)?.pads.get(n as usize)?),
            Self::FootprintZone(f, n) => Item::Zone(footprint(f)?.zones.get(n as usize)?, footprint(f)),
            Self::FootprintShape(f, n) => Item::Shape(footprint(f)?.shapes.get(n as usize)?, footprint(f)),
            Self::FootprintText(f, n) => Item::Text(footprint(f)?.texts.get(n as usize)?, footprint(f)),
            Self::PropertyText(f, n) => {
                let property = footprint(f)?.properties.get(n as usize)?;
                Item::Text(property.text.as_ref()?, footprint(f))
            }
        })
    }

    /// The footprint it is or is a part of.
    pub fn footprint(self) -> Option<u32> {
        match self {
            Self::Footprint(f)
            | Self::Pad(f, _)
            | Self::FootprintZone(f, _)
            | Self::FootprintShape(f, _)
            | Self::FootprintText(f, _)
            | Self::PropertyText(f, _) => Some(f),
            Self::Track(_) | Self::Via(_) | Self::Zone(_) | Self::Shape(_) | Self::Text(_) => None,
        }
    }
}

//! The things on a board that can be picked, lit and outlined.

use ecad_model::*;

use super::{Scene, layers::copper_mask};
use crate::geometry::{self, Solid};

/// Something a net is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Item {
    Track(u32),
    Via(u32),
    /// A footprint and the pad in it.
    Pad(u32, u32),
    Footprint(u32),
    /// A shape or text of the board itself.
    Shape(u32),
    Text(u32),
    Zone(u32),
    /// A zone inside a footprint.
    PartZone(u32, u32),
    /// A property of a footprint that is drawn, such as its reference.
    Property(u32, u32),
    /// Any other text of a footprint.
    PartText(u32, u32),
}

impl Item {
    /// The same thing on another version of the board. `to` says what became of a whole item, such as the
    /// footprint a pad is in.
    pub fn follow(self, to: impl Fn(Self) -> Option<Self>) -> Option<Self> {
        let (whole, piece): (u32, fn(u32, u32) -> Self) = match self {
            Self::Pad(n, _) => (n, Self::Pad),
            Self::PartZone(n, _) => (n, Self::PartZone),
            Self::Property(n, _) => (n, Self::Property),
            Self::PartText(n, _) => (n, Self::PartText),
            _ => return to(self),
        };
        let (Self::Pad(_, k) | Self::PartZone(_, k) | Self::Property(_, k) | Self::PartText(_, k)) = self else {
            return None;
        };
        match to(Self::Footprint(whole))? {
            Self::Footprint(n) => Some(piece(n, k)),
            _ => None,
        }
    }

    /// The net it is on, or [`NetId::NONE`].
    pub fn net(self, board: &Board) -> NetId {
        net(board, self)
    }

    /// The box around it.
    pub fn bounds(self, board: &Board) -> Rect {
        bounds(&solids(board, self))
    }
}

/// What an item covers, on all its layers together, or nothing when there is no such item.
// shortcut: a lit pad or via shows its widest shape on every layer, light each layer apart once nets
// with padstacks are common.
pub(crate) fn solids(board: &Board, item: Item) -> Vec<Solid> {
    let find = || -> Option<Vec<Solid>> {
        let part = |i: u32| board.footprints.get(i as usize);
        let outline = |z: &Zone, place: &Placement| {
            let rings: Polygon = z
                .outline
                .iter()
                .map(|r| r.iter().map(|&p| place.apply(p)).collect())
                .collect();
            vec![Solid::Poly(rings)]
        };
        Some(match item {
            Item::Track(i) => geometry::track(board.tracks.get(i as usize)?),
            Item::Via(i) => board
                .vias
                .get(i as usize)
                .map(|v| vec![Solid::disc(v.at, v.widest() as f64 / 2.0)])?,
            Item::Pad(i, k) => {
                let (f, p) = (part(i)?, part(i)?.pads.get(k as usize)?);
                let bare = p.kind == PadKind::Unplated;
                geometry::pad_hole(p, &f.place)
                    .filter(|_| bare)
                    .map_or_else(|| pad_solids(p, &f.place), |h| vec![h])
            }
            Item::Footprint(i) => {
                let area = part_box(part(i)?, board);
                if area.is_empty() {
                    return None;
                }
                vec![Solid::Poly(vec![geometry::corners(&area).to_vec()])]
            }
            Item::Shape(i) => {
                let mut out = vec![];
                geometry::shape(board.shapes.get(i as usize)?, &Placement::default(), &mut out);
                out
            }
            Item::Text(i) => text_box(board.texts.get(i as usize)?, None, board),
            Item::Property(i, k) => text_box(
                part(i)?.properties.get(k as usize)?.text.as_ref()?,
                Some(part(i)?),
                board,
            ),
            Item::PartText(i, k) => text_box(part(i)?.texts.get(k as usize)?, Some(part(i)?), board),
            Item::Zone(i) => outline(board.zones.get(i as usize)?, &Placement::default()),
            Item::PartZone(i, k) => outline(part(i)?.zones.get(k as usize)?, &part(i)?.place),
        })
    };
    find().unwrap_or_default()
}

/// The copper of a pad on all its layers together.
pub(crate) fn pad_solids(pad: &Pad, place: &Placement) -> Vec<Solid> {
    let looks = pad.looks(LayerSet(u128::MAX));
    looks.flat_map(|(_, pad)| geometry::pad(&pad, place, (0, 0))).collect()
}

/// The box around a text, turned with it.
fn text_box(t: &Text, part: Option<&Footprint>, board: &Board) -> Vec<Solid> {
    let place = part.map_or_else(Placement::default, |f| f.place);
    let t = &t.on_board(&place);
    if let Some(o) = &t.outlines {
        let r = Rect::around(o.iter().flatten().flatten().copied());
        return if r.is_empty() {
            vec![]
        } else {
            vec![Solid::Poly(vec![geometry::corners(&r).to_vec()])]
        };
    }
    let words = ecad_text::says(t, part, board).text;
    let Some((min, max)) = ecad_text::extent(&ecad_text::strokes(&words, &t.style)) else {
        return vec![];
    };
    let r = ecad_text::pen(&t.style) as f64 / 2.0;
    vec![Solid::Box {
        c: ecad_text::place(t, [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]),
        half: ((max[0] - min[0]) / 2.0 + r, (max[1] - min[1]) / 2.0 + r),
        r: 0.0,
        angle: t.angle,
    }]
}

/// The box a click on a part lands in: its pads and drawn body, or whatever else it has.
fn part_box(f: &Footprint, board: &Board) -> Rect {
    let pads = f.pads.iter().fold(Rect::EMPTY, |r, p| {
        let hole = geometry::pad_hole(p, &f.place).map_or(Rect::EMPTY, |h| h.bounds());
        r.union(bounds(&pad_solids(p, &f.place))).union(hole)
    });
    let drawn = |body: bool| {
        let mut solids = vec![];
        let kinds = |l: LayerId| {
            board
                .layers
                .get(l.0 as usize)
                .is_some_and(|l| matches!(l.kind, LayerKind::Fab | LayerKind::Courtyard))
        };
        f.shapes
            .iter()
            .filter(|s| !body || kinds(s.layer))
            .for_each(|s| geometry::shape(s, &f.place, &mut solids));
        bounds(&solids)
    };
    let all = pads.union(drawn(true));
    if all.is_empty() { drawn(false) } else { all }
}

/// The box around several solids.
pub(crate) fn bounds(solids: &[Solid]) -> Rect {
    solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()))
}

/// The net an item is on.
fn net(board: &Board, item: Item) -> NetId {
    let find = || {
        Some(match item {
            Item::Track(i) => board.tracks.get(i as usize)?.net,
            Item::Via(i) => board.vias.get(i as usize)?.net,
            Item::Pad(i, k) => board.footprints.get(i as usize)?.pads.get(k as usize)?.net,
            Item::Shape(i) => board.shapes.get(i as usize)?.net,
            Item::Zone(i) => board.zones.get(i as usize)?.net,
            Item::PartZone(i, k) => board.footprints.get(i as usize)?.zones.get(k as usize)?.net,
            _ => return None,
        })
    };
    find().unwrap_or(NetId::NONE)
}

impl Scene {
    /// The copper layers an item is on, one bit each from the top.
    pub(crate) fn copper_of(&self, item: Item) -> u32 {
        let b = &self.board;
        let layers = match item {
            Item::Track(i) => b.tracks.get(i as usize).map(|t| [t.layer].into_iter().collect()),
            Item::Via(i) => b.vias.get(i as usize).map(|v| v.pads),
            Item::Pad(i, k) => b
                .footprints
                .get(i as usize)
                .and_then(|f| f.pads.get(k as usize))
                .map(|p| p.layers),
            _ => None,
        };
        copper_mask(b, layers.unwrap_or_default())
    }
}

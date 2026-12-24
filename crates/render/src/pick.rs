//! What is under a point, or inside a box.

use ecad_model::*;
use rayon::prelude::*;
use rstar::{AABB, RTree, RTreeObject};

use crate::{
    geometry::{self, Solid},
    scene::{Item, Scene, copper_mask, extent},
    text,
    view::View,
};

pub struct Entry {
    pub bounds: Rect,
    pub item: Item,
    pub layers: LayerSet,
}

impl RTreeObject for Entry {
    type Envelope = AABB<[Nm; 2]>;
    fn envelope(&self) -> Self::Envelope {
        envelope(&self.bounds)
    }
}

fn envelope(r: &Rect) -> AABB<[Nm; 2]> {
    AABB::from_corners([r.min.x, r.min.y], [r.max.x, r.max.y])
}

pub struct Index(RTree<Entry>);

fn bounds(solids: &[Solid]) -> Rect {
    solids.iter().fold(Rect::EMPTY, |r, s| r.union(s.bounds()))
}

/// The box around a text, turned with it.
fn text_box(t: &Text, part: Option<&Footprint>, board: &Board) -> Vec<Solid> {
    let place = part.map_or_else(Placement::default, |f| f.place);
    let t = Text {
        at: place.apply(t.at),
        ..t.clone()
    };
    if let Some(o) = &t.outlines {
        let r = Rect::around(o.iter().flatten().flatten().copied());
        return if r.is_empty() {
            vec![]
        } else {
            vec![Solid::Poly(vec![geometry::corners(&r).to_vec()])]
        };
    }
    let words = text::resolve(&t.text, t.layer, part, board);
    let Some((min, max)) = extent(&text::strokes(&words, &t.style)) else {
        return vec![];
    };
    let r = text::pen(&t.style) as f64 / 2.0;
    vec![Solid::Box {
        c: text::place(&t, [(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0]),
        half: ((max[0] - min[0]) / 2.0 + r, (max[1] - min[1]) / 2.0 + r),
        r: 0.0,
        angle: t.angle,
    }]
}

/// The box a click on a part lands in: its pads and drawn body, or whatever else it has.
fn part_box(f: &Footprint, board: &Board) -> Rect {
    let pads = f.pads.iter().fold(Rect::EMPTY, |r, p| {
        let hole = geometry::pad_hole(p, &f.place).map_or(Rect::EMPTY, |h| h.bounds());
        r.union(bounds(&geometry::pad(p, &f.place, (0, 0)))).union(hole)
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

pub fn solids(board: &Board, item: Item) -> Vec<Solid> {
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
                .map(|v| vec![Solid::disc(v.at, v.size as f64 / 2.0)])?,
            Item::Pad(i, k) => {
                let (f, p) = (part(i)?, part(i)?.pads.get(k as usize)?);
                let bare = p.kind == PadKind::Unplated;
                geometry::pad_hole(p, &f.place)
                    .filter(|_| bare)
                    .map_or_else(|| geometry::pad(p, &f.place, (0, 0)), |h| vec![h])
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

pub fn net(board: &Board, item: Item) -> NetId {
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

impl Index {
    pub fn build(board: &Board) -> Self {
        let one = |l: LayerId| [l].into_iter().collect::<LayerSet>();
        let entry = |item, layers| {
            let bounds = bounds(&solids(board, item));
            (!bounds.is_empty()).then_some(Entry { bounds, item, layers })
        };
        let mut all: Vec<Entry> = vec![];
        all.extend(
            board
                .tracks
                .iter()
                .enumerate()
                .filter_map(|(i, t)| entry(Item::Track(i as u32), one(t.layer))),
        );
        all.extend(
            board
                .vias
                .iter()
                .enumerate()
                .filter_map(|(i, v)| entry(Item::Via(i as u32), v.pads)),
        );
        all.extend(
            board
                .zones
                .iter()
                .enumerate()
                .filter_map(|(i, z)| entry(Item::Zone(i as u32), z.layers)),
        );
        all.extend(
            board
                .shapes
                .iter()
                .enumerate()
                .filter_map(|(i, s)| entry(Item::Shape(i as u32), one(s.layer))),
        );
        all.extend(
            board
                .texts
                .iter()
                .enumerate()
                .filter(|(_, t)| t.visible)
                .filter_map(|(i, t)| entry(Item::Text(i as u32), one(t.layer))),
        );
        let parts: Vec<Entry> = board
            .footprints
            .par_iter()
            .enumerate()
            .flat_map_iter(|(i, f)| {
                let i = i as u32;
                let mut out: Vec<_> = f
                    .pads
                    .iter()
                    .enumerate()
                    .map(|(k, p)| entry(Item::Pad(i, k as u32), p.layers))
                    .collect();
                let everything = f
                    .shapes
                    .iter()
                    .map(|s| s.layer)
                    .chain(f.pads.iter().flat_map(|p| p.layers.iter()));
                out.push(entry(Item::Footprint(i), everything.collect()));
                let text = |t: &Text, item| if t.visible { entry(item, one(t.layer)) } else { None };
                out.extend(
                    f.properties
                        .iter()
                        .enumerate()
                        .map(|(k, p)| p.text.as_ref().and_then(|t| text(t, Item::Property(i, k as u32)))),
                );
                out.extend(
                    f.texts
                        .iter()
                        .enumerate()
                        .map(|(k, t)| text(t, Item::PartText(i, k as u32))),
                );
                out.extend(
                    f.zones
                        .iter()
                        .enumerate()
                        .map(|(k, z)| entry(Item::PartZone(i, k as u32), z.layers)),
                );
                out.into_iter().flatten()
            })
            .collect();
        all.extend(parts);
        Self(RTree::bulk_load(all))
    }

    pub fn bounds(&self) -> Rect {
        self.0.iter().fold(Rect::EMPTY, |r, e| r.union(e.bounds))
    }

    pub fn near(&self, area: &Rect) -> impl Iterator<Item = &Entry> {
        self.0.locate_in_envelope_intersecting(envelope(area))
    }
}

fn strength(view: &View, item: Item) -> f32 {
    match item {
        Item::Track(_) => view.strengths.tracks,
        Item::Pad(..) => view.strengths.pads,
        Item::Via(_) => view.strengths.vias,
        _ => 1.0,
    }
}

impl Scene {
    /// What can be clicked at a place, the likeliest first. `tolerance` is in pixels.
    pub fn pick(&self, view: &View, at: Point, tolerance: f64) -> Vec<Item> {
        let slack = tolerance / view.camera.scale;
        let area = Rect::around([at]).grown(slack.min(1e15).ceil() as Nm);
        let near = if view.camera.flipped { Side::Bottom } else { Side::Top };
        let mut hits: Vec<_> = self
            .index
            .near(&area)
            .filter(|e| strength(view, e.item) > 0.0 && e.layers.iter().any(|l| view.shows(&self.board, l)))
            .filter_map(|e| {
                let miss = self.miss(view, e.item, at)?;
                if miss > slack {
                    return None;
                }
                // Copper on the active layer beats what shows through from another, and so do pads facing the user.
                let facing = |l: LayerId| self.board.layers.get(l.0 as usize).is_some_and(|l| l.side == near);
                let front =
                    e.layers.contains(view.active) || matches!(e.item, Item::Pad(..)) && e.layers.iter().any(facing);
                let (group, kind) = match e.item {
                    Item::Pad(..) => (0, 0),
                    Item::Via(_) => (0, 1),
                    Item::Track(_) => (0, 2),
                    Item::Text(_) | Item::Property(..) | Item::PartText(..) => (0, 3),
                    Item::Shape(_) => (0, 4),
                    Item::Footprint(_) => (1, 0),
                    Item::Zone(_) | Item::PartZone(..) => (2, 0),
                };
                // Of two things one inside the other, the smaller one is meant.
                let size = e.bounds.max - e.bounds.min;
                let rank = if group == 0 && miss > 0.0 {
                    miss
                } else {
                    size.x as f64 * size.y as f64
                };
                Some(((group, miss > 0.0, !front, kind), rank, e.item))
            })
            .collect();
        hits.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
        hits.into_iter().map(|h| h.2).collect()
    }

    /// How far a place is from an item, zero when on it. `None` when it cannot be clicked there.
    fn miss(&self, view: &View, item: Item, at: Point) -> Option<f64> {
        let zone = match item {
            Item::Zone(i) => self.board.zones.get(i as usize),
            Item::PartZone(i, k) => self.board.footprints.get(i as usize)?.zones.get(k as usize),
            _ => None,
        };
        if let Some(z) = zone.filter(|z| !z.fills.is_empty()) {
            let hit = |f: &ZoneFill| {
                view.shows(&self.board, f.layer) && geometry::inside(at, std::slice::from_ref(&f.outline))
            };
            return z.fills.iter().any(hit).then_some(0.0);
        }
        let d = solids(&self.board, item)
            .iter()
            .map(|s| s.distance(at))
            .fold(f64::MAX, f64::min)
            .max(0.0);
        // Areas and parts are large, so only a click inside one counts.
        let large = matches!(item, Item::Zone(_) | Item::PartZone(..) | Item::Footprint(_));
        (!large || d == 0.0).then_some(d)
    }

    /// Everything that lies inside a box, or that it touches.
    pub fn pick_box(&self, view: &View, area: Rect, touching: bool) -> Vec<Item> {
        let whole = |r: &Rect| area.contains(r.min) && area.contains(r.max);
        let mut out: Vec<_> = self
            .index
            .near(&area)
            .filter(|e| strength(view, e.item) > 0.0 && e.layers.iter().any(|l| view.shows(&self.board, l)))
            .filter(|e| whole(&e.bounds) || touching && solids(&self.board, e.item).iter().any(|s| s.touches(&area)))
            .map(|e| e.item)
            .collect();
        out.sort_unstable();
        out
    }

    pub fn net(&self, item: Item) -> NetId {
        net(&self.board, item)
    }

    pub fn item_bounds(&self, item: Item) -> Rect {
        bounds(&solids(&self.board, item))
    }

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

//! The areas that a board and its footprints keep things out of, and what is in them all the same. A module with an
//! antenna brings such an area in its footprint, which nobody drew and which is easily overlooked.

use ecad_fill::copper_inside;
use ecad_model::{Board, Keepout, LayerId, LayerSet, Nm, Rect, to_mm};
use ecad_rules::{
    Item, ItemId, Rules,
    shape::{Area, Core, Outline, Part},
};
use std::sync::Arc;

use crate::words::{counted, listed, trimmed};

/// A rule area, and what is in it that it forbids.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptClear {
    /// The part whose footprint it belongs to. `None` for one drawn on the board.
    pub part: Option<u32>,
    pub forbids: Keepout,
    pub layers: LayerSet,
    /// The box round it.
    pub extent: Rect,
    pub tracks: usize,
    pub vias: usize,
    /// Filled copper in square nanometres, on each layer that has any.
    pub copper: Vec<(LayerId, f64)>,
}

/// Less filled copper than this, in square nanometres, is rounding along the edge.
const HAIR: f64 = 1e8;

/// A track that runs right along the edge touches the area and isn't in it.
const TOUCH: Nm = 1000;

/// Every rule area of the board and of the parts on it that keeps anything out.
pub fn kept_clear(rules: &Rules) -> Vec<KeptClear> {
    let board = rules.board();
    let own = (0..board.zones.len() as u32).map(ItemId::Zone);
    let brought = (0..).zip(board.footprints.iter());
    let brought = brought.flat_map(|(part, footprint)| {
        (0..footprint.zones.len() as u32).map(move |zone| ItemId::FootprintZone(part, zone))
    });
    own.chain(brought).filter_map(|id| one(rules, id)).collect()
}

/// The same for one area drawn on the board.
pub fn of_area(rules: &Rules, area: u32) -> Option<KeptClear> {
    one(rules, ItemId::Zone(area))
}

fn one(rules: &Rules, id: ItemId) -> Option<KeptClear> {
    let board = rules.board();
    let Some(Item::Zone(zone, _)) = id.find(board) else {
        return None;
    };
    let forbids = zone.keepout.filter(|keepout| *keepout != Keepout::default())?;
    let area = Core::Area(Arc::new(Area::new(zone.outline.clone())));
    let area = Outline::new(vec![Part::new(area, 0.0)]);
    let layers: LayerSet = board.copper().filter(|layer| zone.layers.contains(*layer)).collect();
    let is_in = |item: Item, layer| rules.outline(item, layer).grown(-TOUCH).touches(&area);
    let tracks = board.tracks.iter().filter(|track| layers.contains(track.layer));
    let tracks = tracks.filter(|track| is_in(Item::Track(track), track.layer)).count();
    let vias = board.vias.iter().filter(|via| {
        let mut on = layers.iter().filter(|layer| via.pads.contains(*layer));
        on.any(|layer| is_in(Item::Via(via), layer))
    });
    let vias = vias.count();
    let copper = layers
        .iter()
        .map(|layer| (layer, copper_inside(board, &zone.outline, layer)));
    Some(KeptClear {
        part: id.footprint(),
        forbids,
        layers,
        extent: Rect::around(zone.outline.iter().flatten().copied()),
        tracks: if forbids.tracks { tracks } else { 0 },
        vias: if forbids.vias { vias } else { 0 },
        copper: match forbids.copper {
            true => copper.filter(|(_, size)| *size > HAIR).collect(),
            false => Vec::new(),
        },
    })
}

impl KeptClear {
    pub fn is_clear(&self) -> bool {
        self.tracks == 0 && self.vias == 0 && self.copper.is_empty()
    }

    /// What it keeps out, as "tracks, vias, copper areas".
    pub fn keeps_out(&self) -> String {
        let k = &self.forbids;
        let all = [
            (k.tracks, "tracks"),
            (k.vias, "vias"),
            (k.pads, "pads"),
            (k.copper, "copper areas"),
            (k.footprints, "parts"),
        ];
        listed(all.into_iter().filter(|(is, _)| *is).map(|(_, name)| name), 5)
    }

    /// Its layers by name, or that it is on all.
    pub fn on(&self, board: &Board) -> String {
        match board.copper().all(|layer| self.layers.contains(layer)) {
            true => "every copper layer".to_owned(),
            false => listed(self.layers.iter().map(|layer| name(board, layer)), 8),
        }
    }

    /// What is in it that it keeps out, or that nothing is.
    pub fn inside(&self, board: &Board) -> String {
        let mut all = self.crossing();
        let copper = self.copper.iter();
        all.extend(
            copper.map(|(layer, size)| format!("{} mm² of copper on {}", trimmed(size / 1e12, 2), name(board, *layer))),
        );
        match all.is_empty() {
            true => "nothing".to_owned(),
            false => listed(all, 10),
        }
    }

    /// "3 tracks, 1 via", for those that are in it although it keeps them out.
    pub fn tracks_and_vias(&self) -> String {
        listed(self.crossing(), 2)
    }

    fn crossing(&self) -> Vec<String> {
        let counts = [(self.tracks, "track"), (self.vias, "via")];
        let there = counts.into_iter().filter(|(count, _)| *count > 0);
        there.map(|(count, name)| counted(count, name)).collect()
    }

    /// All of it in a line.
    pub fn in_words(&self, board: &Board) -> String {
        let part = self.part.and_then(|part| board.footprints.get(part as usize));
        let whose = part.map_or("Drawn on the board".to_owned(), |part| {
            format!("From the footprint of {}", part.reference())
        });
        let (min, max) = (self.extent.min, self.extent.max);
        let from_to = |from, to| format!("{} to {}", trimmed(to_mm(from), 2), trimmed(to_mm(to), 2));
        format!(
            "{whose}: no {} on {}, x {}, y {} mm. In it now: {}",
            self.keeps_out(),
            self.on(board),
            from_to(min.x, max.x),
            from_to(min.y, max.y),
            self.inside(board)
        )
    }
}

fn name(board: &Board, layer: LayerId) -> &str {
    board.layers.get(layer.0 as usize).map_or("", |layer| &layer.name)
}

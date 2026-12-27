//! The areas that a board and its footprints keep things out of, and what is in them all the same. A module with an
//! antenna brings such an area in its footprint, which nobody drew and which is easily overlooked.

use ecad_fill::copper_inside;
use ecad_model::{Board, Keepout, LayerId, LayerSet, Nm, Rect, Zone, to_mm};
use ecad_rules::shape::{self, Outline, Part};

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
pub fn kept_clear(board: &Board) -> Vec<KeptClear> {
    let own = (0..board.zones.len() as u32).filter_map(|area| of_area(board, area));
    let brought = (0..board.footprints.len() as u32).flat_map(|part| of_part(board, part));
    own.chain(brought).collect()
}

/// The same for one area drawn on the board. `None` for one that is copper or keeps nothing out.
pub fn of_area(board: &Board, area: u32) -> Option<KeptClear> {
    one(board, board.zones.get(area as usize)?, None)
}

/// Those that a part brings in its footprint.
pub fn of_part(board: &Board, part: u32) -> Vec<KeptClear> {
    let zones = board
        .footprints
        .get(part as usize)
        .into_iter()
        .flat_map(|part| part.zones.iter());
    zones.filter_map(|zone| one(board, zone, Some(part))).collect()
}

fn one(board: &Board, zone: &Zone, part: Option<u32>) -> Option<KeptClear> {
    let forbids = zone.keepout.filter(|keepout| *keepout != Keepout::default())?;
    let area = Outline::new(vec![Part::area(zone.outline.clone(), 0.0)]);
    let layers: LayerSet = board.copper().filter(|layer| zone.layers.contains(*layer)).collect();
    let is_in = |copper: Outline| copper.grown(-TOUCH).touches(&area);
    let tracks = board.tracks.iter().filter(|_| forbids.tracks);
    let tracks = tracks.filter(|track| layers.contains(track.layer) && is_in(shape::track(track)));
    let vias = board.vias.iter().filter(|_| forbids.vias);
    let vias = vias.filter(|via| layers.iter().any(|layer| is_in(shape::via(via, layer))));
    let on = layers.iter().filter(|_| forbids.copper);
    let copper = on.map(|layer| (layer, copper_inside(board, &zone.outline, layer)));
    Some(KeptClear {
        part,
        forbids,
        layers,
        extent: Rect::around(zone.outline.iter().flatten().copied()),
        tracks: tracks.count(),
        vias: vias.count(),
        copper: copper.filter(|(_, size)| *size > HAIR).collect(),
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

//! A printed circuit board.
//!
//! `layers` and `nets` are what the rest refers to. `tracks`, `zones`, `footprints` with their
//! `pads`, and `drawings` are what is on it.

mod drawings;
mod footprints;
mod layers;
mod nets;
mod pads;
mod pours;
mod spans;
mod tracks;
mod zones;

use std::collections::HashSet;
use std::sync::Arc;

use crate::{Nm, Source};

pub use drawings::*;
pub use footprints::*;
pub use layers::*;
pub use nets::*;
pub use pads::*;
pub use pours::*;
pub use spans::*;
pub use tracks::*;
pub use zones::*;

/// A whole board. Cloning shares every list, and changing one through `Arc::make_mut` copies that list alone.
#[derive(Clone, Debug, Default)]
pub struct Board {
    pub thickness: Nm,
    pub title: Title,
    pub layers: Arc<Vec<Layer>>,
    /// Empty when the file has no physical stack.
    pub stackup: Arc<Vec<StackLayer>>,
    /// The layers that vias may run between, with that of plain vias among them. Empty when nobody has said, and then
    /// they may run between any. KiCad's files have no place for it.
    pub spans: Arc<Vec<ViaSpan>>,
    /// What covers bare copper, such as "ENIG", as the maker is told.
    pub finish: Option<Arc<str>>,
    pub limits: Arc<Limits>,
    pub classes: Arc<Vec<NetClass>>,
    pub nets: Arc<Vec<Net>>,
    pub tracks: Arc<Vec<Track>>,
    pub vias: Arc<Vec<Via>>,
    pub zones: Arc<Vec<Arc<Zone>>>,
    pub footprints: Arc<Vec<Arc<Footprint>>>,
    pub shapes: Arc<Vec<Shape>>,
    pub texts: Arc<Vec<Text>>,
    pub groups: Arc<Vec<Group>>,
    /// What each thing made in the app is a copy of, if of anything. It has the number [`MADE`] plus
    /// its place here as its `src`.
    pub made: Arc<Vec<Source>>,
    /// Drawings and texts that are locked, by `src`, as they have no field for it.
    pub locked: Arc<HashSet<u32>>,
    /// Texts in footprints that may turn upside down with the part, by `src`. The others stay readable.
    pub free_texts: Arc<HashSet<u32>>,
}

/// A `src` from here up is of something made in the app, see [`Board::made`].
pub const MADE: u32 = 1 << 31;

impl Board {
    /// The `src` of everything that stands on the board by itself.
    pub fn numbers(&self) -> impl Iterator<Item = u32> {
        let copper = self.tracks.iter().map(|t| t.src).chain(self.vias.iter().map(|v| v.src));
        let areas = self.zones.iter().map(|z| z.src);
        let parts = self.footprints.iter().map(|f| f.src);
        let drawn = self
            .shapes
            .iter()
            .map(|s| s.src)
            .chain(self.texts.iter().map(|t| t.src));
        copper.chain(areas).chain(parts).chain(drawn).flatten()
    }

    /// The place in the file that something is from, or was copied from.
    pub fn origin(&self, src: Source) -> Source {
        match src?.checked_sub(MADE) {
            Some(n) => *self.made.get(n as usize)?,
            None => src,
        }
    }

    /// The layer with this fixed name, such as `F.Cu`.
    pub fn layer(&self, name: &str) -> Option<LayerId> {
        self.layers
            .iter()
            .position(|l| &*l.name == name)
            .map(|i| LayerId(i as u8))
    }

    /// The layer something is on once it is turned over. One that belongs to no side is its own opposite.
    pub fn opposite(&self, layer: LayerId) -> LayerId {
        let Some(l) = self.layers.get(layer.0 as usize) else {
            return layer;
        };
        if matches!(l.kind, LayerKind::Copper(_)) {
            return LayerId(self.copper().count() as u8 - 1 - layer.0);
        }
        // shortcut: pairs among the user's own layers are not known, read their front and back types from
        // the file once a board with such a pair turns up.
        let other = match l.name.split_once('.') {
            Some(("F", kind)) => self.layer(&format!("B.{kind}")),
            Some(("B", kind)) => self.layer(&format!("F.{kind}")),
            _ => None,
        };
        other.unwrap_or(layer)
    }

    /// Whether there is anything to look at.
    pub fn is_drawn(&self) -> bool {
        !(self.footprints.is_empty() && self.tracks.is_empty() && self.shapes.is_empty() && self.zones.is_empty())
    }

    /// Copper layers from top to bottom, which is the order they have in `layers`.
    pub fn copper(&self) -> impl Iterator<Item = LayerId> + '_ {
        self.layers
            .iter()
            .enumerate()
            .filter(|(_, l)| matches!(l.kind, LayerKind::Copper(_)))
            .map(|(i, _)| LayerId(i as u8))
    }

    /// The net with exactly this name.
    pub fn net(&self, name: &str) -> Option<NetId> {
        self.nets.iter().position(|n| &*n.name == name).map(|i| NetId(i as u32))
    }
}

/// What the title block says.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Title {
    pub title: Arc<str>,
    pub date: Arc<str>,
    pub revision: Arc<str>,
    pub company: Arc<str>,
    pub comments: Vec<Arc<str>>,
    /// The page size as written, such as `A4`.
    pub paper: Arc<str>,
}

/// Limits for the whole board. `None` means the file does not say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Limits {
    pub clearance: Option<Nm>,
    pub track_width: Option<Nm>,
    pub via_size: Option<Nm>,
    pub annular_ring: Option<Nm>,
    pub hole: Option<Nm>,
    pub hole_to_hole: Option<Nm>,
    pub hole_clearance: Option<Nm>,
    pub edge_clearance: Option<Nm>,
    pub mask_margin: Nm,
    pub mask_min_width: Nm,
    pub paste_margin: Nm,
    pub paste_ratio: f64,
}

/// Items that move together.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: Arc<str>,
    /// Things on the board and other groups, by their `src`.
    pub members: Vec<u32>,
    /// There is more in it than the model holds, such as an image.
    pub has_more: bool,
    /// Locked as a whole, whatever its members say.
    pub locked: bool,
    pub src: Source,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clone_is_a_snapshot() {
        let mut board = Board {
            nets: Arc::new(vec![Net::default()]),
            ..Default::default()
        };
        let before = board.clone();
        assert!(Arc::ptr_eq(&board.nets, &before.nets));
        Arc::make_mut(&mut board.nets).push(Net {
            name: "GND".into(),
            class: 0,
        });
        assert_eq!((board.nets.len(), before.nets.len()), (2, 1));
        assert!(Arc::ptr_eq(&board.tracks, &before.tracks));
    }

    #[test]
    fn layers_have_an_opposite() {
        let layer = |name: &str| Layer {
            name: name.into(),
            title: None,
            kind: if name.ends_with(".Cu") {
                LayerKind::Copper(CopperUse::Signal)
            } else {
                LayerKind::User
            },
            side: Side::Inner,
        };
        let names = "F.Cu In1.Cu In2.Cu B.Cu F.Mask B.Mask Dwgs.User F.Fab";
        let board = Board {
            layers: Arc::new(names.split(' ').map(layer).collect()),
            ..Default::default()
        };
        let opposites = (0..8).map(|n| board.opposite(LayerId(n)).0);
        assert_eq!(opposites.collect::<Vec<_>>(), [3, 2, 1, 0, 5, 4, 6, 7]);
    }
}

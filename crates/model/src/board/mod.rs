//! A printed circuit board.
//!
//! `layers` and `nets` are what the rest refers to. `tracks`, `zones`, `footprints` with their
//! `pads`, and `drawings` are what is on it.

mod drawings;
mod footprints;
mod layers;
mod nets;
mod pads;
mod tracks;
mod zones;

use std::sync::Arc;

use crate::Nm;

pub use drawings::*;
pub use footprints::*;
pub use layers::*;
pub use nets::*;
pub use pads::*;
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
}

impl Board {
    /// The layer with this fixed name, such as `F.Cu`.
    pub fn layer(&self, name: &str) -> Option<LayerId> {
        self.layers
            .iter()
            .position(|l| &*l.name == name)
            .map(|i| LayerId(i as u8))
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

/// Items that move together, by their uuids.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub name: Arc<str>,
    pub members: Vec<Arc<str>>,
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
}

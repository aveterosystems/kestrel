//! The layers of a board, and the physical stack they are pressed from.

use std::sync::Arc;

use crate::Nm;

/// A place in [`Board::layers`](crate::Board::layers).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LayerId(pub u8);

/// Which layers something is on. It has room for 128, and one past those is never in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LayerSet(pub u128);

impl LayerSet {
    /// Whether the layer is in it.
    pub fn contains(self, l: LayerId) -> bool {
        l.0 < 128 && self.0 >> l.0 & 1 == 1
    }

    /// Adds a layer.
    pub fn insert(&mut self, l: LayerId) {
        self.0 |= 1u128.checked_shl(l.0.into()).unwrap_or(0);
    }

    /// Every layer in it, the lowest first.
    pub fn iter(self) -> impl Iterator<Item = LayerId> {
        (0..128).map(LayerId).filter(move |&l| self.contains(l))
    }
}

impl FromIterator<LayerId> for LayerSet {
    fn from_iter<T: IntoIterator<Item = LayerId>>(iter: T) -> Self {
        let mut set = Self::default();
        iter.into_iter().for_each(|l| set.insert(l));
        set
    }
}

/// What a layer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LayerKind {
    Copper(CopperUse),
    Silk,
    Mask,
    Paste,
    Adhesive,
    Courtyard,
    Fab,
    /// The board's outline and cut-outs.
    Edge,
    Margin,
    /// Drawings, comments and the user's own layers.
    User,
}

/// What a copper layer mostly carries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum CopperUse {
    #[default]
    Signal,
    Power,
    Mixed,
    Jumper,
}

/// Where a layer is in the board.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Side {
    #[default]
    Top,
    Inner,
    Bottom,
}

/// One layer to draw on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    /// The fixed name, such as `F.Cu`.
    pub name: Arc<str>,
    /// What the user calls it, if that differs.
    pub title: Option<Arc<str>>,
    pub kind: LayerKind,
    pub side: Side,
}

/// One sheet of the physical stack, top first.
#[derive(Clone, Debug, PartialEq)]
pub struct StackLayer {
    pub name: Arc<str>,
    pub kind: StackKind,
    pub thickness: Nm,
    pub material: Option<Arc<str>>,
    pub colour: Option<Arc<str>>,
    /// Relative dielectric constant.
    pub permittivity: Option<f64>,
    pub loss_tangent: Option<f64>,
    /// Of copper. The files of KiCad have no word for it, so the project's own file keeps it.
    pub roughness: Roughness,
    /// The frequency in hertz that `permittivity` and `loss_tangent` hold at. KiCad takes 1 GHz where it says none.
    pub spec_frequency: Option<f64>,
    pub dielectric_model: DielectricModel,
}

/// The ten-point roughness Rz of each face of a copper foil, as foil makers give it. `None` where it isn't known.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Roughness {
    /// The face bonded to the sheet the copper was etched on: the core of inner layers, the prepreg of outer ones.
    pub bonded: Option<Nm>,
    /// The face that was etched and treated, and with it the sides of the tracks.
    pub other: Option<Nm>,
}

/// How the dielectric constant and loss tangent of insulation change with frequency.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DielectricModel {
    /// The same at every frequency. KiCad takes this where the file says nothing.
    #[default]
    Constant,
    /// Djordjevic and Sarkar's wideband model, fitted to the figures at the spec frequency.
    DjordjevicSarkar,
}

/// What makes a board dearer to make and that no drawing of it shows, so that the maker has to be told.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpecialWork {
    /// Tracks have to keep to an impedance, so the insulation has to be as the stack says.
    pub impedance: bool,
    /// The edge of the board is plated.
    pub plated_edge: bool,
    /// It has contacts at its edge that go into a connector.
    pub edge_connector: bool,
    /// The edge with those contacts is cut at a slant.
    pub slanted_connector: bool,
}

/// What a sheet of the stack is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackKind {
    Copper(LayerId),
    Core,
    Prepreg,
    /// Mask, paste and silkscreen.
    Finish,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layer_sets_hold_the_last_layer() {
        let set: LayerSet = [LayerId(0), LayerId(127)].into_iter().collect();
        assert!(set.contains(LayerId(127)) && !set.contains(LayerId(126)));
        assert_eq!(set.iter().count(), 2);
    }
}

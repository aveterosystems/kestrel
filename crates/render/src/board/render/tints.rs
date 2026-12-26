//! Copper in the colours of its nets: which layers have any, and how layers with it are shared out among passes.
//!
//! Each such layer gets a picture of its own beside its mask, with the colours in it. Putting the layers together then
//! takes the copper there for that of the layer. So a board without coloured nets is drawn as if there were no such
//! thing, and all that dims or lights a layer holds for its coloured copper as well.

use std::{ops::Range, sync::Arc};

use super::Renderer;
use crate::{
    board::{Scene, View},
    flat::{
        composite::{BATCH, TINTS},
        net_colours::NetColours,
        palette::LAYERS,
        prims::Prim,
    },
    serial::Serial,
};

/// The layers of a scene that have coloured copper, for the scene and colours they were found for.
pub(super) struct Tinted {
    made_for: (Serial, Arc<Vec<Option<u32>>>),
    layers: Vec<bool>,
}

impl Renderer {
    /// Finds the layers with coloured copper anew when the scene or the colours are others.
    pub(super) fn find_tinted(&mut self, scene: &Scene, view: &View) {
        let Some(colours) = view.on_copper() else {
            self.tinted = None;
            return;
        };
        let is_known = |known: &Tinted| known.made_for.0 == scene.serial && Arc::ptr_eq(&known.made_for.1, &colours.of);
        if !self.tinted.as_ref().is_some_and(is_known) {
            self.tinted = Some(Tinted {
                made_for: (scene.serial, colours.of.clone()),
                layers: layers_with(&scene.prims, colours),
            });
        }
    }

    /// Whether layers have coloured copper: of the scene itself or of what has changed since.
    pub(super) fn tinted_layers(&self, view: &View) -> Vec<bool> {
        // Copper keeps its colour under a result until that is gone.
        let (Some(tinted), Some(colours), None) = (&self.tinted, view.on_copper(), &self.painting) else {
            return vec![false; LAYERS];
        };
        let mut all = tinted.layers.clone();
        for piece in super::pieces::pieces(view) {
            add(&mut all, &layers_with(&piece.gpu.scene.prims, colours));
        }
        all
    }

    /// The same for lit copper.
    pub(super) fn tinted_lit(&self, scene: &Scene, view: &View) -> Vec<bool> {
        let (Some(light), Some(colours), None) = (&self.light, view.on_copper(), &self.painting) else {
            return vec![false; LAYERS];
        };
        let mut all = layers_with(&light.light.prims, colours);
        let fills = light
            .light
            .fills(scene)
            .filter(|fill| colours.get(fill.net.0).is_some());
        fills.for_each(|fill| all[fill.layer.0 as usize] = true);
        all
    }
}

fn add(all: &mut [bool], more: &[bool]) {
    all.iter_mut().zip(more).for_each(|(all, more)| *all |= more);
}

fn layers_with(prims: &[Prim], colours: &NetColours) -> Vec<bool> {
    let mut layers = vec![false; LAYERS];
    for prim in prims.iter().filter(|prim| colours.get(prim.bits >> 16).is_some()) {
        layers[prim.layer()] = true;
    }
    layers
}

/// Some of the layers of a picture, drawn in one pass.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Share {
    /// Where they are in the list of all.
    pub places: Range<usize>,
    /// Those with coloured copper, counted from the first.
    pub tinted: Vec<usize>,
}

/// Stands for the glow of lit copper in a list of layers.
pub(super) const GLOW: usize = LAYERS;

/// Shares layers out among passes, in their order. A pass has room for so many layers, and for fewer with coloured
/// copper.
pub(super) fn share(layers: impl Iterator<Item = usize>, tinted: &[bool]) -> Vec<Share> {
    let mut all: Vec<Share> = vec![];
    for (place, layer) in layers.enumerate() {
        let is_tinted = tinted.get(layer).copied().unwrap_or(false);
        let has_room = |s: &&mut Share| s.places.len() < BATCH && !(is_tinted && s.tinted.len() == TINTS);
        let last = match all.last_mut().filter(has_room) {
            Some(last) => last,
            None => {
                all.push(Share {
                    places: place..place,
                    tinted: vec![],
                });
                let end = all.len() - 1;
                &mut all[end]
            }
        };
        if is_tinted {
            last.tinted.push(last.places.len());
        }
        last.places.end += 1;
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pass_has_room_for_so_many_layers_and_fewer_coloured_ones() {
        let shared = |tinted: &[usize], count: usize| -> Vec<_> {
            let tinted: Vec<bool> = (0..count).map(|n| tinted.contains(&n)).collect();
            let all = share(0..count, &tinted);
            all.into_iter().map(|s| (s.places, s.tinted)).collect()
        };
        assert_eq!(shared(&[], 0), []);
        assert_eq!(shared(&[], 20), [(0..16, vec![]), (16..20, vec![])]);
        assert_eq!(shared(&[0, 1, 2, 3], 16), [(0..16, vec![0, 1, 2, 3])]);
        assert_eq!(
            shared(&[0, 1, 2, 3, 9, 11], 20),
            [(0..9, vec![0, 1, 2, 3]), (9..20, vec![0, 2])]
        );
    }
}

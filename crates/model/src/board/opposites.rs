//! Which layer something is on once it is turned over.
//!
//! Pairs among the user's own layers are ported from `BOARD::recalcOpposites` in KiCad's `pcbnew/board.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use crate::{Board, Layer, LayerId, LayerKind, Side};

impl Board {
    /// The layer something is on once it is turned over. One that belongs to no side is its own opposite.
    pub fn opposite(&self, layer: LayerId) -> LayerId {
        let Some(l) = self.layers.get(layer.0 as usize) else {
            return layer;
        };
        if matches!(l.kind, LayerKind::Copper(_)) {
            return LayerId(self.copper().count() as u8 - 1 - layer.0);
        }
        let other = match l.name.split_once('.') {
            Some(("F", kind)) => self.layer(&format!("B.{kind}")),
            Some(("B", kind)) => self.layer(&format!("F.{kind}")),
            _ if l.side != Side::Inner => self.opposite_of_user(layer),
            _ => None,
        };
        other.unwrap_or(layer)
    }

    /// Two of the user's own layers belong together when their names do, but for what is before the dot, or
    /// when one follows the other.
    fn opposite_of_user(&self, layer: LayerId) -> Option<LayerId> {
        let own = |(n, l): (usize, &Layer)| {
            let number: u8 = l.name.strip_prefix("User.")?.parse().ok()?;
            (l.side != Side::Inner).then(|| (LayerId(n as u8), number, l.clone()))
        };
        let mut left: Vec<_> = self.layers.iter().enumerate().filter_map(own).collect();
        let kind = |l: &Layer| {
            let name = l.title.as_ref().unwrap_or(&l.name);
            name.split_once('.').map(|(_, kind)| kind.to_owned())
        };
        let mut pairs = vec![];
        let mut first = 0;
        while first < left.len() {
            let (id, _, l) = &left[first];
            let is_other = |(_, _, other): &(_, _, Layer)| {
                other.side != l.side && kind(other).is_some_and(|k| !k.is_empty() && Some(k) == kind(l))
            };
            match left[first + 1..].iter().position(is_other) {
                Some(after) => {
                    pairs.push((*id, left[first + 1 + after].0));
                    left.remove(first + 1 + after);
                    left.remove(first);
                }
                None => first += 1,
            }
        }
        pairs.extend(left.windows(2).filter_map(|two| {
            let [(top, n, a), (bottom, m, b)] = two else {
                return None;
            };
            let named = a.title.is_some() && b.title.is_some();
            (*m == n + 1 && named && (a.side, b.side) == (Side::Top, Side::Bottom)).then_some((*top, *bottom))
        }));
        pairs.into_iter().find_map(|(a, b)| match layer {
            _ if layer == a => Some(b),
            _ if layer == b => Some(a),
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::CopperUse;

    fn opposites(layers: impl Iterator<Item = (&'static str, Side, &'static str)>) -> Vec<u8> {
        let layer = |(name, side, title): (&str, Side, &str)| Layer {
            name: name.into(),
            title: (!title.is_empty()).then(|| title.into()),
            kind: if name.ends_with(".Cu") {
                LayerKind::Copper(CopperUse::Signal)
            } else {
                LayerKind::User
            },
            side,
        };
        let board = Board {
            layers: Arc::new(layers.map(layer).collect()),
            ..Default::default()
        };
        let all = 0..board.layers.len() as u8;
        all.map(|n| board.opposite(LayerId(n)).0).collect()
    }

    #[test]
    fn layers_have_an_opposite() {
        let names = "F.Cu In1.Cu In2.Cu B.Cu F.Mask B.Mask Dwgs.User F.Fab";
        let layers = names.split(' ').map(|name| (name, Side::Inner, ""));
        assert_eq!(opposites(layers), [3, 2, 1, 0, 5, 4, 6, 7]);
    }

    #[test]
    fn layers_of_the_user_pair_up_by_name_and_then_by_place() {
        let layers = [
            ("User.1", Side::Top, "Top.Glue"),
            ("User.2", Side::Bottom, "Under"),
            ("User.3", Side::Bottom, "Bottom.Glue"),
            // These have no names in common, but follow each other.
            ("User.4", Side::Top, "Gold"),
            ("User.5", Side::Bottom, "Carbon"),
            // Without a name of its own a layer belongs to no other.
            ("User.6", Side::Top, ""),
            ("User.7", Side::Bottom, ""),
            ("User.8", Side::Inner, "Notes"),
        ];
        assert_eq!(opposites(layers.into_iter()), [2, 1, 0, 4, 3, 5, 6, 7]);
    }
}

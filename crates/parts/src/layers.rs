//! The layers of a plain board, for footprints that are looked at before they are on any board.

use ecad_model::{CopperUse, Layer, LayerId, LayerKind, Side};

/// The layers of a board with copper on both sides.
pub fn plain_layers() -> Vec<Layer> {
    let layer = |name: String, kind, side| Layer {
        name: name.into(),
        title: None,
        kind,
        side,
    };
    let sides = |name: &'static str, kind| {
        let both = [('F', Side::Top), ('B', Side::Bottom)];
        both.map(|(letter, side)| layer(format!("{letter}.{name}"), kind, side))
    };
    let pairs = [
        ("Cu", LayerKind::Copper(CopperUse::Signal)),
        ("Mask", LayerKind::Mask),
        ("SilkS", LayerKind::Silk),
        ("Paste", LayerKind::Paste),
        ("Adhes", LayerKind::Adhesive),
        ("CrtYd", LayerKind::Courtyard),
        ("Fab", LayerKind::Fab),
    ];
    let mut layers: Vec<_> = pairs.into_iter().flat_map(|(name, kind)| sides(name, kind)).collect();
    layers.push(layer("Edge.Cuts".into(), LayerKind::Edge, Side::Top));
    layers.push(layer("Margin".into(), LayerKind::Margin, Side::Top));
    for name in ["Dwgs.User", "Cmts.User", "Eco1.User", "Eco2.User"] {
        layers.push(layer(name.into(), LayerKind::User, Side::Top));
    }
    layers
}

/// The copper that parts stand on, in [`plain_layers`].
pub const TOP_COPPER: LayerId = LayerId(0);
/// The outline of the board, in [`plain_layers`].
pub const OUTLINE: LayerId = LayerId(14);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_named_layers_are_where_they_are_said_to_be() {
        let layers = plain_layers();
        assert_eq!(&*layers[TOP_COPPER.0 as usize].name, "F.Cu");
        assert_eq!(&*layers[OUTLINE.0 as usize].name, "Edge.Cuts");
    }
}

//! New drawings and texts with the widths and sizes KiCad gives them on each kind of layer, from the `DEFAULT_*`
//! values in KiCad's `include/board_design_settings.h`. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use ecad_model::*;

use super::New;
use super::lettering::is_read_from_below;

/// The width of a line, and the height and stroke of a letter, on a kind of layer.
fn usual(kind: Option<&LayerKind>) -> (Nm, Nm, Nm) {
    let mm = |v: f64| (v * MM as f64).round() as Nm;
    match kind {
        Some(LayerKind::Silk) => (mm(0.1), mm(1.0), mm(0.1)),
        Some(LayerKind::Copper(_)) => (mm(0.2), mm(1.5), mm(0.3)),
        Some(LayerKind::Edge | LayerKind::Courtyard) => (mm(0.05), mm(1.0), mm(0.15)),
        _ => (mm(0.1), mm(1.0), mm(0.15)),
    }
}

impl New {
    /// A drawing on a layer, with the width KiCad gives a line there.
    pub fn drawing(board: &Board, layer: LayerId, kind: ShapeKind, filled: bool) -> Self {
        let fillable = matches!(
            kind,
            ShapeKind::Circle { .. } | ShapeKind::Rect { .. } | ShapeKind::Polygon(_)
        );
        Self::Shape(Shape {
            kind,
            width: usual(board.layers.get(layer.0 as usize).map(|l| &l.kind)).0,
            style: LineStyle::Solid,
            fill: if filled && fillable { Fill::Solid } else { Fill::None },
            layer,
            net: NetId::NONE,
            src: None,
        })
    }

    /// A text on a layer with the size KiCad gives one there, never under the board's own least size and stroke,
    /// mirrored where it is read from below.
    // shortcut: the project's own `defaults` for new text are not read, only its limits; read them when the
    // project settings carry them.
    pub fn text(board: &Board, limits: &MoreLimits, layer: LayerId, at: Point, words: &str) -> Self {
        let (_, height, thickness) = usual(board.layers.get(layer.0 as usize).map(|l| &l.kind));
        let height = height.max(limits.text_height.unwrap_or(0));
        let thickness = thickness.max(limits.text_thickness.unwrap_or(0));
        Self::Text(Text {
            text: words.into(),
            at,
            angle: 0.0,
            style: TextStyle {
                size: (height, height),
                thickness: Some(thickness),
                bold: false,
                italic: false,
                mirrored: is_read_from_below(board, layer),
                h: HAlign::Centre,
                v: VAlign::Middle,
                face: None,
            },
            layer,
            knockout: false,
            outlines: None,
            visible: true,
            room: None,
            src: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_of_layer_has_its_own_sizes() {
        assert_eq!(usual(Some(&LayerKind::Silk)), (100_000, 1_000_000, 100_000));
        assert_eq!(usual(Some(&LayerKind::Edge)).0, 50_000);
        assert_eq!(usual(None), (100_000, 1_000_000, 150_000));
    }

    #[test]
    fn a_new_text_keeps_to_the_boards_least_size() {
        let size = |limits: &MoreLimits| match New::text(&Board::default(), limits, LayerId(0), Point::default(), "A") {
            New::Text(t) => (t.style.size.1, t.style.thickness),
            _ => unreachable!(),
        };
        assert_eq!(size(&MoreLimits::default()), (1_000_000, Some(150_000)));
        let least = MoreLimits {
            text_height: Some(1_200_000),
            text_thickness: Some(200_000),
            ..Default::default()
        };
        assert_eq!(size(&least), (1_200_000, Some(200_000)));
    }
}

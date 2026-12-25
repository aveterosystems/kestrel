//! Texts, on the board and in footprints.

use std::sync::Arc;

use ecad_model::{Nm, Point, Polygon, Text};

use super::reader::{Frame, Reader};
use crate::Node;
use crate::notes::Notes;
use crate::values::{angle, effects, point, points};

/// The size of text whose file does not say.
pub(super) const DEFAULT_TEXT_SIZE: Nm = 1_524_000;

impl<'a> Reader<'a> {
    /// `node` holds the text's place, layer and effects. `value` is what it says.
    pub fn text(&self, node: Node<'a>, value: Arc<str>, frame: &Frame, notes: &mut Notes<'a>) -> Option<Text> {
        let (mut at, mut turned, mut upright) = (Point::ZERO, 0.0, frame.in_footprint);
        let (mut layer, mut knockout, mut hidden) = (None, false, false);
        let (mut style, mut outlines) = (None, None);
        for word in node
            .args()
            .filter(|w| w.is_list() || matches!(w.raw(), b"hide" | b"unlocked"))
        {
            match word.word() {
                b"at" => {
                    at = point(word).unwrap_or_default();
                    turned = angle(word);
                    upright &= !word.has("unlocked");
                }
                b"layer" => {
                    layer = Some(word);
                    knockout = word.has("knockout");
                }
                b"unlocked" => upright &= !word.is_on(),
                b"hide" => hidden = word.is_on(),
                b"effects" => {
                    let effects = effects(Some(word), DEFAULT_TEXT_SIZE, notes);
                    hidden |= effects.hidden;
                    style = Some(effects.style);
                }
                b"render_cache" => outlines = Some(self.outlines(word, frame, notes)),
                _ => notes.unknown(word),
            }
        }
        // A property without effects has no place on the board.
        let layer = self.layers.of_item(layer, node, notes)?;
        Some(Text {
            text: value,
            at,
            angle: if upright {
                upright_angle(turned)
            } else {
                turned.rem_euclid(360.0)
            },
            style: style.unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, notes).style),
            room: None,
            layer,
            knockout,
            outlines,
            visible: !(hidden && frame.in_footprint),
            src: Some(node.id()),
        })
    }

    /// What KiCad worked out for text in an outline font. The file has it in board coordinates.
    pub fn outlines(&self, cache: Node<'a>, frame: &Frame, notes: &mut Notes<'a>) -> Arc<Vec<Polygon>> {
        let mut glyphs = Vec::new();
        for polygon in cache.all("polygon") {
            let mut glyph: Polygon = Vec::new();
            for pts in polygon.all("pts") {
                let ring = points(pts, notes);
                glyph.push(ring.into_iter().map(|p| frame.local(p)).collect());
            }
            glyphs.push(glyph);
        }
        Arc::new(glyphs)
    }
}

/// Turned by half a turn if it would be upside down.
fn upright_angle(angle: f64) -> f64 {
    let angle = angle.rem_euclid(180.0);
    if angle > 90.0 { angle - 180.0 } else { angle }
}

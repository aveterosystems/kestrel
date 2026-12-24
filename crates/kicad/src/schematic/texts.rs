//! Texts, and what holds for every text on a sheet or in a symbol.

use ecad_model::{SchText, TextStyle};

use super::reader::{DEFAULT_TEXT_SIZE, DrawnIn, Reader, words_of};
use crate::Node;
use crate::values::{angle, effects, point};

impl<'a> Reader<'a> {
    /// `angle_unit` is how many degrees one step of its angle is.
    pub fn text(&mut self, node: Node<'a>, drawn_in: DrawnIn, angle_unit: f64) -> Option<SchText> {
        let (mut at, mut turned, mut looks) = (None, 0.0, None);
        for word in node.args().filter(|word| word.is_list()) {
            match word.head() {
                b"at" => {
                    at = point(word);
                    turned = angle(word) * angle_unit;
                }
                b"effects" => looks = Some(effects(Some(word), DEFAULT_TEXT_SIZE, &mut self.notes)),
                _ => self.flag(word),
            }
        }
        let Some(at) = at else {
            self.notes.problem("a text without a place", node);
            return None;
        };
        let looks = looks.unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, &mut self.notes));
        Some(SchText {
            text: self.barred(words_of(node).next()),
            at: drawn_in.place(at),
            angle: level_or_up(turned),
            style: not_mirrored(looks.style),
            // Only texts in symbols can be hidden.
            visible: !(looks.hidden && drawn_in == DrawnIn::Symbol),
            boxed: None,
            src: Some(node.id()),
        })
    }
}

/// Text on a sheet is never drawn as in a mirror, whatever the file says.
pub(super) fn not_mirrored(style: TextStyle) -> TextStyle {
    TextStyle {
        mirrored: false,
        ..style
    }
}

/// Sheets only have level text and text that runs up. Its alignment says which side of its place it is on.
pub(super) fn level_or_up(angle: f64) -> f64 {
    match angle.rem_euclid(360.0) {
        a if a <= 45.0 || a >= 315.0 || (a > 135.0 && a <= 225.0) => 0.0,
        _ => 90.0,
    }
}

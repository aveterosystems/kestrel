//! Properties of symbols, labels and child sheets.

use std::sync::Arc;

use ecad_model::{Point, SchProperty, SchText};

use super::reader::{DEFAULT_TEXT_SIZE, DrawnIn, Reader, STANDARD_PROPERTIES, words_of};
use super::texts::not_mirrored;
use crate::Node;
use crate::values::{angle, effects, point, shared_text};

impl<'a> Reader<'a> {
    pub fn property(&mut self, node: Node<'a>, drawn_in: DrawnIn) -> SchProperty {
        let (mut at, mut turned, mut looks, mut hidden) = (Point::ZERO, 0.0, None, false);
        for word in node.args().filter(|word| word.is_list()) {
            match word.head() {
                b"at" => {
                    at = point(word).unwrap_or_default();
                    turned = angle(word);
                }
                b"effects" => {
                    let effects = effects(Some(word), DEFAULT_TEXT_SIZE, &mut self.notes);
                    hidden |= effects.hidden;
                    looks = Some(effects);
                }
                b"hide" => hidden = word.is_on(),
                b"show_name" => {
                    if word.is_on() {
                        self.notes.left_out(word);
                    }
                }
                _ => self.flag(word),
            }
        }
        let looks = looks.unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, &mut self.notes));
        let mut words = words_of(node);
        let (name, value) = (words.next(), words.next());
        let name = name.map(shared_text).unwrap_or_default();
        let text = match name.eq_ignore_ascii_case("Value") {
            true => self.barred(value),
            false => self.value(value),
        };
        SchProperty {
            // KiCad does not mind the case of its own names.
            name: STANDARD_PROPERTIES
                .into_iter()
                .find(|standard| name.eq_ignore_ascii_case(standard))
                .map_or(name, Arc::from),
            text: SchText {
                text,
                at: drawn_in.place(at),
                angle: turned.rem_euclid(360.0),
                style: not_mirrored(looks.style),
                visible: !hidden,
                boxed: None,
                src: Some(node.id()),
            },
        }
    }
}

//! Pins of symbols.

use std::sync::Arc;

use ecad_model::{Nm, PinDef, PinKind, PinShape};

use super::reader::{DEFAULT_TEXT_SIZE, DrawnIn, Reader};
use crate::Node;
use crate::values::{angle, effects, first_length, point, raw_arg};

impl<'a> Reader<'a> {
    pub fn pin(&mut self, node: Node<'a>) -> Option<PinDef> {
        let (mut at, mut turned, mut length, mut visible) = (None, 0.0, 0, true);
        let mut name = (Arc::default(), DEFAULT_TEXT_SIZE);
        let mut number = name.clone();
        for word in node.args().skip(2) {
            match word.word() {
                b"at" => {
                    at = point(word);
                    turned = angle(word).rem_euclid(360.0);
                }
                b"length" => length = first_length(word).unwrap_or(0),
                b"hide" => visible = !word.is_on(),
                b"name" => name = self.pin_text(word),
                b"number" => number = self.pin_text(word),
                b"alternate" => self.notes.left_out(word),
                _ => self.notes.unknown(word),
            }
        }
        let kind = pin_kind(raw_arg(node, 0)).unwrap_or_else(|| {
            self.notes.problem("a pin of an unknown kind", node);
            PinKind::Unspecified
        });
        let shape = pin_shape(raw_arg(node, 1)).unwrap_or_else(|| {
            self.notes.problem("a pin of an unknown shape", node);
            PinShape::Line
        });
        let Some(at) = at else {
            self.notes.problem("a pin without a place", node);
            return None;
        };
        Some(PinDef {
            kind,
            shape,
            at: DrawnIn::Symbol.place(at),
            angle: turned,
            length,
            name: name.0,
            number: number.0,
            name_size: name.1,
            number_size: number.1,
            visible,
        })
    }

    /// A pin's name or number, and how high its letters are.
    fn pin_text(&mut self, node: Node<'a>) -> (Arc<str>, Nm) {
        let looks = effects(node.get("effects"), DEFAULT_TEXT_SIZE, &mut self.notes);
        (self.barred(node.arg(0)), looks.style.size.1)
    }
}

/// The words for what a pin does.
pub(super) fn pin_kind(word: &[u8]) -> Option<PinKind> {
    Some(match word {
        b"input" => PinKind::Input,
        b"output" => PinKind::Output,
        b"bidirectional" => PinKind::Bidirectional,
        b"tri_state" => PinKind::TriState,
        b"passive" => PinKind::Passive,
        b"free" => PinKind::Free,
        b"unspecified" => PinKind::Unspecified,
        b"power_in" => PinKind::PowerIn,
        b"power_out" => PinKind::PowerOut,
        b"open_collector" => PinKind::OpenCollector,
        b"open_emitter" => PinKind::OpenEmitter,
        b"no_connect" | b"unconnected" => PinKind::NoConnect,
        _ => return None,
    })
}

/// The words for how a pin is drawn.
pub(super) fn pin_shape(word: &[u8]) -> Option<PinShape> {
    Some(match word {
        b"line" => PinShape::Line,
        b"inverted" => PinShape::Inverted,
        b"clock" => PinShape::Clock,
        b"inverted_clock" => PinShape::InvertedClock,
        b"input_low" => PinShape::InputLow,
        b"clock_low" => PinShape::ClockLow,
        b"output_low" => PinShape::OutputLow,
        b"edge_clock_high" => PinShape::EdgeClockHigh,
        b"non_logic" => PinShape::NonLogic,
        _ => return None,
    })
}

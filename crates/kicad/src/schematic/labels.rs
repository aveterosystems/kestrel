//! Labels, net class flags and the pins of child sheets.

use ecad_model::{Label, LabelKind, PortShape, Property, SchText};

use super::reader::{DEFAULT_TEXT_SIZE, DrawnIn, Reader};
use super::texts::{level_or_up, not_mirrored};
use crate::Node;
use crate::values::{angle, effects, point};

impl<'a> Reader<'a> {
    /// `texts` gets the visible properties, since the model keeps no place for them on a label.
    pub fn label(&mut self, node: Node<'a>, texts: &mut Vec<SchText>) -> Option<Label> {
        let (mut at, mut turned, mut looks, mut shape) = (None, 0.0, None, PortShape::Passive);
        let mut properties = Vec::new();
        let is_flag = matches!(node.head(), b"directive_label" | b"netclass_flag");
        for word in node.args().skip(1) {
            match word.word() {
                b"at" => {
                    at = point(word);
                    turned = angle(word);
                }
                b"effects" => looks = Some(effects(Some(word), DEFAULT_TEXT_SIZE, &mut self.notes)),
                b"shape" if is_flag => self.notes.approximate("the shape of a net class flag", word),
                b"shape" => shape = self.port_shape(word.arg(0), node),
                b"length" => self.notes.approximate("the length of a net class flag", word),
                b"property" => {
                    let property = self.property(word, DrawnIn::Sheet);
                    properties.push(Property {
                        name: property.name,
                        value: property.text.text.clone(),
                        text: None,
                    });
                    if property.text.visible && !property.text.text.is_empty() {
                        texts.push(property.text);
                    }
                }
                b"iref" => {}
                _ => self.flag(word),
            }
        }
        let Some(at) = at else {
            self.notes.problem("a label without a place", node);
            return None;
        };
        let looks = looks.unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, &mut self.notes));
        Some(Label {
            kind: match node.head() {
                b"label" => LabelKind::Local,
                b"global_label" => LabelKind::Global(shape),
                b"hierarchical_label" => LabelKind::Hierarchical(shape),
                _ => LabelKind::Directive,
            },
            text: self.barred(node.arg(0)),
            at,
            angle: level_or_up(turned),
            style: not_mirrored(looks.style),
            properties,
            src: Some(node.id()),
        })
    }

    pub fn sheet_pin(&mut self, node: Node<'a>) -> Option<Label> {
        let place = node.get("at");
        let Some(at) = place.and_then(point) else {
            self.notes.problem("a sheet pin without a place", node);
            return None;
        };
        let looks = effects(node.get("effects"), DEFAULT_TEXT_SIZE, &mut self.notes);
        Some(Label {
            kind: LabelKind::Hierarchical(self.port_shape(node.arg(1), node)),
            text: self.barred(node.arg(0)),
            at,
            angle: level_or_up(place.map_or(0.0, angle)),
            style: not_mirrored(looks.style),
            properties: Vec::new(),
            src: Some(node.id()),
        })
    }

    fn port_shape(&mut self, word: Option<Node<'a>>, node: Node<'a>) -> PortShape {
        match word.map_or(&b""[..], Node::raw) {
            b"input" => PortShape::Input,
            b"output" => PortShape::Output,
            b"bidirectional" => PortShape::Bidirectional,
            b"tri_state" => PortShape::TriState,
            b"passive" => PortShape::Passive,
            _ => {
                self.notes.problem("a label of an unknown shape", node);
                PortShape::Passive
            }
        }
    }
}

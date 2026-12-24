//! Labels, net class flags and the pins of child sheets.

use ecad_model::*;

use super::super::fragment::Fragment;
use super::UNSAVED;
use super::looks::put;
use super::words::Words;
use crate::{Error, Node, length, number, quote};

fn port_shape(kind: LabelKind) -> Option<&'static str> {
    let (LabelKind::Global(shape) | LabelKind::Hierarchical(shape)) = kind else {
        return None;
    };
    Some(match shape {
        PortShape::Input => "input",
        PortShape::Output => "output",
        PortShape::Bidirectional => "bidirectional",
        PortShape::TriState => "tri_state",
        PortShape::Passive => "passive",
    })
}

/// Files say which way a label runs from its place, and not only whether it runs up.
fn way(label: &Label) -> f64 {
    let back = if label.style.h == HAlign::Right { 180.0 } else { 0.0 };
    label.angle + back
}

/// The side of its sheet that a pin is on, as an angle.
fn side(pin: &Label, sheet: &ChildSheet) -> f64 {
    match pin.at {
        p if p.x == sheet.at.x => 180.0,
        p if p.x == sheet.at.x + sheet.size.0 => 0.0,
        p if p.y == sheet.at.y => 90.0,
        _ => 270.0,
    }
}

impl Words {
    pub fn label(self, label: &Label, uuid: &str) -> String {
        let (head, more) = match (label.kind, port_shape(label.kind)) {
            (LabelKind::Global(_), Some(shape)) => ("global_label", format!(" (shape {shape})")),
            (LabelKind::Hierarchical(_), Some(shape)) => ("hierarchical_label", format!(" (shape {shape})")),
            (LabelKind::Directive, _) => ("netclass_flag", " (length 2.54) (shape round)".into()),
            _ => ("label", String::new()),
        };
        let place = format!(
            "(at {} {} {})",
            length(label.at.x),
            length(label.at.y),
            number(way(label))
        );
        let fields = label.properties.iter().enumerate();
        let fields: String = fields.map(|(n, p)| format!(" {}", self.field(p, None, n))).collect();
        let (text, effects) = (quote(&self.value(&label.text)), self.effects(&label.style, false));
        format!("({head} {text}{more} {place} {effects} {}{fields})", self.uuid(uuid))
    }

    pub fn change_label(self, f: &mut Fragment, node: Node, old: &Label, new: &Label) -> Result<(), Error> {
        if std::mem::discriminant(&old.kind) != std::mem::discriminant(&new.kind) {
            return Err(UNSAVED);
        }
        if old.kind != new.kind {
            let shape = port_shape(new.kind).map(|shape| format!("(shape {shape})"));
            put(f, node, "shape", &[], shape.as_deref())?;
        }
        self.change_words(f, node, (&old.text, &new.text), new.at)?;
        if way(old) != way(new) {
            f.angle(node.get("at").ok_or(UNSAVED)?, way(new))?;
        }
        self.restyle(f, node, &old.style, &new.style)?;
        self.change_fields(f, node, (&old.properties, &new.properties), (None, None))
    }

    /// What a label or text says, which is the first thing in it, and where it is.
    pub fn change_words(
        self,
        f: &mut Fragment,
        node: Node,
        (old, new): (&str, &str),
        place: Point,
    ) -> Result<(), Error> {
        if old != new {
            f.replace(node.arg(0).ok_or(UNSAVED)?, &quote(&self.value(new)))?;
        }
        f.point(node.get("at").ok_or(UNSAVED)?, place)
    }

    pub fn sheet_pin(self, pin: &Label, sheet: &ChildSheet, uuid: &str) -> String {
        let shape = port_shape(pin.kind).unwrap_or("passive");
        let place = format!("(at {} {} {})", length(pin.at.x), length(pin.at.y), side(pin, sheet));
        let (name, effects) = (quote(&self.value(&pin.text)), self.effects(&pin.style, false));
        format!("(pin {name} {shape} {place} {} {effects})", self.uuid(uuid))
    }

    pub fn change_sheet_pin(
        self,
        f: &mut Fragment,
        node: Node,
        (old, new): (&Label, &Label),
        (was_on, is_on): (&ChildSheet, &ChildSheet),
    ) -> Result<(), Error> {
        if old.kind != new.kind {
            f.replace(node.arg(1).ok_or(UNSAVED)?, port_shape(new.kind).ok_or(UNSAVED)?)?;
        }
        self.change_words(f, node, (&old.text, &new.text), new.at)?;
        if side(old, was_on) != side(new, is_on) {
            f.angle(node.get("at").ok_or(UNSAVED)?, side(new, is_on))?;
        }
        self.restyle(f, node, &old.style, &new.style)
    }
}

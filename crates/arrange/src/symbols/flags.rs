//! What stands for the name of a net: labels, and the symbols of supplies.

use std::sync::Arc;

use ecad_model::*;

use super::body::{Body, stand_in};
use super::outline::ROOM;
use super::texts::{SIZE, extent, letters};
use crate::squares::Way;

/// How a net is named on the sheet.
#[derive(Clone, Debug)]
pub(crate) enum Flag {
    /// The symbol of a supply, whose value is the name.
    Supply(Arc<SymbolDef>),
    Label(LabelKind),
}

/// A flag somewhere on the sheet.
#[derive(Clone, Debug)]
pub(crate) struct Mark {
    pub net: usize,
    /// Where it joins a wire or a pin.
    pub at: Point,
    /// Where it reaches from there.
    pub way: Way,
}

impl Flag {
    /// The ways it may reach from the place where it joins. IEC 61082-1 draws higher supplies above lower ones, so
    /// supplies point up and grounds down, as their symbols do in the library.
    pub fn ways(&self) -> Vec<Way> {
        match self {
            Self::Supply(def) => vec![supply_pin(def).map_or(Way::Up, |(_, way)| way.back())],
            Self::Label(_) => Way::ALL.to_vec(),
        }
    }

    /// Whether its text stands on a wire, and not behind the end of one.
    pub fn is_on_its_wire(&self) -> bool {
        matches!(self, Self::Label(LabelKind::Local))
    }

    /// The room it takes at a place, with the name it shows.
    pub fn rooms(&self, name: &str, at: Point, way: Way) -> Vec<Rect> {
        match self {
            Self::Supply(def) => {
                let place = self.place(at);
                let body = Body::of(&stand_in(place, 0.0, Mirror::None, 1), def, 1);
                let value = value_of(def).map(|text| {
                    let text = &text.text;
                    let room = extent(name, text.at + place, text.angle, &text.style);
                    let more = Point::new(ROOM, ROOM / 2);
                    Rect {
                        min: room.min - more,
                        max: room.max + more,
                    }
                });
                [body.whole()].into_iter().chain(value).collect()
            }
            Self::Label(kind) => vec![label_room(&label_of(*kind, name, at, way))],
        }
    }

    /// Where the symbol of a supply stands when its pin is at a place.
    pub fn place(&self, at: Point) -> Point {
        match self {
            Self::Supply(def) => at - supply_pin(def).map_or(Point::ZERO, |(pin, _)| pin),
            Self::Label(_) => at,
        }
    }
}

/// The value of a supply's symbol, where its library draws it.
pub(super) fn value_of(def: &SymbolDef) -> Option<&SchProperty> {
    def.properties.iter().find(|p| &*p.name == "Value" && p.text.visible)
}

/// The place of the only pin that a supply has, and which way a wire leads from it.
fn supply_pin(def: &SymbolDef) -> Option<(Point, Way)> {
    let body = Body::of(&stand_in(Point::ZERO, 0.0, Mirror::None, 1), def, 1);
    body.pins.first().map(|pin| (pin.at, pin.way))
}

/// A label that reaches from a place, away from the wire or pin that it is on.
pub(crate) fn label_of(kind: LabelKind, text: &str, at: Point, way: Way) -> Label {
    let (angle, h) = match way {
        Way::Right => (0.0, HAlign::Left),
        Way::Left => (0.0, HAlign::Right),
        Way::Up => (90.0, HAlign::Left),
        Way::Down => (90.0, HAlign::Right),
    };
    let v = match kind {
        LabelKind::Local => VAlign::Bottom,
        _ => VAlign::Middle,
    };
    Label {
        kind,
        text: text.into(),
        at,
        angle,
        style: letters(SIZE, h, v),
        properties: Vec::new(),
        src: None,
    }
}

/// The room of a label, with the outline of one that reaches further than the sheet.
pub(crate) fn label_room(label: &Label) -> Rect {
    let size = label.style.size.1;
    // A little above its line, or behind the point of its outline.
    let (along, above) = match label.kind {
        LabelKind::Local => (0, size / 4),
        LabelKind::Global(_) => (size * 5 / 4, 0),
        LabelKind::Hierarchical(_) => (size * 5 / 4, 0),
        LabelKind::Directive => (0, 0),
    };
    let along = if label.style.h == HAlign::Right { -along } else { along };
    let at = label.at + Point::new(along, -above).rotated(label.angle);
    let text = extent(&label.text, at, label.angle, &label.style);
    let mut room = text.union(Rect::around([label.at]));
    if matches!(label.kind, LabelKind::Global(_)) {
        // Its outline is higher, but two of them on neighbouring pins only just touch.
        let more = Point::new(size * 5 / 8, size / 8).rotated(label.angle);
        let more = Point::new(more.x.abs(), more.y.abs());
        room = room.union(Rect {
            min: text.min - more,
            max: text.max + more,
        });
        // It begins at the point, not behind it.
        let far = Point::new(if label.style.h == HAlign::Right { MM } else { -MM }, 0).rotated(label.angle);
        match Way::towards(far) {
            Way::Right => room.max.x = label.at.x,
            Way::Left => room.min.x = label.at.x,
            Way::Down => room.max.y = label.at.y,
            Way::Up => room.min.y = label.at.y,
        }
    }
    room
}

//! How a part stands on the board, in figures: how far it reaches, where its pin 1 is, and which way a connector opens
//! with the line that the edge of the board belongs on.

use ecad_edit::{Item, body};
use ecad_model::{Board, LayerKind, Nm, Point, Rect, Shape};
use ecad_needs::is_connector;
use ecad_rules::shape::pad_centre;

use crate::{kinds::placing::facing, words::mm};

/// See the [module](self).
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    /// The box round its pads and drawings.
    pub reach: Rect,
    /// The name and place of its first pad.
    pub pin_one: Option<(String, Point)>,
    /// For a connector whose footprint shows it.
    pub opening: Option<Opening>,
    /// The box round what it draws of the edge of the board itself, as a card edge does.
    pub own_edge: Option<Rect>,
}

/// Where a connector opens.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    /// In degrees anticlockwise from the right.
    pub way: f64,
    /// Where the line is that its footprint marks as the edge of the board, and how far its body goes over that.
    pub edge: Option<(Point, Nm)>,
}

impl Standing {
    /// `None` when there is no such part.
    pub fn of(board: &Board, part: u32) -> Option<Self> {
        let footprint = board.footprints.get(part as usize)?;
        let numbered = footprint.pads.iter().filter(|pad| !pad.number.is_empty());
        let first = ["1", "A1"]
            .into_iter()
            .find_map(|name| numbered.clone().find(|pad| &*pad.number == name));
        let is_edge = |shape: &&Shape| {
            let layer = board.layers.get(shape.layer.0 as usize);
            layer.is_some_and(|layer| layer.kind == LayerKind::Edge)
        };
        let drawn: Vec<Point> = footprint
            .shapes
            .iter()
            .filter(is_edge)
            .flat_map(|shape| {
                let own = Board {
                    shapes: vec![shape.clone()].into(),
                    ..Board::default()
                };
                let area = body(&own, Item::Shape(0));
                [area.min, area.max].map(|corner| footprint.place.apply(corner))
            })
            .collect();
        let facing = is_connector(footprint.reference()).then(|| facing(board, footprint));
        let opening = facing.filter(|facing| facing.opens).map(|facing| {
            let way = (facing.angle + footprint.place.angle).rem_euclid(360.0);
            let (sin, cos) = way.to_radians().sin_cos();
            let on_edge = |out: Nm| {
                let out = out as f64;
                footprint.place.at + Point::new((out * cos).round() as Nm, (-out * sin).round() as Nm)
            };
            Opening {
                way,
                edge: facing.edge.map(|edge| (on_edge(edge), facing.overhang)),
            }
        });
        Some(Self {
            reach: body(board, Item::Footprint(part)),
            pin_one: first.map(|pad| (pad.number.to_string(), pad_centre(pad, &footprint.place))),
            opening,
            own_edge: (!drawn.is_empty()).then(|| Rect::around(drawn)),
        })
    }

    /// Such as "Reaches x 100 to 108.9 mm, y 95.2 to 104.8 mm. Pin A1 at x 108.1 mm, y 96.8 mm. Opens to the left. Its
    /// edge line is at x 101.3 mm, and 1.3 mm of it go over that."
    pub fn in_words(&self) -> String {
        let span = |from: Nm, to: Nm| format!("{} to {}", mm(from).trim_end_matches(" mm"), mm(to));
        let area = |area: Rect| format!("x {}, y {}", span(area.min.x, area.max.x), span(area.min.y, area.max.y));
        let mut said = format!("Reaches {}.", area(self.reach));
        if let Some((name, at)) = &self.pin_one {
            said += &format!(" Pin {name} at x {}, y {}.", mm(at.x), mm(at.y));
        }
        if let Some(opening) = &self.opening {
            said += &format!(" Opens to {}.", opening.to());
            if let Some((axis, at, over)) = opening.edge_line() {
                let (at, over) = (mm(at), mm(over));
                said += &format!(" Its edge line is at {axis} {at}, and {over} of it go over that.");
            }
        }
        if let Some(edge) = self.own_edge {
            said += &format!(" It draws a board edge of its own: {}.", area(edge));
        }
        said
    }
}

impl Opening {
    /// Such as "the left" or "30°".
    pub fn to(&self) -> String {
        match self.way.round() as i64 % 360 {
            0 => "the right".into(),
            90 => "the top".into(),
            180 => "the left".into(),
            270 => "the bottom".into(),
            way => format!("{way}°"),
        }
    }

    /// The axis that the edge line is across, where on it, and how far the body goes over it. `None` when nothing marks
    /// it, or it isn't upright or level.
    pub fn edge_line(&self) -> Option<(&'static str, Nm, Nm)> {
        let (at, over) = self.edge?;
        match self.way.round() as i64 % 180 {
            0 => Some(("x", at.x, over)),
            90 => Some(("y", at.y, over)),
            _ => None,
        }
    }
}

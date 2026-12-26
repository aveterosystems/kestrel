//! The names of the pins that an edge runs between, over the board while the edge is on it.

use ecad_model::{LayerId, Point};
use gpui::{App, Bounds, Corners, Hsla, Pixels, Window, fill, point, px, size};

use crate::{simulate::drawn_text::write, theme::Theme, workspace::Workspace};

/// Interface pixels of a letter in a label, and across the dot at the pin.
const LETTER: f32 = 6.2;
const DOT: f32 = 9.;

pub(super) struct PinLabel {
    layer: LayerId,
    at: Point,
    name: String,
    ground: Hsla,
}

impl Workspace {
    /// A pin of the route, with its number only where a part has more than one on the line.
    pub(in crate::simulate) fn pin_name(&self, pin: usize) -> String {
        let Some(route) = self.route() else {
            return String::new();
        };
        let Some(at) = route.pins.get(pin) else {
            return String::new();
        };
        let part = self.part_reference(at.part);
        if route.pins.iter().filter(|other| other.part == at.part).count() < 2 {
            return part;
        }
        format!("{part}.{}", self.design.board.footprints[at.part].pads[at.pad].number)
    }

    /// The colours of the driver and of the receiver, in the chart as on the board.
    pub(in crate::simulate) fn trace_colours(&self) -> [Hsla; 2] {
        [self.theme.link, self.theme.warn]
    }

    /// The driver first, then the receiver in the chart, then all others. Nothing while the board shows no edge.
    pub(super) fn pin_labels(&self, seen: &[LayerId]) -> Vec<PinLabel> {
        let Some(course) = self.edge_on_board() else {
            return vec![];
        };
        let receiver = self.simulation.lines.running.receiver().map(|r| r.0);
        let [driver_colour, receiver_colour] = self.trace_colours();
        let label = |pin: usize| {
            let at = &course.route.pins[pin];
            let pads = &self.design.board.footprints[at.part].pads;
            let layer = seen.iter().copied().find(|l| pads[at.pad].layers.contains(*l))?;
            let name = self.pin_name(pin);
            let (name, ground) = match pin {
                pin if pin == course.wiring.driver => (format!("{name} drives"), driver_colour),
                pin if Some(pin) == receiver => (name, receiver_colour),
                _ => (name, self.theme.ink2),
            };
            Some(PinLabel {
                layer,
                at: at.at,
                name,
                ground,
            })
        };
        let first = [Some(course.wiring.driver), receiver];
        let others = course
            .played
            .joined
            .iter()
            .copied()
            .filter(|pin| !first.contains(&Some(*pin)));
        first.into_iter().flatten().chain(others).filter_map(label).collect()
    }
}

pub(super) fn draw(
    labels: &[PinLabel],
    to: impl Fn(Point, LayerId, &App) -> Option<gpui::Point<Pixels>>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let mut taken: Vec<Bounds<Pixels>> = vec![];
    for label in labels {
        let Some(at) = to(label.at, label.layer, cx) else {
            continue;
        };
        for (across, ink) in [(DOT + 4., theme.ground), (DOT, label.ground)] {
            let dot = Bounds::centered_at(at, size(px(across), px(across)));
            window.paint_quad(fill(dot, ink).corner_radii(px(across / 2.)));
        }
        let wide = label.name.chars().count() as f32 * LETTER + 12.;
        let middle = at + point(px(DOT / 2. + 6. + wide / 2.), px(0.));
        let place = Bounds::centered_at(middle, size(px(wide), px(18.)));
        // The one that matters more keeps its name. The other shows once there is room.
        if taken.iter().any(|t| t.intersects(&place)) {
            continue;
        }
        taken.push(place);
        window.paint_quad(fill(place, label.ground).corner_radii(Corners::all(px(9.))));
        write(&label.name, middle, 11.5, theme.ground, window, cx);
    }
}

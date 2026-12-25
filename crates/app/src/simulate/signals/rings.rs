//! Rings round the vias where a signal loses a part of its edge, each with how much that is at most.

use ecad_model::{LayerId, Point};
use ecad_sim::signals::{LayerChange, Signal};
use gpui::{App, Bounds, Corners, Pixels, Window, fill, point, px, size};

use crate::{
    simulate::{drawn_text::write, signals::Scope},
    theme::Theme,
    workspace::Workspace,
};

/// Interface pixels across a ring, and of a letter in its label.
const RING: f32 = 15.;
const LETTER: f32 = 5.8;

pub(super) struct Ring {
    layer: LayerId,
    at: Point,
    label: String,
}

impl Workspace {
    /// One for each layer change in the panel's list, or for those of the one signal that is looked at. The worst
    /// come first.
    pub(super) fn rings(&self, seen: &[LayerId]) -> Vec<Ring> {
        let ring = |(_, change): &(Signal, LayerChange)| {
            // It shows with either of its layers, as the via does.
            let layer = change.layers.into_iter().find(|l| seen.contains(l))?;
            let most = change.lost.ok()?.most * 100.;
            Some(Ring {
                layer,
                at: change.at,
                label: if most < 10. {
                    format!("{most:.1} %")
                } else {
                    format!("{most:.0} %")
                },
            })
        };
        let lines = &self.simulation.lines;
        match lines.scope {
            Scope::Board => self.listed_changes().iter().filter_map(ring).collect(),
            Scope::Line => {
                let own = lines.review.worst.iter().filter(|w| Some(w.0) == lines.chosen);
                own.filter_map(ring).collect()
            }
        }
    }
}

pub(super) fn draw(
    rings: &[Ring],
    to: impl Fn(Point, LayerId, &App) -> Option<gpui::Point<Pixels>>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let mut taken: Vec<Bounds<Pixels>> = vec![];
    for ring in rings {
        let Some(at) = to(ring.at, ring.layer, cx) else {
            continue;
        };
        for (across, wide, ink) in [(RING + 1.5, 4.5, theme.ground), (RING, 2., theme.warn)] {
            let round = Bounds::centered_at(at, size(px(across), px(across)));
            let quad = fill(round, gpui::transparent_black()).corner_radii(px(across / 2.));
            window.paint_quad(quad.border_widths(px(wide)).border_color(ink));
        }
        let wide = ring.label.chars().count() as f32 * LETTER + 10.;
        let middle = at + point(px(RING / 2. + 4. + wide / 2.), px(0.));
        let label = Bounds::centered_at(middle, size(px(wide), px(17.)));
        // The worse one keeps its label. The other shows once there is room.
        if taken.iter().any(|t| t.intersects(&label)) {
            continue;
        }
        taken.push(label);
        window.paint_quad(fill(label, theme.warn).corner_radii(Corners::all(px(8.5))));
        write(&ring.label, middle, 11., theme.ground, window, cx);
    }
}

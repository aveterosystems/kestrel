//! Rings round the vias where a signal loses a part of its edge, each with how much that is at most.

use ecad_model::{LayerId, Point};
use ecad_sim::signals::{LayerChange, Signal};
use gpui::{App, Bounds, Corners, Hsla, Pixels, Window, fill, point, px, size};

use crate::{simulate::signals::Scope, theme::Theme, widgets::write, workspace::Workspace};

/// Interface pixels across a ring, and of a letter in its label.
const RING: f32 = 15.;
const LETTER: f32 = 5.8;

pub(in crate::simulate) struct Ring {
    pub layer: LayerId,
    pub at: Point,
    /// How far above its layer it is in 3D, in nanometres.
    pub over: f64,
    pub label: String,
    pub ink: Hsla,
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
                over: 0.,
                label: if most < 10. {
                    format!("{most:.1} %")
                } else {
                    format!("{most:.0} %")
                },
                ink: self.theme.warn,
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
    to: impl Fn(&Ring, &App) -> Option<gpui::Point<Pixels>>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let seen = rings.iter().filter_map(|ring| Some((ring, to(ring, cx)?)));
    let seen: Vec<_> = seen.collect();
    let around = |at| Bounds::centered_at(at, size(px(RING), px(RING)));
    let mut taken: Vec<Bounds<Pixels>> = seen.iter().map(|(_, at)| around(*at)).collect();
    for (ring, at) in seen {
        for (across, wide, ink) in [(RING + 1.5, 4.5, theme.ground), (RING, 2., ring.ink)] {
            let round = Bounds::centered_at(at, size(px(across), px(across)));
            let quad = fill(round, gpui::transparent_black()).corner_radii(px(across / 2.));
            window.paint_quad(quad.border_widths(px(wide)).border_color(ink));
        }
        let wide = ring.label.chars().count() as f32 * LETTER + 10.;
        let away = px(RING / 2. + 4. + wide / 2.);
        let sides = [away, -away].map(|x| Bounds::centered_at(at + point(x, px(0.)), size(px(wide), px(17.))));
        // No label lies on a ring or on the label of a worse one. It goes to the left, or shows once there is room.
        let is_free = |label: &Bounds<Pixels>| !taken.iter().any(|t| t.intersects(label));
        let Some(label) = sides.into_iter().find(is_free) else {
            continue;
        };
        taken.push(label);
        window.paint_quad(fill(label, ring.ink).corner_radii(Corners::all(px(8.5))));
        write(&ring.label, label.center(), 11., theme.ground, window, cx);
    }
}

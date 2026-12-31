//! What is drawn over the painted tracks: places without a whole way back, the worst places by their number in the
//! panel, and where the line is cut across.

use ecad_model::{LayerId, Point};
use ecad_sim::impedance::{Piece, Return};
use gpui::{
    AnyElement, App, Bounds, Context, Div, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Styled, Window,
    canvas, div, fill, point, px, size,
};

use crate::{
    drawings::{DrawingId, shows::OtherLayers},
    simulate::{
        ResultKind,
        panel::FEW,
        signals::{Place, Scope, judge::middle, pins, rings},
    },
    theme::Theme,
    widgets::write,
    workspace::{View, Workspace},
};

/// Interface pixels of a badge with a number.
const BADGE: f32 = 17.;

/// How a way back that is not whole is drawn. The dashes differ as much as the colours do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(in crate::simulate) enum Stroke {
    Missing,
    Partial,
    /// The way that a current goes instead.
    Round,
}

impl Stroke {
    /// Pixels wide, the dashes and the colour. No dashes make a whole line.
    fn stroke(self, theme: &Theme) -> (f32, [f32; 2], Hsla) {
        match self {
            Self::Missing => (3., [7., 4.], theme.err),
            Self::Partial => (2.2, [2.2, 3.6], theme.ink),
            Self::Round => (2.2, [0., 0.], theme.act),
        }
    }
}

/// Everything to draw, on the board and not yet on the screen.
#[derive(Default)]
pub(in crate::simulate) struct Marks {
    pub(in crate::simulate) lines: Vec<(Stroke, LayerId, Vec<Point>)>,
    /// The number a place has in the list, the worst first.
    pub(in crate::simulate) places: Vec<(LayerId, Point)>,
    /// Both ends of the cut across the line.
    cut: Option<(LayerId, [Point; 2])>,
}

impl Workspace {
    /// Marks over the drawing that shows the board.
    pub(crate) fn result_marks(&self, drawing: DrawingId, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.view != View::Simulate {
            return None;
        }
        let seen: Vec<LayerId> = self.layers_on_show();
        let (marks, rings, labels) = match self.result_kind {
            ResultKind::Signals => self.signal_marks(&seen),
            ResultKind::Ground => (self.ground_marks(), vec![], vec![]),
            ResultKind::Loops => (Marks::default(), self.loop_rings(&seen), vec![]),
            ResultKind::Network => (Marks::default(), self.network_rings(&seen), vec![]),
            ResultKind::Emissions => (Marks::default(), self.emission_rings(&seen), vec![]),
            _ => return None,
        };
        let theme = self.theme.clone();
        let (flat, solid) = (self.board_canvas.clone(), self.board_3d.canvas.clone());
        // Fades in with the board.
        let part = if drawing == DrawingId::Solid {
            solid.read(cx).drawer().opacity()
        } else {
            1.
        };
        let drawn = canvas(
            |_, _, _| {},
            move |bounds, (), window, cx| {
                // The board has moved to where it is in this picture by now, as it is drawn first.
                let above = |at: Point, layer: LayerId, over: f64, cx: &App| -> Option<gpui::Point<Pixels>> {
                    let [x, y] = if drawing == DrawingId::Solid {
                        solid.read(cx).drawer().on_canvas(at, layer, over)?
                    } else {
                        let eye = &flat.read(cx).drawer().eye;
                        if eye.turned().is_some() || !seen.contains(&layer) {
                            return None;
                        }
                        eye.on_canvas(at)
                    };
                    Some(bounds.origin + point(px(x as f32), px(y as f32)))
                };
                let to = |at: Point, layer: LayerId, cx: &App| above(at, layer, 0., cx);
                draw(&marks, to, &theme, window, cx);
                let ring = |ring: &rings::Ring, cx: &App| above(ring.at, ring.layer, ring.over, cx);
                rings::draw(&rings, ring, &theme, window, cx);
                pins::draw(&labels, to, &theme, window, cx);
            },
        );
        Some(
            div()
                .absolute()
                .inset_0()
                .opacity(part)
                .child(drawn.size_full())
                .into_any_element(),
        )
    }

    fn signal_marks(&self, seen: &[LayerId]) -> (Marks, Vec<rings::Ring>, Vec<pins::PinLabel>) {
        // The voltage of an edge is hard to see under anything else.
        let is_running = self.edge_on_board().is_some();
        let marks = match self.simulation.lines.scope {
            Scope::Line if !is_running => self.marks().unwrap_or_default(),
            _ => Marks::default(),
        };
        let rings = if is_running { vec![] } else { self.rings(seen) };
        (marks, rings, self.pin_labels(seen))
    }

    /// Copper layers that show on the flat board.
    fn layers_on_show(&self) -> Vec<LayerId> {
        let shows = &self.board_shows;
        let only = shows.others == OtherLayers::Hide;
        let copper = self.design.facts.copper.iter().enumerate();
        copper
            .filter(|(i, _)| *i == shows.layer || !only && shows.seen.get(*i).copied().unwrap_or(true))
            .map(|(_, l)| *l)
            .collect()
    }

    fn marks(&self) -> Option<Marks> {
        let lines = &self.simulation.lines;
        let found = lines.found.as_ref()?;
        let mut broken: Vec<(Stroke, LayerId, Vec<Point>)> = vec![];
        for p in found.along.iter().flat_map(|a| &a.1.pieces) {
            let how = match p.path {
                Return::Missing => Stroke::Missing,
                Return::Partial => Stroke::Partial,
                _ => continue,
            };
            match broken.last_mut() {
                // One line, so that the dashes go on evenly.
                Some((last, layer, points)) if (*last, *layer) == (how, p.layer) && points.last() == Some(&p.from) => {
                    points.push(p.to);
                }
                _ => broken.push((how, p.layer, vec![p.from, p.to])),
            }
        }
        Some(Marks {
            lines: broken,
            places: self.listed_places().iter().map(|p| (p.piece.layer, p.at())).collect(),
            cut: lines.look.as_ref().map(|l| (l.piece.layer, across(&l.piece))),
        })
    }

    /// The worst places that the panel lists now.
    pub(in crate::simulate) fn listed_places(&self) -> &[Place] {
        let all = &self.simulation.lines.judged.places;
        let count = if self.simulation.all.contains("places") {
            all.len()
        } else {
            FEW
        };
        &all[..count.min(all.len())]
    }

    /// What the lines over the tracks mean, if there are any.
    pub(in crate::simulate) fn marks_legend(&self) -> Vec<Div> {
        let judged = &self.simulation.lines.judged;
        if self.result_kind == ResultKind::Ground && self.shows_way_back() {
            return vec![
                self.line_sample(Stroke::Missing, "No ground beneath"),
                self.line_sample(Stroke::Round, "Way back"),
            ];
        }
        if self.result_kind != ResultKind::Signals
            || self.simulation.lines.scope == Scope::Board
            || self.edge_on_board().is_some()
        {
            return vec![];
        }
        let missing = (judged.missing > 0.).then(|| self.line_sample(Stroke::Missing, "No return path"));
        let partial = (judged.partial > 0.).then(|| self.line_sample(Stroke::Partial, "Partial return path"));
        missing.into_iter().chain(partial).collect()
    }

    /// One line of the legend.
    fn line_sample(&self, how: Stroke, name: &'static str) -> Div {
        let theme = self.theme.clone();
        let sample = canvas(
            |_, _, _| {},
            move |b, (), window, _| {
                let y = b.center().y;
                dashed(&[point(b.left(), y), point(b.right(), y)], how, &theme, window);
            },
        );
        div()
            .flex()
            .items_center()
            .gap(px(7.))
            .child(sample.w(px(22.)).h(px(10.)))
            .child(name)
    }
}

/// The ends of a short line across the middle of a piece.
fn across(piece: &Piece) -> [Point; 2] {
    let middle = middle(piece);
    let along = [(piece.to.x - piece.from.x) as f64, (piece.to.y - piece.from.y) as f64];
    let long = along[0].hypot(along[1]).max(1.);
    let reach = piece.width as f64 * 3.;
    let off = Point::new((-along[1] / long * reach) as i64, (along[0] / long * reach) as i64);
    [middle - off, middle + off]
}

fn draw(
    marks: &Marks,
    to: impl Fn(Point, LayerId, &App) -> Option<gpui::Point<Pixels>>,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    for (how, layer, points) in &marks.lines {
        let points: Option<Vec<_>> = points.iter().map(|p| to(*p, *layer, cx)).collect();
        if let Some(points) = points {
            dashed(&points, *how, theme, window);
        }
    }
    if let Some((layer, [a, b])) = marks.cut
        && let (Some(a), Some(b)) = (to(a, layer, cx), to(b, layer, cx))
    {
        cut_line(a, b, theme, window, cx);
    }
    let mut taken: Vec<Bounds<Pixels>> = vec![];
    for (i, (layer, at)) in marks.places.iter().enumerate() {
        let Some(at) = to(*at, *layer, cx) else { continue };
        let middle = at + point(px(15.), px(-15.));
        let badge = Bounds::centered_at(middle, size(px(BADGE), px(BADGE)));
        // The worse one keeps its place. The other shows once there is room.
        if taken.iter().any(|t| t.intersects(&badge)) {
            continue;
        }
        taken.push(badge);
        stroke(&[at, middle], 1.2, theme.ink, window);
        window.paint_quad(fill(badge, theme.ink).corner_radii(px(BADGE / 2.)));
        write(&(i + 1).to_string(), middle, 11., theme.ground, window, cx);
    }
}

/// A line across the track with its name at both ends, as sections are marked on drawings.
fn cut_line(a: gpui::Point<Pixels>, b: gpui::Point<Pixels>, theme: &Theme, window: &mut Window, cx: &mut App) {
    let middle = point((a.x + b.x) / 2., (a.y + b.y) / 2.);
    let (dx, dy) = (f32::from(b.x - a.x), f32::from(b.y - a.y));
    let long = dx.hypot(dy).max(0.01);
    // Long enough to be seen from far off.
    let reach = (long / 2.).max(13.);
    let off = point(px(dx / long * reach), px(dy / long * reach));
    let ends = [middle - off, middle + off];
    stroke(&ends, 4., theme.ground, window);
    stroke(&ends, 1.6, theme.act, window);
    let further = (reach + 8.) / reach;
    for side in [-further, further] {
        let at = middle + point(off.x * side, off.y * side);
        write("A", at, 11., theme.act, window, cx);
    }
}

fn dashed(points: &[gpui::Point<Pixels>], how: Stroke, theme: &Theme, window: &mut Window) {
    let (wide, dashes, ink) = how.stroke(theme);
    let mut under = PathBuilder::stroke(px(wide + 1.6));
    under.add_polygon(points, false);
    let mut path = PathBuilder::stroke(px(wide));
    if dashes[1] > 0. {
        path = path.dash_array(&dashes.map(px));
    }
    path.add_polygon(points, false);
    for (path, ink) in [(under, theme.ground.opacity(0.75)), (path, ink)] {
        // A line without length has no path, and nothing to show.
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    }
}

fn stroke(points: &[gpui::Point<Pixels>], wide: f32, ink: Hsla, window: &mut Window) {
    let mut path = PathBuilder::stroke(px(wide));
    path.add_polygon(points, false);
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

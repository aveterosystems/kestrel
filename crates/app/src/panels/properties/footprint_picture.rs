//! A small drawing of a part's pads.

use std::sync::Arc;

use ecad_model::{Board, Footprint, LayerKind, Nm, Pad, PadKind, PadShape, Point, Rect as Area, ShapeKind, Side};
use gpui::{
    AnyElement, App, Bounds, Font, FontWeight, Hsla, IntoElement, ParentElement, Path, PathBuilder, Pixels, Styled,
    TextAlign, TextRun, Window, canvas, div, fill, font, point, px, size,
};

use crate::workspace::Workspace;

/// A part ready to paint. Making its paths takes much of a frame for a part with many pads, so they are kept while the
/// panel stays as it is.
struct Picture {
    made_for: (Arc<Footprint>, Bounds<Pixels>, Inks),
    paths: Vec<(Path, Hsla)>,
    holes: Vec<(Bounds<Pixels>, Pixels)>,
    /// The number of each pad, its middle and the room for it.
    numbers: Vec<(Arc<str>, gpui::Point<Pixels>, [f32; 2])>,
}

#[derive(Clone, Copy, PartialEq)]
struct Inks {
    copper: Hsla,
    through: Hsla,
    silk: Hsla,
    courtyard: Hsla,
    ground: Hsla,
}

impl Workspace {
    pub(super) fn footprint_picture(&self, i: usize) -> AnyElement {
        let design = self.design.clone();
        let theme = &self.theme;
        let copper = self.layer_colour(if design.board.footprints[i].side == Side::Bottom {
            design.facts.copper.len().saturating_sub(1)
        } else {
            0
        });
        let inks = Inks {
            copper,
            through: theme.gold,
            silk: theme.silk,
            courtyard: theme.ink3.opacity(0.5),
            ground: theme.ground,
        };
        let paint = move |bounds, (), window: &mut Window, cx: &mut App| {
            let kept = window.use_keyed_state("footprint", cx, |_, _| None::<Picture>);
            let made_for = (design.board.footprints[i].clone(), bounds, inks);
            kept.update(cx, |kept, cx| {
                if kept.as_ref().is_none_or(|k| !k.is_for(&made_for)) {
                    *kept = Picture::new(made_for, &design.board);
                }
                if let Some(picture) = kept {
                    picture.paint(window, cx);
                }
            });
        };
        div()
            .mx(px(10.))
            .mb(px(4.))
            .h(px(136.))
            .rounded(px(10.))
            .bg(theme.ground)
            .child(canvas(|_, _, _| {}, paint).size_full())
            .into_any_element()
    }
}

impl Picture {
    fn is_for(&self, (footprint, bounds, inks): &(Arc<Footprint>, Bounds<Pixels>, Inks)) -> bool {
        Arc::ptr_eq(&self.made_for.0, footprint) && (self.made_for.1, self.made_for.2) == (*bounds, *inks)
    }

    /// Pads and silkscreen of one part, as it sits on the board. `None` when there is nothing to see.
    fn new(made_for: (Arc<Footprint>, Bounds<Pixels>, Inks), board: &Board) -> Option<Self> {
        let (footprint, b, inks) = &made_for;
        let shown = footprint.pads.iter().filter(|p| p.kind != PadKind::Unplated);
        let pads: Vec<_> = shown.map(|p| (p, pad_outline(footprint, p))).collect();
        let lines = lines(footprint, board, inks);
        let all = pads.iter().flat_map(|p| &p.1).chain(lines.iter().flat_map(|l| &l.0));
        let area = Area::around(all.copied());
        if area.is_empty() {
            return None;
        }
        let (w, h) = ((area.max.x - area.min.x) as f32, (area.max.y - area.min.y) as f32);
        if w <= 0. || h <= 0. {
            return None;
        }
        let scale = ((f32::from(b.size.width) - 20.) / w).min((f32::from(b.size.height) - 16.) / h);
        let (mx, my) = ((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
        let flip = if footprint.side == Side::Bottom { -1. } else { 1. };
        let to = |p: &Point| b.center() + point(px((p.x - mx) as f32 * scale * flip), px((p.y - my) as f32 * scale));
        let (mut paths, mut holes, mut numbers) = (vec![], vec![], vec![]);
        let mut draw = |mut path: PathBuilder, points: &[Point], close: bool, ink: Hsla| {
            let points: Vec<_> = points.iter().map(to).collect();
            path.add_polygon(&points, close);
            // A shape with no area has no path, and nothing to show.
            paths.extend(path.build().ok().map(|path| (path, ink)));
        };
        for (pad, outline) in &pads {
            let is_through = pad.kind == PadKind::Through;
            let ink = if is_through { inks.through } else { inks.copper };
            draw(PathBuilder::fill(), outline, true, ink);
            let at = to(&footprint.place.apply(pad.at));
            if let Some((dw, dh)) = pad.drill {
                let r = px(dw.min(dh) as f32 * scale / 2.);
                holes.push((Bounds::centered_at(at, size(r * 2., r * 2.)), r));
            } else {
                let area = Area::around(outline.iter().copied());
                let room = [area.max.x - area.min.x, area.max.y - area.min.y].map(|v| v as f32 * scale);
                numbers.push((pad.number.clone(), at, room));
            }
        }
        for (points, ink, wide) in &lines {
            let wide = (*wide as f32 * scale).max(0.8);
            draw(PathBuilder::stroke(px(wide)), points, false, ink.opacity(0.85 * ink.a));
        }
        Some(Self {
            made_for,
            paths,
            holes,
            numbers,
        })
    }

    fn paint(&self, window: &mut Window, cx: &mut App) {
        for (path, ink) in &self.paths {
            window.paint_path(path.clone(), *ink);
        }
        let ground = self.made_for.2.ground;
        for (hole, radius) in &self.holes {
            window.paint_quad(fill(*hole, ground).corner_radii(*radius));
        }
        for (number, middle, room) in &self.numbers {
            pad_number(number, *middle, *room, ground, window, cx);
        }
    }
}

/// The corners of a pad on the board.
///
/// shortcut: pads with cut, slanted or drawn shapes are shown as their plain box, until the real
/// board drawing can be used here.
fn pad_outline(footprint: &Footprint, pad: &Pad) -> Vec<Point> {
    let (w, h) = (pad.size.0 as f64 / 2., pad.size.1 as f64 / 2.);
    let radius = match pad.shape {
        PadShape::Circle | PadShape::Oval => w.min(h),
        PadShape::RoundRect { ratio } => ratio * 2. * w.min(h),
        _ => 0.,
    };
    let at = footprint.place.apply(pad.at);
    let mut out = vec![];
    for (corner, (sx, sy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)].into_iter().enumerate() {
        let steps = if radius > 0. { 6 } else { 0 };
        for s in 0..=steps {
            let a = (corner as f64 + f64::from(s) / f64::from(steps.max(1))) * std::f64::consts::FRAC_PI_2;
            let (x, y) = if radius > 0. {
                (radius * a.cos(), radius * a.sin())
            } else {
                (0., 0.)
            };
            let local = Point::new(
                (sx * (w - radius) + x) as Nm + pad.offset.x,
                (sy * (h - radius) + y) as Nm + pad.offset.y,
            );
            let turned = local.rotated(pad.angle);
            out.push(Point::new(at.x + turned.x, at.y + turned.y));
        }
    }
    out
}

/// Silkscreen and courtyard as points to join, each with its colour and width.
fn lines(footprint: &Footprint, board: &Board, inks: &Inks) -> Vec<(Vec<Point>, Hsla, Nm)> {
    let mut lines = vec![];
    for shape in &footprint.shapes {
        let kind = board.layers.get(shape.layer.0 as usize).map(|l| l.kind);
        let ink = match kind {
            Some(LayerKind::Silk) => inks.silk,
            Some(LayerKind::Courtyard) => inks.courtyard,
            _ => continue,
        };
        let points = match &shape.kind {
            ShapeKind::Line { start, end } => vec![*start, *end],
            ShapeKind::Arc(a) => a.flatten(20_000),
            ShapeKind::Rect { a, b, .. } => vec![*a, Point::new(b.x, a.y), *b, Point::new(a.x, b.y), *a],
            ShapeKind::Circle { centre, radius } => (0..=32)
                .map(|i| {
                    let (y, x) = (f64::from(i) * std::f64::consts::PI / 16.).sin_cos();
                    let r = *radius as f64;
                    Point::new(centre.x + (r * x) as Nm, centre.y + (r * y) as Nm)
                })
                .collect(),
            ShapeKind::Polygon(p) => p.iter().flatten().copied().collect(),
            ShapeKind::Bezier(p) => p.to_vec(),
        };
        let points: Vec<_> = points.into_iter().map(|p| footprint.place.apply(p)).collect();
        lines.push((points, ink, if kind == Some(LayerKind::Silk) { shape.width } else { 0 }));
    }
    lines
}

/// Writes the number of a pad in its middle, if there is room for it to be read.
fn pad_number(
    number: &str,
    middle: gpui::Point<Pixels>,
    [wide, high]: [f32; 2],
    ink: Hsla,
    window: &mut Window,
    cx: &mut App,
) {
    let long = number.chars().count() as f32;
    let size = (high * 0.7).min(wide * 1.4 / long).min(14.);
    if long == 0. || size < 7. {
        return;
    }
    let run = TextRun {
        len: number.len(),
        font: Font {
            weight: FontWeight::SEMIBOLD,
            ..font("IBM Plex Sans Condensed")
        },
        color: ink,
        ..Default::default()
    };
    let text = window.text_system();
    let line = text.shape_line(number.to_owned().into(), px(size), &[run], None);
    let at = middle - point(line.width / 2., px(size / 2.));
    // A number that cannot be drawn is only left out.
    let _ = line.paint(at, px(size), TextAlign::Left, None, window, cx);
}

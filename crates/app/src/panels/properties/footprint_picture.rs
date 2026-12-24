//! A small drawing of a part's pads.

use ecad_model::{Board, Footprint, LayerKind, Nm, Pad, PadKind, PadShape, Point, Rect as Area, ShapeKind, Side};
use gpui::{
    AnyElement, App, Bounds, Font, FontWeight, Hsla, IntoElement, ParentElement, PathBuilder, Pixels, Styled,
    TextAlign, TextRun, Window, canvas, div, fill, font, point, px, size,
};

use crate::{theme::Theme, workspace::Workspace};

impl Workspace {
    pub(super) fn footprint_picture(&self, i: usize) -> AnyElement {
        let design = self.design.clone();
        let theme = self.theme.clone();
        let copper = self.layer_colour(if design.board.footprints[i].side == Side::Bottom {
            design.facts.copper.len().saturating_sub(1)
        } else {
            0
        });
        div()
            .mx(px(10.))
            .mb(px(4.))
            .h(px(136.))
            .rounded(px(10.))
            .bg(theme.ground)
            .child(
                canvas(
                    |_, _, _| {},
                    move |b, (), window, cx| {
                        picture(
                            &design.board.footprints[i],
                            &design.board,
                            b,
                            copper,
                            &theme,
                            window,
                            cx,
                        );
                    },
                )
                .size_full(),
            )
            .into_any_element()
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

/// Pads and silkscreen of one part, as it sits on the board.
fn picture(
    footprint: &Footprint,
    board: &Board,
    b: Bounds<Pixels>,
    copper: Hsla,
    theme: &Theme,
    window: &mut Window,
    cx: &mut App,
) {
    let pads: Vec<_> = footprint
        .pads
        .iter()
        .filter(|p| p.kind != PadKind::Unplated)
        .map(|p| (p, pad_outline(footprint, p)))
        .collect();
    let lines = lines(footprint, board, theme);
    let all = pads.iter().flat_map(|p| &p.1).chain(lines.iter().flat_map(|l| &l.0));
    let area = Area::around(all.copied());
    if area.is_empty() {
        return;
    }
    let (w, h) = ((area.max.x - area.min.x) as f32, (area.max.y - area.min.y) as f32);
    if w <= 0. || h <= 0. {
        return;
    }
    let scale = ((f32::from(b.size.width) - 20.) / w).min((f32::from(b.size.height) - 16.) / h);
    let (mx, my) = ((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
    let flip = if footprint.side == Side::Bottom { -1. } else { 1. };
    let to = |p: &Point| b.center() + point(px((p.x - mx) as f32 * scale * flip), px((p.y - my) as f32 * scale));
    let mut draw = |mut path: PathBuilder, points: &[Point], close: bool, ink: Hsla| {
        let points: Vec<_> = points.iter().map(to).collect();
        path.add_polygon(&points, close);
        // A shape with no area has no path, and nothing to show.
        if let Ok(path) = path.build() {
            window.paint_path(path, ink);
        }
    };
    for (p, outline) in &pads {
        let ink = if p.kind == PadKind::Through { theme.gold } else { copper };
        draw(PathBuilder::fill(), outline, true, ink);
    }
    for (points, ink, wide) in &lines {
        let wide = (*wide as f32 * scale).max(0.8);
        draw(PathBuilder::stroke(px(wide)), points, false, ink.opacity(0.85 * ink.a));
    }
    for (p, _) in &pads {
        if let Some((dw, dh)) = p.drill {
            let r = px(dw.min(dh) as f32 * scale / 2.);
            let hole = Bounds::centered_at(to(&footprint.place.apply(p.at)), size(r * 2., r * 2.));
            window.paint_quad(fill(hole, theme.ground).corner_radii(r));
        }
    }
    for (pad, outline) in pads.iter().filter(|(p, _)| p.drill.is_none()) {
        let area = Area::around(outline.iter().copied());
        let room = [area.max.x - area.min.x, area.max.y - area.min.y].map(|v| v as f32 * scale);
        let at = to(&footprint.place.apply(pad.at));
        pad_number(&pad.number, at, room, theme.ground, window, cx);
    }
}

/// Silkscreen and courtyard as points to join, each with its colour and width.
fn lines(footprint: &Footprint, board: &Board, theme: &Theme) -> Vec<(Vec<Point>, Hsla, Nm)> {
    let mut lines = vec![];
    for shape in &footprint.shapes {
        let kind = board.layers.get(shape.layer.0 as usize).map(|l| l.kind);
        let ink = match kind {
            Some(LayerKind::Silk) => theme.silk,
            Some(LayerKind::Courtyard) => theme.ink3.opacity(0.5),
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

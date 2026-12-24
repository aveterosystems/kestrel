//! A small drawing of a part's pads.

use ecad_model::{Footprint, LayerKind, Nm, PadKind, PadShape, Point, Rect as Area, ShapeKind, Side};
use gpui::{AnyElement, App, IntoElement, ParentElement, PathBuilder, Styled, Window, canvas, div, fill, point, px};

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
fn pad_outline(footprint: &Footprint, p: &ecad_model::Pad) -> Vec<Point> {
    let (w, h) = (p.size.0 as f64 / 2., p.size.1 as f64 / 2.);
    let r = match p.shape {
        PadShape::Circle | PadShape::Oval => w.min(h),
        PadShape::RoundRect { ratio } => ratio * 2. * w.min(h),
        _ => 0.,
    };
    let at = footprint.place.apply(p.at);
    let mut out = vec![];
    for (k, (sx, sy)) in [(1., 1.), (-1., 1.), (-1., -1.), (1., -1.)].into_iter().enumerate() {
        let steps = if r > 0. { 6 } else { 0 };
        for s in 0..=steps {
            let a = (k as f64 + f64::from(s) / f64::from(steps.max(1))) * std::f64::consts::FRAC_PI_2;
            let (x, y) = if r > 0. { (r * a.cos(), r * a.sin()) } else { (0., 0.) };
            let local = Point::new(
                (sx * (w - r) + x) as Nm + p.offset.x,
                (sy * (h - r) + y) as Nm + p.offset.y,
            );
            let turned = local.rotated(p.angle);
            out.push(Point::new(at.x + turned.x, at.y + turned.y));
        }
    }
    out
}

/// Pads and silkscreen of one part, as it sits on the board.
fn picture(
    footprint: &Footprint,
    board: &ecad_model::Board,
    b: gpui::Bounds<gpui::Pixels>,
    copper: gpui::Hsla,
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
    let mut lines = vec![];
    for s in &footprint.shapes {
        let kind = board.layers.get(s.layer.0 as usize).map(|l| l.kind);
        let ink = match kind {
            Some(LayerKind::Silk) => theme.silk,
            Some(LayerKind::Courtyard) => theme.ink3.opacity(0.5),
            _ => continue,
        };
        let points = match &s.kind {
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
        lines.push((points, ink, if kind == Some(LayerKind::Silk) { s.width } else { 0 }));
    }
    let all = pads.iter().flat_map(|p| &p.1).chain(lines.iter().flat_map(|l| &l.0));
    let area = Area::around(all.copied());
    let (w, h) = ((area.max.x - area.min.x) as f32, (area.max.y - area.min.y) as f32);
    if area.is_empty() || w <= 0. || h <= 0. {
        return;
    }
    let scale = ((f32::from(b.size.width) - 20.) / w).min((f32::from(b.size.height) - 16.) / h);
    let (mx, my) = ((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
    let flip = if footprint.side == Side::Bottom { -1. } else { 1. };
    let to = |p: &Point| b.center() + point(px((p.x - mx) as f32 * scale * flip), px((p.y - my) as f32 * scale));
    let mut draw = |mut path: PathBuilder, points: &[Point], close: bool, ink: gpui::Hsla| {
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
            let hole = gpui::Bounds::centered_at(to(&footprint.place.apply(p.at)), gpui::size(r * 2., r * 2.));
            window.paint_quad(fill(hole, theme.ground).corner_radii(r));
        }
    }
    for (p, outline) in &pads {
        let area = Area::around(outline.iter().copied());
        let (w, h) = (
            (area.max.x - area.min.x) as f32 * scale,
            (area.max.y - area.min.y) as f32 * scale,
        );
        let long = p.number.chars().count() as f32;
        let size = (h * 0.7).min(w * 1.4 / long).min(14.);
        if long == 0. || size < 7. || p.drill.is_some() {
            continue;
        }
        let run = gpui::TextRun {
            len: p.number.len(),
            font: gpui::Font {
                weight: gpui::FontWeight::SEMIBOLD,
                ..gpui::font("IBM Plex Sans Condensed")
            },
            color: theme.ground,
            ..Default::default()
        };
        let line = window
            .text_system()
            .shape_line(p.number.to_string().into(), px(size), &[run], None);
        let at = to(&footprint.place.apply(p.at)) - point(line.width / 2., px(size / 2.));
        // A number that cannot be drawn is only left out.
        let _ = line.paint(at, px(size), gpui::TextAlign::Left, None, window, cx);
    }
}

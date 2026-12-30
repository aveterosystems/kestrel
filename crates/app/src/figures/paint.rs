//! Putting a drawing in the window, as wide as there is room for, with boxes to type in where its figures are.

use gpui::{
    AnyElement, App, BorderStyle, Bounds, Hsla, IntoElement, LineCap, LineJoin, ParentElement, PathBuilder, PathStyle,
    Pixels, Point, StrokeOptions, Styled, Window, canvas, div, point, px, quad, relative, size,
};

use super::{Align, Figure, Shape, outline::Step};
use crate::widgets::{write, write_from};

/// How wide and how high a box on a drawing is.
pub(super) const BOX: (f32, f32) = (62., 24.);

impl Figure {
    /// The drawing, so many interface pixels wide.
    pub(crate) fn show(self, wide: f32) -> AnyElement {
        self.with_boxes(wide, vec![])
    }

    /// The same, with these boxes where the drawing has room for them.
    pub(crate) fn with_boxes(self, wide: f32, boxes: Vec<(&'static str, AnyElement)>) -> AnyElement {
        let scale = wide / self.field.0;
        let high = self.field.1 * scale;
        let places = self.places_of_boxes(wide);
        let boxes = boxes.into_iter().filter_map(|(key, field)| {
            let (_, (left, top)) = *places.iter().find(|(name, _)| *name == key)?;
            Some(div().absolute().left(px(left)).top(px(top)).w(px(BOX.0)).child(field))
        });
        let ground = self.ground;
        let paint = canvas(
            |_, _, _| {},
            move |area, (), window, cx| {
                for shape in &self.shapes {
                    shape.paint(area.origin, scale, window, cx);
                }
            },
        );
        div()
            .relative()
            .flex_none()
            .w(px(wide))
            .h(px(high))
            .rounded(px(6.))
            .overflow_hidden()
            .bg(ground)
            .child(paint.absolute().inset_0().size(relative(1.)))
            .children(boxes)
            .into_any_element()
    }

    /// The upper left corner of each box, which stays on the drawing.
    pub(super) fn places_of_boxes(&self, wide: f32) -> Vec<(&'static str, (f32, f32))> {
        let scale = wide / self.field.0;
        let high = self.field.1 * scale;
        let place = |&(key, (x, y)): &(&'static str, (f32, f32))| {
            let left = (x * scale - BOX.0 / 2.).clamp(4., wide - BOX.0 - 4.);
            let top = (y * scale - BOX.1 / 2.).clamp(4., high - BOX.1 - 4.);
            (key, (left, top))
        };
        self.boxes.iter().map(place).collect()
    }
}

impl Shape {
    fn paint(&self, origin: Point<Pixels>, scale: f32, window: &mut Window, cx: &mut App) {
        let at = |x: f32, y: f32| origin + point(px(x * scale), px(y * scale));
        match self {
            Self::Line {
                steps,
                wide,
                ink,
                dashed,
            } => {
                let mut path = PathBuilder::stroke(px(wide * scale)).with_style(PathStyle::Stroke(StrokeOptions {
                    line_width: wide * scale,
                    line_cap: if *dashed { LineCap::Butt } else { LineCap::Round },
                    line_join: LineJoin::Round,
                    ..Default::default()
                }));
                if *dashed {
                    path = path.dash_array(&[px(4. * scale), px(4. * scale)]);
                }
                follow(path, steps, scale, at, *ink, window);
            }
            Self::Area { steps, ink } => follow(PathBuilder::fill(), steps, scale, at, *ink, window),
            Self::Block {
                from,
                size: (wide, high),
                round,
                fill,
                edge,
            } => {
                let area = Bounds::new(at(from.0, from.1), size(px(wide * scale), px(high * scale)));
                let (edge, ink) = edge.unwrap_or((0., *fill));
                let block = quad(
                    area,
                    px(round * scale),
                    *fill,
                    px(edge * scale),
                    ink,
                    BorderStyle::Solid,
                );
                window.paint_quad(block);
            }
            Self::Words {
                words,
                at: (x, y),
                size,
                ink,
                align,
            } => {
                // Small drawings keep words that can be read.
                let size = (size * scale).max(11.);
                match align {
                    Align::Middle => write(words, at(*x, *y), size, *ink, window, cx),
                    Align::Left => write_from(words, at(*x, *y), false, size, *ink, window, cx),
                }
            }
        }
    }
}

fn follow(
    mut path: PathBuilder,
    steps: &[Step],
    scale: f32,
    at: impl Fn(f32, f32) -> Point<Pixels>,
    ink: Hsla,
    window: &mut Window,
) {
    for step in steps {
        match *step {
            Step::Move(x, y) => path.move_to(at(x, y)),
            Step::Line(x, y) => path.line_to(at(x, y)),
            Step::Curve([ax, ay, bx, by, x, y]) => path.cubic_bezier_to(at(x, y), at(ax, ay), at(bx, by)),
            Step::Arc {
                radius,
                long,
                clockwise,
                to: (x, y),
            } => {
                let round = px(radius * scale);
                path.arc_to(point(round, round), px(0.), long, clockwise, at(x, y));
            }
            Step::Close => path.close(),
        }
    }
    // A line without length has nothing to paint.
    if let Ok(path) = path.build() {
        window.paint_path(path, ink);
    }
}

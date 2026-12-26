//! A small picture of a symbol as it stands on its sheet, painted with the interface.

use ecad_model::{Nm, Point, Rect as Area, Sheet, Symbol};
use ecad_nets::bodies;
use gpui::{AnyElement, IntoElement, PathBuilder, Styled, canvas, point, px};

use super::{card::shown, small_footprint::along};
use crate::workspace::Workspace;

/// How wide its lines are, and how large the whole is.
const LINE: f32 = 1.35;
const SIZE: f32 = 28.;

impl Workspace {
    /// A symbol with one of its units, in the colour that the sheets give it. `None` when its file has no drawing of it.
    pub(crate) fn symbol_picture(&self, sheet: &Sheet, symbol: &Symbol, unit: u32) -> Option<AnyElement> {
        let lines = lines(sheet, symbol, unit);
        let area = Area::around(lines.iter().flatten().copied());
        if area.is_empty() {
            return None;
        }
        let ink = shown(self.sheet_theme().line);
        let paint = move |b: gpui::Bounds<gpui::Pixels>, (), window: &mut gpui::Window, _: &mut gpui::App| {
            let long = (area.max.x - area.min.x).max(area.max.y - area.min.y).max(1);
            let scale = (f32::from(b.size.width) - LINE) / long as f32;
            let (x, y) = ((area.min.x + area.max.x) / 2, (area.min.y + area.max.y) / 2);
            let to = |p: &Point| b.center() + point(px((p.x - x) as f32 * scale), px((p.y - y) as f32 * scale));
            let mut path = PathBuilder::stroke(px(LINE));
            for line in &lines {
                path.add_polygon(&line.iter().map(to).collect::<Vec<_>>(), false);
            }
            if let Ok(path) = path.build() {
                window.paint_path(path, ink);
            }
        };
        Some(canvas(|_, _, _| {}, paint).size(px(SIZE)).into_any_element())
    }
}

/// The lines of its body and its pins, each as points to join, where they are on the sheet.
fn lines(sheet: &Sheet, symbol: &Symbol, unit: u32) -> Vec<Vec<Point>> {
    let mut lines = vec![];
    for body in bodies(sheet, symbol, unit) {
        lines.extend(body.shapes.iter().map(|shape| along(&shape.kind)));
        let pins = body.pins.iter().filter(|pin| pin.visible && pin.length > 0);
        lines.extend(pins.map(|pin| vec![pin.at, pin.at + Point::new(pin.length as Nm, 0).rotated(pin.angle)]));
    }
    for line in &mut lines {
        line.iter_mut().for_each(|p| *p = symbol.apply(*p));
    }
    lines
}

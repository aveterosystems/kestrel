//! Lines and areas on layers without copper against the Gerber files.

use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use ecad_kicad::LoadedBoard;
use ecad_model::*;

use crate::compare;
use crate::gerber::Gerber;
use crate::layer_files::layer_file;
use crate::outlines::{Dot, Line, area, find, line, reach, shape_lines};

#[test]
#[ignore = "needs the corpus and KiCad"]
fn drawings_are_where_kicad_plots_them() {
    let checked = AtomicUsize::new(0);
    // KiCad refuses the first. The second has an outline with a curved side, which the model holds as
    // short lines. The third takes the mask openings out of the silkscreen when it is plotted.
    let known = ["c4_motherboard", "api_kitchen_sink", "issue22475"];
    compare(&["gerbers", "-o", "{}"], &known, |b, f| {
        compare_drawings(b, f, &checked)
    });
    println!("{checked:?} shapes");
}

fn compare_drawings(loaded: &LoadedBoard, folder: &Path, checked: &AtomicUsize) -> Vec<String> {
    let board = &loaded.board;
    let mut wrong = Vec::new();
    for (n, layer) in board.layers.iter().enumerate() {
        let shapes = board.shapes.iter().map(|s| (None, s));
        let inside = board
            .footprints
            .iter()
            .flat_map(|f| f.shapes.iter().map(move |s| (Some(f.place), s)));
        let on: Vec<_> = shapes.chain(inside).filter(|(_, s)| s.layer.0 as usize == n).collect();
        if on.is_empty() || matches!(layer.kind, LayerKind::Copper(_)) {
            continue;
        }
        // KiCad joins all openings in the mask when it has a smallest width.
        if layer.kind == LayerKind::Mask && board.limits.mask_min_width > 0 {
            continue;
        }
        // Not every board has every layer switched on for plotting.
        let Some(file) = layer_file(folder, layer) else {
            continue;
        };
        checked.fetch_add(on.len(), Relaxed);
        let plotted = Plotted::read(&file);
        for (place, shape) in on {
            let off = plotted.differences(loaded, place, shape).into_iter();
            wrong.extend(off.map(|what| format!("{}: {what}", layer.name)));
        }
    }
    wrong
}

/// What KiCad plotted on one layer, without nets.
struct Plotted {
    /// Sorted for [`find`].
    lines: Vec<Line>,
    /// How far each area reaches and how large it is.
    areas: Vec<([f64; 16], f64)>,
}

impl Plotted {
    fn read(file: &Path) -> Self {
        let gerber = Gerber::read(file);
        // Drawings name their footprint, as pads do.
        let lines = gerber.lines.iter().map(|l| {
            let width = (l.dots[0].1 * 2.0).round() as i64;
            line(l.at.0, l.at.1, Some(l.at.2), width, String::new())
        });
        let mut lines: Vec<Line> = lines.collect();
        lines.sort();
        let areas = gerber.regions.iter().map(|(r, a)| (reach(&r.dots), *a)).collect();
        Self { lines, areas }
    }

    /// What of a shape was not plotted. `place` is that of its footprint.
    fn differences(&self, loaded: &LoadedBoard, place: Option<Placement>, s: &Shape) -> Vec<String> {
        let put = |p: Point| place.map_or(p, |place| place.apply(p));
        let mut wrong = Vec::new();
        if s.fill != Fill::None
            && let ShapeKind::Polygon(p) = &s.kind
        {
            let size = area(&p[0]);
            if size < 1e-4 {
                return wrong;
            }
            let dots: Vec<Dot> = p[0].iter().map(|p| (put(*p), 0.0)).collect();
            if s.fill == Fill::Solid && !self.has_area(&dots, size) {
                wrong.push(format!("area at {:?} {size}", put(p[0][0])));
            }
        }
        if !has_plain_lines(loaded, s) {
            return wrong;
        }
        for (a, b, middle) in shape_lines(&s.kind) {
            let one = match (&s.kind, middle) {
                // KiCad always starts circles at their left and right.
                (ShapeKind::Circle { centre, .. }, Some(m)) => {
                    let by = put(*centre) - *centre;
                    line(a + by, b + by, Some(m + by), s.width, String::new())
                }
                _ => line(put(a), put(b), middle.map(put), s.width, String::new()),
            };
            if a.distance(b) > 100.0 && !find(&one, &self.lines) {
                wrong.push(format!("{one:?} of {:?}", s.kind));
            }
        }
        wrong
    }

    fn has_area(&self, dots: &[Dot], size: f64) -> bool {
        let mine = reach(dots);
        self.areas.iter().any(|(theirs, a)| {
            (size - a).abs() < 1e-4 + size * 1e-2 && theirs.iter().zip(mine).all(|(a, b)| (a - b).abs() < 6000.0)
        })
    }
}

/// Whether KiCad plots each side of a shape as one line. It joins the sides of a filled outline anew, so only its
/// area is compared, and the lines of a dimension stop at its text.
fn has_plain_lines(loaded: &LoadedBoard, s: &Shape) -> bool {
    let whole = matches!(s.kind, ShapeKind::Circle { .. } | ShapeKind::Polygon(_));
    let measure = |src| loaded.tree.node(src).is_some_and(|n| n.head() == b"dimension");
    !(whole && s.fill != Fill::None) && !s.src.is_some_and(measure) && s.width != 0 && s.style == LineStyle::Solid
}

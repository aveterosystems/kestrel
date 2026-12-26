//! The panel's outline: the copies, the rails and the tabs joined into one area, written on the edge layer.

use ecad_kicad::length;
use ecad_model::{Point, Polygon};

/// Holes thinner than this on average, in nanometres, are slivers between outlines that are not quite straight.
const SLIVER: f64 = 20_000.0;

/// Every ring of the joined areas as a closed polygon on the edge layer, without slivers.
pub(crate) fn edge(areas: &[Polygon]) -> Vec<String> {
    let joined = ecad_fab::union(areas);
    let rings = joined.iter().flat_map(|area| area.iter().enumerate());
    rings
        .filter(|(i, ring)| *i == 0 || !is_sliver(ring))
        .map(|(_, ring)| polygon(ring))
        .collect()
}

/// Whether a ring is far thinner than it is long.
fn is_sliver(ring: &[Point]) -> bool {
    let pairs = || ring.iter().zip(ring.iter().cycle().skip(1));
    let area = pairs()
        .map(|(a, b)| a.x as f64 * b.y as f64 - b.x as f64 * a.y as f64)
        .sum::<f64>()
        .abs()
        / 2.0;
    let around: f64 = pairs().map(|(a, b)| a.distance(*b)).sum();
    area < SLIVER * around / 2.0
}

fn polygon(ring: &[Point]) -> String {
    let points: Vec<String> = ring
        .iter()
        .map(|p| format!("(xy {} {})", length(p.x), length(p.y)))
        .collect();
    format!(
        "(gr_poly\n\t\t(pts {})\n\t\t(stroke (width 0.05) (type solid))\n\t\t(fill none)\n\t\t(layer \"Edge.Cuts\")\n\t)",
        points.join(" ")
    )
}

/// A line and its words on a layer for drawings, such as a V-score.
pub(crate) fn drawn_line(start: Point, end: Point, layer: &str, words: &str) -> [String; 2] {
    let line = format!(
        "(gr_line (start {} {}) (end {} {}) (stroke (width 0.1) (type solid)) (layer \"{layer}\"))",
        length(start.x),
        length(start.y),
        length(end.x),
        length(end.y)
    );
    let (along_x, gap) = (start.y == end.y, 1_000_000);
    let at = if along_x {
        Point::new(end.x + gap, end.y)
    } else {
        Point::new(end.x, end.y + gap)
    };
    let angle = if along_x { 0 } else { 270 };
    let text = format!(
        "(gr_text \"{words}\" (at {} {} {angle}) (layer \"{layer}\") (effects (font (size 1 1) (thickness 0.15)) (justify left)))",
        length(at.x),
        length(at.y)
    );
    [line, text]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slivers_go_and_holes_stay() {
        let square = |s: f64| {
            vec![
                Point::mm(0.0, 0.0),
                Point::mm(s, 0.0),
                Point::mm(s, s),
                Point::mm(0.0, s),
            ]
        };
        let thin = vec![Point::mm(0.0, 0.0), Point::mm(100.0, 0.0), Point::mm(100.0, 0.016)];
        assert!(is_sliver(&thin) && !is_sliver(&square(1.0)));
        let board = vec![
            square(10.0),
            vec![
                Point::mm(2.0, 2.0),
                Point::mm(2.0, 3.0),
                Point::mm(3.0, 3.0),
                Point::mm(3.0, 2.0),
            ],
        ];
        assert_eq!(edge(&[board]).len(), 2);
    }
}

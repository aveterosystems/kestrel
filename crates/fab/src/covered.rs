//! What a layer covers, and the board's body, as filled areas, for a solid model of the board.

use ecad_model::{Board, LayerId, Point, Polygon};

use crate::image::{Ink, marks, union};
use crate::options::Options;
use crate::outline;

/// Everything a layer covers, as areas whose later rings are holes. What a mark clears is taken away from what was
/// drawn before it, as in its Gerber file.
pub fn covered(board: &Board, id: LayerId, options: &Options) -> Vec<Polygon> {
    let (marks, _) = marks(board, id, options);
    let mut out: Vec<Polygon> = vec![];
    // Marks of one kind in a row are joined at once, which is far quicker than one at a time.
    let mut run: Vec<Polygon> = vec![];
    let mut clearing = false;
    for mark in marks {
        if mark.clear != clearing && !run.is_empty() {
            out = apply(out, &run, clearing);
            run.clear();
        }
        clearing = mark.clear;
        run.extend(mark.ink.outline());
    }
    apply(out, &run, clearing)
}

/// The board's body: its outline less its cut-outs and the holes of its parts. Vias are left in, as KiCad leaves
/// them in its STEP files. Empty when the board has no closed outline.
pub fn body(board: &Board, options: &Options) -> Vec<Polygon> {
    let Some(rings) = outline::rings(board, options) else {
        return vec![];
    };
    // The largest ring is the outline and those inside it its cut-outs.
    let whole = vec![rings];
    let holes: Vec<Polygon> = board
        .footprints
        .iter()
        .flat_map(|part| part.pads.iter().map(move |pad| (part, pad)))
        .filter_map(|(part, pad)| {
            let (w, h) = pad.drill.filter(|d| d.0 > 0 && d.1 > 0)?;
            let half = (w - h).abs() / 2;
            let along = if w > h {
                Point::new(half, 0)
            } else {
                Point::new(0, half)
            }
            .rotated(pad.angle);
            let at = part.place.apply(pad.at);
            let width = w.min(h);
            Some(
                Ink::Line {
                    start: at - along,
                    end: at + along,
                    width,
                }
                .outline(),
            )
        })
        .flatten()
        .collect();
    crate::image::difference(&whole, &holes)
}

/// Joins areas to what is there, or takes them away from it.
fn apply(out: Vec<Polygon>, run: &[Polygon], clearing: bool) -> Vec<Polygon> {
    if run.is_empty() {
        return out;
    }
    match clearing {
        true => crate::image::difference(&out, run),
        false => union(&[out, run.to_vec()].concat()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;

    const BOARD: &str = r#"(kicad_pcb (version 20240108) (generator "test")
  (layers (0 "F.Cu" signal) (31 "B.Cu" signal) (44 "Edge.Cuts" user))
  (gr_rect (start 0 0) (end 10 10) (layer "Edge.Cuts") (stroke (width 0.1)))
  (segment (start 1 1) (end 5 1) (width 1) (layer "F.Cu") (net 0))
  (segment (start 4 1) (end 9 1) (width 1) (layer "F.Cu") (net 0))
  (footprint "H" (layer "F.Cu") (at 5 5)
    (pad "" np_thru_hole circle (at 0 0) (size 2 2) (drill 2) (layers "*.Cu"))))
"#;

    fn board() -> Board {
        // Tests run side by side, so each needs a file of its own.
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("ecad-fab-covered-{}-{n}.kicad_pcb", std::process::id()));
        std::fs::write(&path, BOARD).unwrap();
        let board = ecad_kicad::load_board(&path).unwrap().board;
        let _ = std::fs::remove_file(&path);
        board
    }

    fn options() -> Options {
        let program = Program {
            vendor: String::new(),
            name: String::new(),
            version: String::new(),
        };
        Options::new("test", program)
    }

    fn area(polygon: &Polygon) -> f64 {
        polygon
            .iter()
            .map(|ring| crate::image::twice_area(ring) as f64 / 2e12)
            .sum::<f64>()
            .abs()
    }

    #[test]
    fn tracks_that_overlap_become_one_area() {
        let copper = covered(&board(), LayerId(0), &options());
        assert_eq!(copper.len(), 1);
        // 8 mm by 1 mm with round ends, a circle of 1 mm across in all.
        let expected = 8.0 + std::f64::consts::PI / 4.0;
        assert!((area(&copper[0]) - expected).abs() < 0.01, "{}", area(&copper[0]));
    }

    #[test]
    fn the_body_has_the_holes_of_parts() {
        let body = body(&board(), &options());
        assert_eq!(body.len(), 1);
        assert_eq!(body[0].len(), 2);
        let rings = &body[0];
        let outside = crate::image::twice_area(&rings[0]).abs() as f64 / 2e12;
        let hole = crate::image::twice_area(&rings[1]).abs() as f64 / 2e12;
        assert!(
            (outside - 100.0).abs() < 1e-6 && (hole - std::f64::consts::PI).abs() < 0.01,
            "{outside} {hole}"
        );
    }
}

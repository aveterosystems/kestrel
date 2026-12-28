//! A layer as plain lines and areas, for a drawing of the board such as a PDF. It is what goes into its Gerber file.

use ecad_model::{Arc3, Board, LayerId, Nm, Point, Polygon};

use crate::drill::{PassKind, passes};
use crate::image::{Ink, marks};
use crate::options::Options;

/// One thing drawn on a layer.
#[derive(Clone, Debug, PartialEq)]
pub enum Drawn {
    /// A line with round ends.
    Line { start: Point, end: Point, width: Nm },
    /// An arc with round ends.
    Arc { arc: Arc3, width: Nm },
    /// A filled area, whose later rings are holes.
    Area(Polygon),
}

/// What is on a layer, from the bottom up. With `true` a thing takes away what was drawn before it.
pub fn drawing(board: &Board, id: LayerId, options: &Options) -> Vec<(Drawn, bool)> {
    let (marks, _) = marks(board, id, options);
    let out = marks.into_iter().flat_map(|mark| {
        let clear = mark.clear;
        drawn(mark.ink).into_iter().map(move |drawn| (drawn, clear))
    });
    out.collect()
}

/// One piece of copper, with whose it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Copper<'a> {
    pub drawn: Vec<Drawn>,
    /// The whole name of its net, which is empty if it has none.
    pub net: &'a str,
    pub kind: CopperKind<'a>,
}

/// What a piece of copper is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopperKind<'a> {
    /// A pad on an outer layer.
    Pad {
        part: &'a str,
        number: &'a str,
    },
    /// The ring of a via, or a pad on an inner layer.
    Ring,
    Track,
    Area,
}

/// The copper on a layer.
pub fn copper<'a>(board: &'a Board, id: LayerId, options: &Options) -> Vec<Copper<'a>> {
    let (marks, _) = marks(board, id, options);
    let own = marks.into_iter().filter(|mark| !mark.clear).map(|mark| Copper {
        net: mark.owner.net.unwrap_or_default(),
        kind: match (&mark.ink, mark.owner.pin, mark.owner.part) {
            (_, Some(pin), Some(part)) => CopperKind::Pad {
                part,
                number: pin.number,
            },
            (Ink::Flash { .. }, ..) => CopperKind::Ring,
            (Ink::Region(_), ..) => CopperKind::Area,
            _ => CopperKind::Track,
        },
        drawn: drawn(mark.ink),
    });
    own.collect()
}

fn drawn(ink: Ink) -> Vec<Drawn> {
    match ink {
        Ink::Line { start, end, width } => vec![Drawn::Line { start, end, width }],
        Ink::Arc { arc, width } => vec![Drawn::Arc { arc, width }],
        Ink::Region(rings) => vec![Drawn::Area(rings)],
        flash @ Ink::Flash { .. } => flash.outline().into_iter().map(Drawn::Area).collect(),
    }
}

/// Every hole of the board, without what is drilled out of plated ones again, as a line as wide as the bit, which is a disc where its ends meet.
pub fn holes(board: &Board) -> Vec<Drawn> {
    let passes = passes(board).into_iter().filter(|pass| pass.kind != PassKind::Back);
    let tools = passes.flat_map(|pass| pass.tools);
    let holes = tools.flat_map(|tool| tool.holes.into_iter().map(move |hole| (hole, tool.width)));
    let line = |(hole, width): (crate::drill::Hole, Nm)| Drawn::Line {
        start: hole.start,
        end: hole.end,
        width,
    };
    holes.map(line).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Program;

    const BOARD: &str = r#"(kicad_pcb (version 20240108) (generator "test")
  (layers (0 "F.Cu" signal) (31 "B.Cu" signal))
  (segment (start 0 0) (end 1 0) (width 0.25) (layer "F.Cu") (net 0))
  (footprint "R" (layer "F.Cu") (at 5 5)
    (pad "1" smd rect (at 0 0) (size 1 0.5) (layers "F.Cu"))))
"#;

    #[test]
    fn tracks_stay_lines_and_pads_become_areas() {
        let path = std::env::temp_dir().join(format!("ecad-fab-drawing-{}.kicad_pcb", std::process::id()));
        std::fs::write(&path, BOARD).unwrap();
        let board = ecad_kicad::load_board(&path).unwrap().board;
        let _ = std::fs::remove_file(&path);
        let program = Program {
            vendor: String::new(),
            name: String::new(),
            version: String::new(),
        };
        let drawn = drawing(&board, LayerId(0), &Options::new("test", program));
        let (start, end) = (Point::ZERO, Point::mm(1.0, 0.0));
        assert!(drawn.contains(&(
            Drawn::Line {
                start,
                end,
                width: 250_000
            },
            false
        )));
        let mut areas = drawn.iter().filter_map(|(d, _)| match d {
            Drawn::Area(rings) => Some(rings[0].clone()),
            _ => None,
        });
        let ring = areas.next().expect("the pad");
        let xs = ring.iter().map(|p| p.x);
        assert_eq!((xs.clone().min(), xs.max()), (Some(4_500_000), Some(5_500_000)));
        assert!(areas.next().is_none());
    }
}

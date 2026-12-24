//! The outlines of texts. The strokes of the letters come from whoever draws them, through
//! [`DrawText`], so that there is one font in the program.

use ecad_model::{Board, Footprint, Nm, Point, Rect, Text};

use super::items::corners;
use super::{Core, Outline, Part};

/// The lines a text is drawn with, where they are on the board.
#[derive(Clone, Debug, Default)]
pub struct Strokes {
    pub lines: Vec<Vec<Point>>,
    pub width: Nm,
}

/// Draws a text, whose place is already that on the board, with its variables filled in. The
/// footprint is the one it belongs to.
pub type DrawText = fn(&Board, &Text, Option<&Footprint>) -> Strokes;

pub(super) fn outline(text: &Text, footprint: Option<&Footprint>, board: &Board, draw: DrawText) -> Outline {
    let place = footprint.map(|f| f.place).unwrap_or_default();
    let (parts, pen) = match &text.outlines {
        Some(glyphs) => {
            let placed = |ring: &Vec<Point>| ring.iter().map(|&p| place.apply(p)).collect();
            let glyph = |g: &Vec<Vec<Point>>| Part::area(g.iter().map(placed).collect(), 0.0);
            (glyphs.iter().filter(|g| !g.is_empty()).map(glyph).collect(), 0)
        }
        None => stroked(&strokes(text, footprint, board, draw)),
    };
    match text.knockout {
        true => boxed(text, &parts, pen),
        false => Outline::new(parts),
    }
}

/// The strokes of a text where it is on the board.
pub fn strokes(text: &Text, footprint: Option<&Footprint>, board: &Board, draw: DrawText) -> Strokes {
    let mut on_board = text.clone();
    on_board.at = footprint.map_or(text.at, |f| f.place.apply(text.at));
    draw(board, &on_board, footprint)
}

fn stroked(strokes: &Strokes) -> (Vec<Part>, Nm) {
    let radius = strokes.width as f64 / 2.0;
    let line = |points: &Vec<Point>| match points[..] {
        [one] => vec![Part::new(Core::Point(one), radius)],
        _ => points
            .windows(2)
            .map(|w| Part::new(Core::Line(w[0], w[1]), radius))
            .collect(),
    };
    (strokes.lines.iter().flat_map(line).collect(), strokes.width)
}

/// The filled box that a knocked out text is cut from.
// shortcut: the box is whole, without the letters cut out, so cut them if something ever has to fit inside one.
fn boxed(text: &Text, letters: &[Part], pen: Nm) -> Outline {
    let turn = |part: &Part| {
        let points = match &part.core {
            Core::Point(p) => vec![*p],
            Core::Line(a, b) => vec![*a, *b],
            Core::Arc(arc, _) => vec![arc.start, arc.mid, arc.end],
            Core::Area(area) => area.rings().concat(),
        };
        let upright = points.into_iter().map(|p| p.rotated(-text.angle));
        Rect::around(upright).grown(part.radius.ceil() as Nm)
    };
    let bounds = letters.iter().map(turn).fold(Rect::EMPTY, Rect::union);
    if bounds.is_empty() {
        return Outline::default();
    }
    // As in `GetKnockoutTextMargin` of KiCad's `include/gr_text.h`.
    // Copyright The KiCad Developers, see AUTHORS.txt for contributors.
    let margin = (pen / 2).max((text.style.size.1 as f64 / 9.0).round() as Nm);
    let turned = |p: Point| p.rotated(text.angle);
    let ring = corners(&bounds.grown(margin)).map(turned);
    Outline::new(vec![Part::area(vec![ring.to_vec()], 0.0)])
}

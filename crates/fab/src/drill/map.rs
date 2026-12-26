//! A drawing of a pass of the drill: the board's edge, a sign on every hole and a list of the bits.

use ecad_model::{Board, HAlign, LayerId, LayerKind, MM, Nm, Point, Rect, Text, TextStyle, VAlign, to_mm};

use super::holes::{Pass, PassKind, Tool};
use crate::gerber::{document, of_file};
use crate::image::{Ink, Mark, Owner, circle, marks};
use crate::options::Options;

const LINE: Nm = MM / 10;
const LETTER: Nm = 3 * MM / 2;
/// The smallest sign that can still be told from the others.
const SMALLEST: Nm = MM / 2;

pub(crate) fn drawing(board: &Board, pass: &Pass, options: &Options) -> String {
    let mut inks = vec![];
    let edges = board.layers.iter().position(|l| l.kind == LayerKind::Edge);
    if let Some(edge) = edges {
        inks.extend(marks(board, LayerId(edge as u8), options).0.into_iter().map(|m| m.ink));
    }
    let bounds = Rect::around(inks.iter().flat_map(Ink::outline).flatten().flatten());
    let holes = pass.tools.iter().flat_map(|t| t.holes.iter().map(|h| h.start));
    let bounds = bounds.union(Rect::around(holes));
    for (i, tool) in pass.tools.iter().enumerate() {
        for hole in &tool.holes {
            let middle = Point::new((hole.start.x + hole.end.x) / 2, (hole.start.y + hole.end.y) / 2);
            inks.extend(sign(i, middle, tool.width.max(SMALLEST)));
            if hole.is_slot() {
                inks.extend(slot_edge(hole.start, hole.end, tool.width));
            }
        }
    }
    if !bounds.is_empty() {
        inks.extend(list(pass, Point::new(bounds.min.x, bounds.max.y + 5 * MM)));
    }
    let marks: Vec<Mark> = inks
        .into_iter()
        .map(|ink| Mark {
            ink,
            clear: false,
            function: None,
            owner: Owner::default(),
        })
        .collect();
    document(&of_file(board, options, "Drillmap", Some(true)), &marks, options).0
}

fn line(start: Point, end: Point) -> Ink {
    Ink::Line {
        start,
        end,
        width: LINE,
    }
}

/// A sign that is different for each of the first 127 bits.
fn sign(number: usize, at: Point, size: Nm) -> Vec<Ink> {
    // shortcut: past 127 bits signs repeat, add a number beside them if a board ever has that many
    let parts = number % 127 + 1;
    let r = size / 2;
    let to = |x: Nm, y: Nm| at + Point::new(x * r, y * r);
    let ring = |corners: [Point; 4]| (0..4).map(move |i| line(corners[i], corners[(i + 1) % 4])).collect();
    let all: [Vec<Ink>; 7] = [
        vec![Ink::Arc {
            arc: circle(at, r),
            width: LINE,
        }],
        vec![line(to(-1, 0), to(1, 0))],
        vec![line(to(0, -1), to(0, 1))],
        vec![line(to(-1, -1), to(1, 1))],
        vec![line(to(-1, 1), to(1, -1))],
        ring([to(-1, -1), to(1, -1), to(1, 1), to(-1, 1)]),
        ring([to(0, -1), to(1, 0), to(0, 1), to(-1, 0)]),
    ];
    let wanted = all.into_iter().enumerate().filter(|(i, _)| parts >> i & 1 == 1);
    wanted.flat_map(|(_, inks)| inks).collect()
}

/// The two long sides of a slot and its round ends, as thin lines.
fn slot_edge(start: Point, end: Point, width: Nm) -> Vec<Ink> {
    let outline = Ink::Line { start, end, width }.outline().concat().concat();
    let next = outline.iter().skip(1).chain(outline.first());
    outline.iter().zip(next).map(|(&a, &b)| line(a, b)).collect()
}

/// The sign, width and number of holes of each bit, one under the other.
fn list(pass: &Pass, at: Point) -> Vec<Ink> {
    let mut out = words(&format!("Drill map: {}", pass.name()), at);
    for (i, tool) in pass.tools.iter().enumerate() {
        let row = at + Point::new(0, (i as Nm + 1) * 2 * LETTER);
        out.extend(sign(
            i,
            row + Point::new(LETTER / 2, 0),
            tool.width.clamp(SMALLEST, LETTER),
        ));
        out.extend(words(&entry(pass, tool), row + Point::new(2 * LETTER, 0)));
    }
    out
}

fn entry(pass: &Pass, tool: &Tool) -> String {
    let slots = tool.holes.iter().filter(|h| h.is_slot()).count();
    let holes = tool.holes.len() - slots;
    let count = |n: usize, one: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        _ => Some(format!("{n} {one}s")),
    };
    let counts: Vec<String> = [count(holes, "hole"), count(slots, "slot")]
        .into_iter()
        .flatten()
        .collect();
    let width = to_mm(tool.width);
    let bare = if matches!(pass.kind, PassKind::Unplated | PassKind::Back) {
        ", not plated"
    } else {
        ""
    };
    format!("{width:.3} mm / {:.4} in ({}{bare})", width / 25.4, counts.join(", "))
}

fn words(text: &str, at: Point) -> Vec<Ink> {
    let text = Text {
        text: text.into(),
        at,
        angle: 0.0,
        style: TextStyle {
            size: (LETTER, LETTER),
            thickness: Some(LINE),
            bold: false,
            italic: false,
            mirrored: false,
            h: HAlign::Left,
            v: VAlign::Middle,
            face: None,
        },
        room: None,
        layer: LayerId(0),
        knockout: false,
        outlines: None,
        visible: true,
        src: None,
    };
    let strokes = ecad_text::strokes(&text.text, &text.style);
    ecad_text::segments(&strokes)
        .map(|(a, b)| line(ecad_text::place(&text, a), ecad_text::place(&text, b)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bit_has_its_own_sign() {
        let mut seen: Vec<Vec<Ink>> = vec![];
        for i in 0..127 {
            let sign = sign(i, Point::ZERO, MM);
            assert!(!sign.is_empty() && !seen.contains(&sign), "{i}");
            seen.push(sign);
        }
    }
}

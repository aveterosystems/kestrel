//! The marks of what differs: green round what was added, red round what was removed, amber round what changed.
//! What was removed is only on the earlier board, so its marks are drawn from there.

use ecad_compare::{How, Place};
use ecad_edit::{Item, body};
use ecad_model::{Board, Point, Rect, TrackShape};
use ecad_render::{Mark, Tone};

use crate::workspace::Workspace;

impl Workspace {
    /// Round everything on the board that differs from the earlier version.
    pub(crate) fn comparison_marks(&self) -> Vec<Mark> {
        let Some(comparing) = &self.compare.comparing else {
            return vec![];
        };
        let mut marks = Vec::new();
        for difference in comparing.differences.iter() {
            let Place::Board { before, now } = difference.place else {
                continue;
            };
            let found = match (now, before) {
                (Some(item), _) => Some((&self.design.board, item)),
                (None, Some(item)) => comparing.before_board().map(|board| (board, item)),
                (None, None) => None,
            };
            if let Some((board, item)) = found {
                marks.extend(outline(board, item, tone(difference.how)));
            }
        }
        marks
    }

    /// Round the parts on the sheet on show that differ. One that was removed gets a ring where it was.
    pub(crate) fn comparison_sheet_marks(&self) -> Vec<Mark> {
        let Some(comparing) = &self.compare.comparing else {
            return vec![];
        };
        let Some(scene) = self.design.sheets.get(self.sheet).and_then(Option::as_ref) else {
            return vec![];
        };
        let mut marks = Vec::new();
        for difference in comparing.differences.iter() {
            let Place::Sheet { before, now } = &difference.place else {
                continue;
            };
            let tone = tone(difference.how);
            for spot in now.iter().filter(|spot| spot.0 as usize == self.sheet) {
                marks.extend(rectangle(scene.item_bounds(spot.1), tone));
            }
            if now.is_empty() {
                let here = before.iter().filter(|spot| spot.0 as usize == self.sheet);
                let places = here.filter_map(|spot| comparing.earlier_symbol_at(*spot));
                marks.extend(places.map(|at| Mark::Ring(at, ecad_model::mm(2.54), tone)));
            }
        }
        marks
    }
}

pub(super) fn tone(how: How) -> Tone {
    match how {
        How::Added => Tone::Added,
        How::Removed => Tone::Error,
        How::Changed => Tone::Changed,
    }
}

/// Lines along a track, a ring round a via, the outline of an area, and a box round anything else.
pub(crate) fn outline(board: &Board, item: Item, tone: Tone) -> Vec<Mark> {
    match item {
        Item::Track(n) => match board.tracks.get(n as usize).map(|t| t.shape) {
            Some(TrackShape::Line { start, end }) => vec![Mark::Line(start, end, tone)],
            Some(TrackShape::Arc(arc)) => {
                vec![Mark::Line(arc.start, arc.mid, tone), Mark::Line(arc.mid, arc.end, tone)]
            }
            None => vec![],
        },
        Item::Via(n) => board
            .vias
            .get(n as usize)
            .map_or(vec![], |v| vec![Mark::Ring(v.at, v.size / 2, tone)]),
        Item::Zone(n) => {
            let ring = board.zones.get(n as usize).and_then(|z| z.outline.first());
            ring.map_or(vec![], |ring| {
                sides(ring).map(|(a, b)| Mark::Line(a, b, tone)).collect()
            })
        }
        _ => rectangle(body(board, item), tone),
    }
}

pub(crate) fn rectangle(area: Rect, tone: Tone) -> Vec<Mark> {
    if area.is_empty() {
        return vec![];
    }
    let (a, b) = (area.min, area.max);
    let corners = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
    sides(&corners).map(|(p, q)| Mark::Line(p, q, tone)).collect()
}

fn sides(ring: &[Point]) -> impl Iterator<Item = (Point, Point)> + '_ {
    ring.iter().zip(ring.iter().cycle().skip(1)).map(|(a, b)| (*a, *b))
}

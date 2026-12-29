//! Rooms: the areas of a board that are kept for the parts of a circuit. Drawing one with two clicks, and what shows of
//! them on the board.

use std::sync::Arc;

use ecad_actions::{Action, Saying, needs::within};
use ecad_model::{Board, Point, Rect, to_mm};
use ecad_needs::{Ask, Corrections, Kind, Need, Origin, Sure, part_with};
use ecad_render::{Mark, Tone};
use gpui::Context;

use super::Listed;
use crate::workspace::Workspace;

/// How long the dashes round a room are that parts may leave, and the gaps between them.
const DASH: i64 = 1_000_000;

impl Workspace {
    /// Keeps the area between two corners for the selected parts, as one step.
    pub(crate) fn add_room(&mut self, corners: [Point; 2], cx: &mut Context<Self>) {
        let board = &self.design.board;
        let parts = self.selected_parts();
        let names: Vec<&str> = parts.iter().map(|&part| board.footprints[part].reference()).collect();
        let area = Rect::around(corners);
        if area.min.x == area.max.x || area.min.y == area.max.y {
            // The first corner stays, so the next click can do better.
            self.outlines.begin_at(corners[0]);
            return self.flash("The room needs a width and a height.", cx);
        }
        match within(board, &names, area, true) {
            Ok(ask) => {
                self.put_tool_away(cx);
                self.act(Action::SetLayoutNeeds(vec![Saying::Needed(by_hand(ask))]), cx);
            }
            Err(why) => self.flash(why, cx),
        }
    }

    /// Lets the parts of a room go elsewhere, or keeps them in it.
    pub(super) fn change_room(&mut self, room: &Listed, cx: &mut Context<Self>) {
        if let Ask::Within { parts, area, firm } = &room.need.ask {
            let ask = Ask::Within {
                parts: parts.clone(),
                area: *area,
                firm: !firm,
            };
            let need = Need {
                reason: room.need.reason.clone(),
                ..by_hand(ask)
            };
            self.act(Action::SetLayoutNeeds(vec![Saying::Needed(need)]), cx);
        }
    }

    /// The rooms of a board, each named after its main part. The one looked at is gold.
    pub(crate) fn room_marks(&self, board: &Board) -> Vec<Mark> {
        if board.layout_needs.is_none() || !self.board_shows.extras.contains("rooms") {
            return vec![];
        }
        let chosen = self.chosen_need().and_then(|one| one.need.ask.key());
        let mut marks = vec![];
        for need in Corrections::on(board).needs {
            let Ask::Within { parts, area, firm } = &need.ask else {
                continue;
            };
            let tone = match chosen.is_some() && need.ask.key() == chosen {
                true => Tone::Gold,
                false => Tone::Ink,
            };
            let lines = sides(area).into_iter().flat_map(|side| match firm {
                true => vec![side],
                false => dashes(side),
            });
            marks.extend(lines.map(|(from, to)| Mark::Line(from, to, tone)));
            marks.push(Mark::Words(area.min, name(board, parts).into()));
        }
        marks
    }
}

fn by_hand(ask: Ask) -> Need {
    Need {
        kind: Kind::Other,
        ask,
        reason: String::new(),
        sure: Sure::Certain,
        origin: Origin::User,
    }
}

/// Such as "U1 and 6 more", after the part with the most pins. Properties and the table have them all.
fn name(board: &Board, parts: &[Arc<str>]) -> String {
    let named = parts.iter().filter_map(|id| part_with(board, id));
    let main = named
        .map(|part| &board.footprints[part])
        .max_by_key(|part| part.pads.len());
    let main = main.map_or("Parts", |part| part.reference());
    match parts.len() {
        0 | 1 => main.to_owned(),
        count => format!("{main} and {} more", count - 1),
    }
}

fn sides(area: &Rect) -> [(Point, Point); 4] {
    let (right_top, left_bottom) = (Point::new(area.max.x, area.min.y), Point::new(area.min.x, area.max.y));
    [
        (area.min, right_top),
        (right_top, area.max),
        (area.max, left_bottom),
        (left_bottom, area.min),
    ]
}

fn dashes((from, to): (Point, Point)) -> Vec<(Point, Point)> {
    let count = ((from.distance(to) as i64 / DASH) | 1).max(3);
    let at = |n: i64| {
        let part = n as f64 / count as f64;
        Point::mm(
            to_mm(from.x) + to_mm(to.x - from.x) * part,
            to_mm(from.y) + to_mm(to.y - from.y) * part,
        )
    };
    (0..count).step_by(2).map(|n| (at(n), at(n + 1))).collect()
}

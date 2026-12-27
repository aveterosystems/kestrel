//! From clicks to a dimension on the board: the measured places, then where the crossbar or the text goes.

use ecad_dimension::{crossbar_to, drawn, end_at, settle, text_beside};
use ecad_edit::{Command, New};
use ecad_model::{Dimension, LayerSet, Point, ShapeKind};
use ecad_render::{Mark, Tone};
use gpui::{App, Context, Window};

use super::{Kind, anchors, with_whole_dimensions};
use crate::{
    outlines::{gold, pieces},
    sheet_tools::Naming,
    workspace::{Selection, Workspace},
};

/// How near a pad, an end or a corner a click lands on it, in pixels.
const REACH: f64 = 8.;

impl Workspace {
    /// Where a click of the tool lands. A measured place is on a pad, an end or a corner if there is one near, and the
    /// far end of a radius on the circle. All else is on the grid.
    pub(crate) fn dimension_landing(&self, at: Point, cx: &App) -> Point {
        let points = self.outlines.points();
        let kind = self.settings.outlines.dimension.kind;
        match (kind, points) {
            (Kind::Radius, &[centre]) => self.on_circle(centre, at, cx),
            (_, []) | (Kind::Linear | Kind::Aligned, [_]) => self.anchor_at(at, cx).unwrap_or(self.on_grid(at)),
            _ => self.on_grid(at),
        }
    }

    /// The pad, end or corner within reach of a place.
    pub(crate) fn anchor_at(&self, at: Point, cx: &App) -> Option<Point> {
        anchors::nearest(&self.design.board, self.seen(), at, self.pixels_on_board(REACH, cx))
    }

    /// The nearest place on the circle round a centre, or else where a click would land with nothing there.
    pub(crate) fn on_circle(&self, centre: Point, at: Point, cx: &App) -> Point {
        let at = self.anchor_at(at, cx).unwrap_or(self.on_grid(at));
        let away = centre.distance(at);
        let radius = anchors::radius_round(&self.design.board, self.seen(), centre, away);
        match radius.filter(|_| away > 0.) {
            Some(radius) => {
                let way = at - centre;
                let part = |v: i64| (v as f64 * radius / away).round() as i64;
                centre + Point::new(part(way.x), part(way.y))
            }
            None => at,
        }
    }

    fn seen(&self) -> LayerSet {
        self.visible_layers().collect()
    }

    /// The dimension that the clicks so far make. `None` when there is no layer to draw it on.
    fn dimension_through(&self, points: &[Point]) -> Option<Dimension> {
        let mut new = self.next_dimension()?;
        new.start = *points.first()?;
        new.end = new.start;
        if let Some(&end) = points.get(1) {
            end_at(&mut new, end);
        }
        text_beside(&mut new, self.dimension_unit());
        if let Some(&pointer) = points.get(2) {
            crossbar_to(&mut new, pointer);
        }
        settle(&mut new, self.dimension_unit());
        Some(new)
    }

    /// The next dimension with the text and the line of its layer, before it measures anything.
    pub(super) fn next_dimension(&self) -> Option<Dimension> {
        let (board, layer) = (&self.design.board, self.drawing_layer()?);
        let at = Point::ZERO;
        let line = ShapeKind::Line { start: at, end: at };
        match (
            New::text(board, &self.text_limits(), layer, at, ""),
            New::drawing(board, layer, line, false),
        ) {
            (New::Text(text), New::Shape(line)) => Some(self.settings.outlines.dimension.dimension(
                text,
                line.width,
                self.dimension_unit(),
            )),
            _ => None,
        }
    }

    /// All clicks of one have been made. A leader asks for its text, and the others go on the board.
    pub(crate) fn dimension_clicked(&mut self, points: &[Point], window: &mut Window, cx: &mut Context<Self>) {
        let Some(new) = self.dimension_through(points) else {
            return self.flash("No layer to draw on.", cx);
        };
        if self.settings.outlines.dimension.kind == Kind::Leader {
            return self.ask_name(new.end, "", Naming::Leader(Box::new(new)), window, cx);
        }
        self.add_dimension(new, cx);
    }

    /// Puts a leader on the board with its text. False when it cannot be, and the box stays.
    pub(crate) fn add_leader(&mut self, mut leader: Dimension, words: &str, cx: &mut Context<Self>) -> bool {
        leader.value.said = Some(words.into());
        text_beside(&mut leader, self.dimension_unit());
        settle(&mut leader, self.dimension_unit());
        self.add_dimension(leader, cx)
    }

    fn add_dimension(&mut self, new: Dimension, cx: &mut Context<Self>) -> bool {
        let layer = new.layer;
        let (of, to) = (None, Box::new(new));
        let Some(change) = self.edit(&Command::Dimension { of, to }, cx) else {
            return false;
        };
        self.show_drawings_on(layer, cx);
        let added = Selection::of(change.added.iter().copied());
        self.select(with_whole_dimensions(&self.design.board, added), false, cx);
        true
    }

    /// What the clicks so far and one at the pointer would make, or the leader whose text is being typed, and a ring round the pad or corner it is on.
    pub(crate) fn dimension_marks(&self, points: &[Point], cx: &App) -> Vec<Mark> {
        if let Some(leader) = self.leader_to_name() {
            return lines_of(leader);
        }
        let mut marks = match points {
            [] | [_] => vec![],
            _ => self.dimension_through(points).map_or(vec![], |new| lines_of(&new)),
        };
        let at = points.last().copied();
        if let Some(at) = at.filter(|&at| points.len() < 3 && self.anchor_at(at, cx) == Some(at)) {
            marks.push(Mark::Ring(at, self.pixels_on_board(7., cx) as i64, Tone::Gold));
        }
        marks
    }
}

/// The lines of a dimension and the strokes of its text.
pub(super) fn lines_of(dimension: &Dimension) -> Vec<Mark> {
    let drawn = drawn(dimension, None);
    let mut lines: Vec<_> = drawn.shapes.iter().flat_map(|shape| pieces(&shape.kind)).collect();
    if let Some(text) = &drawn.text {
        let strokes = ecad_text::strokes(&text.text, &text.style);
        let on_board = |at| ecad_text::place(text, at);
        lines.extend(ecad_text::segments(&strokes).map(|(from, to)| (on_board(from), on_board(to))));
    }
    gold(lines)
}

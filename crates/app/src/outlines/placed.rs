//! What is made from a fixed number of clicks: a box, circle or arc drawn on a layer, the board's outline as a box, a
//! mounting hole, and a text, whose words are asked for where it goes. Lines and outlines clicked corner by corner
//! become drawings here too.

use ecad_edit::{Command, Item, New, Setting, TextSetting};
use ecad_model::{LayerId, MoreLimits, Point, ShapeKind};
use gpui::{Context, Window};

use crate::{
    sheet_shapes::SHEET_SHAPE,
    sheet_tools::Naming,
    workspace::{Selection, Workspace},
};

impl Workspace {
    /// A click with a tool that makes what it makes once it has enough of them.
    pub(super) fn point_pressed(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        // A room is for what is selected.
        if self.outlines.points.is_empty() && self.tool != "partroom" {
            self.select(Selection::Nothing, false, cx);
        }
        if self.tool == "dim" && self.outlines.points[..] == [at] {
            // Nothing to measure from a place to itself.
            return;
        }
        self.outlines.points.push(at);
        if self.outlines.points.len() < self.settings.outlines.clicks(self.tool) {
            return cx.notify();
        }
        let points = std::mem::take(&mut self.outlines.points);
        match (self.tool, &points[..]) {
            ("outline", &[a, b]) => self.edge_box(a, b, cx),
            ("partroom", &[a, b]) => self.add_room([a, b], cx),
            ("hole", &[at]) => self.place_hole(at, cx),
            ("gridorigin" | "drillorigin", &[at]) => self.origin_clicked(at, cx),
            ("text", &[at]) => self.ask_for_board_text(at, window, cx),
            ("dim", points) => self.dimension_clicked(points, window, cx),
            (tool, _) => match self.settings.outlines.shape_of(tool).shape(&points) {
                Ok(kind) if tool == SHEET_SHAPE => self.put_on_sheet(vec![kind], cx),
                Ok(kind) => {
                    let new = self.drawings_of(vec![kind]);
                    self.put_drawings(new, cx);
                }
                Err(why) => {
                    // The last click is taken back, so the next one can do better.
                    self.outlines.points = points[..points.len() - 1].to_vec();
                    self.flash(why, cx);
                }
            },
        }
        cx.notify();
    }

    /// New drawings on the layer chosen for them, filled if that is chosen.
    pub(super) fn drawings_of(&self, kinds: Vec<ShapeKind>) -> Option<Vec<New>> {
        let layer = self.drawing_layer()?;
        let filled = self.settings.outlines.filled;
        let board = &self.design.board;
        Some(
            kinds
                .into_iter()
                .map(|k| New::drawing(board, layer, k, filled))
                .collect(),
        )
    }

    fn put_drawings(&mut self, new: Option<Vec<New>>, cx: &mut Context<Self>) {
        match new {
            Some(new) => self.put_outline(new, cx),
            None => self.flash("No layer to draw on.", cx),
        }
    }

    fn place_hole(&mut self, at: Point, cx: &mut Context<Self>) {
        let hole = self.settings.outlines.hole();
        let new = match New::mounting_hole(&self.design.board, hole, at) {
            Ok(new) => new,
            Err(why) => return self.flash(why.to_string(), cx),
        };
        let Some(change) = self.edit(&Command::Add(vec![new]), cx) else {
            return;
        };
        self.select(Selection::of(change.added.iter().copied()), false, cx);
        let name = change
            .added
            .first()
            .and_then(|&item| match item {
                Item::Footprint(n) => self.design.board.footprints.get(n as usize),
                _ => None,
            })
            .map_or(String::new(), |f| f.reference().to_owned());
        self.flash(
            format!("Mounting hole {name}, {}.", self.settings.outlines.hole_size()),
            cx,
        );
    }

    fn ask_for_board_text(&mut self, at: Point, window: &mut Window, cx: &mut Context<Self>) {
        let Some(layer) = self.drawing_layer() else {
            return self.flash("No layer for text.", cx);
        };
        self.ask_name(at, "", Naming::BoardText(layer), window, cx);
    }

    /// Opens the box over a text of the board to change what it says. False when the item is no such text.
    pub(crate) fn ask_for_board_words(&mut self, item: Item, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Item::Text(n) = item else { return false };
        let Some(text) = self.design.board.texts.get(n as usize) else {
            return false;
        };
        let at = text.at;
        let words = self.dimension_said(item).unwrap_or_else(|| text.text.to_string());
        self.ask_name(at, &words, Naming::BoardWords(item), window, cx);
        true
    }

    /// Puts a text on the board. False when it cannot be, and the box stays.
    pub(crate) fn add_board_text(&mut self, at: Point, layer: LayerId, words: &str, cx: &mut Context<Self>) -> bool {
        let new = New::text(&self.design.board, &self.text_limits(), layer, at, words);
        let Some(change) = self.edit(&Command::Add(vec![new]), cx) else {
            return false;
        };
        self.select(Selection::of(change.added.iter().copied()), false, cx);
        self.show_drawings_on(layer, cx);
        true
    }

    /// The board's own least sizes of texts.
    pub(crate) fn text_limits(&self) -> MoreLimits {
        let demands = self.design.demands.board.as_ref();
        demands.map(|s| s.limits.clone()).unwrap_or_default()
    }

    /// Changes what a text of the board says. False when it cannot be, and the box stays.
    pub(crate) fn reword_board_text(&mut self, item: Item, words: &str, cx: &mut Context<Self>) -> bool {
        if let Some(was) = self.dimension_said(item) {
            return was == words || self.say_on_dimension(item, words, cx);
        }
        let to = Setting::Text(TextSetting::Words(words.into()));
        self.edit(&Command::Set { items: vec![item], to }, cx).is_some()
    }
}

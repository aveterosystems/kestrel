//! Text boxes. The cells of tables say the same.

use ecad_model::{Nm, Point, Rect, SchFill, SchShape, SchText, ShapeKind, TextStyle};

use super::reader::{DEFAULT_TEXT_SIZE, DrawnIn, Reader, words_of};
use super::shapes::fill;
use super::texts::{level_or_up, not_mirrored};
use crate::Node;
use crate::values::{Effects, Stroke, angle, effects, point, shared_text, stroke};

/// What the words of a text box say, before they are put together.
#[derive(Default)]
pub(super) struct Written<'a> {
    from: Option<Point>,
    /// The far corner, or how far it is from the first one.
    to: Option<Point>,
    size: Option<Point>,
    angle: f64,
    looks: Option<Effects>,
    border: Option<Stroke>,
    pub fill: SchFill,
    margins: Option<Node<'a>>,
}

impl Written<'_> {
    pub fn area(&self) -> Option<Rect> {
        let from = self.from?;
        Some(Rect::around([from, self.to.or_else(|| Some(from + self.size?))?]))
    }

    pub fn is_upright(&self) -> bool {
        level_or_up(self.angle) != 0.0
    }
}

impl<'a> Reader<'a> {
    /// Gives the text, and the box if it has a line or a fill.
    pub fn text_box(
        &mut self,
        node: Node<'a>,
        drawn_in: DrawnIn,
        shapes: &mut Vec<SchShape>,
        texts: &mut Vec<SchText>,
    ) {
        let written = self.read_text_box(node);
        let Some(area) = written.area() else {
            self.notes.problem("a text box without a place and size", node);
            return;
        };
        let area = Rect::around([drawn_in.place(area.min), drawn_in.place(area.max)]);
        let src = Some(node.id());
        if written.border.is_some() || written.fill != SchFill::None {
            shapes.push(SchShape {
                kind: ShapeKind::Rect {
                    a: area.min,
                    b: area.max,
                    radius: 0,
                },
                width: written.border.as_ref().map_or(-1, |b| b.width),
                style: written.border.as_ref().and_then(|b| b.style).unwrap_or_default(),
                fill: written.fill,
                colour: written.border.as_ref().and_then(|b| b.colour),
                src,
            });
        }
        texts.push(SchText {
            text: words_of(node).next().map(shared_text).unwrap_or_default(),
            at: area.min,
            angle: level_or_up(written.angle),
            style: self.box_style(written),
            visible: true,
            boxed: Some((area.max.x - area.min.x, area.max.y - area.min.y)),
            src,
        });
    }

    /// How the text of a box is drawn.
    pub fn box_style(&mut self, written: Written<'a>) -> TextStyle {
        let looks = written
            .looks
            .unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, &mut self.notes));
        if let Some(margins) = written.margins {
            let line_width = written.border.map_or(0, |b| b.width);
            if !are_usual_margins(margins, looks.style.size.1, line_width) {
                self.notes.approximate("the margins of a text box", margins);
            }
        }
        not_mirrored(looks.style)
    }

    pub fn read_text_box(&mut self, node: Node<'a>) -> Written<'a> {
        let mut written = Written::default();
        for word in node.args().filter(|word| word.is_list()) {
            match word.head() {
                b"at" | b"start" => {
                    written.from = point(word);
                    written.angle = angle(word);
                }
                b"end" => written.to = point(word),
                b"size" => written.size = point(word),
                b"stroke" => written.border = Some(stroke(word, &mut self.notes)),
                b"fill" => written.fill = fill(word),
                b"effects" => written.looks = Some(effects(Some(word), DEFAULT_TEXT_SIZE, &mut self.notes)),
                // Which cells one covers is up to the table.
                b"span" => {}
                b"margins" => written.margins = Some(word),
                _ => self.flag(word),
            }
        }
        written
    }
}

/// Whether the margins are what KiCad leaves round the text when nobody chose them.
pub(crate) fn are_usual_margins(margins: Node, letter_height: Nm, line_width: Nm) -> bool {
    let height = letter_height as f64;
    let usual = [height * 0.8, height * 0.75 + line_width as f64 / 2.0].map(|m| m as Nm);
    margins.args().all(|margin| {
        let margin = margin.length();
        usual.iter().any(|u| margin.is_some_and(|m| (m - u).abs() < 1_000))
    })
}

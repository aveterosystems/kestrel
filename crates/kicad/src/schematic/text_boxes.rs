//! Text boxes, and tables, whose cells are made the same way.

use ecad_model::{Nm, Point, Rect, SchFill, SchShape, SchText, ShapeKind};

use super::reader::{DEFAULT_TEXT_SIZE, DrawnIn, Reader, words_of};
use super::shapes::fill;
use super::texts::{level_or_up, not_mirrored};
use crate::Node;
use crate::values::{Effects, Stroke, angle, effects, point, shared_text, stroke, table_rules};

/// What the words of a text box say, before they are put together.
#[derive(Default)]
struct Written<'a> {
    from: Option<Point>,
    /// The far corner, or how far it is from the first one.
    to: Option<Point>,
    size: Option<Point>,
    angle: f64,
    looks: Option<Effects>,
    border: Option<Stroke>,
    fill: SchFill,
    margins: Option<Node<'a>>,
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
        let to = written.to.or_else(|| Some(written.from? + written.size?));
        let (Some(from), Some(to)) = (written.from, to) else {
            self.notes.problem("a text box without a place and size", node);
            return;
        };
        let area = Rect::around([drawn_in.place(from), drawn_in.place(to)]);
        let src = Some(node.id());
        // A table draws the lines round its cells itself, and only fills them here.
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
        let looks = written
            .looks
            .unwrap_or_else(|| effects(None, DEFAULT_TEXT_SIZE, &mut self.notes));
        if let Some(margins) = written.margins {
            let line_width = written.border.map_or(0, |b| b.width);
            if !are_usual_margins(margins, looks.style.size.1, line_width) {
                self.notes.approximate("the space round the text of a box", margins);
            }
        }
        texts.push(SchText {
            text: words_of(node).next().map(shared_text).unwrap_or_default(),
            at: area.min,
            angle: level_or_up(written.angle),
            style: not_mirrored(looks.style),
            visible: true,
            boxed: Some((area.max.x - area.min.x, area.max.y - area.min.y)),
            src,
        });
    }

    fn read_text_box(&mut self, node: Node<'a>) -> Written<'a> {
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

    pub fn table(&mut self, node: Node<'a>, shapes: &mut Vec<SchShape>, texts: &mut Vec<SchText>) {
        let mut cells = Vec::new();
        let before_all = (shapes.len(), texts.len());
        for cell in node.get("cells").into_iter().flat_map(Node::args) {
            let covers = |n| cell.get("span").and_then(|s| s.arg(n)?.integer()).unwrap_or(1);
            let before = texts.len();
            self.text_box(cell, DrawnIn::Sheet, shapes, texts);
            let Some(SchText {
                at,
                boxed: Some((width, height)),
                ..
            }) = texts.get(before)
            else {
                return;
            };
            let (a, b) = (*at, *at + Point::new(*width, *height));
            let corners = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)];
            cells.push((corners, (covers(0), covers(1))));
        }
        // Cells are not items of their own.
        let (shapes_from, texts_from) = before_all;
        shapes[shapes_from..].iter_mut().for_each(|s| s.src = Some(node.id()));
        texts[texts_from..].iter_mut().for_each(|t| t.src = Some(node.id()));
        texts.retain(|t| !t.text.is_empty() || t.boxed.is_none());
        for (start, end, stroke) in table_rules(node, &cells, &mut self.notes) {
            shapes.push(SchShape {
                kind: ShapeKind::Line { start, end },
                width: stroke.width,
                style: stroke.style.unwrap_or_default(),
                fill: SchFill::None,
                colour: stroke.colour,
                src: Some(node.id()),
            });
        }
    }
}

/// Whether the margins are what KiCad leaves round the text when nobody chose them.
fn are_usual_margins(margins: Node, letter_height: Nm, line_width: Nm) -> bool {
    let height = letter_height as f64;
    let usual = [height * 0.8, height * 0.75 + line_width as f64 / 2.0].map(|m| m as Nm);
    margins.args().all(|margin| {
        let margin = margin.length();
        usual.iter().any(|u| margin.is_some_and(|m| (m - u).abs() < 1_000))
    })
}

//! Drawn lines and shapes, texts, text boxes, tables and rule areas.

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::points::{at, pts};
use super::UNSAVED;
use super::looks::{fill, put, stroke};
use super::thing::Drawing;
use super::words::Words;
use crate::values::point;
use crate::{Error, Node, length, number, quote};

/// The corners of a row of lines, or of an outline.
fn corners(shapes: &[&SchShape]) -> Option<Vec<Point>> {
    if let [
        SchShape {
            kind: ShapeKind::Polygon(rings),
            ..
        },
    ] = shapes
    {
        return rings.first().cloned();
    }
    let mut corners = Vec::new();
    for shape in shapes {
        let ShapeKind::Line { start, end } = shape.kind else {
            return None;
        };
        if corners.last().is_none_or(|last| *last != start) {
            corners.push(start);
        }
        corners.push(end);
    }
    (corners.len() == shapes.len() + 1).then_some(corners)
}

/// The word for a shape, and the lists that say where it is.
pub(super) fn outline(shapes: &[&SchShape]) -> Option<(&'static str, Vec<(&'static str, String)>)> {
    let own = |name, p| (name, at(name, p));
    Some(match &shapes.first()?.kind {
        ShapeKind::Line { .. } | ShapeKind::Polygon(_) => ("polyline", vec![("pts", pts(&corners(shapes)?))]),
        ShapeKind::Arc(a) => ("arc", vec![own("start", a.start), own("mid", a.mid), own("end", a.end)]),
        ShapeKind::Circle { centre, radius } => (
            "circle",
            vec![
                own("center", *centre),
                ("radius", format!("(radius {})", length(*radius))),
            ],
        ),
        ShapeKind::Rect { a, b, radius } => {
            let mut lists = vec![own("start", *a), own("end", *b)];
            if *radius > 0 {
                lists.push(("radius", format!("(radius {})", length(*radius))));
            }
            ("rectangle", lists)
        }
        ShapeKind::Bezier(points) => ("bezier", vec![("pts", pts(points))]),
    })
}

fn line_of(shape: &SchShape) -> String {
    stroke(shape.width, shape.style, shape.colour, "solid")
}

impl Words {
    pub fn drawing(self, new: &Drawing, uuid: &str) -> Result<String, Error> {
        let uuid = self.uuid(uuid);
        if let [text] = new.texts[..] {
            return Ok(match text.boxed {
                Some(size) => self.text_box(text, size, new.shapes.first().copied(), &uuid),
                None => {
                    let place = format!(
                        "(at {} {} {})",
                        length(text.at.x),
                        length(text.at.y),
                        number(text.angle)
                    );
                    let sim = self.flag("exclude_from_sim", false);
                    let (words, effects) = (quote(&self.value(&text.text)), self.effects(&text.style, false));
                    format!("(text {words}{sim} {place} {effects} {uuid})")
                }
            });
        }
        let first = new.shapes.first().ok_or(UNSAVED)?;
        let (word, lists) = outline(&new.shapes).ok_or(UNSAVED)?;
        let lists: String = lists.into_iter().map(|(_, text)| format!(" {text}")).collect();
        let shape = |name: &str| format!("({word}{lists} {} {}{name})", line_of(first), fill(first.fill));
        Ok(match new.is_area {
            true => format!("(rule_area {})", shape(&format!(" {uuid}"))),
            false => shape(&format!(" {uuid}")),
        })
    }

    fn text_box(self, text: &SchText, (width, height): (Nm, Nm), border: Option<&SchShape>, uuid: &str) -> String {
        let place = format!(
            "(at {} {} {})",
            length(text.at.x),
            length(text.at.y),
            number(text.angle)
        );
        let line = border.map_or_else(|| stroke(-1, LineStyle::Solid, None, "solid"), line_of);
        let inside = fill(border.map_or(SchFill::None, |b| b.fill));
        let (words, effects) = (quote(&self.value(&text.text)), self.effects(&text.style, false));
        let sim = self.flag("exclude_from_sim", false);
        let size = format!("(size {} {})", length(width), length(height));
        format!("(text_box {words}{sim} {place} {size} {line} {inside} {effects} {uuid})")
    }

    pub fn change_drawing(self, f: &mut Fragment, node: Node, old: &Drawing, new: &Drawing) -> Result<(), Error> {
        match node.head() {
            b"table" => return change_table(f, node, old, new),
            b"rule_area" => {
                let line = node.get("polyline").ok_or(UNSAVED)?;
                return change_shape(f, line, &old.shapes, &new.shapes);
            }
            _ => {}
        }
        let ([was], [is]) = (&old.texts[..], &new.texts[..]) else {
            return change_shape(f, node, &old.shapes, &new.shapes);
        };
        match is.boxed {
            Some(size) => self.change_box(f, node, is, size)?,
            None => f.point(node.get("at").ok_or(UNSAVED)?, is.at)?,
        }
        if was.text != is.text {
            let mut words = crate::schematic::words_of(node);
            f.replace(words.next().ok_or(UNSAVED)?, &quote(&self.value(&is.text)))?;
        }
        if was.angle != is.angle {
            f.angle(node.get("at").or_else(|| node.get("start")).ok_or(UNSAVED)?, is.angle)?;
        }
        self.restyle(f, node, &was.style, &is.style)?;
        change_line(f, node, old.shapes.first().copied(), new.shapes.first().copied())
    }

    /// Where a text box is. Older ones have two corners, and others may start at any of the four.
    fn change_box(self, f: &mut Fragment, node: Node, new: &SchText, (width, height): (Nm, Nm)) -> Result<(), Error> {
        let far = new.at + Point::new(width, height);
        let from = node.get("at").or_else(|| node.get("start")).ok_or(UNSAVED)?;
        let start = point(from).ok_or(UNSAVED)?;
        let (to, end) = match (node.get("end"), node.get("size")) {
            (Some(end), _) => (end, point(end).ok_or(UNSAVED)?),
            (None, Some(size)) => (size, start + point(size).ok_or(UNSAVED)?),
            (None, None) => return Err(UNSAVED),
        };
        if Rect::around([start, end]) == Rect::around([new.at, far]) {
            return Ok(());
        }
        f.point(from, new.at)?;
        f.point(to, if to.head() == b"end" { far } else { far - new.at })
    }
}

fn change_shape(f: &mut Fragment, node: Node, old: &[&SchShape], new: &[&SchShape]) -> Result<(), Error> {
    let ((_, was), (word, is)) = outline(old).zip(outline(new)).ok_or(UNSAVED)?;
    if word.as_bytes() != node.head() {
        return Err(UNSAVED);
    }
    if was != is {
        // An arc in an old file has more lists that say where it is.
        for list in node
            .args()
            .filter(|n| matches!(n.head(), b"radius" | b"angles" | b"mid"))
        {
            if !is.iter().any(|(name, _)| name.as_bytes() == list.head()) {
                f.remove(list)?;
            }
        }
        for (name, text) in &is {
            put(f, node, name, &["pts", "start", "mid", "center", "end"], Some(text))?;
        }
    }
    change_line(f, node, old.first().copied(), new.first().copied())
}

fn change_line(f: &mut Fragment, node: Node, old: Option<&SchShape>, new: Option<&SchShape>) -> Result<(), Error> {
    let looks = |s: &SchShape| (s.width, s.style, s.colour);
    if old.map(looks) != new.map(looks) {
        put(
            f,
            node,
            "stroke",
            &["pts", "end", "radius", "size"],
            new.map(line_of).as_deref(),
        )?;
    }
    if old.map(|s| s.fill) != new.map(|s| s.fill) {
        put(f, node, "fill", &["stroke"], new.map(|s| fill(s.fill)).as_deref())?;
    }
    Ok(())
}

/// A table can only be moved as a whole.
fn change_table(f: &mut Fragment, node: Node, old: &Drawing, new: &Drawing) -> Result<(), Error> {
    let by = old.moved_to(new).ok_or(UNSAVED)?;
    for cell in node.get("cells").into_iter().flat_map(Node::args) {
        for name in ["at", "start", "end"] {
            if let Some((list, p)) = cell.get(name).and_then(|list| Some((list, point(list)?))) {
                f.point(list, p + by)?;
            }
        }
    }
    Ok(())
}

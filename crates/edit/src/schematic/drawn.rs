//! The lines, shapes, pictures and tables on a sheet: their corners, and moving, adding and taking one away.
//!
//! Lines one after another are one drawing, as in a file, though the model has a shape for each. They have the same
//! `src`. A row that ends where it began is an outline, whose first corner is there again as its last.

use ecad_model::*;
use ecad_nets::Item;

use super::command::{Error, Setting};
use super::draft::check_place;
use super::pictures::{scale_from, stretched};
use super::tables;
use super::work::Work;
use crate::outline::{Grip, box_corners, corner_moved};

const NONE: Error = Error::Unfit("Only lines and shapes have corners to move.");

/// The shapes of the drawing that one of them belongs to, by their places in the list of the sheet. None for the
/// box round a text, which is changed in another way.
pub fn drawing_of(sheet: &Sheet, shape: u32) -> Vec<u32> {
    let Some(src) = sheet.shapes.get(shape as usize).map(|s| s.src) else {
        return vec![];
    };
    if src.is_some() && sheet.texts.iter().any(|text| text.src == src) {
        return vec![];
    }
    let all = (0..).zip(sheet.shapes.iter());
    all.filter(|(n, s)| *n == shape || src.is_some() && s.src == src)
        .map(|(n, _)| n)
        .collect()
}

/// A row of lines from corner to corner, or one outline if it ends where it began.
pub fn row(corners: Vec<Point>) -> Vec<ShapeKind> {
    if is_closed(&corners) {
        return vec![ShapeKind::Polygon(vec![corners])];
    }
    let line = |w: &[Point]| ShapeKind::Line { start: w[0], end: w[1] };
    corners.windows(2).map(line).collect()
}

/// The places a drawing, a text box or a picture can be taken by: its corners, and the middles of its lines, which
/// become corners. A table is taken by the ends of its lines.
pub fn drawing_grips(sheet: &Sheet, drawing: Item) -> Vec<Grip> {
    if let Item::Table(n) = drawing {
        return sheet.tables.get(n as usize).map(tables::grips).unwrap_or_default();
    }
    match Form::of(sheet, drawing) {
        Some(Form::Row { corners, .. }) => {
            let own = &corners[..corners.len() - usize::from(is_closed(&corners))];
            let middles = corners.windows(2).map(|w| Grip::Middle(w[0], w[1]));
            own.iter().map(|&at| Grip::Corner(at)).chain(middles).collect()
        }
        Some(Form::Other(kind)) => match kind {
            ShapeKind::Rect { a, b, .. } => box_corners(a, b).map(Grip::Corner).into(),
            ShapeKind::Arc(arc) => [arc.start, arc.mid, arc.end].map(Grip::Corner).into(),
            ShapeKind::Circle { centre, radius } => [centre, centre + Point::new(radius, 0)].map(Grip::Corner).into(),
            ShapeKind::Bezier(points) => points.map(Grip::Corner).into(),
            _ => vec![],
        },
        None => vec![],
    }
}

/// What a drawing is with a corner moved, or with a new one at a place. A picture keeps its proportions, and the corner
/// across from the one that is moved. In a table the column or row before the line gets another size.
pub fn drag_drawing(sheet: &Sheet, drawing: Item, grip: Grip, to: Point) -> Result<Setting, Error> {
    if let (Item::Table(n), Grip::Corner(from)) = (drawing, grip) {
        let table = sheet
            .tables
            .get(n as usize)
            .and_then(|table| tables::dragged(table, from, to));
        return Ok(Setting::Table(Box::new(table.ok_or(NONE)?)));
    }
    drag_outline(sheet, drawing, grip, to).map(Setting::Shape)
}

fn drag_outline(sheet: &Sheet, drawing: Item, grip: Grip, to: Point) -> Result<Vec<ShapeKind>, Error> {
    if let (Item::Picture(n), Grip::Corner(from)) = (drawing, grip) {
        return stretched(sheet.pictures.get(n as usize).ok_or(NONE)?, from, to);
    }
    match (Form::of(sheet, drawing).ok_or(NONE)?, grip) {
        (Form::Row { mut corners, outline }, grip) => {
            match grip {
                Grip::Corner(from) => corners.iter_mut().filter(|at| **at == from).for_each(|at| *at = to),
                Grip::Middle(a, b) => {
                    let at = corners.windows(2).position(|w| w == [a, b]).ok_or(NONE)?;
                    corners.insert(at + 1, to);
                }
            }
            remade(corners, outline)
        }
        (Form::Other(ShapeKind::Arc(arc)), Grip::Corner(from)) if from == arc.mid => {
            Ok(vec![ShapeKind::Arc(Arc3 { mid: to, ..arc })])
        }
        (Form::Other(ShapeKind::Bezier(points)), Grip::Corner(from)) => {
            Ok(vec![ShapeKind::Bezier(points.map(|p| if p == from { to } else { p }))])
        }
        (Form::Other(kind), Grip::Corner(from)) => Ok(vec![corner_moved(&kind, from, to).ok_or(NONE)?]),
        (Form::Other(_), Grip::Middle(..)) => Err(NONE),
    }
}

/// What a row of lines or an outline is without one of its corners.
pub fn without_corner(sheet: &Sheet, drawing: Item, at: Point) -> Result<Vec<ShapeKind>, Error> {
    let Some(Form::Row { mut corners, outline }) = Form::of(sheet, drawing) else {
        return Err(Error::Unfit("Only corners of lines and polygons can be removed."));
    };
    let was_closed = is_closed(&corners);
    corners.retain(|&corner| corner != at);
    if was_closed && corners.first() != corners.last() {
        corners.push(corners[0]);
    }
    if was_closed && corners.len() < 4 {
        return Err(Error::Unfit("An outline needs at least three corners."));
    }
    remade(corners, outline)
}

/// The area of a text box. `None` for a text without a box.
pub fn text_box(sheet: &Sheet, text: u32) -> Option<Rect> {
    box_of(sheet.texts.get(text as usize)?)
}

/// The text whose box a shape draws. `None` for a drawing of its own.
pub fn text_in_box(sheet: &Sheet, shape: u32) -> Option<u32> {
    let src = sheet.shapes.get(shape as usize)?.src?;
    let text = (0..).zip(sheet.texts.iter()).find(|(_, text)| text.src == Some(src))?.0;
    text_box(sheet, text).map(|_| text)
}

/// The area of the box a text is in.
pub(super) fn box_of(text: &SchText) -> Option<Rect> {
    let (wide, high) = text.boxed?;
    Some(Rect::around([text.at, text.at + Point::new(wide, high)]))
}

/// Makes a text box fill an area, with the outline that is drawn round it.
pub(super) fn set_box(work: &mut Work, src: Source, area: Rect) -> Result<(), Error> {
    let size = area.max - area.min;
    if size.x <= 0 || size.y <= 0 {
        return Err(Error::Unfit("A box needs a size."));
    }
    check_place(area.min)?;
    check_place(area.max)?;
    for text in work.texts.iter_mut().filter(|t| t.src == src && t.boxed.is_some()) {
        (text.at, text.boxed) = (area.min, Some((size.x, size.y)));
    }
    for outline in work.shapes.iter_mut().filter(|s| s.src == src) {
        outline.kind = ShapeKind::Rect {
            a: area.min,
            b: area.max,
            radius: 0,
        };
    }
    Ok(())
}

/// Puts other shapes in the place of those of a drawing. It keeps its width, colours and place among the others.
/// A text box takes one rectangle, as its size and place.
pub(super) fn reshape(work: &mut Work, src: Source, kinds: &[ShapeKind]) -> Result<(), Error> {
    if let Some(picture) = work.pictures.iter_mut().find(|p| p.src == src) {
        let [ShapeKind::Rect { a, b, .. }] = kinds else {
            return Err(NONE);
        };
        let area = Rect::around([*a, *b]);
        let scale = (area.max.x - area.min.x) as f64 / picture.file.size().0;
        return scale_from(picture, scale, area.min);
    }
    let is_boxed = work.texts.iter().any(|text| text.src == src);
    if let (true, [ShapeKind::Rect { a, b, .. }]) = (is_boxed, kinds) {
        return set_box(work, src, Rect::around([*a, *b]));
    }
    let Some(first) = work.shapes.iter().position(|s| s.src == src) else {
        return Err(NONE);
    };
    let like = work.shapes[first].clone();
    let word = |kind: &ShapeKind| match kind {
        // Files have one word for both.
        ShapeKind::Polygon(_) => std::mem::discriminant(&ShapeKind::Line {
            start: Point::ZERO,
            end: Point::ZERO,
        }),
        kind => std::mem::discriminant(kind),
    };
    check_shapes(kinds.iter())?;
    if is_boxed || kinds.is_empty() || kinds.iter().any(|kind| word(kind) != word(&like.kind)) {
        return Err(Error::Unfit("Shapes can't change type."));
    }
    work.shapes.retain(|s| s.src != src);
    let new = kinds.iter().map(|kind| SchShape {
        kind: kind.clone(),
        ..like.clone()
    });
    work.shapes.splice(first..first, new);
    Ok(())
}

/// Refuses shapes that are too far away.
pub(super) fn check_shapes<'k>(mut kinds: impl Iterator<Item = &'k ShapeKind>) -> Result<(), Error> {
    kinds.try_for_each(|kind| {
        let mut done = Ok(());
        kind.clone().each_point(|at| {
            if let Err(why) = check_place(*at) {
                done = Err(why);
            }
        });
        done
    })
}

/// What a drawing is made of, as far as its corners go.
enum Form {
    /// Lines from corner to corner. `outline` is set for one the model holds as an outline, which it stays.
    Row {
        corners: Vec<Point>,
        outline: bool,
    },
    Other(ShapeKind),
}

impl Form {
    fn of(sheet: &Sheet, drawing: Item) -> Option<Self> {
        let shape = match drawing {
            Item::Shape(shape) => shape,
            Item::Text(text) => {
                let Rect { min: a, max: b } = text_box(sheet, text)?;
                return Some(Self::Other(ShapeKind::Rect { a, b, radius: 0 }));
            }
            Item::Picture(picture) => {
                let Rect { min: a, max: b } = sheet.pictures.get(picture as usize)?.area();
                return Some(Self::Other(ShapeKind::Rect { a, b, radius: 0 }));
            }
            _ => return None,
        };
        let pieces = drawing_of(sheet, shape);
        let kinds: Vec<_> = pieces.iter().map(|&n| &sheet.shapes[n as usize].kind).collect();
        match kinds[..] {
            [ShapeKind::Polygon(rings)] => Some(Self::Row {
                corners: rings.first().filter(|ring| ring.len() > 1)?.clone(),
                outline: true,
            }),
            [ShapeKind::Line { start, .. }, ..] => {
                let mut corners = vec![*start];
                for kind in kinds {
                    let ShapeKind::Line { start, end } = kind else {
                        return None;
                    };
                    if corners.last() != Some(start) {
                        return None;
                    }
                    corners.push(*end);
                }
                Some(Self::Row {
                    corners,
                    outline: false,
                })
            }
            [other] => Some(Self::Other(other.clone())),
            _ => None,
        }
    }
}

fn is_closed(corners: &[Point]) -> bool {
    corners.len() > 3 && corners.first() == corners.last()
}

/// The shapes of a row that has other corners now. Two that fell together are one.
fn remade(mut corners: Vec<Point>, outline: bool) -> Result<Vec<ShapeKind>, Error> {
    corners.dedup();
    match outline {
        _ if corners.len() < 2 => Err(Error::Unfit("A line needs two ends.")),
        true => Ok(vec![ShapeKind::Polygon(vec![corners])]),
        false => Ok(row(corners)),
    }
}

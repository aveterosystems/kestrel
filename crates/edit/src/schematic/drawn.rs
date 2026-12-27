//! The lines and shapes drawn on a sheet: their corners, and moving, adding and taking one away.
//!
//! Lines one after another are one drawing, as in a file, though the model has a shape for each. They have the same
//! `src`. A row that ends where it began is an outline, whose first corner is there again as its last.

use ecad_model::*;

use super::command::Error;
use super::draft::check_place;
use super::work::Work;
use crate::outline::{Grip, box_corners, corner_moved};

const NONE: Error = Error::Unfit("Only lines and shapes have corners to move.");

/// The shapes of the drawing that one of them belongs to, by their places in the list of the sheet. None for the
/// lines of a table and the box round a text, which are changed in other ways.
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

/// The places a drawing can be taken by: its corners, and the middles of its lines, which become corners.
pub fn drawing_grips(sheet: &Sheet, shape: u32) -> Vec<Grip> {
    match Form::of(sheet, shape) {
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

/// What a drawing is with a corner moved, or with a new one at a place.
pub fn drag_drawing(sheet: &Sheet, shape: u32, grip: Grip, to: Point) -> Result<Vec<ShapeKind>, Error> {
    match (Form::of(sheet, shape).ok_or(NONE)?, grip) {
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
pub fn without_corner(sheet: &Sheet, shape: u32, at: Point) -> Result<Vec<ShapeKind>, Error> {
    let Some(Form::Row { mut corners, outline }) = Form::of(sheet, shape) else {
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

/// Puts other shapes in the place of those of a drawing. It keeps its width, colours and place among the others.
pub(super) fn reshape(work: &mut Work, src: Source, kinds: &[ShapeKind]) -> Result<(), Error> {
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
    let is_boxed = work.texts.iter().any(|text| text.src == src);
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
    fn of(sheet: &Sheet, shape: u32) -> Option<Self> {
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

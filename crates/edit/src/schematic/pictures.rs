//! How large the pictures on a sheet are.

use ecad_model::*;

use super::command::Error;
use super::draft::check_place;

/// How large the longer side of a picture can be.
const SMALLEST: f64 = 0.5e6;
const LARGEST: f64 = 2e9;

/// The area of a picture with one corner moved. It keeps its proportions, and the corner across from that one.
pub(super) fn stretched(picture: &Picture, from: Point, to: Point) -> Result<Vec<ShapeKind>, Error> {
    let area = picture.area();
    let across = |from: Nm, a: Nm, b: Nm| if from == a { (b, -1.0) } else { (a, 1.0) };
    let (x, right) = across(from.x, area.min.x, area.max.x);
    let (y, down) = across(from.y, area.min.y, area.max.y);
    let (wide, high) = picture.file.size();
    let along = |far: Nm, way: f64, size: f64| far as f64 * way / size;
    let scale = along(to.x - x, right, wide).max(along(to.y - y, down, high));
    check_scale(picture, scale)?;
    let size = |size: f64, way: f64| (size * scale * way).round() as Nm;
    Ok(vec![ShapeKind::Rect {
        a: Point::new(x, y),
        b: Point::new(x + size(wide, right), y + size(high, down)),
        radius: 0,
    }])
}

/// Gives a picture another scale and its top left corner a place.
pub(super) fn scale_from(picture: &mut Picture, scale: f64, corner: Point) -> Result<(), Error> {
    check_scale(picture, scale)?;
    check_place(corner)?;
    picture.scale = scale;
    let (wide, high) = picture.size();
    picture.at = corner + Point::new(wide / 2, high / 2);
    Ok(())
}

/// Refuses a picture that nobody could see or click, or that is larger than any paper.
pub(super) fn check_scale(picture: &Picture, scale: f64) -> Result<(), Error> {
    let (wide, high) = picture.file.size();
    let larger = wide.max(high) * scale;
    if (SMALLEST..=LARGEST).contains(&larger) {
        return Ok(());
    }
    Err(Error::Unfit("A picture can be from 0.5 mm to 2 m large."))
}

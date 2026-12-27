//! Pictures on a sheet.

use ecad_model::Picture;
use krilla::{
    geom::{Size, Transform},
    image::Image,
    surface::Surface,
};

use crate::shapes::Place;

/// Draws a picture in its own colours, or in greys on a page in black and white. A damaged one is left out.
pub(crate) fn draw(surface: &mut Surface, picture: &Picture, in_greys: bool) {
    let area = picture.area();
    let (left, top) = Place::SAME.at(area.min.x as f64, area.min.y as f64);
    let (right, bottom) = Place::SAME.at(area.max.x as f64, area.max.y as f64);
    if let (Some(image), Some(size)) = (image(picture, in_greys), Size::from_wh(right - left, bottom - top)) {
        surface.push_transform(&Transform::from_translate(left, top));
        surface.draw_image(image, size);
        surface.pop();
    }
}

fn image(picture: &Picture, in_greys: bool) -> Option<Image> {
    let file = &picture.file;
    // A photograph goes in as it is, which is much smaller than its pixels.
    if !in_greys && let Ok(photo) = Image::from_jpeg(file.bytes.clone().into(), true) {
        return Some(photo);
    }
    let (wide, high) = file.pixels;
    let mut colours = ecad_picture::colours(file)?;
    if in_greys {
        colours.as_chunks_mut().0.iter_mut().for_each(grey);
    }
    Some(Image::from_rgba8(colours, wide, high))
}

/// Takes the colour out of a pixel, as KiCad does.
fn grey([red, green, blue, _]: &mut [u8; 4]) {
    let light = f32::from(*red) * 0.2126 + f32::from(*green) * 0.7152 + f32::from(*blue) * 0.0722;
    [*red, *green, *blue] = [light.round() as u8; 3];
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pixel_keeps_its_light_and_strength() {
        let mut pixel = [255, 0, 0, 128];
        grey(&mut pixel);
        assert_eq!(pixel, [54, 54, 54, 128]);
    }
}

//! Taking in a file.

use std::io::Cursor;

use ecad_model::PictureFile;
use image::ImageReader;

use crate::density::dots_per_inch;

/// The kinds of files that can be read, by the ends of their names.
pub const EXTENSIONS: [&str; 5] = ["png", "jpg", "jpeg", "bmp", "gif"];

/// A picture from what its file holds. `None` when it is no picture, or one of another kind.
pub fn read(bytes: Vec<u8>) -> Option<PictureFile> {
    let reader = reader(&bytes)?;
    let dots_per_inch = dots_per_inch(&bytes, reader.format()?);
    let pixels = reader.into_dimensions().ok()?;
    (pixels.0 > 0 && pixels.1 > 0).then_some(PictureFile {
        bytes,
        pixels,
        dots_per_inch,
    })
}

pub(crate) fn reader(bytes: &[u8]) -> Option<ImageReader<Cursor<&[u8]>>> {
    ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()
}

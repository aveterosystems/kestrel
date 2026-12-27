//! A picture on a sheet, such as a logo or a photograph.

use std::sync::Arc;

use crate::{Nm, Point, Rect, Source};

/// One use of a picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    /// The middle of it.
    pub at: Point,
    /// How many times the size its pixels give it.
    pub scale: f64,
    pub file: Arc<PictureFile>,
    pub src: Source,
}

/// What a picture was read from: a PNG, a JPEG or the like.
#[derive(PartialEq, Eq)]
pub struct PictureFile {
    /// The file as it was, byte by byte.
    pub bytes: Vec<u8>,
    /// Width and height.
    pub pixels: (u32, u32),
    pub dots_per_inch: u32,
}

impl std::fmt::Debug for PictureFile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self { bytes, pixels, .. } = self;
        write!(f, "PictureFile({pixels:?}, {} bytes)", bytes.len())
    }
}

impl PictureFile {
    /// Width and height at a scale of 1, in parts of a nanometre too.
    pub fn size(&self) -> (f64, f64) {
        let size = |pixels: u32| f64::from(pixels) * 25.4e6 / f64::from(self.dots_per_inch.max(1));
        (size(self.pixels.0), size(self.pixels.1))
    }
}

impl Picture {
    /// Width and height on the sheet.
    pub fn size(&self) -> (Nm, Nm) {
        let (wide, high) = self.file.size();
        let scaled = |size: f64| (size * self.scale).round() as Nm;
        (scaled(wide), scaled(high))
    }

    /// What it covers.
    pub fn area(&self) -> Rect {
        let (wide, high) = self.size();
        let min = self.at - Point::new(wide / 2, high / 2);
        Rect::around([min, min + Point::new(wide, high)])
    }
}

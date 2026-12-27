//! The colours of a picture.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use ecad_model::PictureFile;
use image::RgbaImage;

use crate::file::reader;

/// A picture pixel by pixel, ready for the graphics card.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    /// The picture, then each time the same at half the size, down to a single pixel. Every pixel has its red, green
    /// and blue, taken times how solid it is, and then that.
    pub levels: Vec<Vec<u8>>,
}

/// The pictures someone has the pixels of, so that they are worked out once.
static KNOWN: Mutex<Vec<(Weak<PictureFile>, Weak<Pixels>)>> = Mutex::new(Vec::new());

/// `None` when the file is damaged. Slow for a large one, unless somebody has its pixels already.
pub fn pixels(file: &Arc<PictureFile>) -> Option<Arc<Pixels>> {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.retain(|(_, pixels)| pixels.strong_count() > 0);
    let own = known
        .iter()
        .find(|(of, _)| std::ptr::eq(of.as_ptr(), Arc::as_ptr(file)));
    if let Some(pixels) = own.and_then(|(_, pixels)| pixels.upgrade()) {
        return Some(pixels);
    }
    let (width, height) = file.pixels;
    let mut first = colours(file)?;
    for pixel in first.as_chunks_mut::<4>().0 {
        let solid = u32::from(pixel[3]);
        let times = |c: u8| ((u32::from(c) * solid + 127) / 255) as u8;
        *pixel = [times(pixel[0]), times(pixel[1]), times(pixel[2]), pixel[3]];
    }
    let pixels = Arc::new(Pixels {
        width,
        height,
        levels: levels(first, width, height),
    });
    known.push((Arc::downgrade(file), Arc::downgrade(&pixels)));
    Some(pixels)
}

/// The red, green, blue and strength of each pixel, in rows from the top. `None` when the file is damaged.
pub fn colours(file: &PictureFile) -> Option<Vec<u8>> {
    let all: RgbaImage = reader(&file.bytes)?.decode().ok()?.into_rgba8();
    (all.dimensions() == file.pixels).then(|| all.into_raw())
}

fn levels(first: Vec<u8>, mut width: u32, mut height: u32) -> Vec<Vec<u8>> {
    let mut all = vec![first];
    while width > 1 || height > 1 {
        all.extend(all.last().map(|last| halved(last, width, height)));
        (width, height) = ((width / 2).max(1), (height / 2).max(1));
    }
    all
}

/// Four pixels become one, which is what they are together.
fn halved(old: &[u8], width: u32, height: u32) -> Vec<u8> {
    let (width, height) = (width as usize, height as usize);
    let mut new = Vec::with_capacity((width / 2).max(1) * (height / 2).max(1) * 4);
    for y in 0..(height / 2).max(1) {
        for x in 0..(width / 2).max(1) {
            let across = [2 * x, (2 * x + 1).min(width - 1)];
            let down = [2 * y, (2 * y + 1).min(height - 1)];
            let four = down.map(|y| across.map(|x| (y * width + x) * 4));
            new.extend((0..4).map(|c| {
                let sum: u32 = four.iter().flatten().map(|at| u32::from(old[at + c])).sum();
                ((sum + 2) / 4) as u8
            }));
        }
    }
    new
}

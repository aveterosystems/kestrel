//! Turning and mirroring. Pictures on a sheet have no angle, so what is turned are the pixels, as in KiCad.

use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};

use ecad_model::PictureFile;
use image::{ImageFormat, codecs::jpeg::JpegEncoder};

use crate::file::{read, reader};

/// How good photographs stay, of 100.
const QUALITY: u8 = 95;
/// How many turned pictures are kept.
const KEPT: usize = 8;

/// What is done to a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// A quarter turn anticlockwise.
    Left,
    /// Left and right change places.
    Flip,
    /// Top and bottom change places.
    Topple,
}

type Known = (Arc<PictureFile>, Turn, Arc<PictureFile>);

/// The last ones, as a picture that is turned while it is dragged is asked for with every step.
static LAST: Mutex<VecDeque<Known>> = Mutex::new(VecDeque::new());

/// The picture turned, as a file of its own. `None` when the old one is damaged.
pub fn turned(file: &Arc<PictureFile>, turn: Turn) -> Option<Arc<PictureFile>> {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    let known = last.iter().find(|(of, by, _)| Arc::ptr_eq(of, file) && *by == turn);
    if let Some((.., new)) = known {
        return Some(new.clone());
    }
    let new = Arc::new(turn_pixels(file, turn)?);
    last.truncate(KEPT - 1);
    last.push_front((file.clone(), turn, new.clone()));
    Some(new)
}

fn turn_pixels(file: &PictureFile, turn: Turn) -> Option<PictureFile> {
    let old = reader(&file.bytes)?;
    let format = old.format()?;
    let old = old.decode().ok()?;
    let new = match turn {
        Turn::Left => old.rotate270(),
        Turn::Flip => old.fliph(),
        Turn::Topple => old.flipv(),
    };
    let mut bytes = Cursor::new(Vec::new());
    match format {
        ImageFormat::Jpeg => new.write_with_encoder(JpegEncoder::new_with_quality(&mut bytes, QUALITY)),
        _ => new.write_to(&mut bytes, ImageFormat::Png),
    }
    .ok()?;
    read(bytes.into_inner())
}

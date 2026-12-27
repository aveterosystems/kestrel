//! How many pixels an inch has, by what the file says and the way KiCad rounds it, so that a picture is as large here
//! as there.
//!
//! Follows KiCad's `common/bitmap_base.cpp` (`updatePPI`). Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use image::ImageFormat;

/// What a file has that says nothing of it.
const USUAL: u32 = 300;

enum Density {
    PerInch(u32),
    PerCentimetre(u32),
}

pub(crate) fn dots_per_inch(bytes: &[u8], format: ImageFormat) -> u32 {
    let density = match format {
        ImageFormat::Png => png(bytes),
        ImageFormat::Jpeg => jpeg(bytes),
        ImageFormat::Bmp => bmp(bytes),
        _ => None,
    };
    match density {
        Some(Density::PerInch(dots @ 2..)) => dots,
        Some(Density::PerCentimetre(dots @ 2..)) => (f64::from(dots) * 2.54).round() as u32,
        _ => USUAL,
    }
}

/// The `pHYs` chunk, which has pixels for each metre when its last byte is one. KiCad takes a number without a unit to
/// be for an inch, here and in a JPEG.
fn png(bytes: &[u8]) -> Option<Density> {
    let mut rest = bytes.get(8..)?;
    loop {
        let long = u32::from_be_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        let (kind, chunk) = (rest.get(4..8)?, rest.get(8..)?);
        match kind {
            b"pHYs" => {
                let across = u32::from_be_bytes(chunk.get(..4)?.try_into().ok()?);
                return Some(match chunk.get(8)? {
                    1 => Density::PerCentimetre(across / 100),
                    _ => Density::PerInch(across),
                });
            }
            b"IDAT" => return None,
            _ => rest = chunk.get(long.checked_add(4)?..)?,
        }
    }
}

/// The JFIF header, which is among the segments before the picture itself.
fn jpeg(bytes: &[u8]) -> Option<Density> {
    let mut rest = bytes.strip_prefix(&[0xff, 0xd8])?;
    loop {
        let (kind, long) = (rest.get(..2)?, rest.get(2..4)?);
        let segment = rest.get(4..2 + usize::from(u16::from_be_bytes(long.try_into().ok()?)))?;
        if let ([0xff, 0xe0], Some(header)) = (kind, segment.strip_prefix(b"JFIF\0")) {
            let across = u32::from(u16::from_be_bytes(header.get(3..5)?.try_into().ok()?));
            return Some(match header[2] {
                2 => Density::PerCentimetre(across),
                _ => Density::PerInch(across),
            });
        }
        // Only what is before the first row of pixels can say it.
        if kind == [0xff, 0xda] {
            return None;
        }
        rest = &rest[4 + segment.len()..];
    }
}

fn bmp(bytes: &[u8]) -> Option<Density> {
    let across = u32::from_le_bytes(bytes.get(38..42)?.try_into().ok()?);
    Some(Density::PerCentimetre(across / 100))
}

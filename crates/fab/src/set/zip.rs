//! Putting files in a zip file.
//!
//! The format is that of the ZIP Application Note by PKWARE, with only what a set needs of it.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use flate2::Compression;
use flate2::write::DeflateEncoder;

use super::{File, earlier, folder, go_on};
use crate::progress::Progress;

/// The version of the format that has deflate, and the flag for names in UTF-8.
const VERSION: u16 = 20;
const UTF_8: u16 = 1 << 11;
/// Made on Unix. For files made on DOS, which is zero, `unzip` takes names as DOS wrote them whatever the flag says.
const UNIX: u16 = 3 << 8;
/// A plain file that all may read and its owner may change.
const MODE: u32 = 0o100_644 << 16;
const DEFLATE: u16 = 8;
/// 1 January 1980 at midnight, the first moment the format knows.
const DATE: [u16; 2] = [0, 0x21];

/// Writes the zip file, and gives the sum over it.
pub(super) fn write(path: &Path, files: &[File], progress: &Progress) -> io::Result<u32> {
    let contents = archive(files, progress)?;
    let sum = earlier::sum(&contents);
    let draft = folder::beside(path)?;
    let result = fs::write(&draft, contents).and_then(|()| fs::rename(&draft, path));
    if result.is_err() {
        // The first error is the one worth telling.
        let _ = fs::remove_file(&draft);
    }
    result.map(|()| sum)
}

fn archive(files: &[File], progress: &Progress) -> io::Result<Vec<u8>> {
    let (mut out, mut index) = (vec![], vec![]);
    for file in files {
        go_on(progress)?;
        let start = size(out.len())?;
        let mut encoder = DeflateEncoder::new(vec![], Compression::default());
        encoder.write_all(file.contents.as_bytes())?;
        let packed = encoder.finish()?;
        let about = about(file, packed.len())?;
        out.extend(b"PK\x03\x04");
        out.extend(&about);
        out.extend(file.name.as_bytes());
        out.extend(&packed);
        index.extend(b"PK\x01\x02");
        index.extend((UNIX | VERSION).to_le_bytes());
        index.extend(&about);
        // No comment, on the first disk, with nothing to say about what is in it.
        index.extend([0; 6]);
        index.extend(MODE.to_le_bytes());
        index.extend(start.to_le_bytes());
        index.extend(file.name.as_bytes());
    }
    let count = u16::try_from(files.len()).map_err(|_| too_large())?;
    let start = size(out.len())?;
    let length = size(index.len())?;
    out.extend(index);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(length.to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0; 2]);
    Ok(out)
}

/// The fields that stand both before a file and in the index at the end.
fn about(file: &File, packed: usize) -> io::Result<Vec<u8>> {
    let name = u16::try_from(file.name.len()).map_err(|_| too_large())?;
    let mut out = vec![];
    for field in [VERSION, UTF_8, DEFLATE, DATE[0], DATE[1]] {
        out.extend(field.to_le_bytes());
    }
    let sum = crc32fast::hash(file.contents.as_bytes());
    for field in [sum, size(packed)?, size(file.contents.len())?] {
        out.extend(field.to_le_bytes());
    }
    // The last field is for extras, of which there are none.
    for field in [name, 0] {
        out.extend(field.to_le_bytes());
    }
    Ok(out)
}

fn size(bytes: usize) -> io::Result<u32> {
    u32::try_from(bytes).map_err(|_| too_large())
}

fn too_large() -> io::Error {
    io::Error::new(io::ErrorKind::FileTooLarge, "the files are too large for a zip file")
}

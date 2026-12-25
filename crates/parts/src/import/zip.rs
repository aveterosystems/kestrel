//! Reading files out of a zip that is not to be trusted. They stay in memory, and nothing is written.
//!
//! The format is that of the ZIP Application Note by PKWARE.

use std::fs::File;
use std::io::Read;
use std::ops::Range;
use std::path::Path;

use flate2::read::DeflateDecoder;

/// The largest zip, the largest file in it, and the most of all that is unpacked, in bytes.
const LARGEST_ZIP: u64 = 200 << 20;
const LARGEST_FILE: u64 = 100 << 20;
const LARGEST_SUM: u64 = 300 << 20;
/// The most files in it.
const MOST: usize = 2_000;

const NO_ZIP: &str = "This is not a zip, or it is damaged.";
const TOO_LARGE: &str = "This zip is too large for parts.";

/// A zip, read into memory.
pub(super) struct Archive {
    bytes: Vec<u8>,
    pub entries: Vec<Entry>,
    /// How much may still be unpacked.
    left: u64,
}

/// A file in it.
pub(super) struct Entry {
    /// With its folders, and `/` between them.
    pub name: String,
    packed: Range<usize>,
    is_packed: bool,
    sum: u32,
}

impl Archive {
    pub fn open(path: &Path) -> Result<Self, String> {
        let file = File::open(path).map_err(|why| format!("The zip could not be read: {why}"))?;
        let mut bytes = vec![];
        file.take(LARGEST_ZIP + 1)
            .read_to_end(&mut bytes)
            .map_err(|why| format!("The zip could not be read: {why}"))?;
        if bytes.len() as u64 > LARGEST_ZIP {
            return Err(TOO_LARGE.into());
        }
        Self::new(bytes)
    }

    pub fn new(bytes: Vec<u8>) -> Result<Self, String> {
        Ok(Self {
            entries: entries(&bytes)?,
            bytes,
            left: LARGEST_SUM,
        })
    }

    /// Unpacks one file, by its place among the entries.
    pub fn read(&mut self, n: usize) -> Result<Vec<u8>, String> {
        let entry = self.entries.get(n).ok_or(NO_ZIP)?;
        let packed = self.bytes.get(entry.packed.clone()).ok_or(NO_ZIP)?;
        // The size that a zip states may be a lie, so what comes out is counted.
        let most = LARGEST_FILE.min(self.left);
        let mut out = vec![];
        let read = if entry.is_packed {
            DeflateDecoder::new(packed).take(most + 1).read_to_end(&mut out)
        } else {
            packed.take(most + 1).read_to_end(&mut out)
        };
        if out.len() as u64 > most {
            return Err(TOO_LARGE.into());
        }
        if read.is_err() || crc32fast::hash(&out) != entry.sum {
            return Err(format!("{} in the zip is damaged.", entry.name));
        }
        self.left -= out.len() as u64;
        Ok(out)
    }
}

/// The files that the list at the end of a zip names.
fn entries(bytes: &[u8]) -> Result<Vec<Entry>, String> {
    let end = end_of(bytes).ok_or(NO_ZIP)?;
    let count = number(bytes, end + 10, 2).ok_or(NO_ZIP)?;
    let mut at = number(bytes, end + 16, 4).ok_or(NO_ZIP)?;
    // Zips over 4 GB say so with the largest number that fits.
    if count > MOST || at == u32::MAX as usize {
        return Err(TOO_LARGE.into());
    }
    let mut all = vec![];
    for _ in 0..count {
        let (entry, next) = entry(bytes, at)?;
        all.extend(entry);
        at = next;
    }
    Ok(all)
}

/// Where the last part of a zip starts, which a comment may follow.
fn end_of(bytes: &[u8]) -> Option<usize> {
    const SIZE: usize = 22;
    let last = bytes.len().checked_sub(SIZE)?;
    let first = last.saturating_sub(u16::MAX as usize);
    (first..=last)
        .rev()
        .find(|at| bytes[*at..].starts_with(b"PK\x05\x06") && number(bytes, at + 20, 2) == Some(last - at))
}

/// A line of the list, which is `None` for a folder, and where the next one starts.
fn entry(bytes: &[u8], at: usize) -> Result<(Option<Entry>, usize), String> {
    let field = |from: usize, size| number(bytes, at + from, size).ok_or(NO_ZIP);
    if !bytes.get(at..).is_some_and(|rest| rest.starts_with(b"PK\x01\x02")) {
        return Err(NO_ZIP.into());
    }
    let (flags, method, packed, start) = (field(8, 2)?, field(10, 2)?, field(20, 4)?, field(42, 4)?);
    let sum = field(16, 4)? as u32;
    let end = at + 46 + field(28, 2)?;
    let name = String::from_utf8_lossy(bytes.get(at + 46..end).ok_or(NO_ZIP)?).replace('\\', "/");
    let next = end + field(30, 2)? + field(32, 2)?;
    if leads_outside(&name) {
        return Err("This zip has a path that leads out of it. It was not opened.".into());
    }
    if name.ends_with('/') {
        return Ok((None, next));
    }
    if flags & 1 != 0 {
        return Err("This zip needs a password.".into());
    }
    if !matches!(method, 0 | 8) {
        return Err("This zip is packed in a way that cannot be read.".into());
    }
    // The name stands before the file again, with extras of another length.
    let local = |from: usize| number(bytes, start + from, 2).ok_or(NO_ZIP);
    let data = start + 30 + local(26)? + local(28)?;
    let entry = Entry {
        name,
        packed: data..data + packed,
        is_packed: method == 8,
        sum,
    };
    Ok((Some(entry), next))
}

/// Whether a name would end up outside the folder that the zip is unpacked in. Nothing is unpacked in a folder here,
/// but whoever makes such a zip means harm.
fn leads_outside(name: &str) -> bool {
    name.starts_with('/') || name.contains(':') || name.contains('\0') || name.split('/').any(|folder| folder == "..")
}

/// A number of up to four bytes, the smallest first.
fn number(bytes: &[u8], at: usize, size: usize) -> Option<usize> {
    let digits = bytes.get(at..at.checked_add(size)?)?;
    Some(digits.iter().rev().fold(0, |sum, digit| sum << 8 | *digit as usize))
}

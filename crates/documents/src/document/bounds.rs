//! What a PDF may take when it is unpacked. A small file can hold streams that unpack to gigabytes, or pictures of a
//! size that no memory holds, and the reader has no limits of its own. So everything is unpacked here first, in pieces
//! that are thrown away.

use std::{collections::HashMap, io::Read};

use flate2::read::ZlibDecoder;
use hayro::hayro_syntax::{
    Filter, Pdf,
    object::{Array, Dict, MaybeRef, Object, ObjectIdentifier, Stream},
};
use memchr::memmem;

/// The most bytes in one stream, and in all that aren't pictures.
const ONE: usize = 200 << 20;
const ALL: usize = 600 << 20;
/// The most dots in a picture.
const DOTS: u64 = 100_000_000;
const PAGES: usize = 20_000;

const TOO_LARGE: &str =
    "This PDF unpacks to far more than a datasheet holds. It's damaged, or made to do harm, and wasn't read.";

/// Checks what is unpacked while a PDF is opened: the streams that list its objects, and those that hold some. They are
/// found in the bytes of the file, as nothing has been read yet.
// shortcut: in an encrypted file these can't be looked into, upgrade when the reader takes a limit of its own.
pub(super) fn check_file(file: &[u8]) -> Result<(), String> {
    let mut left = ALL;
    let mut before = 0;
    while let Some(place) = memmem::find(&file[before..], b"stream") {
        let start = before + place + b"stream".len();
        let head = &file[before..before + place];
        before = start;
        if head.ends_with(b"end") || !lists_objects(head) {
            continue;
        }
        let packed = file[start..].trim_ascii_start();
        // Packed twice, which makes a million bytes of one. Nobody does that to a list. With the slash, as fonts are
        // called such things as TJLZWW+Times.
        if find_all(head, b"/Flate").chain(find_all(head, b"/LZW")).count() > 1 {
            return Err(TOO_LARGE.to_owned());
        }
        left = left.checked_sub(inflated(packed, None)?).ok_or(TOO_LARGE)?;
    }
    Ok(())
}

/// Checks everything else in it. Says why no page of it can be drawn, if a picture in it is too large for that.
pub(super) fn check_streams(pdf: &Pdf) -> Result<Option<String>, String> {
    if pdf.pages().len() > PAGES {
        return Err(TOO_LARGE.to_owned());
    }
    let mut sizes = HashMap::new();
    let mut left = ALL;
    let mut is_picture_too_large = false;
    for object in pdf.objects() {
        let Object::Stream(stream) = object else { continue };
        let dict = stream.dict();
        let side = |name: &str| dict.get::<u32>(name).map_or(0, u64::from);
        let is_picture = side("Width") > 0;
        is_picture_too_large |= side("Width") * side("Height") > DOTS;
        let (size, dots) = unpacked(&stream)?;
        is_picture_too_large |= dots > DOTS;
        if !is_picture {
            left = left.checked_sub(size).ok_or(TOO_LARGE)?;
        }
        sizes.insert(stream.obj_id(), size);
    }
    check_pages(pdf, &sizes)?;
    Ok(is_picture_too_large.then(|| "A picture in this PDF is too large to draw. Its text can be read.".to_owned()))
}

/// The same stream can be the content of many pages, and is unpacked and kept for each.
fn check_pages(pdf: &Pdf, sizes: &HashMap<ObjectIdentifier, usize>) -> Result<(), String> {
    let mut left = ALL;
    for page in pdf.pages().iter() {
        let dict: &Dict<'_> = page.raw();
        let one = dict.get_ref("Contents").map(ObjectIdentifier::from);
        let several = dict.get::<Array<'_>>("Contents");
        let several = several.iter().flat_map(Array::raw_iter).filter_map(|part| match part {
            MaybeRef::Ref(place) => Some(ObjectIdentifier::from(place)),
            MaybeRef::NotRef(_) => None,
        });
        for id in one.into_iter().chain(several) {
            left = left
                .checked_sub(sizes.get(&id).copied().unwrap_or(0))
                .ok_or(TOO_LARGE)?;
        }
    }
    Ok(())
}

/// How many bytes a stream has once it is unpacked, and how many dots its picture says it has.
fn unpacked(stream: &Stream<'_>) -> Result<(usize, u64), String> {
    let filters = stream.filters();
    let mut data = stream.raw_data().into_owned();
    for (place, filter) in filters.iter().enumerate() {
        let is_last = place + 1 == filters.len();
        match filter {
            Filter::FlateDecode | Filter::LzwDecode => {
                let mut next = Vec::new();
                let keep = (!is_last).then_some(&mut next);
                let size = if *filter == Filter::FlateDecode {
                    inflated(&data, keep)?
                } else {
                    unpacked_lzw(&data, keep)?
                };
                if is_last {
                    return Ok((size, 0));
                }
                data = next;
            }
            // One byte becomes 64 at most, and these two become fewer. What comes out isn't worth a reader of our own.
            Filter::RunLengthDecode | Filter::AsciiHexDecode | Filter::Ascii85Decode => {
                let most = if *filter == Filter::RunLengthDecode { 64 } else { 1 };
                // Deflate makes a byte into 1032 at most.
                let then = if is_last { 1 } else { 1032 };
                let size = data.len().saturating_mul(most * then);
                return if size > ONE.saturating_mul(4) {
                    Err(TOO_LARGE.to_owned())
                } else {
                    Ok((data.len(), 0))
                };
            }
            Filter::DctDecode | Filter::JpxDecode => return Ok((data.len(), own_dots(&data))),
            Filter::CcittFaxDecode | Filter::Jbig2Decode | Filter::Crypt => return Ok((data.len(), 0)),
        }
    }
    Ok((data.len(), 0))
}

/// Unpacks deflated data and says how much it was. What is damaged counts up to there, as the reader takes that too.
fn inflated(packed: &[u8], keep: Option<&mut Vec<u8>>) -> Result<usize, String> {
    measured(ZlibDecoder::new(packed), keep)
}

fn unpacked_lzw(packed: &[u8], keep: Option<&mut Vec<u8>>) -> Result<usize, String> {
    let mut decoder = weezl::decode::Decoder::with_tiff_size_switch(weezl::BitOrder::Msb, 8);
    let mut buffer = vec![0; 1 << 16];
    let (mut rest, mut size, mut keep) = (packed, 0, keep);
    loop {
        let step = decoder.decode_bytes(rest, &mut buffer);
        rest = &rest[step.consumed_in..];
        size = grown(size, &buffer[..step.consumed_out], &mut keep)?;
        let goes_on = matches!(step.status, Ok(weezl::LzwStatus::Ok));
        if !goes_on || (step.consumed_in, step.consumed_out) == (0, 0) {
            return Ok(size);
        }
    }
}

fn measured(mut from: impl Read, mut keep: Option<&mut Vec<u8>>) -> Result<usize, String> {
    let mut buffer = vec![0; 1 << 16];
    let mut size = 0;
    while let Ok(count @ 1..) = from.read(&mut buffer) {
        size = grown(size, &buffer[..count], &mut keep)?;
    }
    Ok(size)
}

fn grown(size: usize, more: &[u8], keep: &mut Option<&mut Vec<u8>>) -> Result<usize, String> {
    if let Some(keep) = keep {
        keep.extend_from_slice(more);
    }
    let size = size + more.len();
    if size > ONE {
        Err(TOO_LARGE.to_owned())
    } else {
        Ok(size)
    }
}

/// The dots that a JPEG or JPEG 2000 picture says it has. That can be more than the PDF says of it.
fn own_dots(picture: &[u8]) -> u64 {
    let number = |place: usize, length: usize| {
        let bytes = picture.get(place..place + length).unwrap_or_default();
        bytes.iter().fold(0_u64, |number, byte| number << 8 | u64::from(*byte))
    };
    // The mark of the start and the one of the size follow each other in JPEG 2000.
    if let Some(start) = memmem::find(picture, &[0xFF, 0x4F, 0xFF, 0x51]) {
        return number(start + 8, 4).saturating_mul(number(start + 12, 4));
    }
    let mut place = 2;
    while picture.get(place) == Some(&0xFF) {
        let mark = number(place + 1, 1);
        if matches!(mark, 0xC0..=0xCF) && !matches!(mark, 0xC4 | 0xC8 | 0xCC) {
            return number(place + 5, 2) * number(place + 7, 2);
        }
        place += 2 + number(place + 2, 2).max(2) as usize;
    }
    0
}

/// Whether this is the head of a stream that holds objects or lists them. Such a head names `First` or `W`, and any
/// letter of a name can be written as a number.
fn lists_objects(head: &[u8]) -> bool {
    let is_name = |name: &[u8]| find_all(head, name).any(|end| !head.get(end).is_some_and(u8::is_ascii_alphanumeric));
    head.contains(&b'#') || is_name(b"/First") || is_name(b"/W")
}

/// Where `what` ends, each time it is there.
fn find_all<'a>(data: &'a [u8], what: &'a [u8]) -> impl Iterator<Item = usize> + 'a {
    memmem::find_iter(data, what).map(|place| place + what.len())
}

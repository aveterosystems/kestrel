//! Making a zip for the tests, also of the app. Files are only packed when they are asked to be.

use std::io::Write;

use flate2::{Compression, write::DeflateEncoder};

/// A file for a zip, with what the zip says of it. A hostile zip is made by changing that.
pub struct Written {
    pub name: String,
    pub sum: u32,
    pub method: u16,
    pub flags: u16,
    /// As the zip says it. What is there is `packed`.
    pub size: u32,
    pub packed: Vec<u8>,
}

impl Written {
    /// A file as it is.
    pub fn plain(name: &str, data: &[u8]) -> Self {
        Self {
            name: name.into(),
            sum: crc32fast::hash(data),
            method: 0,
            flags: 0,
            size: data.len() as u32,
            packed: data.into(),
        }
    }

    /// A packed one.
    pub fn packed(name: &str, data: &[u8]) -> Self {
        let mut encoder = DeflateEncoder::new(vec![], Compression::fast());
        encoder.write_all(data).unwrap();
        Self {
            method: 8,
            packed: encoder.finish().unwrap(),
            ..Self::plain(name, data)
        }
    }
}

pub fn zip(files: &[Written]) -> Vec<u8> {
    let (mut out, mut list) = (vec![], vec![]);
    for file in files {
        let start = out.len() as u32;
        let mut about = vec![];
        for field in [20, file.flags, file.method, 0, 0x21] {
            about.extend(field.to_le_bytes());
        }
        for field in [file.sum, file.packed.len() as u32, file.size] {
            about.extend(field.to_le_bytes());
        }
        about.extend([file.name.len() as u16, 0].map(u16::to_le_bytes).concat());
        out.extend([b"PK\x03\x04", &*about, file.name.as_bytes(), &file.packed].concat());
        list.extend(
            [
                b"PK\x01\x02\x14\x00",
                &*about,
                &[0; 10],
                &start.to_le_bytes(),
                file.name.as_bytes(),
            ]
            .concat(),
        );
    }
    let count = (files.len() as u16).to_le_bytes();
    let (size, start) = ((list.len() as u32).to_le_bytes(), (out.len() as u32).to_le_bytes());
    let end = [b"PK\x05\x06\0\0\0\0", &count[..], &count, &size, &start, &[0; 2]].concat();
    [out, list, end].concat()
}

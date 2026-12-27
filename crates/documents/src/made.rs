//! Small PDFs for the tests, written here so that no maker's document is needed.

use std::{fmt::Write as _, io::Write as _, sync::atomic::AtomicBool};

use flate2::{Compression, write::ZlibEncoder};

use crate::Document;

pub(crate) static GO_ON: AtomicBool = AtomicBool::new(false);

/// A PDF by its objects. The first is the root, the second the list of pages, the third a font called `F`.
pub(crate) struct Made {
    objects: Vec<Vec<u8>>,
    trailer: String,
}

impl Made {
    /// One page of A4 for each content.
    pub(crate) fn new(contents: &[&str]) -> Self {
        let mut made = Self {
            objects: vec![Vec::new(); 3],
            trailer: String::new(),
        };
        made.set(1, "<< /Type /Catalog /Pages 2 0 R >>");
        made.set(
            3,
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
        );
        let mut kids = String::new();
        for content in contents {
            let content = made.add_stream("", content.as_bytes());
            let page = made.add(&format!("<< /Type /Page /Parent 2 0 R /Contents {content} 0 R >>"));
            let _ = write!(kids, "{page} 0 R ");
        }
        let resources = "/Resources << /Font << /F 3 0 R >> /XObject << /X 4 0 R >> >>";
        let pages = format!(
            "<< /Type /Pages /Kids [{kids}] /Count {} /MediaBox [0 0 595 842] {resources} >>",
            contents.len()
        );
        made.set(2, &pages);
        made
    }

    /// Adds an object and gives its number.
    pub(crate) fn add(&mut self, object: &str) -> usize {
        self.objects.push(object.as_bytes().to_vec());
        self.objects.len()
    }

    pub(crate) fn add_stream(&mut self, entries: &str, data: &[u8]) -> usize {
        let mut object = format!("<< /Length {} {entries} >>\nstream\n", data.len()).into_bytes();
        object.extend_from_slice(data);
        object.extend_from_slice(b"\nendstream");
        self.objects.push(object);
        self.objects.len()
    }

    pub(crate) fn set(&mut self, number: usize, object: &str) {
        self.objects[number - 1] = object.as_bytes().to_vec();
    }

    pub(crate) fn trailer(&mut self, entries: &str) {
        self.trailer.push_str(entries);
    }

    pub(crate) fn bytes(&self) -> Vec<u8> {
        let mut bytes = b"%PDF-1.7\n".to_vec();
        let mut places = Vec::new();
        for (place, object) in self.objects.iter().enumerate() {
            places.push(bytes.len());
            bytes.extend(format!("{} 0 obj\n", place + 1).bytes());
            bytes.extend_from_slice(object);
            bytes.extend_from_slice(b"\nendobj\n");
        }
        let start = bytes.len();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", places.len() + 1);
        for place in &places {
            let _ = writeln!(table, "{place:010} 00000 n ");
        }
        let size = places.len() + 1;
        let _ = write!(
            table,
            "trailer\n<< /Size {size} /Root 1 0 R {} >>\nstartxref\n{start}\n%%EOF",
            self.trailer
        );
        bytes.extend(table.bytes());
        bytes
    }

    pub(crate) fn open(&self) -> Result<Document, String> {
        Document::from_bytes(self.bytes(), &GO_ON)
    }
}

/// Text at places given in points from the lower left corner, with its size.
pub(crate) fn texts(all: &[(f64, f64, f64, &str)]) -> String {
    all.iter().fold(String::new(), |mut page, (x, y, size, text)| {
        let _ = writeln!(page, "BT /F {size} Tf {x} {y} Td ({text}) Tj ET");
        page
    })
}

pub(crate) fn deflated(data: &[u8]) -> Vec<u8> {
    let mut to = ZlibEncoder::new(Vec::new(), Compression::best());
    to.write_all(data).and_then(|()| to.finish()).unwrap()
}

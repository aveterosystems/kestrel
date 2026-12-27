//! The chapters that a PDF lists, with their pages.

use std::collections::{HashMap, HashSet};

use hayro::hayro_syntax::{
    Pdf,
    object::{Array, Dict, MaybeRef, Name, Object, ObjectIdentifier, String as PdfString},
};

use crate::text::plain;

/// More than any document has, and an end for a list that goes in circles.
const MOST: usize = 5000;
const DEEPEST: usize = 12;

/// A chapter, or a part of one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chapter {
    pub title: String,
    /// Its first page, counted from 1.
    pub page: usize,
    /// 0 for a chapter, 1 for a part of one, and so on.
    pub depth: usize,
}

pub(super) fn chapters(pdf: &Pdf) -> Vec<Chapter> {
    let pages = pdf.pages().iter().enumerate();
    let mut reader = Reader {
        pdf,
        pages: pages
            .filter_map(|(n, page)| Some((page.raw().obj_id()?, n + 1)))
            .collect(),
        seen: HashSet::new(),
        chapters: Vec::new(),
    };
    if let Some(all) = reader.root().and_then(|root| root.get::<Dict<'_>>("Outlines")) {
        reader.read(&all, 0);
    }
    reader.chapters
}

/// Text outside of pages: UTF-16 or UTF-8 if it says so, and otherwise nearly Latin 1.
pub(super) fn words(bytes: &[u8]) -> String {
    let text = match bytes {
        [0xFE, 0xFF, rest @ ..] => utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => utf16(rest, u16::from_le_bytes),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        // Some programs write UTF-8 without saying so.
        _ => std::str::from_utf8(bytes).map_or_else(|_| bytes.iter().map(|b| latin(*b)).collect(), str::to_owned),
    };
    let mut words = String::new();
    text.chars().for_each(|c| plain(c, &mut words));
    words.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> String {
    let units: Vec<u16> = bytes.as_chunks().0.iter().map(|pair| read(*pair)).collect();
    String::from_utf16_lossy(&units)
}

/// The few signs that PDF has at places of its own and that titles use.
fn latin(byte: u8) -> char {
    match byte {
        0x80 => '•',
        0x84 => '—',
        0x85 => '–',
        0x8D => '“',
        0x8E => '”',
        0x90 => '’',
        0x92 => '™',
        _ => char::from(byte),
    }
}

struct Reader<'a> {
    pdf: &'a Pdf,
    pages: HashMap<ObjectIdentifier, usize>,
    seen: HashSet<ObjectIdentifier>,
    chapters: Vec<Chapter>,
}

impl<'a> Reader<'a> {
    fn root(&self) -> Option<Dict<'a>> {
        self.pdf.xref().get(self.pdf.xref().root_id())
    }

    fn read(&mut self, parent: &Dict<'a>, depth: usize) {
        let mut next = parent.get_ref("First");
        while let Some(place) = next {
            let id = ObjectIdentifier::from(place);
            if self.chapters.len() >= MOST || !self.seen.insert(id) {
                return;
            }
            let Some(entry) = self.pdf.xref().get::<Dict<'_>>(id) else {
                return;
            };
            let title = entry.get::<PdfString<'_>>("Title").map(|title| words(title.as_bytes()));
            if let (Some(title), Some(page)) = (title.filter(|title| !title.is_empty()), self.page_of(&entry)) {
                self.chapters.push(Chapter { title, page, depth });
            }
            if depth < DEEPEST {
                self.read(&entry, depth + 1);
            }
            next = entry.get_ref("Next");
        }
    }

    fn page_of(&self, entry: &Dict<'a>) -> Option<usize> {
        let action = entry.get::<Dict<'_>>("A");
        let target = entry
            .get::<Object<'_>>("Dest")
            .or_else(|| action?.get::<Object<'_>>("D"))?;
        let place = self.place(target, 0)?;
        match place.raw_iter().next()? {
            MaybeRef::Ref(page) => self.pages.get(&ObjectIdentifier::from(page)).copied(),
            // Counted from 0 here.
            MaybeRef::NotRef(Object::Number(page)) => Some(page.as_i64() as usize + 1),
            MaybeRef::NotRef(_) => None,
        }
        .filter(|page| *page <= self.pdf.pages().len())
    }

    /// Follows a target that has a name to the place it stands for.
    fn place(&self, target: Object<'a>, depth: usize) -> Option<Array<'a>> {
        let name = match target {
            Object::Array(place) => return Some(place),
            Object::Dict(named) => return named.get("D"),
            Object::String(name) => name.as_bytes().to_vec(),
            Object::Name(name) => return self.old_place(&name),
            _ => return None,
        };
        let names = self.root()?.get::<Dict<'_>>("Names")?.get::<Dict<'_>>("Dests")?;
        self.named(&names, &name, depth)
    }

    fn old_place(&self, name: &Name<'a>) -> Option<Array<'a>> {
        let place = self.root()?.get::<Dict<'_>>("Dests")?.get::<Object<'_>>(name)?;
        match place {
            Object::Array(place) => Some(place),
            Object::Dict(named) => named.get("D"),
            _ => None,
        }
    }

    /// Looks a name up in the tree of names, whose branches say the first and the last name they hold.
    fn named(&self, branch: &Dict<'a>, name: &[u8], depth: usize) -> Option<Array<'a>> {
        if depth > DEEPEST {
            return None;
        }
        if let Some(limits) = branch.get::<Array<'_>>("Limits") {
            let limits: Vec<PdfString<'_>> = limits.iter().collect();
            let is_outside = |ends: &[PdfString<'_>]| name < ends[0].as_bytes() || name > ends[1].as_bytes();
            if limits.len() == 2 && is_outside(&limits) {
                return None;
            }
        }
        if let Some(names) = branch.get::<Array<'_>>("Names") {
            let mut pairs = names.flex_iter();
            while let Some(key) = pairs.next::<PdfString<'_>>() {
                let place = pairs.next::<Object<'_>>()?;
                if key.as_bytes() == name {
                    return match place {
                        Object::Array(place) => Some(place),
                        Object::Dict(named) => named.get("D"),
                        _ => None,
                    };
                }
            }
        }
        let branches = branch.get::<Array<'_>>("Kids")?;
        branches
            .iter::<Dict<'_>>()
            .find_map(|branch| self.named(&branch, name, depth + 1))
    }
}

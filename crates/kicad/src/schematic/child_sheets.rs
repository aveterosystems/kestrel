//! Sheets on a sheet.

use std::sync::Arc;

use ecad_model::{ChildSheet, LineStyle, SchProperty};

use super::reader::{DrawnIn, Reader};
use super::texts::level_or_up;
use crate::Node;
use crate::values::{colour, first_text, pair, point, stroke};

/// Paths and what they stand for.
pub(super) type ByPath<T> = Vec<(Arc<str>, T)>;

/// What a file says about a sheet below it, next to [`ChildSheet`].
#[derive(Default)]
pub(super) struct Below {
    /// Its place among the files that were read. `None` if it could not be read.
    pub file: Option<usize>,
    /// Page numbers by the path of the sheet it is on.
    pub pages: ByPath<Arc<str>>,
}

impl<'a> Reader<'a> {
    pub fn child_sheet(&mut self, node: Node<'a>) -> Option<(ChildSheet, Below)> {
        let mut below = Below::default();
        let (mut at, mut size, mut pins, mut properties) = (None, None, Vec::new(), Vec::new());
        let mut uuid = Arc::default();
        let (mut in_bom, mut on_board, mut do_not_fit) = (true, true, false);
        for word in node.args() {
            match word.word() {
                b"in_bom" => in_bom = word.is_on(),
                b"on_board" => on_board = word.is_on(),
                b"dnp" => do_not_fit = word.is_on(),
                b"at" => at = point(word),
                b"size" => size = pair(word),
                b"uuid" => uuid = first_text(word),
                b"stroke" => {
                    let stroke = stroke(word, &mut self.notes);
                    if stroke.colour.is_some() || !matches!(stroke.style, None | Some(LineStyle::Solid)) {
                        self.notes.approximate("the line round a sheet", word);
                    }
                }
                b"fill" => {
                    if word.get("color").and_then(colour).is_some() {
                        self.notes.approximate("the colour of a sheet", word);
                    }
                }
                b"property" => {
                    let property = self.sheet_property(word, properties.len());
                    properties.push(property);
                }
                b"pin" => pins.extend(self.sheet_pin(word)),
                b"instances" => {
                    for path in word.all("project").flat_map(|project| project.all("path")) {
                        below.pages.extend(page_name(path).map(|page| (first_text(path), page)));
                        path.all("variant").for_each(|v| self.notes.left_out(v));
                    }
                }
                _ => self.flag(word),
            }
        }
        let (Some(at), Some(size)) = (at, size) else {
            self.notes.problem("a sheet without a place and size", node);
            return None;
        };
        let value = |name: &str| {
            let property = properties.iter().find(|p| &*p.name == name);
            property.map(|p| p.text.text.clone()).unwrap_or_default()
        };
        let child = ChildSheet {
            uuid,
            name: value("Sheetname"),
            file: value("Sheetfile"),
            at,
            size,
            pins,
            in_bom,
            on_board,
            do_not_fit,
            properties,
            src: Some(node.id()),
        };
        Some((child, below))
    }

    /// `before` is how many properties the sheet has already.
    fn sheet_property(&mut self, node: Node<'a>, before: usize) -> SchProperty {
        let mut property = self.property(node, DrawnIn::Sheet);
        let is_early = self.version <= 20200310;
        property.name = match &*property.name.to_ascii_lowercase() {
            "sheetname" | "sheet name" => "Sheetname".into(),
            "sheetfile" | "sheet file" => "Sheetfile".into(),
            // Early files had wrong names here, but always the same order.
            _ if is_early && before == 0 => "Sheetname".into(),
            _ if is_early && before == 1 => "Sheetfile".into(),
            _ => property.name,
        };
        property.text.angle = level_or_up(property.text.angle);
        property
    }
}

pub(super) fn page_name(path: Node) -> Option<Arc<str>> {
    path.get("page").map(first_text)
}

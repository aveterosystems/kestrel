//! One sheet, as its file has it.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{
    BusAlias, ChildSheet, Junction, Label, Picture, Point, SchShape, SchText, Sheet, Source, Table, Wire, WireKind,
};

use super::child_sheets::{Below, ByPath, page_name};
use super::library_text;
use super::reader::{DrawnIn, NEWER, Reader, whole_number};
use super::references::OldSymbol;
use crate::values::{first_text, paper, read_title};
use crate::{Node, SCHEMATIC_VERSION};

/// One file, before it is known where it is used.
#[derive(Default)]
pub(super) struct Part {
    pub sheet: Sheet,
    /// One for each of the sheet's children.
    pub below: Vec<Below>,
    /// Page numbers in the top sheet, as KiCad 6 has them.
    pub old_pages: ByPath<Arc<str>>,
    /// References in the top sheet, as KiCad 6 has them.
    pub old_symbols: HashMap<String, OldSymbol>,
}

/// The lists of a sheet while they grow.
#[derive(Default)]
struct Items<'a> {
    /// Read last, since they need the library.
    symbols: Vec<Node<'a>>,
    wires: Vec<Wire>,
    junctions: Vec<Junction>,
    no_connects: Vec<(Point, Source)>,
    bus_entries: Vec<((Point, Point), Source)>,
    labels: Vec<Label>,
    children: Vec<ChildSheet>,
    shapes: Vec<SchShape>,
    rule_areas: Vec<u32>,
    texts: Vec<SchText>,
    pictures: Vec<Picture>,
    tables: Vec<Table>,
    bus_aliases: Vec<BusAlias>,
}

impl<'a> Reader<'a> {
    pub fn sheet(&mut self, root: Node<'a>) -> Part {
        if self.version > SCHEMATIC_VERSION {
            self.notes.problem(NEWER, root);
        }
        let mut part = Part::default();
        let mut items = Items::default();
        for node in root.args() {
            if !self.about_sheet(node, &mut part) {
                self.sheet_item(node, &mut items, &mut part.below);
            }
        }
        let sheet = &mut part.sheet;
        let library = sheet.library.iter().enumerate();
        let by_name: HashMap<_, _> = library.map(|(n, def)| (def.id.clone(), n)).collect();
        let symbols = items.symbols.into_iter();
        sheet.symbols = Arc::new(symbols.filter_map(|s| self.symbol(s, &by_name)).collect());
        sheet.wires = Arc::new(items.wires);
        sheet.junctions = Arc::new(items.junctions);
        let (places, sources) = items.no_connects.into_iter().unzip();
        (sheet.no_connects, sheet.no_connect_sources) = (Arc::new(places), Arc::new(sources));
        let (ends, sources) = items.bus_entries.into_iter().unzip();
        (sheet.bus_entries, sheet.bus_entry_sources) = (Arc::new(ends), Arc::new(sources));
        sheet.labels = Arc::new(items.labels);
        sheet.children = Arc::new(items.children);
        sheet.shapes = Arc::new(items.shapes);
        sheet.rule_areas = Arc::new(items.rule_areas);
        sheet.texts = Arc::new(items.texts);
        sheet.pictures = Arc::new(items.pictures);
        sheet.tables = Arc::new(items.tables);
        sheet.bus_aliases = Arc::new(items.bus_aliases);
        part
    }

    /// Takes in what stands once in a file. Says whether `node` was that.
    fn about_sheet(&mut self, node: Node<'a>, part: &mut Part) -> bool {
        let sheet = &mut part.sheet;
        match node.head() {
            b"uuid" => sheet.uuid = first_text(node),
            b"paper" => sheet.title.paper = paper(node),
            // This was the word for paper at first, and later for something of no use here.
            b"page" => {
                if self.version <= 20200506 {
                    sheet.title.paper = paper(node);
                }
            }
            b"title_block" => read_title(node, &mut sheet.title, &mut self.notes),
            b"lib_symbols" => {
                let mut symbols = self.library(node);
                for (symbol, text) in symbols.iter_mut().zip(node.all("symbol")) {
                    symbol.written = library_text::written(self.tree, text);
                }
                sheet.library = Arc::new(symbols.into_iter().map(Arc::new).collect());
            }
            b"sheet_instances" => part.old_pages = self.old_pages(node, &sheet.uuid),
            b"symbol_instances" => part.old_symbols.extend(node.all("path").map(old_symbol)),
            b"embedded_fonts" | b"host" => {}
            _ => return false,
        }
        true
    }

    fn sheet_item(&mut self, node: Node<'a>, items: &mut Items<'a>, below: &mut Vec<Below>) {
        match node.head() {
            b"symbol" => items.symbols.push(node),
            b"wire" => items.wires.extend(self.wire(node, WireKind::Wire)),
            b"bus" => items.wires.extend(self.wire(node, WireKind::Bus)),
            b"junction" => items.junctions.extend(self.junction(node)),
            b"no_connect" => {
                let mark = self.no_connect(node);
                items.no_connects.extend(mark.map(|at| (at, Some(node.id()))));
            }
            b"bus_entry" => {
                let entry = self.bus_entry(node);
                items.bus_entries.extend(entry.map(|ends| (ends, Some(node.id()))));
            }
            b"label" | b"global_label" | b"hierarchical_label" | b"directive_label" | b"netclass_flag" => {
                items.labels.extend(self.label(node));
            }
            b"text" => items.texts.extend(self.text(node, DrawnIn::Sheet, 1.0)),
            b"text_box" => self.text_box(node, DrawnIn::Sheet, &mut items.shapes, &mut items.texts),
            b"table" => items.tables.extend(self.table(node)),
            b"polyline" | b"arc" | b"circle" | b"rectangle" | b"bezier" => {
                self.shape(node, DrawnIn::Sheet, &mut items.shapes);
            }
            b"rule_area" => self.rule_area(node, &mut items.shapes, &mut items.rule_areas),
            b"sheet" => {
                if let Some((child, one)) = self.child_sheet(node) {
                    items.children.push(child);
                    below.push(one);
                }
            }
            b"bus_alias" => items.bus_aliases.push(self.bus_alias(node)),
            b"image" => items.pictures.extend(self.picture(node)),
            b"group" | b"embedded_files" => self.notes.left_out(node),
            _ => self.notes.unknown(node),
        }
    }

    fn bus_alias(&self, node: Node<'a>) -> BusAlias {
        let members = node.get("members").into_iter().flat_map(Node::args);
        BusAlias {
            name: self.barred(node.arg(0)),
            members: members.map(|member| self.barred(Some(member))).collect(),
        }
    }

    fn old_pages(&self, node: Node<'a>, top_uuid: &str) -> ByPath<Arc<str>> {
        let paths = node.all("path");
        paths
            .filter_map(|path| {
                let page = page_name(path)?;
                let path = first_text(path);
                // Until KiCad 7 these paths did not start at the top sheet.
                let full = match &*path {
                    "/" => format!("/{top_uuid}").into(),
                    below if self.version < 20221002 => format!("/{top_uuid}{below}").into(),
                    _ => path,
                };
                Some((full, page))
            })
            .collect()
    }
}

/// The path of a symbol, and what the top sheet says about it.
fn old_symbol(path: Node) -> (String, OldSymbol) {
    let text = |name| path.get(name).map(first_text).unwrap_or_default();
    let symbol = OldSymbol {
        reference: text("reference"),
        unit: whole_number(path.get("unit"), 1),
        value: text("value"),
        footprint: text("footprint"),
    };
    (first_text(path).to_string(), symbol)
}

//! Symbols on a sheet.
//!
//! How texts turn with their symbol is ported from KiCad's `eeschema/sch_field.cpp`.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors. GPL-3.0-or-later.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::{HAlign, Mirror, Nm, Placement, Point, SchText, Symbol, SymbolInstance, VAlign};

use super::reader::{DrawnIn, Reader, whole_number, with_slashes};
use crate::Node;
use crate::values::{angle, first_raw, first_text, point};

impl<'a> Reader<'a> {
    /// `library` says where the drawing of a symbol stands in the library of the sheet.
    pub fn symbol(&mut self, node: Node<'a>, library: &HashMap<Arc<str>, usize>) -> Option<Symbol> {
        let mut symbol = Symbol {
            uuid: Arc::default(),
            def: None,
            id: Arc::default(),
            place: Placement::default(),
            mirror: Mirror::None,
            unit: 1,
            body: 1,
            in_bom: true,
            on_board: true,
            in_positions: true,
            do_not_fit: false,
            properties: Vec::new(),
            instances: Vec::new(),
            src: Some(node.id()),
        };
        for word in node.args() {
            self.symbol_word(word, &mut symbol);
        }
        let place = node.all("at").last();
        let Some(at) = place.and_then(point) else {
            self.notes.problem("a symbol without a place", node);
            return None;
        };
        let mut turned = place.map_or(0.0, angle).rem_euclid(360.0);
        if turned % 90.0 != 0.0 {
            self.notes
                .problem("the angle of a symbol that is not a quarter turn", node);
            turned = 0.0;
        }
        symbol.place = Placement { at, angle: turned };
        let own_name = node.all("lib_name").last().map(|name| with_slashes(&first_text(name)));
        symbol.def = library.get(own_name.as_ref().unwrap_or(&symbol.id)).copied();
        if symbol.def.is_none() {
            self.notes
                .problem("the drawing of a symbol, which the file does not hold", node);
        }
        keep_texts_readable(&mut symbol);
        Some(symbol)
    }

    fn symbol_word(&mut self, word: Node<'a>, symbol: &mut Symbol) {
        match word.word() {
            // These are read together later.
            b"lib_name" | b"at" => {}
            b"lib_id" => symbol.id = with_slashes(&first_text(word)),
            b"mirror" => {
                symbol.mirror = match first_raw(word) {
                    b"x" => Mirror::X,
                    _ => Mirror::Y,
                }
            }
            b"unit" => symbol.unit = whole_number(Some(word), 1),
            b"convert" | b"body_style" => symbol.body = whole_number(Some(word), 1),
            b"uuid" => symbol.uuid = first_text(word),
            b"in_bom" => symbol.in_bom = word.is_on(),
            b"on_board" => symbol.on_board = word.is_on(),
            b"in_pos_files" => symbol.in_positions = word.is_on(),
            b"dnp" => symbol.do_not_fit = word.is_on(),
            b"property" => {
                let mut property = self.property(word, DrawnIn::Sheet);
                if symbol.properties.iter().any(|p| p.name == property.name) {
                    property.name = first_text(word);
                }
                symbol.properties.push(property);
            }
            // `alternates` reads the functions chosen here.
            b"pin" => {}
            b"instances" => self.symbol_instances(word, &mut symbol.instances),
            b"default_instance" => {}
            _ => self.flag(word),
        }
    }

    fn symbol_instances(&mut self, node: Node<'a>, instances: &mut Vec<SymbolInstance>) {
        // A sheet may be shared, and `references` takes the first when none fits.
        let mut projects: Vec<_> = node.all("project").collect();
        projects.sort_by_key(|project| project.arg(0).is_none_or(|name| name.text() != self.project));
        for path in projects.into_iter().flat_map(|project| project.all("path")) {
            instances.push(SymbolInstance {
                path: first_text(path),
                reference: path.get("reference").map(first_text).unwrap_or_default(),
                unit: whole_number(path.get("unit"), 1),
            });
            path.all("variant").for_each(|v| self.notes.left_out(v));
        }
    }
}

/// Turns the texts of a symbol with it, as far as KiCad does.
fn keep_texts_readable(symbol: &mut Symbol) {
    let turn = |p: Point| symbol.apply(p) - symbol.place.at;
    let turned: Vec<_> = symbol.properties.iter().map(|p| as_drawn(&p.text, turn)).collect();
    for (property, (angle, h, v)) in symbol.properties.iter_mut().zip(turned) {
        let text = &mut property.text;
        (text.angle, text.style.h, text.style.v) = (angle, h, v);
    }
}

/// How a text that turns with its symbol is drawn, since KiCad keeps it readable.
fn as_drawn(text: &SchText, turn: impl Fn(Point) -> Point) -> (f64, HAlign, VAlign) {
    const FAR: Nm = 1_000_000;
    let steps = (text.angle / 90.0).round() * 90.0;
    let along = turn(Point::new(FAR, 0).rotated(steps));
    let down = turn(Point::new(0, FAR).rotated(steps));
    let upward = along.x == 0;
    let backwards = if upward { along.y > 0 } else { along.x < 0 };
    let over = if upward { down.x < 0 } else { down.y < 0 };
    let h = match text.style.h {
        HAlign::Left if backwards => HAlign::Right,
        HAlign::Right if backwards => HAlign::Left,
        h => h,
    };
    let v = match text.style.v {
        VAlign::Top if over => VAlign::Bottom,
        VAlign::Bottom if over => VAlign::Top,
        v => v,
    };
    (if upward { 90.0 } else { 0.0 }, h, v)
}

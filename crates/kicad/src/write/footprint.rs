//! A footprint's own `.kicad_mod` file, written as a board that holds only that part.
//!
//! The file is read inside the words of a board, so that every change goes through the same code as a part on a
//! board, and what was not changed stays as written. Pads, drawings and texts may come and go here, as they may not
//! on a board.

use std::collections::HashMap;
use std::sync::Arc;

use ecad_model::*;

use super::fresh::On;
use super::names::Names;
use super::place::Layout;
use super::thing::Thing;
use super::uuid::Uuids;
use super::{UNSAVED, Writer, read_marks};
use crate::board::read_footprint;
use crate::layout::prettify;
use crate::versions::BOARD_VERSION;
use crate::{Error, Node, Tree, quote};

/// The file of a footprint that was read from `text`, with the edits that lead to `edited`. Its `src` numbers are
/// those [`crate::parse_footprint`] gave for `text`, and its name may differ from the file's.
pub fn write_footprint(text: &str, layers: &[Layer], edited: &Footprint) -> Result<String, Error> {
    let version = Tree::parse(text.as_bytes().to_vec())?.version();
    let before = format!("(kicad_pcb (version {version})\n");
    let wrapped = Tree::parse(format!("{before}{text}\n)").into_bytes())?;
    let node = wrapped.root().args().filter(|n| n.is_list()).last();
    let node = node
        .filter(|n| matches!(n.head(), b"footprint" | b"module"))
        .ok_or(UNSAVED)?;
    let old = read_footprint(node, version, layers).ok_or(UNSAVED)?;
    let mut new = edited.clone();
    // The words round it come before everything, so every number goes up by the same.
    shift_sources(&mut new, node.id());
    let name = std::mem::replace(&mut new.library, old.library.clone());
    let board = |part: Footprint| Board {
        layers: Arc::new(layers.to_vec()),
        footprints: Arc::new(vec![Arc::new(part)]),
        ..Board::default()
    };
    let mut old_board = board(old);
    read_marks(&wrapped, &mut old_board);
    let new_board = Board {
        locked: old_board.locked.clone(),
        free_texts: old_board.free_texts.clone(),
        ..board(new)
    };
    let writer = Writer {
        tree: &wrapped,
        old: &old_board,
        new: &new_board,
        names: &Names::new(&wrapped, &new_board),
        uuids: Uuids::of(&wrapped),
        places: HashMap::new(),
        in_library: true,
    };
    let written = writer.write()?.to_bytes().into_owned();
    let inside = written
        .get(before.len()..written.len().saturating_sub(2))
        .ok_or(UNSAVED)?;
    let out = String::from_utf8(inside.to_vec()).map_err(|_| UNSAVED)?;
    if name == old_board.footprints[0].library {
        return Ok(out);
    }
    let mut tree = Tree::parse(out.into_bytes())?;
    let word = tree.root().arg(0).ok_or(UNSAVED)?.id();
    tree.replace(word, &quote(&name))?;
    String::from_utf8(tree.to_bytes().into_owned()).map_err(|_| UNSAVED)
}

/// The file of a new, empty footprint called `name`, as KiCad 10 writes one.
pub fn new_footprint(name: &str) -> String {
    let font = "(effects (font (size 1 1) (thickness 0.15)))";
    let property = |key: &str, value: &str, y: f64, layer: &str, hide: &str| {
        format!(
            "(property {} {} (at 0 {y} 0) (layer {layer}){hide} {font})",
            quote(key),
            quote(value)
        )
    };
    let lines = [
        format!("(version {BOARD_VERSION})"),
        "(generator \"pcbnew\")".to_owned(),
        "(generator_version \"10.0\")".to_owned(),
        "(layer \"F.Cu\")".to_owned(),
        property("Reference", "REF**", -2.0, "\"F.SilkS\"", ""),
        property("Value", name, 2.0, "\"F.Fab\"", ""),
        property("Datasheet", "", 0.0, "\"F.Fab\"", " (hide yes)"),
        property("Description", "", 0.0, "\"F.Fab\"", " (hide yes)"),
        "(attr smd)".to_owned(),
        "(embedded_fonts no)".to_owned(),
    ];
    let words = lines.join(" ");
    prettify(&format!("(footprint {} {words})", quote(name)), 0) + "\n"
}

impl Writer<'_> {
    /// Puts something new into a part, after the last thing of its kind.
    pub(super) fn add_inside(
        &self,
        f: &mut super::fragment::Fragment,
        node: Node,
        thing: &Thing,
        part: &Footprint,
    ) -> Result<(), Error> {
        const TEXTS: [&str; 4] = ["layer", "descr", "tags", "property"];
        const SHAPES: [&str; 8] = [
            "attr",
            "fp_text",
            "fp_line",
            "fp_arc",
            "fp_circle",
            "fp_rect",
            "fp_poly",
            "fp_curve",
        ];
        // Library files name nothing inside a part, and a board names everything.
        let mut name = || String::new();
        let mut added: Vec<(Vec<&str>, String)> = Vec::new();
        for t in &thing.texts {
            let start = format!("fp_text user {}", quote(&t.text));
            let text = self.fresh_text(t, &start, "", &mut name, Some(&part.place));
            added.push(([&TEXTS[..], &["fp_text"]].concat(), text));
        }
        for s in &thing.shapes {
            added.push((
                [&TEXTS[..], &SHAPES].concat(),
                self.fresh_shape(s, On::Part, "", &mut name)?,
            ));
        }
        for p in &thing.pads {
            added.push(([&TEXTS[..], &SHAPES, &["pad"]].concat(), self.fresh_pad(p, &mut name)?));
        }
        if !thing.zones.is_empty() || !thing.parts.is_empty() || !thing.tracks.is_empty() {
            return Err(UNSAVED);
        }
        let tabs = Layout::of(self.tree).tabs;
        for (after, text) in added {
            let text = if tabs { prettify(&text, 1) } else { text };
            f.insert(node, &after, text.trim_start())?;
        }
        Ok(())
    }
}

/// Adds `by` to every number of the part and of what is in it.
fn shift_sources(part: &mut Footprint, by: u32) {
    let shift = |src: &mut Source| *src = src.map(|n| n + by);
    shift(&mut part.src);
    part.pads.iter_mut().for_each(|p| {
        shift(&mut p.src);
        if let PadShape::Custom { parts, .. } = &mut p.shape {
            parts.iter_mut().for_each(|s| shift(&mut s.src));
        }
    });
    part.shapes.iter_mut().for_each(|s| shift(&mut s.src));
    part.texts.iter_mut().for_each(|t| shift(&mut t.src));
    let properties = part.properties.iter_mut().filter_map(|p| p.text.as_mut());
    properties.for_each(|t| shift(&mut t.src));
    part.zones.iter_mut().for_each(|z| shift(&mut Arc::make_mut(z).src));
}

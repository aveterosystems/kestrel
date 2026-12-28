//! Child sheets.

use ecad_model::*;

use super::super::fragment::Fragment;
use super::super::points::at;
use super::UNSAVED;
use super::looks::{colour, put, stroke};
use super::sheet::SheetWriter;
use super::uses::Use;
use crate::{Error, Node};

fn flags(c: &ChildSheet) -> [(&'static str, bool); 3] {
    [("in_bom", c.in_bom), ("on_board", c.on_board), ("dnp", c.do_not_fit)]
}

/// The width of the edge of a sheet in KiCad.
const EDGE: Nm = 152_400;

/// KiCad writes the usual colour of the inside as one that isn't seen.
fn fill(child: &ChildSheet) -> String {
    let own = child.fill.map_or("(color 0 0 0 0.0000)".to_owned(), colour);
    format!("(fill {own})")
}

impl SheetWriter<'_> {
    /// `name` makes names for the pins.
    pub fn child(&self, child: &ChildSheet, name: &mut dyn FnMut() -> String) -> String {
        let words = self.words;
        let size = at("size", Point::new(child.size.0, child.size.1));
        let mut out = format!("(sheet {} {size}", at("at", child.at));
        if words.version >= 20240602 {
            out += &words.flag("exclude_from_sim", false);
            out += &flags(child).map(|(name, on)| words.flag(name, on)).concat();
        }
        let edge = stroke(EDGE, LineStyle::Solid, child.border, "solid");
        out += &format!(" {edge} {}", fill(child));
        out += &format!(" {}", words.uuid(&child.uuid));
        for (n, field) in child.properties.iter().enumerate() {
            out += &format!(" {}", words.field(field, None, n));
        }
        for pin in &child.pins {
            out += &format!(" {}", words.sheet_pin(pin, child, &name()));
        }
        if words.has_pages() || !self.top_lists_pages() {
            let pages = self.pages(self.edited, self.number, &child.uuid);
            out += &format!(" {}", self.uses(&pages.iter().map(Use::of_page).collect::<Vec<_>>()));
        }
        out + ")"
    }

    pub fn change_child(
        &self,
        f: &mut Fragment,
        node: Node,
        (old, new): (&ChildSheet, &ChildSheet),
        is_copy: bool,
    ) -> Result<(), Error> {
        f.point(node.get("at").ok_or(UNSAVED)?, new.at)?;
        f.point(node.get("size").ok_or(UNSAVED)?, Point::new(new.size.0, new.size.1))?;
        for ((name, was), (_, is)) in flags(old).into_iter().zip(flags(new)) {
            if was != is {
                let text = format!("({name} {})", if is { "yes" } else { "no" });
                put(
                    f,
                    node,
                    name,
                    &["at", "size", "exclude_from_sim", "in_bom", "on_board"],
                    Some(&text),
                )?;
            }
        }
        change_colours(f, node, (old, new))?;
        self.words
            .change_fields(f, node, (&old.properties, &new.properties), (None, None))?;
        self.change_pins(f, node, (old, new))?;
        let pages = |s: &Schematic, sheet: usize, c: &ChildSheet| {
            let pages = self.pages(s, sheet, &c.uuid);
            pages.iter().map(Use::of_page).collect::<Vec<_>>()
        };
        if self.words.has_pages() || !self.top_lists_pages() {
            let was = self
                .new
                .origin
                .map(|n| pages(&self.loaded.schematic, n as usize, old))
                .unwrap_or_default();
            self.change_uses(f, node, (&was, &pages(self.edited, self.number, new)), is_copy)?;
        }
        Ok(())
    }

    fn change_pins(&self, f: &mut Fragment, node: Node, (old, new): (&ChildSheet, &ChildSheet)) -> Result<(), Error> {
        let known = |pins: &[Label], src: Source| pins.iter().position(|p| src.is_some() && p.src == src);
        for pin in &old.pins {
            let list = node.all("pin").find(|n| Some(n.id()) == pin.src).ok_or(UNSAVED)?;
            match known(&new.pins, pin.src) {
                Some(n) => self.words.change_sheet_pin(f, list, (pin, &new.pins[n]), (old, new))?,
                None => f.remove(list)?,
            }
        }
        let added = new.pins.iter().filter(|p| known(&old.pins, p.src).is_none());
        for (n, pin) in added.enumerate() {
            // The sheet itself and what it had when it was made take the first numbers.
            let name = self.uuids.make(new.src.unwrap_or(0), 1000 + n as u32);
            f.insert(node, &["property", "pin"], &self.words.sheet_pin(pin, new, &name))?;
        }
        Ok(())
    }
}

/// Only the colours change, so an edge keeps its width and style.
fn change_colours(f: &mut Fragment, node: Node, (old, new): (&ChildSheet, &ChildSheet)) -> Result<(), Error> {
    let before = ["at", "size", "exclude_from_sim", "in_bom", "on_board", "dnp"];
    if old.border != new.border {
        match node.get("stroke") {
            Some(edge) => put(f, edge, "color", &["width", "type"], new.border.map(colour).as_deref())?,
            None => {
                let edge = stroke(EDGE, LineStyle::Solid, new.border, "solid");
                put(f, node, "stroke", &before, Some(&edge))?;
            }
        }
    }
    if old.fill != new.fill {
        put(f, node, "fill", &[&before[..], &["stroke"]].concat(), Some(&fill(new)))?;
    }
    Ok(())
}

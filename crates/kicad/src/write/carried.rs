//! Items the model has only as the lines and texts they draw: dimensions, text boxes, tables and targets.
//! They can only be moved, so this finds out how they were and does the same to what is in the file.
//!
//! What a dimension does is ported from `Rotate` and `Mirror` in KiCad's `pcbnew/pcb_dimension.cpp`, and
//! tables from `pcbnew/pcb_table.cpp`. Copyright (C) 2020 Jon Evans. Copyright The KiCad Developers, see
//! AUTHORS.txt for contributors. GPL-3.0-or-later.

use ecad_model::*;

use super::fragment::Fragment;
use super::motion::Motion;
use super::part::Moved;
use super::points::{move_points, points_of, pts};
use super::thing::Thing;
use super::{UNSAVED, Writer};
use crate::values::{first_length, point};
use crate::{Error, Node};

/// How something on the board moved.
fn motion_of(old: &Thing, new: &Thing) -> Option<Motion> {
    if let ([], [old], [new]) = (&*old.shapes, &*old.texts, &*new.texts) {
        return Some(Motion::of_text(old, new));
    }
    let points = |t: &Thing| t.shapes.iter().flat_map(|s| points_of(s)).collect::<Vec<_>>();
    Motion::between(&points(old), &points(new))
}

impl Writer<'_> {
    pub fn whole(
        &self,
        f: &mut Fragment,
        node: Node,
        old: &Thing,
        new: &Thing,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        let is_dimension = node.head() == b"dimension";
        let motion = match moved {
            None => motion_of(old, new).ok_or(UNSAVED)?,
            // In a part, only a dimension says where it is on the board.
            Some(moved) if is_dimension => moved.motion,
            Some(moved) if moved.motion.over => Motion::OVER,
            Some(_) => Motion::NONE,
        };
        let layers = |t: &Thing| t.shapes.first().map(|s| s.layer).or(t.texts.first().map(|t| t.layer));
        if let (Some(old), Some(new)) = (layers(old), layers(new)) {
            self.names.relayer(f, node, old, new)?;
        }
        match node.head() {
            b"dimension" => self.dimension(f, node, old, new, &motion, moved),
            b"gr_text_box" | b"fp_text_box" => {
                let texts = old.texts.first().copied().zip(new.texts.first().copied());
                self.text_box(f, node, texts, &motion, moved)
            }
            b"table" => self.table(f, node, old, new, &motion, moved),
            b"target" => {
                let at = node.get("at").ok_or(UNSAVED)?;
                f.point(at, motion.point(point(at).ok_or(UNSAVED)?))
            }
            _ => Err(UNSAVED),
        }
    }

    fn dimension(
        &self,
        f: &mut Fragment,
        node: Node,
        old: &Thing,
        new: &Thing,
        motion: &Motion,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        // Before KiCad 6 the file had every line that was drawn.
        for list in node.args().filter(|n| n.is_list() && n.head() != b"gr_text") {
            move_points(f, list, motion)?;
        }
        let kind = node.get("type").and_then(|t| t.arg(0)).map_or(&b""[..], Node::raw);
        if let Some(list) = node.get("height") {
            let height = first_length(list).ok_or(UNSAVED)?;
            match kind {
                b"orthogonal" => turn_height(f, node, list, height, motion)?,
                _ if motion.over => f.length(list, 0, -height)?,
                _ => {}
            }
        }
        let (Some(node), [old], [new]) = (node.get("gr_text"), &*old.texts, &*new.texts) else {
            return Ok(());
        };
        // Its text too stands where it is on the board.
        let on_board = |t: &Text, p: Point| Text { at: p, ..t.clone() };
        let Some(moved) = moved else {
            return self.text(f, node, old, new, None);
        };
        let at = node.get("at").and_then(point).ok_or(UNSAVED)?;
        self.text(
            f,
            node,
            &on_board(old, at),
            &on_board(new, moved.motion.point(at)),
            None,
        )
    }

    fn text_box(
        &self,
        f: &mut Fragment,
        node: Node,
        texts: Option<(&Text, &Text)>,
        motion: &Motion,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        if let Some(list) = node.get("pts") {
            move_points(f, list, motion)?;
        } else {
            let (start, end) = (node.get("start").ok_or(UNSAVED)?, node.get("end").ok_or(UNSAVED)?);
            move_box(f, start, end, motion)?;
        }
        let angle = node.get("angle").and_then(|a| a.arg(0));
        let new = motion.angle(angle.and_then(Node::number).unwrap_or(0.0));
        match angle {
            Some(_) if motion.turn == 0.0 && !motion.over => {}
            Some(word) => f.replace(word, &crate::number(new))?,
            None if new == 0.0 => {}
            None => f.insert(
                node,
                &["start", "end", "pts", "margins"],
                &format!("(angle {})", crate::number(new)),
            )?,
        }
        match texts {
            Some((old, new)) => self.words(f, node, old, new, moved),
            None => Ok(()),
        }
    }

    fn table(
        &self,
        f: &mut Fragment,
        node: Node,
        old: &Thing,
        new: &Thing,
        motion: &Motion,
        moved: Option<&Moved>,
    ) -> Result<(), Error> {
        let cells: Vec<Node> = node.get("cells").ok_or(UNSAVED)?.args().collect();
        let mut texts = old.texts.iter().copied().zip(new.texts.iter().copied());
        let mut changed = Vec::new();
        for &cell in &cells {
            // An empty cell has no text on the board.
            let words = cell.args().find(|w| !w.is_list() && w.raw() != b"locked");
            let text = words.filter(|w| !w.text().is_empty()).and_then(|_| texts.next());
            let mut own = Fragment::of(self.tree, cell)?;
            if let Some(layer) = cell.get("layer").filter(|_| motion.over) {
                self.names.turn_over(&mut own, layer)?;
            }
            self.text_box(&mut own, cell, text, motion, moved)?;
            changed.push(own.finish()?);
        }
        let columns = node.get("column_count").and_then(|c| c.arg(0)?.integer()).unwrap_or(0);
        if motion.over && columns > 0 {
            // Its first column is always the left one, as seen from the front.
            changed.chunks_mut(columns as usize).for_each(<[String]>::reverse);
            let widths: Vec<Node> = node.get("column_widths").into_iter().flat_map(Node::args).collect();
            for (old, new) in widths.iter().zip(widths.iter().rev()) {
                f.replace(*old, &String::from_utf8_lossy(new.raw()))?;
            }
        }
        cells
            .into_iter()
            .zip(changed)
            .try_for_each(|(cell, text)| f.swap(cell, text))
    }

    /// Moves what a part has that the model does not know at all, but that says where it is on the board.
    pub fn loose(&self, f: &mut Fragment, node: Node, motion: &Motion) -> Result<(), Error> {
        let is_barcode = node.head() == b"barcode";
        let Some(at) = node
            .get("at")
            .filter(|_| is_barcode || matches!(node.head(), b"image" | b"point"))
        else {
            return Ok(());
        };
        f.point(at, motion.point(point(at).ok_or(UNSAVED)?))?;
        if is_barcode {
            let angle = at.arg(2).and_then(Node::number).unwrap_or(0.0);
            f.angle(at, motion.angle(angle))?;
        }
        match node.get("layer") {
            Some(layer) if motion.over && node.head() != b"point" => self.names.turn_over(f, layer),
            _ => Ok(()),
        }
    }
}

/// A dimension along x or y keeps to one of them, whichever is nearer after a turn.
fn turn_height(f: &mut Fragment, node: Node, list: Node, height: Nm, motion: &Motion) -> Result<(), Error> {
    let orientation = node.get("orientation").and_then(|o| o.arg(0));
    let upright = orientation.and_then(Node::integer) == Some(1);
    let out = if upright {
        Point::new(height, 0)
    } else {
        Point::new(0, height)
    };
    let out = motion.vector(out);
    let upright = if height == 0 {
        upright
    } else {
        out.x.abs() > out.y.abs()
    };
    let nearest = if upright { out.x } else { out.y };
    f.length(list, 0, height.abs() * nearest.signum())?;
    match orientation {
        Some(word) => f.replace(word, if upright { "1" } else { "0" }),
        None => Ok(()),
    }
}

/// Moves a box given by two corners. Only an upright one can be, so by an odd angle it becomes an outline.
fn move_box(f: &mut Fragment, start: Node, end: Node, motion: &Motion) -> Result<(), Error> {
    let (a, b) = (point(start).ok_or(UNSAVED)?, point(end).ok_or(UNSAVED)?);
    if motion.is_none() {
        return Ok(());
    }
    if motion.turn % 90.0 != 0.0 {
        let corners = [a, Point::new(b.x, a.y), b, Point::new(a.x, b.y)].map(|p| motion.point(p));
        f.replace(start, &pts(&corners))?;
        return f.remove(end);
    }
    let r = Rect::around([motion.point(a), motion.point(b)]);
    f.point(start, r.min)?;
    f.point(end, r.max)
}

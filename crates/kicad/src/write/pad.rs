//! Pads, which say more in a file than the model holds, so a pad that is turned over is so word by word.
//!
//! What changes is ported from `PAD::Flip` in KiCad's `pcbnew/pad.cpp`.
//! Copyright (C) 2018 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use ecad_model::*;

use super::fragment::Fragment;
use super::fresh_part::{corners, hole, kind_name, shape_name};
use super::part::Moved;
use super::points::at;
use super::{UNSAVED, Writer};
use crate::values::{first_number, point};
use crate::{Error, Node, number, quote};

impl Writer<'_> {
    pub fn pad(&self, f: &mut Fragment, node: Node, old: &Pad, new: &Pad, moved: Option<&Moved>) -> Result<(), Error> {
        let over = moved.is_some_and(|m| m.motion.over);
        if !over {
            let known = Pad {
                number: new.number.clone(),
                kind: new.kind,
                shape: changeable_shape(&old.shape, &new.shape),
                size: new.size,
                offset: new.offset,
                drill: new.drill,
                layers: new.layers,
                net: new.net,
                at: new.at,
                angle: new.angle,
                function: new.function.clone(),
                src: new.src,
                ..old.clone()
            };
            if known != *new {
                return Err(UNSAVED);
            }
            self.make(f, node, old, new)?;
        }
        if (old.at, old.angle) != (new.at, new.angle) {
            let at = node.get("at").ok_or(UNSAVED)?;
            f.point(at, new.at)?;
            if old.angle != new.angle {
                f.angle(at, new.angle)?;
            }
        }
        if old.net != new.net {
            self.names.set_net(f, node, new.net)?;
        }
        if old.function != new.function {
            let after = ["net", "layers", "roundrect_rratio", "chamfer"];
            f.word(node, "pinfunction", &after, new.function.as_deref())?;
        }
        if over { self.turn_pad_over(f, node) } else { Ok(()) }
    }

    /// Changes what a pad is: its number, kind, shape, size, hole and layers.
    fn make(&self, f: &mut Fragment, node: Node, old: &Pad, new: &Pad) -> Result<(), Error> {
        let word = |n: usize| node.arg(n).ok_or(UNSAVED);
        if old.number != new.number {
            f.replace(word(0)?, &quote(&new.number))?;
        }
        if old.kind != new.kind {
            f.replace(word(1)?, kind_name(new.kind))?;
        }
        if shape_name(&old.shape) != shape_name(&new.shape) {
            f.replace(word(2)?, shape_name(&new.shape))?;
        }
        if old.size != new.size {
            let size = node.get("size").ok_or(UNSAVED)?;
            f.length(size, 0, new.size.0)?;
            f.length(size, 1, new.size.1)?;
        }
        if (old.drill, old.offset) != (new.drill, new.offset) {
            replace_word(f, node, &["drill"], &["size", "rect_delta"], &hole(new))?;
        }
        if old.layers != new.layers {
            f.replace(node.get("layers").ok_or(UNSAVED)?, &self.names.layers(new.layers, true))?;
        }
        if old.shape != new.shape && !matches!(new.shape, PadShape::Custom { .. }) {
            let delta = match new.shape {
                PadShape::Trapezoid { delta } => format!(" {}", at("rect_delta", delta)),
                _ => String::new(),
            };
            replace_word(f, node, &["rect_delta"], &["size"], &delta)?;
            let corner_words = ["roundrect_rratio", "chamfer_ratio", "chamfer"];
            replace_word(
                f,
                node,
                &corner_words,
                &["layers", "remove_unused_layers"],
                &corners(&new.shape),
            )?;
        }
        Ok(())
    }

    /// shortcut: the shapes a pad has on other layers stay on those, swap them with the front's once a part
    /// with such pads has to be turned over.
    fn turn_pad_over(&self, f: &mut Fragment, list: Node) -> Result<(), Error> {
        for n in list.args().filter(|n| n.is_list()) {
            match n.head() {
                b"layers" | b"zone_layer_connections" => self.names.turn_over(f, n)?,
                b"offset" | b"rect_delta" | b"start" | b"mid" | b"end" | b"center" | b"xy" => {
                    if let Some(p) = point(n) {
                        f.point(n, Point::new(p.x, -p.y))?;
                    }
                }
                // How far an arc from before KiCad 6 goes.
                b"angle" if list.head() == b"gr_arc" => {
                    if let (Some(word), Some(angle)) = (n.arg(0), first_number(n)) {
                        f.replace(word, &number(-angle))?;
                    }
                }
                b"chamfer" => n.args().try_for_each(|corner| swap(f, corner, "top_", "bottom_"))?,
                b"front" | b"back" | b"front_post_machining" | b"back_post_machining" => {
                    n.children()
                        .take(1)
                        .try_for_each(|side| swap(f, side, "front", "back"))?;
                }
                _ => self.turn_pad_over(f, n)?,
            }
        }
        Ok(())
    }
}

/// What a pad's shape may become: any plain shape, while a drawn one stays as it is.
fn changeable_shape(old: &PadShape, new: &PadShape) -> PadShape {
    match (old, new) {
        (PadShape::Custom { .. }, _) | (_, PadShape::Custom { .. }) => numbered_like(old, new),
        _ => new.clone(),
    }
}

/// Takes the lists that start with `words` out of a pad and puts `text` in after one of `after`. `text` is empty, or
/// lists each with a space before them.
fn replace_word(f: &mut Fragment, node: Node, words: &[&str], after: &[&str], text: &str) -> Result<(), Error> {
    let old = node.args().filter(|n| words.iter().any(|w| n.word() == w.as_bytes()));
    old.into_iter().try_for_each(|n| f.remove(n))?;
    // Each goes in right after the same place, so the last goes first.
    lists(text)
        .into_iter()
        .rev()
        .try_for_each(|list| f.insert(node, after, list))
}

/// The lists one after the other in a text that holds no strings.
fn lists(text: &str) -> Vec<&str> {
    let (mut out, mut depth, mut start) = (Vec::new(), 0, 0);
    for (i, c) in text.char_indices() {
        match c {
            '(' => {
                start = if depth == 0 { i } else { start };
                depth += 1;
            }
            ')' => {
                depth -= 1;
                if depth == 0 {
                    out.push(&text[start..=i]);
                }
            }
            _ => {}
        }
    }
    out
}

/// The old shape with the new one's numbers, as those are of another file when a part comes from a library.
fn numbered_like(old: &PadShape, new: &PadShape) -> PadShape {
    let mut shape = old.clone();
    if let (PadShape::Custom { parts, .. }, PadShape::Custom { parts: new, .. }) = (&mut shape, new) {
        parts.iter_mut().zip(new).for_each(|(part, new)| part.src = new.src);
    }
    shape
}

/// Changes a word that starts with one of two names to the other.
fn swap(f: &mut Fragment, word: Node, one: &str, other: &str) -> Result<(), Error> {
    let text = word.text();
    let swapped = [(one, other), (other, one)]
        .into_iter()
        .find_map(|(a, b)| Some(format!("{b}{}", text.strip_prefix(a)?)));
    swapped.map_or(Ok(()), |new| f.replace(word, &new))
}

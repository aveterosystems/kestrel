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
use super::pour::zone_connect;
use super::teardrops::{BEFORE_IN_PAD, write_teardrop};
use super::{UNSAVED, Writer};
use crate::board::PAD_USES;
use crate::values::{first_number, point};
use crate::{Error, Node, length, number, quote};

impl Writer<'_> {
    pub fn pad(&self, f: &mut Fragment, node: Node, old: &Pad, new: &Pad, moved: Option<&Moved>) -> Result<(), Error> {
        let over = moved.is_some_and(|m| m.motion.over);
        if over && !old.others.is_empty() {
            // What the front and the back are changes places, which takes a second look at the turned text.
            let mut own = Fragment::of(self.tree, node)?;
            self.pad_words(&mut own, node, old, new, over)?;
            return f.replace(node, &self.swap_front_and_back(own.finish()?)?);
        }
        self.pad_words(f, node, old, new, over)
    }

    fn pad_words(&self, f: &mut Fragment, node: Node, old: &Pad, new: &Pad, over: bool) -> Result<(), Error> {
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
                others: new.others.clone(),
                function: new.function.clone(),
                pin_type: new.pin_type.clone(),
                used_as: new.used_as,
                machining: new.machining.clone(),
                teardrop: new.teardrop,
                joining: PadJoining {
                    join: new.joining.join,
                    spoke_width: new.joining.spoke_width,
                    ..old.joining
                },
                src: new.src,
                ..old.clone()
            };
            if known != *new || !self.is_same_look(old, new) {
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
        let after = ["net", "layers", "roundrect_rratio", "chamfer"];
        if old.function != new.function {
            f.word(node, "pinfunction", &after, new.function.as_deref())?;
        }
        if old.pin_type != new.pin_type {
            let kind = Some(&*new.pin_type).filter(|kind| !kind.is_empty());
            f.word(node, "pintype", &[&after[..], &["pinfunction"]].concat(), kind)?;
        }
        // Before how it is joined, as both go in right after the same place.
        if old.joining.spoke_width != new.joining.spoke_width {
            let place = BEFORE_IN_PAD.iter().position(|word| *word == "thermal_width");
            let after = &BEFORE_IN_PAD[..place.unwrap_or(BEFORE_IN_PAD.len())];
            let width = new.joining.spoke_width;
            let text = width.map_or(String::new(), |width| {
                format!("(thermal_bridge_width {})", length(width))
            });
            replace_word(f, node, &["thermal_width", "thermal_bridge_width"], after, &text)?;
        }
        if old.joining.join != new.joining.join {
            node.all("zone_connect").try_for_each(|old| f.remove(old))?;
            if new.joining.join.is_some() {
                let before = BEFORE_IN_PAD.iter().take_while(|word| **word != "zone_connect");
                f.insert(
                    node,
                    &before.copied().collect::<Vec<_>>(),
                    zone_connect(new.joining.join).trim_start(),
                )?;
            }
        }
        if old.teardrop != new.teardrop {
            write_teardrop(f, node, BEFORE_IN_PAD, &new.teardrop)?;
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
        if old.machining != new.machining {
            self.change_back_drills(f, node, old.machining.as_deref(), new.machining.as_deref())?;
        }
        if old.used_as != new.used_as {
            let word = PAD_USES.iter().find(|(_, used_as)| *used_as == new.used_as);
            let text = word.map_or(String::new(), |(word, _)| format!(" (property {word})"));
            replace_word(f, node, &["property"], &PROPERTY_AFTER, &text)?;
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

    fn turn_pad_over(&self, f: &mut Fragment, list: Node) -> Result<(), Error> {
        for n in list.args().filter(|n| n.is_list()) {
            match n.head() {
                b"layers" | b"zone_layer_connections" => self.names.turn_over(f, n)?,
                // What is at the front and the back changes places as a whole.
                b"layer" => {
                    let (first, last) = (LayerId(0), self.new.copper().last().unwrap_or_default());
                    let outer = [first, last].map(|l| self.names.layer(l));
                    if n.arg(0).is_some_and(|name| !outer.contains(&&*name.text())) {
                        self.names.turn_over(f, n)?;
                    }
                    self.turn_pad_over(f, n)?;
                }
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
                b"tenting" => swap_sides(f, n)?,
                b"front_post_machining" | b"back_post_machining" => swap_front(f, n)?,
                _ => self.turn_pad_over(f, n)?,
            }
        }
        Ok(())
    }
}

/// What KiCad writes before the fabrication property of a pad.
const PROPERTY_AFTER: [&str; 8] = [
    "at",
    "size",
    "rect_delta",
    "drill",
    "backdrill",
    "tertiary_drill",
    "front_post_machining",
    "back_post_machining",
];

/// What a pad's shape may become: any plain shape, while a drawn one stays as it is.
fn changeable_shape(old: &PadShape, new: &PadShape) -> PadShape {
    match (old, new) {
        (PadShape::Custom { .. }, _) | (_, PadShape::Custom { .. }) => numbered_like(old, new),
        _ => new.clone(),
    }
}

/// Takes the lists that start with `words` out of a pad and puts `text` in after one of `after`. `text` is empty, or
/// lists each with a space before them.
pub(super) fn replace_word(
    f: &mut Fragment,
    node: Node,
    words: &[&str],
    after: &[&str],
    text: &str,
) -> Result<(), Error> {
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

/// Lets a list such as `(tenting (front yes) (back no))`, or `(tenting front)`, speak of the other sides.
pub(super) fn swap_sides(f: &mut Fragment, list: Node) -> Result<(), Error> {
    for side in list.args() {
        if side.is_list() {
            swap_front(f, side)?;
        } else {
            swap(f, side, "front", "back")?;
        }
    }
    Ok(())
}

/// Lets the name of a list speak of the other side.
pub(super) fn swap_front(f: &mut Fragment, list: Node) -> Result<(), Error> {
    list.children()
        .take(1)
        .try_for_each(|name| swap(f, name, "front", "back"))
}

/// The old shape with the new one's numbers, as those are of another file when a part comes from a library.
pub(super) fn numbered_like(old: &PadShape, new: &PadShape) -> PadShape {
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

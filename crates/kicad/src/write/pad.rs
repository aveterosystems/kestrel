//! Pads, which say more in a file than the model holds, so a pad that is turned over is so word by word.
//!
//! What changes is ported from `PAD::Flip` in KiCad's `pcbnew/pad.cpp`.
//! Copyright (C) 2018 Jean-Pierre Charras. Copyright The KiCad Developers, see AUTHORS.txt for
//! contributors. GPL-3.0-or-later.

use ecad_model::*;

use super::fragment::Fragment;
use super::part::Moved;
use super::{UNSAVED, Writer};
use crate::values::{first_number, point};
use crate::{Error, Node, number};

impl Writer<'_> {
    pub fn pad(&self, f: &mut Fragment, node: Node, old: &Pad, new: &Pad, moved: Option<&Moved>) -> Result<(), Error> {
        let over = moved.is_some_and(|m| m.motion.over);
        if !over {
            let known = Pad {
                shape: numbered_like(&old.shape, &new.shape),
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

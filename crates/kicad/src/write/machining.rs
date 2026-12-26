//! What is drilled and cut out of plated holes again, written as KiCad 10 does.
//!
//! The words are ported from KiCad's `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use std::fmt::Write;

use ecad_model::Machining;

use super::UNSAVED;
use super::Writer;
use super::fragment::Fragment;
use super::pad::{replace_word, swap_front};
use crate::{Error, Node, length, number, quote};

/// KiCad's words for the back drill from the top and that from the bottom.
const BACK_DRILL_WORDS: [&str; 2] = ["backdrill", "tertiary_drill"];

impl Writer<'_> {
    /// The words for a new pad or via, each with a space before it.
    pub fn fresh_machining(&self, machining: Option<&Machining>) -> String {
        let mut out = self.back_drill_words(machining);
        let Some(machining) = machining else { return out };
        for (side, recess) in ["front", "back"].into_iter().zip(machining.recesses) {
            let Some(recess) = recess else { continue };
            let kind = if recess.cone.is_some() {
                "countersink"
            } else {
                "counterbore"
            };
            let _ = write!(out, " ({side}_post_machining {kind}");
            for (word, value) in [("size", recess.width), ("depth", recess.depth)] {
                if value > 0 {
                    let _ = write!(out, " ({word} {})", length(value));
                }
            }
            if let Some(angle) = recess.cone.filter(|angle| *angle > 0.0) {
                let _ = write!(out, " (angle {})", number(angle));
            }
            out.push(')');
        }
        out
    }

    /// The words for the back drills of a pad or via, each with a space before it. The one from the top is first.
    pub fn back_drill_words(&self, machining: Option<&Machining>) -> String {
        let mut out = String::new();
        let Some(machining) = machining else { return out };
        for (word, drill) in BACK_DRILL_WORDS.into_iter().zip(machining.back_drills) {
            if let Some(drill) = drill {
                let [from, to] = [drill.span.0, drill.span.1].map(|l| quote(self.names.layer(l)));
                // Writing to a string cannot fail.
                let _ = write!(out, " ({word} (size {}) (layers {from} {to}))", length(drill.width));
            }
        }
        out
    }

    /// Writes the back drills of a pad or via in place of those it had, if the rest of its machining is as it was.
    pub fn change_back_drills(
        &self,
        f: &mut Fragment,
        node: Node,
        old: Option<&Machining>,
        new: Option<&Machining>,
    ) -> Result<(), Error> {
        let recesses = |m: Option<&Machining>| m.map(|m| m.recesses).unwrap_or_default();
        if recesses(old) != recesses(new) {
            return Err(UNSAVED);
        }
        replace_word(
            f,
            node,
            &BACK_DRILL_WORDS,
            &["at", "size", "rect_delta", "drill"],
            &self.back_drill_words(new),
        )
    }

    /// Lets the words of a via speak of the other side.
    pub fn turn_machining_over(&self, f: &mut Fragment, via: Node) -> Result<(), Error> {
        for word in via.args() {
            match word.head() {
                b"backdrill" | b"tertiary_drill" => word
                    .get("layers")
                    .map_or(Ok(()), |layers| self.names.turn_over(f, layers))?,
                b"front_post_machining" | b"back_post_machining" => swap_front(f, word)?,
                _ => {}
            }
        }
        Ok(())
    }
}

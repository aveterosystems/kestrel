//! What closes the holes of vias, as the board and each via say it.
//!
//! Ported from `parseFrontBackOptBool` and its callers in KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Cover;

use crate::Node;
use crate::values::first_raw;

/// Takes in a word such as `(tenting (front yes) (back no))` or `(filling yes)`. Says whether it was one.
pub(super) fn read_cover(word: Node, cover: &mut Cover) -> bool {
    match word.head() {
        b"tenting" => cover.tented = sides(word),
        b"covering" => cover.covered = sides(word),
        b"plugging" => cover.plugged = sides(word),
        b"filling" => cover.filled = choice(word),
        b"capping" => cover.capped = choice(word),
        _ => return false,
    }
    true
}

/// The same for the board, where a side that is not named is not closed.
pub(super) fn read_usual_cover(word: Node, cover: &mut Cover) -> bool {
    let is_one = read_cover(word, cover);
    let sides = match word.head() {
        b"tenting" => &mut cover.tented,
        b"covering" => &mut cover.covered,
        b"plugging" => &mut cover.plugged,
        _ => return is_one,
    };
    *sides = sides.map(|side| side.or(Some(false)));
    true
}

/// KiCad 9 and older wrote the sides alone, as in `(tenting front back)`.
fn sides(node: Node) -> [Option<bool>; 2] {
    ["front", "back"].map(|side| match node.get(side) {
        Some(own) => choice(own),
        None => node.has(side).then_some(true),
    })
}

fn choice(node: Node) -> Option<bool> {
    (first_raw(node) != b"none").then(|| node.is_on())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tree;

    #[test]
    fn each_side_says_yes_or_no_or_leaves_it_open() {
        let read = |words: &str, read: fn(Node, &mut Cover) -> bool| {
            let tree = Tree::parse(format!("(via {words})").into()).unwrap();
            let mut cover = Cover::default();
            assert!(tree.root().args().all(|word| read(word, &mut cover)), "{words}");
            cover
        };
        const YES: Option<bool> = Some(true);
        const NO: Option<bool> = Some(false);
        for (words, own, usual) in [
            ("(tenting front back)", [YES, YES], [YES, YES]),
            ("(tenting back)", [None, YES], [NO, YES]),
            ("(tenting none)", [None, None], [NO, NO]),
            ("(tenting (front yes) (back no))", [YES, NO], [YES, NO]),
            ("(tenting (front none) (back yes))", [None, YES], [NO, YES]),
        ] {
            assert_eq!(read(words, read_cover).tented, own, "{words}");
            assert_eq!(read(words, read_usual_cover).tented, usual, "{words}");
        }
        let cover = read("(filling yes) (capping none) (plugging (front yes))", read_cover);
        assert_eq!((cover.filled, cover.capped, cover.plugged), (YES, None, [YES, None]));
    }
}

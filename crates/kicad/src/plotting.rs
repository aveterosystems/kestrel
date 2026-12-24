//! What a board's file says of the files to be made from it.
//!
//! What is assumed when a word is missing is ported from KiCad's
//! `pcbnew/pcb_io/kicad_sexpr/pcb_io_kicad_sexpr_parser.cpp`.
//! Copyright (C) 2012 CERN. Copyright The KiCad Developers, see AUTHORS.txt for contributors.
//! GPL-3.0-or-later.

use ecad_model::Point;

use crate::LoadedBoard;
use crate::tree::Node;
use crate::values::point;

/// What the designer chose in KiCad for the files that go to the maker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plotting {
    /// The place that KiCad calls the drill and place file origin, if one was set.
    pub origin: Option<Point>,
    /// The mask covers vias on the top, and on the bottom.
    pub covers_vias: [bool; 2],
}

/// What KiCad gives a new board.
impl Default for Plotting {
    fn default() -> Self {
        Self {
            origin: None,
            covers_vias: [true; 2],
        }
    }
}

impl LoadedBoard {
    pub fn plotting(&self) -> Plotting {
        read(self.tree.root())
    }
}

fn read(board: Node) -> Plotting {
    let mut out = Plotting::default();
    let Some(setup) = board.get("setup") else { return out };
    out.origin = setup
        .get("aux_axis_origin")
        .and_then(point)
        .filter(|at| *at != Point::ZERO);
    if let Some(tenting) = setup.get("tenting") {
        // KiCad 9 wrote the sides alone, as in `(tenting front back)`.
        out.covers_vias = ["front", "back"].map(|side| {
            let own = tenting.get(side).and_then(|side| side.arg(0));
            tenting.has(side) || own.is_some_and(|v| v.raw() == b"yes")
        });
    }
    // Before that it was a choice for the plot, about vias that are open.
    let plot = setup.get("pcbplotparams").and_then(|plot| plot.get("viasonmask"));
    if let Some(open) = plot {
        out.covers_vias = [!open.is_on(); 2];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Tree;

    #[test]
    fn the_file_says_where_the_origin_is_and_whether_vias_are_covered() {
        let of = |setup: &str| {
            let text = format!("(kicad_pcb (setup {setup}))");
            read(Tree::parse(text.into()).unwrap().root())
        };
        assert_eq!(of("").covers_vias, [true; 2]);
        assert_eq!(of("(aux_axis_origin 0 0)").origin, None);
        assert_eq!(of("(aux_axis_origin 10.5 -2)").origin, Some(Point::mm(10.5, -2.0)));
        for (words, covers) in [
            ("(tenting front back)", [true, true]),
            ("(tenting back)", [false, true]),
            ("(tenting none)", [false, false]),
            ("(tenting (front yes) (back no))", [true, false]),
            ("(tenting (front none) (back yes))", [false, true]),
            ("(pcbplotparams (viasonmask true))", [false, false]),
            ("(pcbplotparams (viasonmask false))", [true, true]),
        ] {
            assert_eq!(of(words).covers_vias, covers, "{words}");
        }
    }
}

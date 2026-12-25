//! Writing a pass of the drill as an Excellon file.
//!
//! The layout follows EXCELLON_WRITER in KiCad's pcbnew/exporters/gendrill_excellon_writer.cpp, with
//! slots cut in routing mode.
//! Copyright The KiCad Developers, see AUTHORS.txt for contributors.

use std::fmt::Write;

use ecad_model::{Board, Nm, Point, Recess, to_mm};

use super::holes::{Hole, Pass, Tool};
use crate::gerber::of_file;
use crate::options::Options;

pub(crate) fn document(board: &Board, pass: &Pass, options: &Options) -> String {
    let mut out = String::from("M48\n; FORMAT={-:-/ absolute / metric / decimal}\n");
    // Writing to a string cannot fail.
    for attribute in of_file(board, options, &pass.function(), None) {
        let _ = writeln!(out, "; #@! {attribute}");
    }
    out.push_str("FMAT,2\nMETRIC\n");
    for (i, tool) in pass.tools.iter().enumerate() {
        let function = pass.tool_function(tool);
        let _ = writeln!(
            out,
            "; #@! TA.AperFunction,{function}\nT{}C{:.3}",
            i + 1,
            to_mm(tool.width)
        );
    }
    out.push_str("; #@! TD\n%\nG90\nG05\n");
    let at = |p: Point| {
        // Rounding may leave a zero with a sign, which some readers refuse.
        let number = |v: Nm| (v as f64 / 1000.0).round() / 1000.0 + 0.0;
        format!(
            "X{:.3}Y{:.3}",
            number(p.x - options.origin.x),
            number(options.origin.y - p.y)
        )
    };
    each_tool(
        &mut out,
        &pass.tools,
        |h| !h.is_slot(),
        |h| format!("{}{}\n", mouths(h), at(h.start)),
    );
    let slot = |h: &Hole| format!("{}G00{}\nM15\nG01{}\nM16\nG05\n", mouths(h), at(h.start), at(h.end));
    each_tool(&mut out, &pass.tools, Hole::is_slot, slot);
    out.push_str("M30\n");
    out
}

/// What is cut into the ends of a hole, as comments before it.
fn mouths(hole: &Hole) -> String {
    let sides = ["front", "back"].into_iter().zip(&hole.recesses);
    let recesses = sides.filter_map(|(side, recess)| Some(mouth(side, recess.as_ref()?)));
    recesses.collect()
}

fn mouth(side: &str, recess: &Recess) -> String {
    let shape = if recess.cone.is_some() {
        "countersink"
    } else {
        "counterbore"
    };
    let mut out = format!("; Post-machining {side} {shape}");
    for (word, length) in [("dia", recess.width), ("depth", recess.depth)] {
        if length > 0 {
            let _ = write!(out, " {word} {:.3}mm", to_mm(length));
        }
    }
    if let Some(angle) = recess.cone.filter(|angle| *angle > 0.0) {
        let _ = write!(out, " angle {}deg", (angle * 10.0).round() / 10.0);
    }
    out + "\n"
}

/// Writes the holes that `wanted` picks, changing the bit only when it has something to do.
fn each_tool(out: &mut String, tools: &[Tool], wanted: impl Fn(&Hole) -> bool, line: impl Fn(&Hole) -> String) {
    for (i, tool) in tools.iter().enumerate() {
        let mut holes = tool.holes.iter().filter(|h| wanted(h)).peekable();
        if holes.peek().is_some() {
            let _ = writeln!(out, "T{}", i + 1);
        }
        holes.for_each(|h| out.push_str(&line(h)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_mouth_is_told_before_its_hole() {
        let recess = |cone, depth| Recess {
            width: 1_500_000,
            depth,
            cone,
        };
        assert_eq!(
            mouth("front", &recess(Some(82.5), 0)),
            "; Post-machining front countersink dia 1.500mm angle 82.5deg\n"
        );
        assert_eq!(
            mouth("back", &recess(None, 400_000)),
            "; Post-machining back counterbore dia 1.500mm depth 0.400mm\n"
        );
    }
}

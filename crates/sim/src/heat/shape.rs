//! What stays the same however fine the mesh is: the board, its copper and its holes.

use std::collections::BTreeSet;

use ecad_model::{Board, PadKind};
use rayon::prelude::*;

use crate::control::Control;
use crate::copper::{self, Outlines};
use crate::holes::{Hole, holes};
use crate::outline::outline;
use crate::power::find_part;
use crate::setup::Setup;
use crate::stack::{Stack, odd_holes, unfilled};
use crate::{Failure, Problem};

/// What stays the same however fine the mesh is.
pub(crate) struct Shape {
    pub(super) stack: Stack,
    pub(super) outline: Outlines,
    /// The copper of each layer.
    pub(super) copper: Vec<Outlines>,
    pub(super) holes: Vec<Hole>,
    /// A warning about areas that were taken as bare.
    pub empty: Option<String>,
}

impl Shape {
    pub(crate) fn new(board: &Board, setup: &Setup, control: &Control) -> Result<Self, Failure> {
        let stack = Stack::new(board, setup).map_err(Failure::Problems)?;
        let mut problems = unfilled(board, None);
        // An area without copper on a board that has been filled most likely had no room for any.
        let mut empty = None;
        if board.zones.iter().any(|z| !z.fills.is_empty()) && !problems.is_empty() {
            empty = Some(empty_areas(board));
            problems.clear();
        }
        problems.extend(odd_holes(board, None));
        problems.extend(setup.parts.iter().filter_map(|p| part_problem(board, &stack, &p.part)));
        let outline = match outline(board) {
            Ok(outline) if problems.is_empty() => outline,
            result => {
                problems.extend(result.err());
                return Err(Failure::Problems(problems));
            }
        };
        control.now("Reading the copper")?;
        let copper: Vec<Outlines> = stack
            .copper
            .par_iter()
            .map(|c| copper::on_layer(board, c.id, None))
            .collect();
        control.check()?;
        let holes = holes(board, &stack, |_| true);
        Ok(Self {
            stack,
            outline,
            copper,
            holes,
            empty,
        })
    }
}

/// A warning that names the nets whose areas hold no copper.
fn empty_areas(board: &Board) -> String {
    let empty = board.zones.iter().filter(|z| z.keepout.is_none() && z.fills.is_empty());
    let nets: BTreeSet<&str> = empty
        .filter_map(|z| Some(&*board.nets.get(z.net.0 as usize)?.name))
        .collect();
    format!(
        "Some copper areas hold no copper, on {}. If that is wrong, fill all areas and run again.",
        nets.into_iter().collect::<Vec<_>>().join(", ")
    )
}

/// Why the heat of a part cannot reach the board, if it cannot.
fn part_problem(board: &Board, stack: &Stack, part: &str) -> Option<Problem> {
    let Some(fp) = find_part(board, part) else {
        return Some(Problem::new(format!(
            "This board has no part called {part}. Pick another one in the setup."
        )));
    };
    let mut pads = fp.pads.iter().filter(|p| p.kind != PadKind::Unplated);
    let on_copper = pads.any(|p| stack.copper.iter().any(|c| p.layers.contains(c.id)));
    (!on_copper).then(|| {
        Problem::new(format!(
            "{part} has no pads on copper, so its heat has no way into the board."
        ))
    })
}

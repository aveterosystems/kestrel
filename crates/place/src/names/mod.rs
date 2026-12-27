//! Places the names of parts, which are their references on the silkscreen, so that a board can be read: clear of
//! openings in the solder mask, holes, the edge of the board, other silkscreen and each other, and next to the part
//! they belong to.
//!
//! The method is that of J. Christensen, J. Marks and S. Shieber, "An empirical study of algorithms for point-feature
//! label placement", ACM Transactions on Graphics 14(3), 1995: each name has a set of places round its part, some
//! better than others, and simulated annealing picks one for each so that as few as possible are in conflict. What a
//! conflict is comes from the design rule checks, through [`Silkscreen`].
//!
//! - `body`: the room a part takes up on the board
//! - `label`: a name, what it looks like turned and smaller, and the places it can have
//! - `spots`: where round a part a name can go
//! - `cost`: how good a place is by itself
//! - `choose`: the annealing

mod body;
mod choose;
mod cost;
mod label;
mod spots;

use ecad_check::drc::Silkscreen;
use ecad_edit::{Groups, Item, NamePlace, name_of_part};
use ecad_model::{Board, LayerKind};
use ecad_rules::Rules;
use rayon::prelude::*;

use body::Body;
use choose::Chooser;
use cost::Surroundings;
use label::{Label, add_smaller, is_large_enough, labels, name};

/// What came of placing names.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Names {
    /// The names that get another place. The others are best where they are.
    pub places: Vec<NamePlace>,
    /// The parts whose names have no clear place. They got the best there is.
    pub unclear: Vec<u32>,
    /// The parts that were asked for by name and whose names are locked themselves.
    pub locked: Vec<u32>,
    /// How many names there were to place.
    pub looked_at: usize,
    /// How many findings the checks have about these names, before and after.
    pub findings: (usize, usize),
}

/// Finds places for the names of some parts, or of all that aren't locked. Names that are hidden or on another layer
/// stay as they are, and so do those of parts beside the board. The same board gives the same places, and there are
/// never more findings than before. `None` when `goes_on` said to stop.
pub fn place_names(rules: &Rules, which: Option<&[u32]>, goes_on: &(dyn Fn() -> bool + Sync)) -> Option<Names> {
    let board = rules.board();
    let silkscreen = Silkscreen::new(rules);
    let bodies: Vec<Body> = board.footprints.iter().map(|f| Body::of(board, f)).collect();
    let (locked, mut parts) = with_names(board, which);
    parts.retain(|&part| silkscreen.is_on_board(&bodies[part as usize].outline));
    let mut labels = labels(rules, &parts);
    // The checks say nothing of letters beside the board, and would find these too small on it.
    labels.retain(|label| silkscreen.is_on_board(&label.looks[0].outline) || is_large_enough(rules, label));
    let surroundings = Surroundings::new(&silkscreen, board, &bodies, &labels);
    let look = |label: &mut Label| goes_on().then(|| surroundings.look_beside(label));
    labels.par_iter_mut().map(look).collect::<Option<()>>()?;

    let first = Chooser::new(&silkscreen, &labels);
    let chosen = first.choose(goes_on)?;
    let is_crowded =
        |&name: &usize| labels[name].spots[chosen[name]].is_covered || first.findings_of(&chosen, name) > 0;
    let crowded: Vec<usize> = (0..labels.len()).filter(is_crowded).collect();
    let chosen = if crowded.is_empty() {
        chosen
    } else {
        for name in crowded {
            let smaller = add_smaller(rules, &mut labels[name]);
            surroundings.look_further(&mut labels[name], smaller);
        }
        Chooser::new(&silkscreen, &labels).choose(goes_on)?
    };
    Some(outcome(&Chooser::new(&silkscreen, &labels), &labels, chosen, locked))
}

/// The parts whose names are locked though they were asked for, and those whose names are to be placed.
fn with_names(board: &Board, which: Option<&[u32]>) -> (Vec<u32>, Vec<u32>) {
    let groups = Groups::on(board);
    let is_asked = |&part: &u32| match which {
        Some(parts) => parts.contains(&part),
        None => !groups.is_locked(Item::Footprint(part)),
    };
    let is_on_silk = |part: &u32| {
        let layer = name(board, *part).filter(|text| text.visible).map(|text| text.layer.0);
        layer
            .and_then(|n| board.layers.get(n as usize))
            .is_some_and(|l| l.kind == LayerKind::Silk)
    };
    let is_locked = |part: &u32| name_of_part(board, *part).is_some_and(|name| groups.is_locked(name));
    let all = 0..board.footprints.len() as u32;
    let (locked, free) = all.filter(is_asked).filter(is_on_silk).partition(is_locked);
    (if which.is_some() { locked } else { Vec::new() }, free)
}

/// What comes of the chosen spots. Nothing moves if there were fewer findings before.
fn outcome(chooser: &Chooser, labels: &[Label], mut chosen: Vec<usize>, locked: Vec<u32>) -> Names {
    // The first spot of each is where it is.
    let as_it_was = vec![0; labels.len()];
    let before = chooser.findings(&as_it_was);
    if chooser.findings(&chosen) > before {
        chosen = as_it_was;
    }
    let each = || labels.iter().zip(&chosen);
    let is_unclear = |name: &usize| chooser.findings_of(&chosen, *name) > 0;
    Names {
        places: each()
            .filter(|(_, spot)| **spot != 0)
            .map(|(label, &spot)| label.place(&label.spots[spot]))
            .collect(),
        unclear: (0..labels.len())
            .filter(is_unclear)
            .map(|name| labels[name].part)
            .collect(),
        locked,
        looked_at: labels.len(),
        findings: (before, chooser.findings(&chosen)),
    }
}

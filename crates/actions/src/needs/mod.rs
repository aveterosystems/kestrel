//! What the circuit needs of its layout: the list of it that placing, the assistant and the window go by.
//!
//! - `words`: a need and what the board makes of it, in words
//! - `asks`: something that is asked for by the names of parts and pins, once it is checked
//! - `limits`: what no layout of a board can give

mod asks;
mod limits;
mod words;

use ecad_model::{Board, Schematic};
use ecad_needs::{Ask, Corrections, Judgement, Kind, Need, find, judge, merge};

pub(crate) use asks::key;
pub use asks::{Sort, ask, within};
pub(crate) use limits::possible;
pub use words::{figure, heading, short, source, wanted, whole, without_limit};

/// A need, and whether it is said to be wrong.
#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub need: Need,
    pub is_wrong: bool,
}

/// All that a circuit needs of its layout, the most certain first: what is found, below what documents and the user say
/// of it. It takes a while on a large design.
pub fn needs_of(board: &Board, schematic: &Schematic) -> Vec<Need> {
    let all = all_of(board, schematic).into_iter();
    all.filter(|one| !one.is_wrong).map(|one| one.need).collect()
}

/// The same with those that are said to be wrong, after the others.
pub fn all_of(board: &Board, schematic: &Schematic) -> Vec<Listed> {
    let (found, said) = (find(board, schematic).needs, Corrections::on(board));
    let mut needs = merge(&found, &said);
    needs.sort_by_key(|need| std::cmp::Reverse(need.sure));
    // Without the marks, for what documents say in place of what was found.
    let unmarked = Corrections {
        wrong: vec![],
        ..said.clone()
    };
    let wrong = merge(&found, &unmarked).into_iter().filter(|need| said.is_wrong(need));
    let listed = |is_wrong| move |need| Listed { need, is_wrong };
    needs
        .into_iter()
        .map(listed(false))
        .chain(wrong.map(listed(true)))
        .collect()
}

/// The antennas that copper is too close to, in words.
pub(crate) fn crowded_antennas(board: &Board, schematic: &Schematic) -> Vec<String> {
    let mut needs = needs_of(board, schematic);
    needs.retain(|need| need.kind == Kind::Antenna && matches!(need.ask, Ask::Apart { .. }));
    let judged = judge(board, &needs);
    let crowded = needs.iter().zip(&judged).filter(|(_, judged)| is_missed(judged));
    crowded.map(|(need, judged)| short(board, need, judged)).collect()
}

/// Whether the layout doesn't give it. Where nobody gave a figure it can't be said.
pub fn is_missed(judged: &Judgement) -> bool {
    judged.met == Some(false)
}

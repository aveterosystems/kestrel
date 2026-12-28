//! What moving parts by hand did to the layout: who moves them can't see it from the places alone.

use std::collections::BTreeSet;

use ecad_model::{Board, Schematic};
use ecad_needs::judge;
use ecad_place::{Measures, clashes, measure};
use ecad_rules::Rules;

use super::wishes::wishes;
use crate::{
    kinds::outline,
    needs::{is_missed, needs_of, short},
    words::{counted, mm},
};

/// The estimated tracks, crossings and needs after a move against those before it, and what is wrong with where the
/// moved parts are now. Nothing without an outline, as nothing is on the board then.
pub(crate) fn effect(before: &Rules, after: &Rules, schematic: &Schematic, moved: &[usize]) -> (String, Vec<String>) {
    let board = after.board();
    let (Some(on_board), needs) = (is_on_board(board), needs_of(board, schematic)) else {
        return Default::default();
    };
    let measured = |rules: &Rules| measure(rules, &wishes(rules.board(), &needs)).ok();
    let (Some(was), Some(is)) = (measured(before), measured(after)) else {
        return Default::default();
    };
    let name = |part: u32| board.footprints[part as usize].reference();
    let moved: BTreeSet<u32> = moved.iter().map(|part| *part as u32).collect();
    let clashes = clashes(after, |part| moved.contains(&part)).into_iter();
    let mut wrong: Vec<String> = clashes
        .map(|(part, other)| match other {
            Some(other) => format!("{} overlaps {}", name(part), name(other)),
            None => format!("{} is off the board, or where a rule area forbids it", name(part)),
        })
        .collect();
    let judged = judge(board, &needs);
    // A need of a part that is still to come can't be met yet.
    let placed = needs.iter().zip(&judged).filter(|(need, _)| {
        let mut parts = need.ask.parts().into_iter();
        parts.all(|id| ecad_needs::part_with(board, id).is_some_and(|part| on_board.contains(&part)))
    });
    let missed = placed.filter(|(_, judged)| is_missed(judged));
    let (own, others): (Vec<_>, Vec<_>) = missed.partition(|(need, _)| {
        let mut parts = need
            .ask
            .parts()
            .into_iter()
            .filter_map(|id| ecad_needs::part_with(board, id));
        parts.any(|part| moved.contains(&(part as u32)))
    });
    wrong.extend(own.into_iter().map(|(need, judged)| short(board, need, judged)));
    if !others.is_empty() {
        wrong.push(format!(
            "{} of parts that didn't move not met",
            counted(others.len(), "layout need")
        ));
    }
    let left = board.footprints.len() - on_board.len();
    (said(&was, &is, left), wrong)
}

/// The parts whose origin is within the box round the outline.
fn is_on_board(board: &Board) -> Option<BTreeSet<usize>> {
    let edge = outline::edge(board)?;
    let is_in =
        |at: ecad_model::Point| (edge.min.x..=edge.max.x).contains(&at.x) && (edge.min.y..=edge.max.y).contains(&at.y);
    let all = board.footprints.iter().enumerate();
    Some(all.filter(|(_, part)| is_in(part.place.at)).map(|(n, _)| n).collect())
}

fn said(was: &Measures, is: &Measures, left: usize) -> String {
    let whole = |length| mm(length / 1_000_000 * 1_000_000);
    let mut said = format!(
        "Estimated tracks {}, before {}. {}, before {}. The busiest part of the board needs {:.0}% of its room for tracks.",
        whole(is.wire_length),
        whole(was.wire_length),
        counted(is.crossings, "crossing"),
        was.crossings,
        is.crowding * 100.0,
    );
    if left > 0 {
        said += &format!(" Still beside the board, and not counted: {}.", counted(left, "part"));
    }
    said
}

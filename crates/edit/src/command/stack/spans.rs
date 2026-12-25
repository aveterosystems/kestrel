//! Which layers vias may run between. Plain vias are always in the list, as every maker drills through the board.

use std::sync::Arc;

use ecad_model::*;

use super::Error;

/// The spans of the vias that are on the board, with that of plain vias, in the order they are listed.
pub fn spans_in_use(board: &Board) -> Vec<ViaSpan> {
    let used = board.vias.iter().map(ViaSpan::of);
    in_order(board, board.through_span().into_iter().chain(used).collect())
}

pub(super) fn limit(board: &mut Board, on: bool) -> Result<(), Error> {
    board.spans = Arc::new(match on {
        true if board.spans.is_empty() => spans_in_use(board),
        true => return Ok(()),
        false => vec![],
    });
    Ok(())
}

pub(super) fn add(board: &mut Board, span: ViaSpan) -> Result<(), Error> {
    let (upper, lower) = span.layers;
    let is_copper = |layer| board.copper().any(|copper| copper == layer);
    if !is_copper(upper) || !is_copper(lower) {
        return Err(Error::Unfit("The board has no such copper layer any more."));
    }
    if upper == lower {
        return Err(Error::Unfit("A via joins two different layers."));
    }
    let span = ViaSpan {
        layers: (upper.min(lower), upper.max(lower)),
        ..span
    };
    if board.spans.contains(&span) {
        return Err(Error::Unfit("This via span is in the list already."));
    }
    limit(board, true)?;
    let mut spans = board.spans.to_vec();
    spans.push(span);
    board.spans = Arc::new(in_order(board, spans));
    Ok(())
}

pub(super) fn remove(board: &mut Board, span: ViaSpan) -> Result<(), Error> {
    if board.through_span() == Some(span) {
        return Err(Error::Unfit("Vias through the whole board are always there."));
    }
    Arc::make_mut(&mut board.spans).retain(|one| *one != span);
    Ok(())
}

/// Plain vias first, then from the top down, each once.
fn in_order(board: &Board, mut spans: Vec<ViaSpan>) -> Vec<ViaSpan> {
    let through = board.through_span();
    spans.sort_unstable_by_key(|span| (Some(*span) != through, span.layers, span.is_micro));
    spans.dedup();
    spans
}

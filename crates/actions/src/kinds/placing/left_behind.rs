//! The tracks that moved parts leave behind: they lead nowhere now, or lie under a pad.

use std::sync::Arc;

use ecad_edit::{Command, Item, Outcome};
use ecad_route::{World, renew_teardrops, stranded};

use crate::{Run, words::counted};

/// Adds the steps that take them out to those that moved the parts, and gives what to say about it.
pub(crate) fn left_behind(run: &Run, commands: &mut Vec<Command>, moved: &[usize]) -> Result<String, String> {
    let before = run.world.board();
    if before.tracks.is_empty() && before.vias.is_empty() {
        return Ok(String::new());
    }
    let mut outcomes = Vec::new();
    for command in &*commands {
        let board = outcomes.last().map_or(before, |last: &Outcome| &last.board);
        outcomes.push(command.on(board).map_err(|why| why.to_string())?);
    }
    let after = outcomes.last().map_or(before, |last| &last.board);
    let now = World::new(Arc::new(run.world.rules().after(after)));
    let items = stranded(before, &now, moved);
    if items.is_empty() {
        return Ok(String::new());
    }
    let vias = items.iter().filter(|item| matches!(item, Item::Via(_))).count();
    let gone = [(items.len() - vias, "track"), (vias, "via")];
    let gone = gone.into_iter().filter(|(count, _)| *count > 0);
    let gone: Vec<String> = gone.map(|(count, one)| counted(count, one)).collect();
    let delete = Command::Delete { items };
    outcomes.push(delete.on(after).map_err(|why| why.to_string())?);
    commands.push(delete);
    let step = Outcome::joined(before, &outcomes);
    commands.extend(step.and_then(|step| renew_teardrops(before, &step)));
    Ok(format!(
        " Removed {} that led to where the parts were, or are in their way now: route again.",
        gone.join(" and ")
    ))
}

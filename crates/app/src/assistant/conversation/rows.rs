//! What is drawn of the conversation: a function of the list of items and the time, and of nothing else. A turn is a
//! message with the plan and the `work` on it.

use std::{collections::HashSet, time::Instant};

use super::{
    Answerer, Item, Message, State, Talk, What,
    work::{Work, work},
};

pub(super) enum Row<'a> {
    Message(&'a Item, &'a Message),
    /// Another agent goes on from here, with the message of this id.
    Handover {
        id: u64,
        from: &'a Answerer,
        to: &'a Answerer,
    },
    /// The plan, which stands above the work.
    Plan(&'a Item),
    Work(Work<'a>),
}

/// The rows, a list for each message with the work on it. `open` holds the ids of messages whose work is unfolded.
pub(super) fn rows<'a>(talk: &'a Talk, open: &HashSet<u64>, now: Instant) -> Vec<Vec<Row<'a>>> {
    let (waiting, read): (Vec<&Item>, Vec<&Item>) = talk.items.iter().partition(|item| item.state == State::Waiting);
    // One that was never read has no work of its own.
    let is_message = |item: &&Item| matches!(&item.what, What::Message(message) if message.began.is_some());
    let mut all: Vec<_> = read
        .chunk_by(|_, next| !is_message(next))
        .map(|turn| turn_rows(turn, talk, open, now))
        .collect();
    hand_over(&mut all);
    if all.is_empty() {
        all.push(vec![]);
    }
    if let Some(last) = all.last_mut() {
        last.extend(waiting.into_iter().filter_map(message));
    }
    all
}

/// Marks each message that went to another agent than the one before.
fn hand_over(turns: &mut [Vec<Row>]) {
    let mut before: Option<&Answerer> = None;
    for turn in turns {
        let Some(Row::Message(item, message)) = turn.first() else {
            continue;
        };
        let (id, by) = (item.id, message.by.as_ref());
        if let (Some(from), Some(to)) = (before, by)
            && from.kind != to.kind
        {
            turn.insert(0, Row::Handover { id, from, to });
        }
        before = by.or(before);
    }
}

fn turn_rows<'a>(turn: &[&'a Item], talk: &'a Talk, open: &HashSet<u64>, now: Instant) -> Vec<Row<'a>> {
    let said = turn.first().and_then(|item| message(item));
    let rest = &turn[usize::from(said.is_some())..];
    let of = match &said {
        Some(Row::Message(item, message)) => Some((*item, *message)),
        _ => None,
    };
    let (plans, rest): (Vec<&Item>, Vec<&Item>) = rest
        .iter()
        .copied()
        .partition(|item| matches!(item.what, What::Plan(_)));
    let is_open = of.is_some_and(|(item, _)| open.contains(&item.id));
    let mut rows: Vec<Row> = said.into_iter().collect();
    rows.extend(plans.into_iter().map(Row::Plan));
    rows.extend(work(of, &rest, talk, is_open, now).map(Row::Work));
    rows
}

fn message(item: &Item) -> Option<Row<'_>> {
    match &item.what {
        What::Message(message) => Some(Row::Message(item, message)),
        _ => None,
    }
}

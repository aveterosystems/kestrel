//! What is drawn of the conversation: a function of the list of items and the time, and of nothing else.
//!
//! While there is work, one row says for how long and one says what it is doing, which is replaced. Afterwards the work
//! folds to one line. The last answer, failures and notices never fold.

use std::{
    collections::HashSet,
    time::{Duration, Instant},
};

use ecad_assist::Phase;

use super::{Answerer, Item, Message, State, Talk, What};
use crate::assistant::tools::Step;

pub(super) enum Row<'a> {
    Message(&'a Item, &'a Message),
    /// Another agent goes on from here, with the message of this id.
    Handover {
        id: u64,
        from: &'a Answerer,
        to: &'a Answerer,
    },
    /// For how long it has been at work on the message of this id.
    Working {
        id: u64,
        by: Option<&'a Answerer>,
        time: Duration,
    },
    Live(Live<'a>),
    /// The work that is over, by the id of its message.
    Fold {
        id: u64,
        by: Option<&'a Answerer>,
        words: String,
        /// `None` if there is nothing to open.
        is_open: Option<bool>,
        /// What it holds, once it is open.
        work: Vec<&'a Item>,
    },
    Item(&'a Item),
}

/// What it is doing now.
pub(super) enum Live<'a> {
    Stopping,
    Step(&'a Step, State),
    Thought(String),
    /// It has asked the user something.
    Asking,
    Writing,
    /// It writes down what a tool is to be given.
    Preparing(String),
    Phase(Phase),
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

/// The plan stands above the work.
fn turn_rows<'a>(turn: &[&'a Item], talk: &'a Talk, open: &HashSet<u64>, now: Instant) -> Vec<Row<'a>> {
    let said = turn.first().and_then(|item| message(item));
    let work = &turn[usize::from(said.is_some())..];
    let (id, state, clock) = match &said {
        Some(Row::Message(item, message)) => (item.id, item.state, Some(*message)),
        _ => (0, State::Done, None),
    };
    let by = clock.and_then(|message| message.by.as_ref());
    let mut rows: Vec<Row> = said.into_iter().collect();
    let is_plan = |item: &&&Item| matches!(item.what, What::Plan(_));
    rows.extend(work.iter().filter(is_plan).map(|item| Row::Item(item)));
    let work: Vec<&Item> = work.iter().filter(|item| !is_plan(item)).copied().collect();
    let last_answer = work.iter().rposition(|item| is_shown_answer(item));
    let stays = |at: usize, item: &Item| {
        Some(at) == last_answer
            || matches!(
                item.what,
                What::Questions(_) | What::Notice(_) | What::Failure(..) | What::PastFailure(_) | What::Message(_)
            )
    };
    let staying = work.iter().enumerate().filter(|(at, item)| stays(*at, item));
    // Before the first answer there is only the question over the box.
    let is_empty =
        |item: &Item| matches!(&item.what, What::Questions(all) if all.reply.is_some() && all.answers.is_empty());
    let staying = staying
        .filter(move |(_, item)| !is_empty(item))
        .map(|(_, item)| message(item).unwrap_or(Row::Item(item)));
    if state == State::Running && talk.run.is_some() {
        let began = clock.and_then(|message| message.began).unwrap_or(now);
        // While it waits for the user it doesn't work.
        let now = talk.waits_since().unwrap_or(now);
        let time = now.duration_since(began);
        rows.push(Row::Working { id, by, time });
        rows.extend(staying);
        rows.extend(live(&work, talk).map(Row::Live));
        return rows;
    }
    let folded: Vec<_> = work.iter().enumerate().filter(|(at, item)| !stays(*at, item)).collect();
    if let Some(took) = clock
        .and_then(|message| message.took)
        // Each answer says who gave it, also one that took no steps.
        .filter(|_| state == State::Stopped || !folded.is_empty() || (by.is_some() && last_answer.is_some()))
    {
        let is_open = (!folded.is_empty()).then(|| open.contains(&id));
        let words = match state {
            State::Stopped => format!("Stopped after {}", lasted(took)),
            _ => format!("Worked for {}", lasted(took)),
        };
        let work = folded
            .iter()
            .map(|(_, item)| **item)
            .filter(|_| is_open == Some(true))
            .collect();
        rows.push(Row::Fold {
            id,
            by,
            words,
            is_open,
            work,
        });
    }
    rows.extend(staying);
    rows
}

fn message(item: &Item) -> Option<Row<'_>> {
    match &item.what {
        What::Message(message) => Some(Row::Message(item, message)),
        _ => None,
    }
}

fn is_shown_answer(item: &Item) -> bool {
    matches!(&item.what, What::Answer(text) if !text.is_empty())
}

/// The one row that is replaced. None is needed while the answer itself can be seen to grow.
fn live<'a>(work: &[&'a Item], talk: &Talk) -> Option<Live<'a>> {
    let run = talk.run.as_ref()?;
    if run.stopping.is_some() {
        return Some(Live::Stopping);
    }
    if talk.waits_since().is_some() {
        return Some(Live::Asking);
    }
    if matches!(run.phase, Phase::Offline | Phase::Busy) {
        return Some(Live::Phase(run.phase));
    }
    if let Some(preparing) = &run.preparing {
        return Some(Live::Preparing(preparing.in_words()));
    }
    let running = |item: &&&'a Item| item.state == State::Running && matches!(item.what, What::Step(_));
    let now = work.iter().rev().find(running).or(work.last());
    match now.map(|item| (&item.what, item.state)) {
        Some((What::Step(step), state)) if run.phase != Phase::Thinking || state == State::Running => {
            Some(Live::Step(step, state))
        }
        Some((What::Answer(text), State::Running)) => text.is_empty().then_some(Live::Writing),
        Some((What::Thought(text), _)) => Some(match headline(&text.text) {
            Some(words) => Live::Thought(words),
            None => Live::Phase(Phase::Thinking),
        }),
        _ => Some(Live::Phase(run.phase)),
    }
}

/// The first sentence of the last paragraph that has a whole one, without its marks.
fn headline(thought: &str) -> Option<String> {
    let all: Vec<String> = thought
        .split("\n\n")
        .map(|text| text.replace(['*', '`', '#'], ""))
        .collect();
    let sentence = |(at, paragraph): (usize, &String)| {
        let line = paragraph.trim();
        let is_whole = at + 1 < all.len() || line.ends_with('.');
        let end = line.find(". ").or(line.find('\n')).or(is_whole.then_some(line.len()))?;
        Some(line[..end].trim_end_matches('.').to_owned()).filter(|words| !words.is_empty())
    };
    all.iter().enumerate().rev().find_map(sentence)
}

/// How long something took: "12s", "2m 10s", "1h 5m".
pub(super) fn lasted(time: Duration) -> String {
    let seconds = time.as_secs();
    match (seconds / 3600, seconds / 60 % 60, seconds % 60) {
        (0, 0, seconds) => format!("{seconds}s"),
        (0, minutes, seconds) => format!("{minutes}m {seconds}s"),
        (hours, minutes, _) => format!("{hours}h {minutes}m"),
    }
}

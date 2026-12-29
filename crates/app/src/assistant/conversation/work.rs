//! The work on one message: every step and thought in the order they came, with what is said between them.
//!
//! While it works, the steps since the last answer can be seen, and all but the last few of them fold to "12 earlier
//! steps". Once an answer begins, what led to it folds into the line that says how long the work took. The last answer,
//! questions, failures and notices never fold. Nothing changes its place in the list, so that nothing jumps.

use std::time::{Duration, Instant};

use ecad_assist::Phase;

use super::{Answerer, Item, Message, State, Talk, What};

/// So many of the last steps can be seen while it works.
const RECENT: usize = 6;

pub(super) struct Work<'a> {
    /// `None` if nothing is known of when it was done.
    pub head: Option<Head<'a>>,
    pub parts: Vec<Part<'a>>,
    /// Steps still under way among those that are folded, such as a 3D model that is made beside the rest.
    pub beside: Vec<&'a Item>,
    /// What it does now, if no step says so.
    pub live: Option<Live>,
    pub is_running: bool,
}

/// Who works on it, and for how long.
pub(super) struct Head<'a> {
    /// That of the message.
    pub id: u64,
    pub by: Option<&'a Answerer>,
    pub words: String,
    /// `None` if there is nothing to open.
    pub is_open: Option<bool>,
}

/// Items that open and shut together.
pub(super) struct Part<'a> {
    pub items: Vec<&'a Item>,
    pub kind: PartKind,
    pub is_shown: bool,
    /// A line stands for them, which says how many there are.
    pub is_counted: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum PartKind {
    /// An answer, or what else is said to the user.
    Said,
    Steps,
}

/// What it is doing now.
#[derive(Clone, PartialEq, Debug)]
pub(super) enum Live {
    Stopping,
    /// It has asked the user something.
    Asking,
    Writing,
    /// It writes down what a tool is to be given.
    Preparing(String),
    Phase(Phase),
}

/// The work on a message, `None` if there is nothing to say of it.
pub(super) fn work<'a>(
    of: Option<(&'a Item, &'a Message)>,
    items: &[&'a Item],
    talk: &Talk,
    is_open: bool,
    now: Instant,
) -> Option<Work<'a>> {
    let is_running = talk.run.is_some() && of.is_some_and(|(item, _)| item.state == State::Running);
    // Before the first answer there is only the question over the box.
    let is_empty = |item: &Item| match &item.what {
        What::Questions(all) => all.reply.is_some() && all.answers.is_empty(),
        What::Answer(text) => text.is_empty(),
        // Not every model says what it thinks.
        What::Thought(text) => text.text.trim().is_empty(),
        _ => false,
    };
    let seen: Vec<&Item> = items.iter().copied().filter(|item| !is_empty(item)).collect();
    let parts = parts(&seen, is_running, is_open);
    let is_folded = |part: &&Part| !part.is_shown || is_open && !never_folds(part, &seen);
    let folds = parts.iter().any(|part| is_folded(&part));
    let has_answer = seen.iter().any(|item| is_answer(item));
    let folded = parts.iter().filter(|part| !part.is_shown).flat_map(|part| &part.items);
    let work = Work {
        head: of.and_then(|(item, message)| {
            let is_open = folds.then_some(is_open);
            let words = match is_running {
                true => time_so_far(message, talk, now),
                false => time_taken(item, message, folds || has_answer && message.by.is_some())?,
            };
            Some(Head {
                id: item.id,
                by: message.by.as_ref(),
                words,
                is_open,
            })
        }),
        beside: folded
            .copied()
            .filter(|item| is_running && item.state == State::Running)
            .collect(),
        live: live(items, talk).filter(|_| is_running),
        parts,
        is_running,
    };
    (work.head.is_some() || !work.parts.is_empty()).then_some(work)
}

/// The items in their order, cut where some of them fold and others don't.
fn parts<'a>(items: &[&'a Item], is_running: bool, is_open: bool) -> Vec<Part<'a>> {
    let last_answer = items.iter().rposition(|item| is_answer(item));
    let mut parts = vec![];
    let mut from = 0;
    for span in items.chunk_by(|a, b| !is_answer(a) && !is_answer(b)) {
        let at = from;
        from += span.len();
        if is_answer(span[0]) {
            parts.push(Part {
                items: span.to_vec(),
                kind: PartKind::Said,
                is_shown: is_open || Some(at) == last_answer,
                is_counted: false,
            });
            continue;
        }
        let is_now = is_running && last_answer.is_none_or(|last| at > last);
        let recent = recent(span);
        for (is_recent, span) in [(false, &span[..recent]), (true, &span[recent..])] {
            parts.extend(span.chunk_by(|a, b| is_said(a) == is_said(b)).map(|items| Part {
                items: items.to_vec(),
                kind: if is_said(items[0]) {
                    PartKind::Said
                } else {
                    PartKind::Steps
                },
                is_shown: is_open || is_said(items[0]) || is_now && is_recent,
                is_counted: is_now && !is_recent && !is_open && !is_said(items[0]),
            }));
        }
    }
    parts
}

/// Where the last few begin. A line that stands for a single one would save nothing.
fn recent(span: &[&Item]) -> usize {
    match span.len().saturating_sub(RECENT) {
        0 | 1 => 0,
        older => older,
    }
}

/// Whether a part can be seen also when the work is folded.
fn never_folds(part: &Part, all: &[&Item]) -> bool {
    let last = all.iter().rev().find(|item| is_answer(item));
    part.kind == PartKind::Said && (!is_answer(part.items[0]) || last.is_some_and(|last| last.id == part.items[0].id))
}

fn is_answer(item: &Item) -> bool {
    matches!(item.what, What::Answer(_))
}

/// Whether it is for the user to read, and no part of the work.
fn is_said(item: &Item) -> bool {
    !matches!(item.what, What::Step(_) | What::PastStep(_) | What::Thought(_))
}

fn time_so_far(message: &Message, talk: &Talk, now: Instant) -> String {
    // While it waits for the user it doesn't work.
    let now = talk.waits_since().unwrap_or(now);
    let began = message.began.unwrap_or(now);
    format!("Working for {}", lasted(now.duration_since(began)))
}

/// `None` if there was no work. Each answer says who gave it, also one that took no steps.
fn time_taken(item: &Item, message: &Message, has_come_to_something: bool) -> Option<String> {
    let took = message.took?;
    match item.state {
        State::Stopped => Some(format!("Stopped after {}", lasted(took))),
        _ => has_come_to_something.then(|| format!("Worked for {}", lasted(took))),
    }
}

/// None is needed while a step or a thought is on its way, or the answer itself can be seen to grow.
fn live(work: &[&Item], talk: &Talk) -> Option<Live> {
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
    let last = work.last();
    match last.map(|item| (&item.what, item.state)) {
        Some((What::Answer(text), State::Running)) => text.is_empty().then_some(Live::Writing),
        Some((What::Step(_), State::Running)) => None,
        Some((What::Thought(text), State::Running)) if !text.text.trim().is_empty() => None,
        // It has begun, so what it does until the next step is to think.
        Some(_) if run.phase == Phase::Asked => Some(Live::Phase(Phase::Thinking)),
        _ => Some(Live::Phase(run.phase)),
    }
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

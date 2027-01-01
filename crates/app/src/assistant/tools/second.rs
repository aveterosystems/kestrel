//! A second agent beside the one the user talks with: the same program on the same account, with a brief, a few tools and
//! a mind of its own. It does one thing and ends.

use std::{
    path::PathBuf,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use ecad_assist::{Agent, Choice, Event, Failure, Kind, Log, Spent, Start, Tools, new_id};

use crate::assistant::account::home;

/// How often is looked whether the work was stopped.
pub(super) const LOOK: Duration = Duration::from_millis(100);
/// Longer than any of its work should take.
const PATIENCE: Duration = Duration::from_secs(900);

/// Which program it is, and how it is asked.
#[derive(Clone)]
pub(super) struct Second {
    pub kind: Kind,
    pub program: PathBuf,
    pub choice: Choice,
    pub log: Option<Log>,
}

/// The one thing to do.
pub(super) struct Job<'a> {
    /// What it is called in the log.
    pub name: String,
    /// Who the agent is.
    pub instructions: String,
    pub tools: Arc<dyn Tools>,
    pub brief: &'a str,
    pub is_stopped: &'a dyn Fn() -> bool,
    /// Whether it has to wait for the user, which doesn't count as its time.
    pub waits: &'a dyn Fn() -> bool,
    /// Told what it took so far.
    pub spent: &'a dyn Fn(Vec<Spent>),
}

/// How it ended.
pub(super) enum Done {
    /// With its last words.
    Said(String),
    /// With the reason, for the user.
    Failed(String),
    Stopped,
}

impl Second {
    /// Returns once the work is over.
    pub fn work(&self, job: Job) -> Done {
        let (tell, heard) = mpsc::channel();
        let start = Start {
            kind: self.kind,
            program: self.program.clone(),
            instructions: job.instructions,
            tools: job.tools,
            session: None,
            choice: self.choice.clone(),
            may_search: false,
            home: home(self.kind),
            log: self.log.as_ref().map(|log| log.beside(job.name)),
        };
        let agent = match Agent::start(start, move |event| drop(tell.send(event))) {
            Ok(agent) => agent,
            Err(why) => return Done::Failed(in_words(self.kind, why)),
        };
        agent.say(&new_id(), job.brief);
        let (mut began, mut words) = (Instant::now(), String::new());
        loop {
            if (job.is_stopped)() {
                return Done::Stopped;
            }
            if (job.waits)() {
                began = Instant::now();
            }
            match heard.recv_timeout(LOOK) {
                Ok(Event::Words(more)) => words += &more,
                Ok(Event::Paragraph) => words.clear(),
                Ok(Event::Spent(spent)) => (job.spent)(spent),
                Ok(Event::Done { .. }) => return Done::Said(words.trim().to_owned()),
                Ok(Event::Failed(why) | Event::Ended(why)) => return Done::Failed(in_words(self.kind, why)),
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    return Done::Failed(format!("{} ended.", self.kind.name()));
                }
                Err(mpsc::RecvTimeoutError::Timeout) if began.elapsed() > PATIENCE => {
                    return Done::Failed("It took too long.".to_owned());
                }
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
}

fn in_words(kind: Kind, why: Failure) -> String {
    match why {
        Failure::Limit { .. } => format!("The limit of your {} is reached.", kind.account()),
        Failure::Ended(why) | Failure::Other(why) if !why.is_empty() => why.trim().to_owned(),
        _ => format!("{} couldn't be asked.", kind.name()),
    }
}

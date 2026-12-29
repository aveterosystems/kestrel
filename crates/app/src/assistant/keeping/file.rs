//! One conversation on disk: a folder of its own with a JSON file in it. The agent runs in the same folder, as it keeps
//! its part of a conversation by the folder's name, and that way both can be deleted together.

use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use serde::{Deserialize, Serialize};

use crate::assistant::{
    conversation::{
        Answerer, Item, Message, Paced, PastStep, Plan, Questions, Stage, Stands, State, Talk, What, in_words,
    },
    documents::Source,
    tools::Exchange,
};

const NAME: &str = "conversation.json";
/// Goes up when an older program couldn't read it any more.
const VERSION: u32 = 1;

/// A conversation as it is kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct Kept {
    version: u32,
    /// The project it is about, by the file that stands beside KiCad's.
    pub project: PathBuf,
    pub title: String,
    /// When something was last said, in seconds since 1970.
    changed: u64,
    /// What the agent knows it by, if it keeps a copy.
    pub session: Option<String>,
    items: Vec<KeptItem>,
    /// The documents that were read, for the pages that answers name.
    #[serde(default)]
    pub sources: Vec<Source>,
}

/// A line of the list of conversations.
#[derive(Clone, Debug, PartialEq)]
pub(in crate::assistant) struct Entry {
    pub folder: PathBuf,
    pub title: String,
    pub changed: SystemTime,
    /// Who has answered in it, the last one last.
    pub by: Vec<Answerer>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct KeptItem {
    state: State,
    #[serde(flatten)]
    what: KeptWhat,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum KeptWhat {
    Message {
        words: String,
        about: Option<String>,
        /// How long the work on it took. `None` if it was never read.
        seconds: Option<f64>,
        is_steer: bool,
        /// Older ones don't say.
        #[serde(default)]
        by: Option<Answerer>,
    },
    Answer {
        text: String,
    },
    Thought {
        text: String,
    },
    Step {
        words: String,
        figure: String,
        /// Older ones don't say.
        #[serde(default)]
        exchange: Exchange,
    },
    /// Each with its answer, if there was one.
    Questions {
        asked: Vec<(String, Option<String>)>,
    },
    Plan {
        stages: Vec<KeptStage>,
    },
    Notice {
        words: String,
    },
    /// Why there was no answer. What could be done about it then is of no use later.
    Failure {
        words: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct KeptStage {
    title: String,
    settled: Vec<String>,
    stands: Stands,
    seconds: f64,
}

impl Kept {
    /// `None` if nothing has been said.
    pub fn of(talk: &Talk, project: PathBuf, session: Option<String>, now: Instant) -> Option<Self> {
        let title = talk.title()?;
        let since = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
        Some(Self {
            version: VERSION,
            project,
            title,
            changed: since.unwrap_or_default().as_secs(),
            session,
            items: talk.items.iter().map(|item| keep(item, now)).collect(),
            sources: vec![],
        })
    }

    /// Writes beside the old file first, so that there is a whole one at any time.
    pub fn write(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        let part = folder.join("conversation.part");
        fs::write(&part, serde_json::to_vec(self)?)?;
        fs::rename(part, folder.join(NAME))
    }

    pub fn read(folder: &Path) -> Option<Self> {
        let kept: Self = serde_json::from_slice(&fs::read(folder.join(NAME)).ok()?).ok()?;
        (kept.version <= VERSION).then_some(kept)
    }

    /// Who has answered, each one once and the last one last.
    fn answerers(&self) -> Vec<Answerer> {
        let mut all: Vec<Answerer> = vec![];
        for item in &self.items {
            if let KeptWhat::Message { by: Some(by), .. } = &item.what {
                all.retain(|other| other != by);
                all.push(by.clone());
            }
        }
        all
    }

    pub fn into_talk(self, now: Instant) -> Talk {
        Talk::of(
            self.items
                .into_iter()
                .map(|item| (item.state, bring_back(item.what, now))),
        )
    }
}

/// The conversations about a project, the newest first. What can't be read is left out, and left alone.
pub(super) fn list(root: &Path, project: &Path) -> Vec<Entry> {
    let folders = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path());
    let read = |folder: PathBuf| {
        let kept = Kept::read(&folder).filter(|kept| kept.project == project)?;
        Some(Entry {
            folder,
            by: kept.answerers(),
            title: kept.title,
            changed: SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(kept.changed))?,
        })
    };
    let mut all: Vec<Entry> = folders.filter_map(read).collect();
    all.sort_by(|a, b| b.changed.cmp(&a.changed).then_with(|| a.folder.cmp(&b.folder)));
    all
}

/// Deletes what is kept of one here. One that is gone already is fine.
pub(super) fn delete(folder: &Path) -> io::Result<()> {
    match fs::remove_dir_all(folder) {
        Err(why) if why.kind() != io::ErrorKind::NotFound => Err(why),
        _ => Ok(()),
    }
}

fn keep(item: &Item, now: Instant) -> KeptItem {
    let what = match &item.what {
        What::Message(message) => KeptWhat::Message {
            words: message.words.clone(),
            about: message.about.clone(),
            seconds: message
                .began
                .map(|began| message.took.unwrap_or_else(|| now.duration_since(began)).as_secs_f64()),
            is_steer: message.is_steer,
            by: message.by.clone(),
        },
        What::Answer(text) => KeptWhat::Answer {
            text: text.text.clone(),
        },
        What::Thought(text) => KeptWhat::Thought {
            text: text.text.clone(),
        },
        What::Step(step) => KeptWhat::Step {
            words: step.told(item.state),
            figure: step.figure.clone(),
            exchange: step.exchange.clone(),
        },
        What::PastStep(past) => KeptWhat::Step {
            words: past.words.clone(),
            figure: past.figure.clone(),
            exchange: past.exchange.clone(),
        },
        What::Questions(questions) => KeptWhat::Questions {
            asked: questions
                .all
                .iter()
                .enumerate()
                .map(|(at, question)| (question.asks.clone(), questions.answers.get(at).cloned()))
                .collect(),
        },
        What::Plan(plan) => KeptWhat::Plan {
            stages: (0..plan.stages.len()).map(|at| keep_stage(plan, at, now)).collect(),
        },
        What::Notice(words) => KeptWhat::Notice { words: words.clone() },
        What::PastFailure(words) => KeptWhat::Failure { words: words.clone() },
        What::Failure(kind, why) => KeptWhat::Failure {
            words: in_words(*kind, why, SystemTime::now()).to_string(),
        },
    };
    let state = match item.state {
        // Nobody will go on with it when it is read again.
        State::Waiting | State::Running => State::Stopped,
        over => over,
    };
    KeptItem { state, what }
}

fn keep_stage(plan: &Plan, at: usize, now: Instant) -> KeptStage {
    let stage = &plan.stages[at];
    KeptStage {
        title: stage.title.clone(),
        settled: stage.settled.clone(),
        // The draft isn't kept, so what is only in there is to be done again.
        stands: match stage.stands {
            Stands::Drafted => Stands::Open,
            stands => stands,
        },
        seconds: plan.time_of(at, now).as_secs_f64(),
    }
}

fn bring_back(what: KeptWhat, now: Instant) -> What {
    let whole = |text: String| {
        let mut all = Paced::default();
        all.add(&text, now);
        all.finish();
        all
    };
    let stage = |kept: KeptStage| Stage {
        title: kept.title,
        settled: kept.settled,
        stands: kept.stands,
        // Written by hand it could be anything.
        took: Duration::try_from_secs_f64(kept.seconds).unwrap_or_default(),
    };
    match what {
        KeptWhat::Message {
            words,
            about,
            seconds,
            is_steer,
            by,
        } => {
            let took = seconds.map(|seconds| Duration::try_from_secs_f64(seconds).unwrap_or_default());
            What::Message(Message {
                words,
                about,
                sent: String::new(),
                began: took.map(|_| now),
                took,
                is_steer,
                by,
            })
        }
        KeptWhat::Answer { text } => What::Answer(whole(text)),
        KeptWhat::Thought { text } => What::Thought(whole(text)),
        KeptWhat::Step {
            words,
            figure,
            exchange,
        } => What::PastStep(PastStep {
            words,
            figure,
            exchange,
        }),
        KeptWhat::Questions { asked } => What::Questions(Questions::past(asked)),
        KeptWhat::Plan { stages } => What::Plan(Plan::of(stages.into_iter().map(stage).collect())),
        KeptWhat::Notice { words } => What::Notice(words),
        KeptWhat::Failure { words } => What::PastFailure(words),
    }
}

//! Questions that the assistant has for the user. They are answered one after the other, and it waits for all of them.

use std::{sync::mpsc::Sender, time::Instant};

/// One question, with what could be the answer. The user can always give another.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::assistant) struct Question {
    pub asks: String,
    /// The one it would choose comes first.
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(in crate::assistant) struct Choice {
    pub name: String,
    /// What speaks for it, in a few words.
    pub why: String,
}

/// Where the answer to a tool goes that waits for the window. The tool gives up when this is dropped.
pub(in crate::assistant) type Reply = Sender<Result<String, String>>;

/// Questions that were asked together.
pub(in crate::assistant) struct Questions {
    pub all: Vec<Question>,
    /// The answers so far, in the same order.
    pub answers: Vec<String>,
    /// Since when it waits.
    pub since: Instant,
    /// `None` once they are answered or nobody waits any more.
    pub reply: Option<Reply>,
}

impl Questions {
    pub fn new(all: Vec<Question>, reply: Reply, now: Instant) -> Self {
        Self {
            all,
            answers: vec![],
            since: now,
            reply: Some(reply),
        }
    }

    /// Those of a conversation that was kept. The answers that are missing were never given.
    pub fn past(asked: Vec<(String, Option<String>)>, now: Instant) -> Self {
        let question = |asks: &String| Question {
            asks: asks.clone(),
            choices: vec![],
        };
        Self {
            all: asked.iter().map(|(asks, _)| question(asks)).collect(),
            answers: asked.into_iter().map_while(|(_, answer)| answer).collect(),
            since: now,
            reply: None,
        }
    }

    /// The one that is to be answered next, with its place among them.
    pub fn next(&self) -> Option<(usize, &Question)> {
        let at = self.answers.len();
        self.all.get(at).map(|question| (at, question))
    }

    /// Answers the next one. Whoever waits gets the answers with the last of them, and then this is true.
    pub fn answer(&mut self, words: String) -> bool {
        self.answers.push(words);
        if self.answers.len() < self.all.len() {
            return false;
        }
        if let Some(reply) = self.reply.take() {
            // If it has given up meanwhile, the end of its turn says so.
            let _ = reply.send(Ok(self.in_words()));
        }
        true
    }

    /// Each question with its answer, for the agent.
    pub fn in_words(&self) -> String {
        let no_answer = || "no answer".to_owned();
        let answers = self.answers.iter().cloned().chain(std::iter::repeat_with(no_answer));
        let lines = self.all.iter().zip(answers);
        let lines: Vec<String> = lines
            .map(|(question, answer)| format!("{} {answer}", question.asks))
            .collect();
        lines.join("\n")
    }
}

//! Asks real questions about a real board, and holds every figure of the answers against what the tools said. It runs
//! on the Claude account of whoever starts it.
//!
//! `TRY_FILE=<board> TRY_QUESTIONS=<file with a question on each line> cargo test --release -p ecad-app
//! assistant::trial -- --ignored --nocapture`
//!
//! `building` gives it a brief instead, to make a board from nothing, and `laying` a circuit whose board has to be laid
//! out.

pub(crate) mod building;
mod laying;

use std::{
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use ecad_assist::{Agent, Answer, Event, Session, Standing, Start, Tool, Tools, Usage, look, new_id};
use gpui::TestAppContext;
use serde_json::Value;

use super::{instructions::instructions, tools::Reader};
use crate::{design::open::open_design, workspace::tests::open};

/// Longer than any answer should take.
const PATIENCE: Duration = Duration::from_secs(900);
/// For as long it may take to stop.
const TO_STOP: Duration = Duration::from_secs(60);

/// Keeps all that the tools say.
struct Overheard {
    reader: Reader,
    said: Mutex<String>,
}

impl Tools for Overheard {
    fn list(&self) -> Vec<Tool> {
        self.reader.list()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        let answer = self.reader.answer(name, given);
        let text = answer.as_ref().map_or_else(|why| why, |answer| &answer.text);
        *self.said.lock().unwrap() += &format!("\n\n{name} {given}\n{text}");
        answer
    }
}

#[gpui::test]
#[ignore = "asks Claude, on the account of whoever runs it"]
fn real_questions(cx: &mut TestAppContext) {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let questions = std::fs::read_to_string(given("TRY_QUESTIONS")).unwrap();
    let (view, cx) = open(open_design(Path::new(&given("TRY_FILE"))).unwrap(), cx);
    for question in questions.lines().filter(|line| !line.is_empty()) {
        let known = view.update(cx, |this, _| this.known());
        let overheard = Arc::new(Overheard {
            reader: Reader::alone(Arc::new(Mutex::new(Some(Arc::new(known)))), Arc::default()),
            said: Mutex::default(),
        });
        let answer = Talk::new(overheard.clone()).say(question);
        let said = overheard.said.lock().unwrap();
        println!("\n=== {question}\n{answer}");
        println!(
            "--- figures no tool gave: {:?}",
            unfounded(&answer, &format!("{question}\n{said}"))
        );
        if std::env::var("TRY_ALL").is_ok() {
            println!("--- the tools said:{said}");
        }
    }
}

/// Claude Code keeps its own record of the conversation, with the tokens it took, if there is a folder for it.
fn session() -> Option<Session> {
    let folder = std::env::var_os("TRY_SESSION")?.into();
    let (id, is_old) = (new_id(), false);
    Some(Session { folder, id, is_old })
}

/// An agent, and what is heard from it.
struct Talk {
    agent: Agent,
    heard: mpsc::Receiver<Event>,
}

impl Talk {
    fn new(tools: Arc<dyn Tools>) -> Self {
        let (tell, heard) = mpsc::channel();
        let Standing::SignedIn(program) = look() else {
            panic!("needs Claude Code, signed in");
        };
        let start = Start {
            program,
            instructions: instructions(),
            tools,
            session: session(),
            choice: Default::default(),
        };
        let agent = Agent::start(start, move |event| drop(tell.send(event))).unwrap();
        Self { agent, heard }
    }

    /// Says something and waits for the whole answer.
    fn say(&self, words: &str) -> String {
        self.agent.say(&new_id(), words);
        let mut heard = Heard::default();
        while !heard.is_over {
            heard.take(self.heard.recv_timeout(PATIENCE).expect("an answer in time"));
        }
        assert_eq!(heard.trouble, None);
        heard.answer
    }

    /// The same for long work, which may fail or run out of time and still leave something behind.
    fn say_until(&self, words: &str, mut end: Instant) -> Heard {
        self.agent.say(&new_id(), words);
        let mut heard = Heard::default();
        while !heard.is_over {
            match self.heard.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok(event) => heard.take(event),
                Err(_) if heard.trouble.is_some() => break,
                Err(why) => {
                    heard.trouble = Some(why.to_string());
                    let _ = self.agent.stop();
                    // What was used until then still comes.
                    end = Instant::now() + TO_STOP;
                }
            }
        }
        heard
    }
}

/// What an answer has come to so far.
#[derive(Default)]
struct Heard {
    answer: String,
    used: Vec<Usage>,
    /// Why it isn't whole.
    trouble: Option<String>,
    is_over: bool,
}

impl Heard {
    fn take(&mut self, event: Event) {
        match event {
            Event::Words(words) => self.answer += &words,
            Event::Paragraph => self.answer += "\n\n",
            Event::Used(used) => self.used = used,
            Event::Done { .. } => self.is_over = true,
            Event::Phase(_) | Event::Thought(_) | Event::Taken(_) => {}
            other => {
                self.trouble = Some(format!("{other:?}"));
                self.is_over = true;
            }
        }
    }
}

/// The figures of an answer that are in nothing it was told, however it rounded them or whichever prefix it gave them.
fn unfounded(answer: &str, told: &str) -> Vec<String> {
    let told: Vec<f64> = figures(told).iter().filter_map(|figure| figure.parse().ok()).collect();
    let is_told = |figure: &String| {
        let decimals = figure.split_once('.').map_or(0, |(_, after)| after.len());
        let half = 0.501 * 10f64.powi(-(decimals as i32));
        let value: f64 = figure.parse().unwrap_or_default();
        let is_it = |told: &f64| {
            [1., 1e3, 1e-3]
                .iter()
                .any(|prefix| (told * prefix - value).abs() <= half)
        };
        told.iter().any(is_it)
    };
    figures(answer).into_iter().filter(|figure| !is_told(figure)).collect()
}

/// Every number that isn't part of a name.
fn figures(text: &str) -> Vec<String> {
    let words = text.split(|c: char| !(c.is_alphanumeric() || "._+".contains(c)));
    let figure = |word: &str| {
        let word = word.trim_matches(|c: char| !c.is_ascii_digit());
        (!word.is_empty() && word.parse::<f64>().is_ok()).then(|| word.to_owned())
    };
    let starts = |word: &&str| word.starts_with(|c: char| c.is_ascii_digit());
    words.filter(starts).filter_map(figure).collect()
}

#[test]
fn a_figure_that_nobody_gave_is_found() {
    let told = "U3 is 1.236 mm from C8, 0.0678 V lost";
    assert!(unfounded("**U3**: 1.24 mm from `C8`, 67.8 mV.", told).is_empty());
    assert_eq!(unfounded("1.25 mm, and U99.", told), ["1.25"]);
}

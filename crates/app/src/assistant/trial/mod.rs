//! Asks real questions about a real board, and holds every figure of the answers against what the tools said. It runs
//! on the Claude account of whoever starts it.
//!
//! `TRY_FILE=<board> TRY_QUESTIONS=<file with a question on each line> cargo test --release -p ecad-app
//! assistant::trial -- --ignored --nocapture`
//!
//! With `TRY_DOCUMENTS=<folder>` it may search for datasheets and fetch them, which are kept there.
//!
//! `building` gives it a brief instead, to make a board from nothing.
//!
//! Each conversation ends with a table of what it took, from `figures`. `score` holds the boards of many briefs against
//! KiCad's checks.

pub(crate) mod building;
mod figures;
mod score;

use std::{
    cell::RefCell,
    path::Path,
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

use ecad_assist::{Agent, Answer, Event, Session, Spent, Standing, Start, Tool, Tools, look, new_id};
use gpui::TestAppContext;
use serde_json::Value;

use self::figures::{Counted, table};
use super::{documents::Documents, instructions::instructions, tools::Reader};
use crate::{design::open::open_design, parts::places::Places, workspace::tests::open};

/// Longer than any answer should take.
const PATIENCE: Duration = Duration::from_secs(900);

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
    view.update(cx, |this, _| this.parts.places = Places::usual());
    for question in questions.lines().filter(|line| !line.is_empty()) {
        let known = view.update(cx, |this, _| {
            if let Some(shelf) = std::env::var_os("TRY_DOCUMENTS") {
                this.assistant.documents = Arc::new(Documents::alone(shelf.into()));
            }
            this.known()
        });
        let overheard = Arc::new(Overheard {
            reader: Reader::alone(Arc::new(Mutex::new(Some(Arc::new(known)))), Arc::default()),
            said: Mutex::default(),
        });
        let documents = view.read_with(cx, |this, _| this.assistant.documents.clone());
        let answer = Talk::new(overheard.clone(), documents).say(question);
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

/// One that has no second agent beside it makes the models itself.
fn instructions_for(tools: &dyn Tools) -> String {
    let has_makers = tools.list().iter().any(|tool| tool.name == "make_models");
    let own = "Order models once the parts are settled, all in one call, and go on without waiting.";
    let instructions = instructions()
        + &std::env::var("ZZ_HOW")
            .map(|f| std::fs::read_to_string(f).unwrap())
            .unwrap_or_default();
    assert!(instructions.contains(own));
    match has_makers {
        true => instructions,
        false => instructions.replace(own, "").replace("make_models", "make_model"),
    }
}

/// An agent, and what is heard from it.
struct Talk {
    agent: Agent,
    heard: mpsc::Receiver<Event>,
    documents: Arc<Documents>,
    began: Instant,
    spent: RefCell<Vec<Spent>>,
    tools: Arc<Counted>,
}

impl Talk {
    fn new(tools: Arc<dyn Tools>, documents: Arc<Documents>) -> Self {
        let (tell, heard) = mpsc::channel();
        let Standing::SignedIn(program) = look(Default::default(), None) else {
            panic!("needs Claude Code, signed in");
        };
        let tools = Arc::new(Counted::new(tools));
        let start = Start {
            kind: Default::default(),
            program,
            instructions: instructions_for(&*tools),
            tools: tools.clone(),
            session: session(),
            choice: ecad_assist::Choice {
                effort: std::env::var("ZZ_EFFORT").ok(),
                ..Default::default()
            },
            may_search: documents.is_web_allowed(),
            home: None,
        };
        documents.let_search(start.may_search);
        let agent = Agent::start(start, move |event| drop(tell.send(event))).unwrap();
        Self {
            agent,
            heard,
            documents,
            began: Instant::now(),
            spent: RefCell::default(),
            tools,
        }
    }

    /// Says something and waits for the whole answer.
    fn say(&self, words: &str) -> String {
        self.agent.say(&new_id(), words);
        let mut answer = String::new();
        loop {
            match self.heard.recv_timeout(PATIENCE).expect("an answer in time") {
                Event::Words(words) => answer += &words,
                Event::Paragraph => answer += "\n\n",
                Event::Done { .. } => return answer,
                Event::Searches { words, .. } => println!("\n[the web] {words}"),
                Event::Found { addresses, .. } => {
                    println!("\n[the web gave] {}", addresses.join(" "));
                    self.documents.found(addresses);
                }
                Event::Spent(spent) => *self.spent.borrow_mut() = spent,
                Event::Thought(more) => {
                    use std::io::Write;
                    print!("{}", more.replace('\n', "\n~ "));
                    let _ = std::io::stdout().flush();
                }
                Event::Phase(_) | Event::Model(_) | Event::Taken(_) => {}
                other => panic!("{other:?}"),
            }
        }
    }
}

/// The figures are wanted all the more of a conversation that ended badly.
impl Drop for Talk {
    fn drop(&mut self) {
        let took = self.began.elapsed();
        println!(
            "\n--- figures\n{}",
            table(took, &self.spent.borrow(), &self.tools.calls())
        );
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

//! Gives the assistant a brief and an empty project, accepts what it proposes, and leaves the project to be looked at
//! and checked with KiCad. It runs on the Claude account of whoever starts it.
//!
//! Lines of `---` divide the brief. What stands after one is the answer to all that the assistant asks, or is said if
//! there is no proposal yet. Without one it gets what it recommends itself. It goes through its plan without stops.
//!
//! With `TRY_REPLAY=<what an earlier run printed>` the tools are asked the same again, and nobody else is asked.
//!
//! With `TRY_DOCUMENTS=<folder>` it may fetch datasheets, which are kept there. Without it the user has none to give.
//! With `TRY_SESSION=<folder>` Claude Code keeps its record, by which the tokens can be counted.
//!
//! `TRY_BRIEF=<text file> TRY_FOLDER=<a new folder> cargo test --release -p ecad-app
//! a_board_from_a_brief -- --ignored --nocapture`

use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use ecad_assist::{Answer, Tool, Tools};
use ecad_documents::Shelf;
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::Value;

use super::Talk;
use crate::{
    assistant::{
        consulting::{begun, finished},
        conversation::{Plan, Questions, Reply},
        documents::Documents,
        tools::{Known, Reader, Request, Workbench},
    },
    design::open::open_design,
    editing::Then,
    parts::places::Places,
    proposals::Offer,
    workspace::{Workspace, tests::open},
};

/// Prints all that the tools are asked and say, with the time, and counts it.
pub(super) struct Followed {
    reader: Reader,
    pub began: Instant,
    /// How often each tool was used, how often it failed, and the seconds it took.
    pub calls: Mutex<BTreeMap<String, (usize, usize, f64)>>,
}

impl Tools for Followed {
    fn list(&self) -> Vec<Tool> {
        self.reader.list()
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Answer, String> {
        let began = self.began.elapsed().as_secs_f64();
        let answer = self.reader.answer(name, given);
        let took = self.began.elapsed().as_secs_f64() - began;
        let (mark, text) = match &answer {
            Ok(answer) => ("", &answer.text),
            Err(why) => (" FAILED", why),
        };
        println!("\n[{began:.0} s, took {took:.1} s] {name}{mark} {given}\n{text}");
        let mut calls = self.calls.lock().unwrap();
        let (used, failed, seconds) = calls.entry(name.to_owned()).or_default();
        *used += 1;
        *failed += usize::from(answer.is_err());
        *seconds += took;
        drop(calls);
        answer
    }
}

#[gpui::test]
#[ignore = "asks Claude, on the account of whoever runs it, and needs KiCad"]
fn a_board_from_a_brief(cx: &mut TestAppContext) {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let project = ecad_kicad::new_project(Path::new(&given("TRY_FOLDER"))).unwrap();
    let (view, cx) = open(open_design(&project).unwrap(), cx);
    let known = known(&view, cx, &project);
    let bench = Arc::default();
    let answer = std::env::var("TRY_BRIEF").ok().and_then(|brief| {
        let brief = std::fs::read_to_string(brief).unwrap();
        brief.split_once("\n---\n").map(|(_, answer)| answer.to_owned())
    });
    let followed = followed(known, &bench, answer);
    let offer = match std::env::var("TRY_REPLAY") {
        Ok(earlier) => replay(&std::fs::read_to_string(earlier).unwrap(), &followed, &bench),
        Err(_) => build(&given("TRY_BRIEF"), followed, &bench),
    };
    let Some(offer) = offer else {
        return println!("--- no proposal");
    };
    accept(&view, cx, offer);
    println!("--- saved {}", project.display());
}

/// What the assistant is told of a project, with the libraries of this computer. Nobody is there to give it documents.
pub(super) fn known(view: &Entity<Workspace>, cx: &mut VisualTestContext, project: &Path) -> Known {
    view.update(cx, |this, _| {
        this.file = Some(project.to_owned());
        this.parts.places = Places::usual();
        let shelf = std::env::var_os("TRY_DOCUMENTS").map(|folder| Shelf::new(PathBuf::from(folder)));
        let mut documents = Documents::new(shelf, true);
        documents.patience = Duration::ZERO;
        this.assistant.documents = Arc::new(documents);
        this.known()
    })
}

/// Accepts a proposal as the user would, and saves the project.
pub(super) fn accept(view: &Entity<Workspace>, cx: &mut VisualTestContext, offer: Offer) {
    view.update(cx, |this, cx| this.propose(offer, cx));
    cx.run_until_parked();
    let why = view.read_with(cx, |this, _| this.toast.as_ref().map(|toast| toast.text.clone()));
    assert!(
        view.read_with(cx, |this, _| this.is_trying()),
        "It can't be shown: {why:?}"
    );
    view.update_in(cx, |this, window, cx| {
        this.accept_proposal(cx);
        this.save(Then::Nothing, window, cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |this, _| !this.has_changes()), "It wasn't saved.");
}

/// Answers questions with these words, and has the plan done in one go.
fn user_with(answer: Option<String>) -> Box<dyn Fn(Request, Reply) + Send + Sync> {
    let plan = Mutex::new(Plan::default());
    Box::new(move |request, reply| {
        let mut plan = plan.lock().unwrap();
        let answer = match request {
            Request::Ask(all) => {
                let mut questions = Questions::new(all, reply);
                while let Some((_, question)) = questions.next() {
                    let best = question.choices[0].name.clone();
                    questions.answer(answer.clone().unwrap_or(best));
                }
                return;
            }
            Request::Plan(stages) => {
                plan.change(stages, Instant::now());
                Ok(begun(&plan, false))
            }
            Request::Finished(title, settled) => plan
                .finish(title.as_deref(), settled, false, Instant::now())
                .map(|()| finished(&plan, false)),
        };
        let _ = reply.send(answer);
    })
}

/// Has the assistant work through a brief until it proposes something.
fn build(brief: &str, followed: Followed, bench: &Mutex<Workbench>) -> Option<Offer> {
    let brief = std::fs::read_to_string(brief).unwrap();
    let began = followed.began;
    let talk = Talk::new(Arc::new(followed));
    brief.split("\n---\n").find_map(|words| {
        println!("\n>>> {words}");
        let said = talk.say(words);
        println!("\n=== after {:.0} s\n{said}", began.elapsed().as_secs_f64());
        bench.lock().unwrap().offer()
    })
}

/// The tools, with a user who answers any question with these words, or takes what is recommended.
pub(super) fn followed(known: Known, bench: &Arc<Mutex<Workbench>>, answer: Option<String>) -> Followed {
    Followed {
        reader: Reader {
            hand_over: user_with(answer),
            ..Reader::alone(Arc::new(Mutex::new(Some(Arc::new(known)))), Arc::clone(bench))
        },
        began: Instant::now(),
        calls: Mutex::default(),
    }
}

/// Puts before the user what the tools make of the design when they are asked what they were in an earlier run, by what
/// that printed. Only trying by hand uses it, which there is for a Mac only.
#[cfg(target_os = "macos")]
pub(crate) fn propose_again(
    workspace: &mut crate::workspace::Workspace,
    earlier: &Path,
    cx: &mut gpui::Context<crate::workspace::Workspace>,
) {
    use crate::assistant::conversation::State;

    let bench = Arc::default();
    let followed = followed(workspace.known(), &bench, None);
    let offer = replay(&std::fs::read_to_string(earlier).unwrap(), &followed, &bench);
    // The card of a proposal stands under a message.
    let (talk, now) = (&mut workspace.assistant.talk, Instant::now());
    talk.say("Do it again".to_owned(), None, "again".to_owned(), now);
    talk.taken("again", now);
    talk.end(State::Done, now);
    workspace.propose(offer.expect("it changes something"), cx);
}

/// Asks the tools what they were asked in an earlier run.
fn replay(earlier: &str, followed: &Followed, bench: &Mutex<Workbench>) -> Option<Offer> {
    for line in earlier.lines().filter(|line| line.starts_with('[')) {
        let asked = line.split_once("] ").and_then(|(_, asked)| {
            let (name, given) = asked.split_once(' ')?;
            Some((name, serde_json::from_str(given.trim_start_matches("FAILED ")).ok()?))
        });
        if let Some((name, given)) = asked {
            let _ = followed.call(name, &given);
        }
    }
    bench.lock().unwrap().offer()
}

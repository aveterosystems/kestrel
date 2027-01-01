//! Gives the assistant a brief and an empty project, accepts what it proposes, and leaves the project to be looked at
//! and checked with KiCad. It runs on the Claude account of whoever starts it.
//!
//! Lines of `---` divide the brief. What stands after one is the answer to all that the assistant asks, or is said if
//! there is no proposal yet. Without one it gets what it recommends itself. It goes through its plan without stops.
//!
//! If the folder holds a project already, the work begins from that.
//!
//! With `TRY_REPLAY=<what an earlier run printed>` the tools are asked the same again, and nobody else is asked.
//!
//! With `TRY_DOCUMENTS=<folder>` it may fetch datasheets, which are kept there. Without it the user has none to give.
//! With `TRY_MAKERS=1` a second agent makes the 3D models beside the work and reviews the layout, as in the window.
//! Without it the same one does both.
//! With `TRY_SESSION=<folder>` Claude Code keeps its record of each step.
//!
//! `TRY_BRIEF=<text file> TRY_FOLDER=<a new folder> cargo test --release -p ecad-app
//! a_board_from_a_brief -- --ignored --nocapture`

use std::{
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Instant,
};

use ecad_assist::{Answer, Standing, Tool, Tools, look};
use gpui::TestAppContext;
use serde_json::Value;

use super::Talk;
use crate::{
    assistant::{
        consulting::{begun, finished},
        conversation::{Plan, Questions, Reply},
        documents::Documents,
        tools::{Known, Makers, Reader, Request, Step, Workbench},
    },
    design::open::open_design,
    editing::Then,
    parts::places::Places,
    proposals::Offer,
    workspace::tests::open,
};

/// Prints all that the tools are asked and say, with the time.
struct Followed {
    reader: Reader,
    began: Instant,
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
        answer
    }
}

#[gpui::test]
#[ignore = "asks Claude, on the account of whoever runs it, and needs KiCad"]
fn a_board_from_a_brief(cx: &mut TestAppContext) {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let folder = given("TRY_FOLDER");
    let project =
        project_in(Path::new(&folder)).unwrap_or_else(|| ecad_kicad::new_project(Path::new(&folder)).unwrap());
    let (view, cx) = open(open_design(&project).unwrap(), cx);
    let known = view.update(cx, |this, _| {
        this.file = Some(project.clone());
        this.parts.places = Places::usual();
        this.assistant.documents = Arc::new(match std::env::var_os("TRY_DOCUMENTS") {
            Some(folder) => Documents::alone(folder.into()),
            None => Documents::new(None, true),
        });
        this.known()
    });
    let bench = Arc::default();
    let answer = std::env::var("TRY_BRIEF").ok().and_then(|brief| {
        let brief = std::fs::read_to_string(brief).unwrap();
        brief.split_once("\n---\n").map(|(_, answer)| answer.to_owned())
    });
    let followed = followed(known, &bench, answer);
    let offer = match std::env::var("TRY_REPLAY") {
        Ok(earlier) => replay(&std::fs::read_to_string(earlier).unwrap(), &followed, &bench),
        Err(_) => {
            let documents = view.read_with(cx, |this, _| this.assistant.documents.clone());
            build(&given("TRY_BRIEF"), followed, documents, &bench)
        }
    };
    let Some(offer) = offer else {
        return println!("--- no proposal");
    };
    println!("--- datasheets not read: {}", offer.unread.join(", "));
    view.update(cx, |this, cx| this.propose(offer, cx));
    cx.run_until_parked();
    let why = view.read_with(cx, |this, _| this.toast.as_ref().map(|toast| toast.text.clone()));
    assert!(
        view.read_with(cx, |this, _| this.is_trying()),
        "It can't be shown: {why:?}"
    );
    let figures = view.read_with(cx, |this, _| this.loaded_in_words());
    view.update_in(cx, |this, window, cx| {
        this.accept_proposal(cx);
        this.save(Then::Nothing, window, cx);
    });
    cx.run_until_parked();
    assert!(view.read_with(cx, |this, _| !this.has_changes()), "It wasn't saved.");
    println!("--- {}", figures.join("\n--- "));
    println!("--- saved {}", project.display());
}

/// What the reviewer alone says of a finished board: `TRY_FOLDER=<its folder> TRY_ABOUT=<what it is told> TRY_MAKERS=1`.
#[gpui::test]
#[ignore = "asks Claude, on the account of whoever runs it"]
fn a_review_of_a_board(cx: &mut TestAppContext) {
    let project = project_in(Path::new(&std::env::var("TRY_FOLDER").unwrap())).unwrap();
    let (view, cx) = open(open_design(&project).unwrap(), cx);
    let tools = followed(view.update(cx, |this, _| this.known()), &Arc::default(), None);
    let about = std::env::var("TRY_ABOUT").unwrap();
    tools
        .answer("ask_reviewer", &serde_json::json!({ "about": about }))
        .unwrap();
    println!("took: {:?}", tools.reader.makers.unwrap().spent());
}

/// The project of a folder that is there already.
fn project_in(folder: &Path) -> Option<PathBuf> {
    let files = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|entry| Some(entry.ok()?.path()));
    files
        .into_iter()
        .find(|file| file.extension().is_some_and(|ending| ending == "kicad_pro"))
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
fn build(brief: &str, followed: Followed, documents: Arc<Documents>, bench: &Mutex<Workbench>) -> Option<Offer> {
    let brief = std::fs::read_to_string(brief).unwrap();
    let (began, makers) = (followed.began, followed.reader.makers.clone());
    let talk = Talk::new(Arc::new(followed), documents);
    brief.split("\n---\n").find_map(|words| {
        println!("\n>>> {words}");
        let said = talk.say(words);
        println!("\n=== after {:.0} s\n{said}", began.elapsed().as_secs_f64());
        if let Some(makers) = &makers {
            while makers.is_busy() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            println!("\n=== models after {:.0} s", began.elapsed().as_secs_f64());
            println!("not made: {:?}\ntook: {:?}", makers.take_notes(), makers.spent());
        }
        bench.lock().unwrap().offer()
    })
}

/// The tools, with a user who answers any question with these words, or takes what is recommended.
fn followed(known: Known, bench: &Arc<Mutex<Workbench>>, answer: Option<String>) -> Followed {
    let began = Instant::now();
    let known = Arc::new(Mutex::new(Some(Arc::new(known))));
    let makers = || {
        let tell = move |step: Step, state| {
            println!(
                "\n[{:.0} s] beside: {}",
                began.elapsed().as_secs_f64(),
                step.told(state)
            );
        };
        let its = Reader {
            tell: Box::new(tell),
            ..Reader::alone(known.clone(), bench.clone())
        };
        let Standing::SignedIn(program) = look(Default::default(), None) else {
            panic!("needs Claude Code, signed in");
        };
        Arc::new(Makers::new(Default::default(), program, Default::default(), its))
    };
    Followed {
        reader: Reader {
            hand_over: user_with(answer),
            makers: std::env::var_os("TRY_MAKERS").map(|_| makers()),
            ..Reader::alone(known.clone(), Arc::clone(bench))
        },
        began,
    }
}

/// Has the tools do again what they did in an earlier run, by what that printed, as if the assistant did it now, with a
/// pause before each step. Only trying by hand uses it, which there is for a Mac only.
#[cfg(target_os = "macos")]
pub(crate) fn watch_again(
    workspace: &mut crate::workspace::Workspace,
    earlier: &Path,
    pause: std::time::Duration,
    cx: &mut gpui::Context<crate::workspace::Workspace>,
) {
    use ecad_assist::Event;
    use gpui::AppContext;

    use crate::assistant::asking::Heard;

    let earlier = std::fs::read_to_string(earlier).unwrap();
    let (send, heard) = async_channel::unbounded();
    let mut reader = workspace.reader(&send);
    let (ask, go_on) = (reader.hand_over, user_with(None));
    // Questions are for whoever tries the window, and its plan is done in one go.
    reader.hand_over = Box::new(move |request, reply| match request {
        Request::Ask(_) => ask(request, reply),
        _ => go_on(request, reply),
    });
    let brief = earlier.lines().find_map(|line| line.strip_prefix(">>> "));
    let (talk, now) = (&mut workspace.assistant.talk, Instant::now());
    talk.say(brief.unwrap_or("Do it again").to_owned(), None, "again".to_owned(), now);
    talk.taken("again", now);
    workspace.renew_known();
    let reader = Arc::new(reader);
    let clock = cx.background_executor().clone();
    // By the clock of the window, so that a slow one misses nothing.
    cx.background_spawn(async move {
        for (name, given) in asked(&earlier) {
            clock.timer(pause).await;
            if !matches!(name, "ask_user" | "read_document" | "place_parts" | "route_nets") {
                let _ = reader.answer(name, &given);
                continue;
            }
            // These wait for a click or are watched while they work, and here the window has the thread that they would
            // be on.
            let (done, is_done) = async_channel::bounded::<()>(1);
            let (reader, given) = (reader.clone(), given.clone());
            let name = name.to_owned();
            std::thread::spawn(move || {
                let _ = reader.answer(&name, &given);
                drop(done);
            });
            let _ = is_done.recv().await;
        }
        let _ = send.try_send(Heard::Agent(Event::Done { is_stopped: false }));
    })
    .detach();
    cx.spawn(async move |this, cx| {
        while let Ok(heard) = heard.recv().await {
            let _ = this.update(cx, |this, cx| this.hear_from_agent(heard, cx));
        }
    })
    .detach();
}

/// Asks the tools what they were asked in an earlier run.
fn replay(earlier: &str, followed: &Followed, bench: &Mutex<Workbench>) -> Option<Offer> {
    for (name, given) in asked(earlier) {
        let _ = followed.call(name, &given);
    }
    bench.lock().unwrap().offer()
}

/// What the tools were asked in a run, by what that printed.
fn asked(earlier: &str) -> impl Iterator<Item = (&str, Value)> {
    earlier.lines().filter(|line| line.starts_with('[')).filter_map(|line| {
        let (name, given) = line.split_once("] ")?.1.split_once(' ')?;
        Some((name, serde_json::from_str(given.trim_start_matches("FAILED ")).ok()?))
    })
}

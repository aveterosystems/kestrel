//! Models made by a second agent, for which a script stands in that says what Claude Code would.

use std::{path::PathBuf, process::Command, thread, time::Duration};

use ecad_assist::{Event, Kind, Standing, Tools};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::{Value, json};

use super::{Told, circuits::empty, reader_of};
use crate::{
    assistant::{
        account::Account,
        asking::Heard,
        conversation::State,
        tools::{Makers, Reader},
    },
    design::open::open_design,
    parts::tests::Project,
    workspace::{Workspace, tests::open},
};

const LINES: &str = "[1] SENSOR datasheet, page 9
total 2.6,2,1 [1]
box black at 0,0,0 size 2,2,1 [1]
pins metal flat size 0.4,0.6,0.2 span 2.6 [1]";

/// A program that uses `make_model` with these lines, and then says something. Without lines it only says it.
fn program(folder: &Project, lines: Option<&str>, says: &str) -> PathBuf {
    let given = json!({ "name": "make_model", "arguments": { "footprint": "Project_parts:SENSOR", "lines": lines } });
    stand_in(folder, "Make the 3D model", lines.map(|_| given), says)
}

/// A program that waits for these words, uses a tool if it's given one, and then says something.
pub(super) fn stand_in(folder: &Project, hears: &str, given: Option<Value>, says: &str) -> PathBuf {
    let call = json!({ "type": "control_request", "request_id": "1", "request": {
        "subtype": "mcp_message", "message": { "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": given },
    } });
    let words = json!({ "type": "stream_event", "event": {
        "type": "content_block_delta", "delta": { "type": "text_delta", "text": says },
    } });
    let (call, end) = (call.to_string(), json!({ "type": "result", "is_error": false }));
    let use_it = given.map_or(String::new(), |_| {
        format!("cat <<'END'\n{call}\nEND\nwhile read -r line; do case \"$line\" in *control_response*) break;; esac; done\n")
    });
    let script = format!(
        "#!/bin/sh\nwhile read -r line; do case \"$line\" in *'{hears}'*) break;; esac; done\n{use_it}\
         cat <<'END'\n{words}\n{end}\nEND\ncat > /dev/null\n"
    );
    let program = folder.path().join("claude");
    // The shell writes it, as Linux refuses to start what another test may still hold open.
    let write = ["-c", r#"printf '%s' "$1" > "$0" && chmod 755 "$0""#];
    let mut shell = Command::new("/bin/sh");
    assert!(shell.args(write).arg(&program).arg(script).status().unwrap().success());
    program
}

fn window<'a>(folder: &Project, cx: &'a mut TestAppContext) -> (Entity<Workspace>, &'a mut VisualTestContext) {
    let (view, cx) = open(open_design(&empty(folder)).unwrap(), cx);
    view.update(cx, |this, _| this.parts.places = folder.places());
    (view, cx)
}

/// Makes a footprint for the models to be of.
fn make_sensor(reader: &Reader) {
    let pads = "1, -1, -0.5, 0.6, 0.4\n2, -1, 0.5, 0.6, 0.4\n3, 1, 0, 0.6, 0.4";
    let sensor = json!({ "style": "drawn", "name": "SENSOR", "source": "SENSOR datasheet, page 9", "body": [2, 2], "pads": pads });
    reader.call("make_footprint", &sensor).unwrap();
}

/// The tools of the first agent, with a footprint made already.
fn with_makers(program: PathBuf, view: &Entity<Workspace>, cx: &mut VisualTestContext) -> (Reader, Told) {
    let (reader, _, told) = reader_of(view, cx);
    let its = Reader {
        tell: Box::new({
            let told = told.clone();
            move |step, state| told.lock().unwrap().push((step, state))
        }),
        ..Reader::alone(reader.known.clone(), reader.bench.clone())
    };
    make_sensor(&reader);
    let makers = Makers::new(Kind::Claude, program, Default::default(), its);
    let reader = Reader {
        makers: Some(makers.into()),
        ..reader
    };
    (reader, told)
}

fn order(footprint: &str, of: &str) -> Value {
    json!({ "models": format!("{footprint} | {of} | page 9") })
}

fn finish(reader: &Reader) {
    let makers = reader.makers.as_ref().unwrap();
    let is_done = (0..6000).any(|_| {
        thread::sleep(Duration::from_millis(20));
        !makers.is_busy()
    });
    assert!(is_done, "it should have ended long ago");
}

#[gpui::test]
fn a_model_is_made_beside_the_work_for_the_same_draft(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let (reader, told) = with_makers(program(&folder, Some(LINES), "Done."), &view, cx);
    let names: Vec<&str> = reader.list().iter().map(|tool| tool.name).collect();
    assert!(names.contains(&"make_models") && !names.contains(&"make_model"));

    let refused = |given: Value| reader.call("make_models", &given).unwrap_err();
    assert!(refused(json!({ "models": "" })).starts_with("Give one to 30 models"));
    assert!(refused(order("Project_parts:SENSOR", " ")).contains("which document"));
    assert!(refused(order("Project_parts:OTHER", "x")).contains("OTHER"));

    let said = reader.call("make_models", &order("Project_parts:SENSOR", "https://x.com/s.pdf"));
    assert!(said.unwrap().starts_with("It is being made."));
    finish(&reader);
    let offer = reader.bench.lock().unwrap().offer().unwrap();
    assert_eq!(offer.said.len(), 2);
    assert!(
        offer.said[1].starts_with("Made a 3D model for Project_parts:SENSOR"),
        "{:?}",
        offer.said
    );
    assert!(offer.made.all()[0].model.is_some());
    let told = told.lock().unwrap();
    let (last, state) = told.last().unwrap();
    assert_eq!(
        (last.told(*state), *state),
        ("Made the 3D model of SENSOR".to_owned(), State::Done)
    );
    assert!(reader.makers.as_ref().unwrap().take_notes().is_empty());
}

#[gpui::test]
fn taking_an_action_back_leaves_the_models_of_the_other_agent(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let (reader, _) = with_makers(program(&folder, Some(LINES), "Done."), &view, cx);
    let symbol = json!({ "name": "SENSOR", "footprint": "Project_parts:SENSOR", "source": "SENSOR datasheet, page 3",
                         "pins": "number, name, type\n1, VDD, power\n2, GND, ground\n3, OUT, output" });
    reader.call("make_symbol", &symbol).unwrap();
    reader
        .call("make_models", &order("Project_parts:SENSOR", "https://x.com/s.pdf"))
        .unwrap();
    finish(&reader);
    let undone = reader.call("undo_action", &json!({})).unwrap();
    assert!(undone.starts_with("Took back make_symbol"), "{undone}");
    let offer = reader.bench.lock().unwrap().offer().unwrap();
    assert!(offer.made.all()[0].model.is_some());
    // Without its footprint a model is of no use.
    let undone = reader.call("undo_action", &json!({})).unwrap();
    assert!(undone.starts_with("Took back make_footprint"), "{undone}");
    assert!(reader.bench.lock().unwrap().offer().is_none());
}

#[gpui::test]
fn why_a_model_was_not_made_is_told_once(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let (reader, told) = with_makers(program(&folder, None, "The datasheet has no drawing."), &view, cx);
    reader
        .call("make_models", &order("Project_parts:SENSOR", "https://x.com/s.pdf"))
        .unwrap();
    finish(&reader);
    let makers = reader.makers.as_ref().unwrap();
    assert_eq!(
        makers.take_notes(),
        ["No 3D model of SENSOR. The datasheet has no drawing."]
    );
    assert!(makers.take_notes().is_empty());
    assert_eq!(told.lock().unwrap().last().unwrap().1, State::Failed);
}

#[gpui::test]
fn stopping_ends_the_work_and_what_waits(cx: &mut TestAppContext) {
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let (reader, told) = with_makers(program(&folder, Some(LINES), "Done."), &view, cx);
    // While the user looks at a stage nothing is done in the draft.
    let its = reader.makers.as_ref().unwrap();
    its.hold(true);
    let one = "Project_parts:SENSOR | https://x.com/s.pdf";
    reader
        .call("make_models", &json!({ "models": format!("{one}\n\n{one}") }))
        .unwrap();
    thread::sleep(Duration::from_millis(500));
    assert!(its.is_busy());
    assert!(
        reader.bench.lock().unwrap().offer().unwrap().made.all()[0]
            .model
            .is_none()
    );
    its.stop();
    assert!(!its.is_busy());
    let is_over = || told.lock().unwrap().last().unwrap().1 == State::Stopped;
    assert!((0..100).any(|_| {
        thread::sleep(Duration::from_millis(20));
        is_over()
    }));
    assert!(its.take_notes().is_empty());
}

#[gpui::test]
fn the_draft_is_offered_once_its_models_are_there(cx: &mut TestAppContext) {
    cx.executor().allow_parking();
    let folder = Project::new();
    let (view, cx) = window(&folder, cx);
    let program = program(&folder, Some(LINES), "Done.");
    let reader = view.update(cx, |this, cx| {
        this.switch_assistant(cx);
        this.assistant.account = Account::Stands(Standing::SignedIn(program));
        this.ask_words("Make a sensor".to_owned(), cx);
        Reader {
            makers: Some(this.assistant.agent.as_ref().unwrap().makers.clone()),
            ..Reader::alone(this.assistant.known.clone(), this.assistant.bench.clone())
        }
    });
    make_sensor(&reader);
    reader
        .call("make_models", &order("Project_parts:SENSOR", "https://x.com/s.pdf"))
        .unwrap();
    let bench = reader.bench.lock().unwrap();
    view.update(cx, |this, cx| {
        this.hear_from_agent(Heard::Agent(Event::Done { is_stopped: false }), cx);
        assert!(
            this.assistant.talk.is_busy() && !this.has_proposal(),
            "a model is still being made"
        );
    });
    drop(bench);
    let is_offered = (0..6000).any(|_| {
        thread::sleep(Duration::from_millis(20));
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        view.read_with(cx, |this, _| this.has_proposal())
    });
    assert!(is_offered);
    view.update(cx, |this, _| {
        assert!(!this.assistant.talk.is_busy());
        assert!(this.design.made.all()[0].model.is_some());
        this.assistant.agent = None;
    });
}

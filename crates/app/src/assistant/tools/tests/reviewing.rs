//! What a second agent says of a layout, for which a script stands in that says what Claude Code would.

use std::{path::PathBuf, sync::Arc, thread, time::Duration};

use ecad_assist::{Kind, Tools};
use gpui::TestAppContext;
use serde_json::json;

use super::{Known, Told, modelling::stand_in, tools};
use crate::{
    assistant::{
        conversation::State,
        tools::{Makers, Reader},
    },
    parts::tests::Project,
};

/// The tools for the example, which is routed, with this program to review it.
fn reviewed_by(program: PathBuf, cx: &mut TestAppContext) -> (Reader, Arc<Known>, Told) {
    let (reader, known, told) = tools(cx);
    let its = Reader {
        tell: Box::new({
            let told = told.clone();
            move |step, state| told.lock().unwrap().push((step, state))
        }),
        ..Reader::alone(reader.known.clone(), reader.bench.clone())
    };
    let makers = Makers::new(Kind::Claude, program, Default::default(), its);
    let reader = Reader {
        makers: Some(makers.into()),
        ..reader
    };
    (reader, known, told)
}

#[gpui::test]
fn a_reviewer_looks_for_itself_and_its_list_comes_back(cx: &mut TestAppContext) {
    let folder = Project::new();
    let look = json!({ "name": "look_at", "arguments": { "of": "copper" } });
    // It waits for these words, so it has been told that there is copper, and what the first agent says.
    let hears = "the copper is drawn. Judge both.\\n\\nU1 is a driver";
    let (reader, _, told) = reviewed_by(stand_in(&folder, hears, Some(look), "1. Turn U1 by 180°."), cx);
    assert!(reader.call("ask_reviewer", &json!({})).is_err());
    let said = reader
        .call("ask_reviewer", &json!({ "about": "U1 is a driver" }))
        .unwrap();
    assert!(
        said.starts_with("1. Turn U1 by 180°.") && said.contains("hold each item"),
        "{said}"
    );
    let told: Vec<String> = told
        .lock()
        .unwrap()
        .iter()
        .map(|(step, state)| step.told(*state))
        .collect();
    assert_eq!(
        told[2..],
        [
            "Asking a reviewer about the layout",
            "Looking at the copper",
            "Looked at the copper",
            "Asked a reviewer about the layout"
        ]
    );
}

#[gpui::test]
fn the_next_reviewer_hears_what_the_one_before_asked_for(cx: &mut TestAppContext) {
    let folder = Project::new();
    // The first one answers the board's purpose. The second answers only once it hears the words of the first.
    let (reader, ..) = reviewed_by(stand_in(&folder, "U1 is a driver", None, "1. Turn U1 by 180°."), cx);
    let ask = || reader.call("ask_reviewer", &json!({ "about": "U1 is a driver" }));
    ask().unwrap();
    stand_in(
        &folder,
        "no good advice you leave out.\\n\\n1. Turn U1 by 180°.",
        None,
        "U1 still stands so.",
    );
    assert!(ask().unwrap().starts_with("U1 still stands so."));
}

#[gpui::test]
fn a_reviewer_can_do_nothing_but_look(cx: &mut TestAppContext) {
    let folder = Project::new();
    let erase = json!({ "name": "unroute", "arguments": { "nets": ["GND"] } });
    let (reader, ..) = reviewed_by(stand_in(&folder, "U1", Some(erase), "Nothing."), cx);
    reader.call("ask_reviewer", &json!({ "about": "U1" })).unwrap();
    assert!(reader.bench.lock().unwrap().offer().is_none());
}

#[gpui::test]
fn stopping_ends_the_review(cx: &mut TestAppContext) {
    let folder = Project::new();
    // It never hears this.
    let (reader, known, told) = reviewed_by(stand_in(&folder, "never said", None, ""), cx);
    let stops = thread::spawn(move || {
        thread::sleep(Duration::from_millis(300));
        known.stop();
    });
    let said = reader.call("ask_reviewer", &json!({ "about": "U1" }));
    assert_eq!(said.unwrap_err(), "Stopped.");
    stops.join().unwrap();
    assert_eq!(told.lock().unwrap().last().unwrap().1, State::Failed);
}

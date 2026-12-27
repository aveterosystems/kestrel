//! Gives the assistant a project with its circuit drawn and nothing placed, has it lay out the board, accepts what it
//! proposes, and leaves the project to be checked with KiCad. It runs on the Claude account of whoever starts it.
//!
//! The project is changed where it is, so give it a copy. The assistant is told nothing but the task. It answers its own
//! questions with what it recommends, and goes through its plan without stops. The last line it prints says what the run
//! took. `TRY_SESSION` and `TRY_DOCUMENTS` are as in `building`.
//!
//! `TRY_TASK=<text file> TRY_PROJECT=<.kicad_pro file> cargo test --release -p ecad-app
//! a_layout_from_a_circuit -- --ignored --nocapture`

use std::{path::Path, sync::Arc, time::Duration};

use gpui::TestAppContext;
use serde_json::{Value, json};

use super::{
    Heard, Talk,
    building::{Followed, accept, followed, known},
};
use crate::{design::open::open_design, workspace::tests::open};

/// Work that takes longer is stopped, and what is in the draft by then counts.
const LONGEST: Duration = Duration::from_secs(12 * 3600);

#[gpui::test]
#[ignore = "asks Claude, on the account of whoever runs it"]
fn a_layout_from_a_circuit(cx: &mut TestAppContext) {
    let given = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("{name} is not set"));
    let task = std::fs::read_to_string(given("TRY_TASK")).unwrap();
    let project = given("TRY_PROJECT");
    let project = Path::new(&project);
    let (view, cx) = open(open_design(project).unwrap(), cx);
    let bench = Arc::default();
    let followed = Arc::new(followed(known(&view, cx, project), &bench, None));
    let heard = Talk::new(followed.clone()).say_until(&task, followed.began + LONGEST);
    println!("\n=== {}", heard.answer);
    let record = record(&followed, &heard);
    let offer = bench.lock().unwrap().offer();
    let is_laid = offer.is_some();
    if let Some(offer) = offer {
        accept(&view, cx, offer);
    }
    println!("--- saved: {is_laid}\n--- run {record}");
}

/// What the run took.
fn record(followed: &Followed, heard: &Heard) -> Value {
    let calls = followed.calls.lock().unwrap();
    let calls = calls.iter().map(|(name, (used, failed, seconds))| {
        let of_tool = json!({ "calls": used, "failed": failed, "seconds": seconds.round() });
        (name.clone(), of_tool)
    });
    let models = heard.used.iter().map(|used| {
        json!({
            "model": used.model, "input": used.input, "output": used.output,
            "cache_read": used.cache_read, "cache_write": used.cache_write, "dollars": used.dollars,
        })
    });
    json!({
        "minutes": (followed.began.elapsed().as_secs_f64() / 6.).round() / 10.,
        "models": models.collect::<Vec<_>>(),
        "tools": calls.collect::<serde_json::Map<_, _>>(),
        "trouble": heard.trouble,
    })
}

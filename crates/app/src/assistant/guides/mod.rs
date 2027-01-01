//! `read_guide`: what an experienced designer knows of one kind of circuit or one difficulty, a page each. The agent
//! reads one when the board has such a circuit, or when a tool's answer points it there, so that not every conversation
//! carries all of them.

use ecad_assist::{StepWords, Tool};
use serde_json::{Value, json};

struct Guide {
    name: &'static str,
    /// When to read it.
    when: &'static str,
    text: &'static str,
}

pub(super) const CROSSING: &str = "crossing_a_supply";

const ALL: [Guide; 5] = [
    Guide {
        name: "placing_and_drawing",
        when: "before you place the first part of any board",
        text: include_str!("placing_and_drawing.md"),
    },
    Guide {
        name: "switching_regulators",
        when: "before you place or draw a step-down regulator with a coil",
        text: include_str!("switching_regulators.md"),
    },
    Guide {
        name: "main_supply",
        when: "before you route a board whose main supply goes to three circuits or more",
        text: include_str!("main_supply.md"),
    },
    Guide {
        name: "reviewing_a_layout",
        when: "once a board is placed and routed, before you end your turn",
        text: include_str!("reviewing_a_layout.md"),
    },
    Guide {
        name: CROSSING,
        when: "when a supply lies between signals and where they go",
        text: include_str!("crossing_a_supply.md"),
    },
];

pub(super) fn tool() -> Tool {
    Tool {
        name: "read_guide",
        about: "A page on one kind of circuit or difficulty, by experienced designers: what matters most, the usual \
                arrangement, and mistakes to look for.",
        takes: json!({ "guide": { "enum": ALL.map(|guide| guide.name) } }),
        needs: &["guide"],
        changes: false,
        words: StepWords {
            running: "Reading",
            done: "Read",
            failed: "Couldn't read",
            what: |given| {
                format!(
                    "the guide on {}",
                    given["guide"].as_str().unwrap_or("this").replace('_', " ")
                )
            },
        },
    }
}

pub(super) fn text(given: &Value) -> Result<String, String> {
    let guide = ALL.iter().find(|guide| given["guide"] == guide.name);
    guide.map(|guide| guide.text.to_owned()).ok_or_else(|| {
        let names = ALL.map(|guide| guide.name).join(", ");
        format!("There is no such guide. There are {names}.")
    })
}

/// Which guides there are and when to read each, for the instructions.
pub(super) fn contents() -> String {
    let lines = ALL.map(|guide| format!("{} {}", guide.name, guide.when));
    lines.join("; ")
}

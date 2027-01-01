//! `ask_reviewer`: a second agent that has never seen the board looks at pictures of it, and lists what it would have
//! mended before it signs. Whoever drew a board is blind to its faults, and a fresh pair of eyes isn't.

use std::sync::Arc;

use ecad_assist::{Answer as Shown, StepWords, Tool, Tools};
use serde_json::{Value, json};

use super::{Answer, Known, Makers, Reader, picture, second::Done};
use crate::assistant::instructions::reviewer_instructions;

pub(super) const NAME: &str = "ask_reviewer";

/// What the first agent is told with the list.
const MENDING: &str = "\n\nThe reviewer saw only pictures, so hold each item against the pads and what the circuit \
     needs. If you were asked to work on the board, go through all items in this order, the first ones first: mend it, or \
     say at the end which you left and the reason in figures. That copper is worked out or drawn already is no reason: \
     where a chip, a relay or a connector has to turn or move, do that, and work out the copper anew. Nor is a cure that \
     looks tight: try it with move_parts, and look. The next reviewer gets this list and sees what you left. Draw a track or an \
     area again whole rather than adding a piece. Don't take a cure that makes a main current's way longer or a loop \
     larger than it was.";

/// What the next reviewer is told before the list of the one before.
const EARLIER: &str = "\n\nAn earlier reviewer saw this board before it was changed, and asked for what follows. Look for \
     yourself first. Then see what of it is still there: what you would ask for too goes into your list with \"asked for \
     before\", and what is mended or was no good advice you leave out.\n\n";

pub(super) fn tool() -> Tool {
    Tool {
        name: NAME,
        about: "A senior engineer who has never seen this board says from pictures what to mend. Ask when all parts are \
                placed, before you work out any copper, and when the board is done.",
        takes: json!({ "about": {
            "type": "string",
            "description": "What the board does, its chips and connectors, currents, fast signals, what can't move.",
        } }),
        needs: &["about"],
        changes: false,
        words: StepWords {
            running: "Asking a reviewer about",
            done: "Asked a reviewer about",
            failed: "Couldn't ask a reviewer about",
            what: |_| "the layout".to_owned(),
        },
    }
}

pub(super) fn answer(makers: &Makers, given: &Value, known: &Known) -> Result<Answer, String> {
    let about = given["about"].as_str().unwrap_or_default().trim();
    if about.is_empty() {
        return Err("Say in about what the reviewer has to know of the board.".to_owned());
    }
    let design = &known.design;
    if !design.has_board {
        return Err("There's no board to review yet.".to_owned());
    }
    let eyes = Arc::new(Eyes(makers.reader.clone()));
    let mut brief = format!("{}\n\n{about}", so_far(design.board.tracks.is_empty()));
    if let Some(list) = makers.last_review() {
        brief += EARLIER;
        brief += &list;
    }
    match makers.ask("Review of the layout", reviewer_instructions(), eyes, &brief) {
        Done::Said(list) if !list.is_empty() => {
            makers.keep_review(list.clone());
            Ok(Answer::new(list + MENDING))
        }
        Done::Said(_) => Err("The reviewer said nothing. Look at the board yourself.".to_owned()),
        Done::Failed(why) => Err(format!("{why} Look at the board yourself.")),
        Done::Stopped => Err("Stopped.".to_owned()),
    }
}

fn so_far(has_no_tracks: bool) -> &'static str {
    match has_no_tracks {
        true => {
            "The parts are placed, and no track is drawn yet. Judge the places and how the parts are turned, by the \
             copper they will need: picture the tracks and areas, and say where they would cross, go round something or \
             cut the ground. Pink lines are what has to be joined."
        }
        false => "The parts are placed and the copper is drawn. Judge both.",
    }
}

/// All that the reviewer can do.
struct Eyes(Arc<Reader>);

impl Tools for Eyes {
    fn list(&self) -> Vec<Tool> {
        vec![picture::tool()]
    }

    fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.answer(name, given).map(|answer| answer.text)
    }

    fn answer(&self, name: &str, given: &Value) -> Result<Shown, String> {
        match name == picture::tool().name {
            true => self.0.answer(name, given),
            false => Err(super::no_tool(name)),
        }
    }
}

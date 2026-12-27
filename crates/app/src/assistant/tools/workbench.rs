//! The draft the assistant works on. It begins with the first tool that changes something, and from then on all tools
//! read it in place of the design. The design itself changes only when the user accepts what came of it.

use std::sync::Arc;

use ecad_actions::{
    Draft, Kind, Size, Taken, Watch,
    words::{counted, mm},
};
use ecad_assist::{StepWords, Tool};
use serde_json::{Value, json};

use super::{Answer, Known, steps::named};
use crate::{
    drawings::film::Snapshot,
    proposals::{Offer, Whole},
};

/// The draft, once there is one.
#[derive(Default)]
pub(crate) struct Workbench(Option<Open>);

struct Open {
    draft: Draft,
    /// The design as it was at the question it was last worked on for.
    asked: Arc<Known>,
    /// The same with the draft for its board.
    known: Arc<Known>,
}

/// The tools for the draft as a whole.
pub(super) const TOOLS: [fn() -> Tool; 2] = [
    || Tool {
        name: "undo_action",
        about: "Takes back the last action on the draft, such as one that made things worse.",
        takes: json!({}),
        needs: &[],
        changes: true,
        words: StepWords {
            running: "Taking back",
            done: "Took back",
            failed: "Couldn't take back",
            what: |_| "the last change".to_owned(),
        },
    },
    || Tool {
        name: "discard_draft",
        about: "Throws the whole draft away.",
        takes: json!({}),
        needs: &[],
        changes: true,
        words: StepWords {
            running: "Discarding",
            done: "Discarded",
            failed: "Couldn't discard",
            what: |_| "the draft".to_owned(),
        },
    },
];

/// A tool that changes the board, as the agent is told of it.
pub(super) fn tool(kind: &Kind) -> Tool {
    Tool {
        name: kind.name,
        about: kind.about,
        takes: (kind.takes)(),
        needs: kind.needs,
        changes: true,
        words: StepWords {
            running: kind.verbs.0,
            done: kind.verbs.1,
            failed: kind.verbs.2,
            what: names,
        },
    }
}

/// The part or the nets that an action is given, and nothing if it is for all.
fn names(given: &Value) -> String {
    let key = if given["part"].is_string() { "part" } else { "nets" };
    named(given, key, "")
}

impl Workbench {
    /// What the tools read: the draft if there is one, and otherwise the design as it was when the question was asked.
    /// A draft of a board that has changed since is made again. An error says why that can't be done.
    pub(in crate::assistant) fn reading(&mut self, asked: &Arc<Known>) -> Result<Arc<Known>, String> {
        let Some(open) = &mut self.0 else {
            return Ok(asked.clone());
        };
        if Arc::ptr_eq(&open.asked, asked) {
            return Ok(open.known.clone());
        }
        if !asked.is_start_of(&open.draft) {
            match asked
                .start()
                .and_then(|from| open.draft.again(from, watch(asked, None)))
            {
                Ok(draft) => open.draft = draft,
                Err(_) if asked.is_stopped() => return Err("Stopped.".to_owned()),
                Err(why) => {
                    self.0 = None;
                    return Err(format!(
                        "The user has changed the design, and the draft doesn't fit it any more. {why} The draft is \
                         gone. Start again from the design as it is now."
                    ));
                }
            }
        }
        open.asked = asked.clone();
        open.read_again();
        Ok(open.known.clone())
    }

    /// Takes an action on the draft, which begins with it if there is none. `so_far` is told how far it is.
    pub(super) fn take(
        &mut self,
        kind: &'static Kind,
        given: &Value,
        asked: &Arc<Known>,
        so_far: &(dyn Fn(String) + Sync),
    ) -> Result<Answer, String> {
        self.reading(asked)?;
        let mut open = match self.0.take() {
            Some(open) => open,
            None => Open::new(asked)?,
        };
        if !open.known.design.has_board && kind.needs_board {
            self.keep(open);
            return Err("There is no board yet. Bring the parts over with update_board first.".to_owned());
        }
        let done = open.draft.take(kind, given, watch(asked, Some(so_far)));
        let done = match done {
            Ok(done) => done,
            Err(why) => {
                self.keep(open);
                return Err(why);
            }
        };
        open.read_again();
        let mut text = done.said;
        done.left.iter().for_each(|line| text += &format!("\n- {line}"));
        text += &format!("\n{}", open.in_words());
        self.keep(open);
        Ok(Answer {
            pictures: done.pictures,
            ..Answer::new(text)
        })
    }

    /// `None` when it is no tool of the draft.
    pub(super) fn use_tool(&mut self, name: &str) -> Option<Result<Answer, String>> {
        if !matches!(name, "undo_action" | "discard_draft") {
            return None;
        }
        let Some(mut open) = self.0.take() else {
            return Some(Err("There is no draft. Nothing has been changed.".to_owned()));
        };
        let undone = (name == "undo_action").then(|| open.draft.undo()).flatten();
        let Some(Taken { kind, said, .. }) = undone else {
            return Some(Ok(Answer::new(
                "The draft is gone. The design is as it was.".to_owned(),
            )));
        };
        open.read_again();
        let text = format!("Took back {}: {said}\n{}", kind.name, open.in_words());
        self.keep(open);
        Some(Ok(Answer::new(text)))
    }

    /// A draft without steps is none.
    fn keep(&mut self, open: Open) {
        self.0 = Some(open).filter(|open| !open.draft.steps().is_empty());
    }

    /// The draft as it stands, to be watched.
    pub(crate) fn snapshot(&self) -> Option<Snapshot> {
        self.0.as_ref().map(|open| open.known.snapshot())
    }

    /// What there is for the user to decide on.
    pub(crate) fn offer(&self) -> Option<Offer> {
        let open = self.0.as_ref()?;
        Some(Offer {
            said: open.draft.steps().iter().map(|step| step.said.clone()).collect(),
            commands: match open.draft.layered() {
                Some(_) => vec![],
                None => open.draft.commands(),
            },
            whole: open.draft.layered().map(|layered| Whole {
                design: open.known.design.clone(),
                names: layered.names.clone(),
            }),
            made: open.draft.made().clone(),
            unread: open.known.unread_beside(&open.asked),
            sheets: open.draft.is_on_sheets().then(|| open.draft.schematic().clone()),
            now: open.asked.state(),
            after: open.known.state(),
            limit: open.known.limit,
        })
    }
}

impl Open {
    fn new(asked: &Arc<Known>) -> Result<Self, String> {
        Ok(Self {
            draft: Draft::new(asked.start()?)?,
            asked: asked.clone(),
            known: asked.clone(),
        })
    }

    fn read_again(&mut self) {
        self.known = Arc::new(self.asked.with_draft(&self.draft));
    }

    /// Where the draft stands, for the agent.
    fn in_words(&self) -> String {
        let steps = counted(self.draft.steps().len(), "step");
        if !self.known.design.has_board {
            return format!("Draft with {steps}.");
        }
        let size = Size::of(self.draft.board());
        format!(
            "Draft with {steps}: {} connections to route, {} of tracks, {} vias.",
            size.open,
            // A tenth of a millimetre is as much as anyone reads of a total.
            mm(size.tracks / 100_000 * 100_000),
            size.vias
        )
    }
}

fn watch<'a>(asked: &'a Known, so_far: Option<&'a (dyn Fn(String) + Sync)>) -> Watch<'a> {
    Watch {
        stop: Some(&asked.stop),
        so_far,
    }
}

//! Something to begin with, made from the open design: building what isn't there yet, its errors, its supplies. A new one
//! is a function more in `ALL`, be it a question or something to be done. One that ends in "…" is for the user to
//! complete, and the others are asked as they are.

use crate::{checks::Set, workspace::Workspace};

/// So many can be taken in at a glance.
const MOST: usize = 3;

/// What is known of the design that a question can be about.
#[derive(Default)]
struct State {
    /// How many parts the schematic has, and how many the board.
    drawn: usize,
    placed: usize,
    board_errors: usize,
    schematic_errors: usize,
    /// Connections that are left to route.
    missing: usize,
    /// The supply that most parts take power from.
    supply: Option<String>,
    /// There is a simulation of the voltage drop as it is now.
    has_drop: bool,
}

impl Workspace {
    pub(super) fn first_questions(&self) -> Vec<String> {
        let errors = |set: Set| self.checks.of(set).findings.as_ref().map_or(0, |found| found.errors);
        let supply = self.simulation.rails.first();
        let facts = &self.design.facts;
        questions(&State {
            drawn: facts.symbols.len(),
            // Without a board they are those of the schematic.
            placed: if self.design.has_board {
                facts.part_list.len()
            } else {
                0
            },
            board_errors: errors(Set::Board),
            schematic_errors: errors(Set::Schematic),
            missing: self.connections.as_ref().map_or(0, |all| all.missing),
            supply: supply.map(|rail| self.design.net_name(rail.net)),
            has_drop: self.simulation.loaded(&self.design).is_some(),
        })
    }
}

/// What can be begun with, the most urgent first. Each says nothing if it doesn't suit the design.
const ALL: [fn(&State) -> Option<String>; 9] = [
    build, example, layout, errors, routing, review, supply, decoupling, purpose,
];

fn questions(state: &State) -> Vec<String> {
    ALL.iter().filter_map(|question| question(state)).take(MOST).collect()
}

fn build(state: &State) -> Option<String> {
    (state.drawn + state.placed == 0).then(|| "Build a board that…".to_owned())
}

fn example(state: &State) -> Option<String> {
    (state.drawn + state.placed == 0).then(|| "Build a 3.3 V, 1 A supply that runs from USB-C".to_owned())
}

fn layout(state: &State) -> Option<String> {
    (state.drawn > 0 && state.placed == 0).then(|| "Build the board from this schematic".to_owned())
}

fn errors(state: &State) -> Option<String> {
    match state.board_errors + state.schematic_errors {
        0 => None,
        1 => Some("What does the one error mean?".to_owned()),
        errors => Some(format!("Which of the {errors} errors matter most?")),
    }
}

fn routing(state: &State) -> Option<String> {
    match state.missing {
        0 => None,
        1 => Some("Route the last connection".to_owned()),
        missing => Some(format!("Route the {missing} connections that are left")),
    }
}

fn review(state: &State) -> Option<String> {
    (state.placed > 0 && state.missing == 0).then(|| "What would a reviewer mend in this layout?".to_owned())
}

fn supply(state: &State) -> Option<String> {
    let supply = state.supply.as_ref()?;
    Some(match state.has_drop {
        true => format!("Where does {supply} lose most of its voltage?"),
        false => format!("What feeds {supply}, and what does it supply?"),
    })
}

fn decoupling(state: &State) -> Option<String> {
    (state.placed > 0).then(|| "Is the decoupling close enough?".to_owned())
}

fn purpose(state: &State) -> Option<String> {
    (state.drawn + state.placed > 0).then(|| "What does this circuit do?".to_owned())
}

#[cfg(test)]
mod tests {
    use ecad_assist::Standing;

    use super::*;
    use crate::assistant::Account;

    #[test]
    fn questions_are_about_what_the_design_has() {
        let empty = questions(&State::default());
        assert!(empty.len() == 2 && empty[0] == "Build a board that…");
        let sheet = State {
            drawn: 9,
            ..State::default()
        };
        assert_eq!(
            questions(&sheet),
            ["Build the board from this schematic", "What does this circuit do?"]
        );
        let board = State {
            drawn: 9,
            placed: 9,
            board_errors: 3,
            schematic_errors: 2,
            missing: 12,
            supply: Some("+3V3".to_owned()),
            has_drop: false,
        };
        assert_eq!(
            questions(&board),
            [
                "Which of the 5 errors matter most?",
                "Route the 12 connections that are left",
                "What feeds +3V3, and what does it supply?",
            ]
        );
        let done = State {
            board_errors: 1,
            schematic_errors: 0,
            missing: 1,
            has_drop: true,
            ..board
        };
        let asked = questions(&done);
        assert_eq!(asked[0], "What does the one error mean?");
        assert_eq!(asked[1], "Route the last connection");
        assert_eq!(asked[2], "Where does +3V3 lose most of its voltage?");
        let routed = State { missing: 0, ..done };
        assert_eq!(questions(&routed)[1], "What would a reviewer mend in this layout?");
    }

    #[gpui::test]
    fn one_that_is_only_begun_goes_into_the_box(cx: &mut gpui::TestAppContext) {
        let (view, cx) = crate::workspace::tests::open(crate::example::design(), cx);
        view.update_in(cx, |this, window, cx| {
            this.switch_assistant(cx);
            this.assistant.account = Account::Stands(Standing::SignedIn("/nowhere/claude".into()));
            this.file = Some("/nowhere/board.kicad_pro".into());
            this.open_assistant(window, cx);
        });
        cx.run_until_parked();
        view.update_in(cx, |this, window, cx| {
            this.begin_with("Build a board that…", window, cx);
        });
        cx.simulate_keystrokes("x v");
        view.update_in(cx, |this, window, cx| {
            assert_eq!(this.inputs.ask.read(cx).value().as_ref(), "Build a board that xv");
            assert!(this.assistant.talk.items.is_empty());
            this.begin_with("What does this circuit do?", window, cx);
            assert!(!this.assistant.talk.items.is_empty());
        });
    }
}

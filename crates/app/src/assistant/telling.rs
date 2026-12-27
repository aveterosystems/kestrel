//! What the agent is told with a question: what is selected and on show, and what has happened since the last one.

use std::{fmt::Write, sync::Arc};

use ecad_edit::schematic::Change;
use ecad_model::{Point, to_mm};

use super::{
    Assistant,
    conversation::{Plan, What},
};
use crate::{
    checks::is_same_layout,
    design::Design,
    workspace::{Selection, View, Workspace},
};

/// How many parts are named when many are selected.
const NAMED: usize = 40;

impl Workspace {
    /// What is selected, as the box and the question show it. `None` when it is nothing, or was left out.
    pub(super) fn asked_with(&self) -> Option<String> {
        let is_out = self.assistant.left_out.as_ref() == Some(&self.selection);
        let is_some = self.selection != Selection::Nothing && !self.in_library_editor();
        (is_some && !is_out).then(|| self.selection_in_short())
    }

    /// What the agent is told of the window with a question.
    pub(super) fn now_in_words(&self) -> String {
        let mut all = vec![];
        if self.asked_with().is_some() {
            all.push(format!("Selected: {}.", self.selected_in_words()));
        }
        all.push(format!("On show: {}.", self.view_in_words()));
        all.extend(self.origin_in_words());
        all.extend(self.assistant.decided.map(str::to_owned));
        let is_new = |before: &Arc<Design>| !is_same_design(before, &self.design);
        if self.assistant.asked_about.as_ref().is_some_and(is_new) {
            all.push("The design has changed since the last question, so read again what matters.".to_owned());
        }
        // One from another day.
        if self.assistant.asked_about.is_none() && !self.assistant.talk.items.is_empty() {
            let words = "The design may have changed since the last question, and a draft from then is gone, so read again what \
                         matters.";
            all.push(words.to_owned());
            all.extend(
                self.assistant
                    .talk
                    .plan()
                    .filter(|plan| !plan.is_over())
                    .map(Plan::in_words),
            );
        }
        format!("[{}]\n\n", all.join(" "))
    }

    /// Where the window measures from, unless that is where the tools do.
    fn origin_in_words(&self) -> Option<String> {
        let from = self.measured_from();
        let (x, y) = (to_mm(from.x), to_mm(from.y));
        (from != Point::ZERO).then(|| {
            format!(
                "The user's window measures the board from x {x}, y {y} mm of what the tools take and give. Add that to a \
                 place the user names, and take it off one you tell them."
            )
        })
    }

    fn view_in_words(&self) -> &'static str {
        match self.view {
            View::Schematic => "the schematic",
            View::Split => "the schematic and the board",
            View::Simulate => "simulation results",
            _ => "the board",
        }
    }

    fn selected_in_words(&self) -> String {
        let parts = self.selected_parts();
        if !parts.is_empty() {
            let names: Vec<String> = parts
                .iter()
                .take(NAMED)
                .map(|part| self.part_reference(*part))
                .collect();
            let more = parts.len().saturating_sub(NAMED);
            let more = if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            };
            return format!("{}{more}", names.join(", "));
        }
        match self.selected_net() {
            Some(net) => format!("net {}", self.design.net_name(net)),
            None => self.selection_in_short(),
        }
    }
}

impl Assistant {
    /// The conversation so far, for a program that wasn't there for it.
    pub(super) fn so_far(&self) -> String {
        let mut out = String::new();
        // The last one is the question that is about to be asked.
        for item in self.talk.items.iter().rev().skip(1).rev() {
            let _ = match &item.what {
                What::Message(message) => writeln!(out, "User: {}", message.words),
                What::Answer(answer) => writeln!(out, "You: {}", answer.text),
                What::Notice(words) => writeln!(out, "Note: {words}"),
                What::Questions(questions) => {
                    writeln!(out, "You asked, and the user answered:\n{}", questions.in_words())
                }
                What::Plan(plan) => writeln!(out, "Your {}", plan.in_words()),
                What::Thought(_) | What::Step(_) | What::PastStep { .. } | What::Failure(..) | What::PastFailure(_) => {
                    Ok(())
                }
            };
        }
        match out.is_empty() {
            true => out,
            false => format!("[This is how the conversation went so far.]\n{out}\n"),
        }
    }
}

/// Whether what the tools read of both is the same.
pub(super) fn is_same_design(a: &Design, b: &Design) -> bool {
    // A proposal that was looked at leaves a copy of the same schematic.
    is_same_layout(&a.board, &b.board)
        && Change::between(&a.schematic, &b.schematic).is_empty()
        && Arc::ptr_eq(&a.demands, &b.demands)
}

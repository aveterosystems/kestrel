//! The assistant's questions for the user, and its plan: what the window does with both, and what the user makes of them.
//!
//! - `card`: the frame over the box to ask in, for whatever the assistant needs of the user
//! - `questions_card`: the question that is open, and those that were answered

mod card;
mod questions_card;
#[cfg(test)]
mod tests;

use std::{sync::atomic::Ordering, time::Instant};

use gpui::{Context, Point};

use super::{
    Assistant,
    conversation::{Plan, Questions, Reply, Stage},
    drafting::REJECTED,
    tools::Request,
};
use crate::workspace::Workspace;

/// What the box to ask in says while it is empty.
pub(crate) const HINT: &str = "Ask, or say what you want done";

impl Workspace {
    /// Does what a tool wants of the window. The questions are answered when the user has.
    pub(super) fn hear_request(&mut self, request: Request, reply: Reply, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let stops = self.settings.assistant_stops;
        let assistant = &mut self.assistant;
        if assistant.talk.run.is_none() || assistant.talk.is_stopping() {
            return;
        }
        let answer = match request {
            Request::Ask(all) => return assistant.talk.ask(Questions::new(all, reply), now),
            Request::Plan(stages) => assistant.set_plan(stages, stops, now),
            Request::Finished(title, settled) => assistant.finish_stage(title.as_deref(), settled, stops, now),
        };
        // A tool that has given up doesn't need it.
        let _ = reply.send(answer);
    }

    /// Answers the question that is open.
    pub(super) fn answer_question(&mut self, words: String, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        // Before the agent has the answer, as it may ask for a document right away.
        self.assistant.documents.is_here();
        self.assistant.talk.answer_question(words, now);
        self.scroll(card::SCROLL).set_offset(Point::default());
        self.show_what_is_new(now, cx);
    }

    /// Whether the work stands still until the user has answered.
    pub(super) fn is_waiting_for_user(&self) -> bool {
        self.assistant.talk.open_questions().is_some() || self.assistant.documents.is_waiting()
    }

    /// Whether the assistant stops after each stage from now on.
    pub(super) fn set_stops(&mut self, stops: bool, cx: &mut Context<Self>) {
        self.settings.assistant_stops = stops;
        self.save_settings_soon(cx);
        cx.notify();
    }

    /// What the empty box to ask in says.
    pub(super) fn box_hint(&self) -> &'static str {
        if self.is_waiting_for_user() {
            "Or type your own answer"
        } else if self.has_proposal() {
            "Or say what to change"
        } else if self.assistant.is_rejected() {
            "What should be different?"
        } else {
            HINT
        }
    }

    /// The stage that can be begun by a button. None while there is something to decide on, or to say, first.
    pub(super) fn stage_to_go_on_with(&self) -> Option<&Stage> {
        let assistant = &self.assistant;
        let waits = assistant.talk.is_busy() || self.has_proposal() || assistant.is_rejected() || !self.can_ask();
        assistant.talk.plan().filter(|_| !waits)?.next()
    }

    pub(super) fn go_on_with_plan(&mut self, cx: &mut Context<Self>) {
        if let Some(words) = self
            .stage_to_go_on_with()
            .map(|stage| format!("Go on with the plan: {}", stage.title))
        {
            self.ask_words(words, cx);
        }
    }
}

impl Assistant {
    fn set_plan(&mut self, stages: Vec<Stage>, stops: bool, now: Instant) -> Result<String, String> {
        match self.talk.plan_mut() {
            Some(plan) => plan.change(stages, now),
            None if stages.len() < 2 => {
                return Err("Work of one stage needs no plan. Do it without one.".to_owned());
            }
            None => {
                self.open_stages.clear();
                self.talk.begin_plan(Plan::of(stages), now);
            }
        }
        Ok(self.talk.plan().map_or(String::new(), |plan| begun(plan, stops)))
    }

    /// A stage is done in the draft. The answer says how it goes on.
    fn finish_stage(
        &mut self,
        title: Option<&str>,
        settled: Vec<String>,
        stops: bool,
        now: Instant,
    ) -> Result<String, String> {
        let plan = self
            .talk
            .plan_mut()
            .ok_or("There is no plan, so nothing has to be finished.")?;
        plan.finish(title, settled, stops, now)?;
        self.held.store(stops, Ordering::Relaxed);
        Ok(finished(plan, stops))
    }

    /// What was in the draft is part of the design now, or is gone.
    pub(super) fn decide_stages(&mut self, is_accepted: bool) {
        if let Some(plan) = self.talk.plan_mut() {
            plan.decide(is_accepted);
        }
    }

    /// The user has rejected the last draft and hasn't said yet what should be different.
    pub(super) fn is_rejected(&self) -> bool {
        self.decided == Some(REJECTED)
    }
}

/// What the agent is told of the plan it has made or changed.
pub(super) fn begun(plan: &Plan, stops: bool) -> String {
    let stop = if stops {
        " The user looks at each stage before the next."
    } else {
        ""
    };
    let next = plan.next().map_or("Nothing is left to do.".to_owned(), |stage| {
        format!("Now do {}, and call finish_stage at its end.", stage.title)
    });
    format!("The user sees it. {}{stop} {next}", plan.in_words())
}

/// What it is told at the end of a stage.
pub(super) fn finished(plan: &Plan, stops: bool) -> String {
    let end = "The user looks at it now, to accept it or to say what to change. End your turn: say in a sentence or two \
               what came of it and what to look at.";
    match plan.next() {
        Some(next) if !stops => format!("Go on with {}.", next.title),
        Some(next) => format!("{end} Do nothing of {} yet.", next.title),
        None => format!("That was the last stage. {end}"),
    }
}

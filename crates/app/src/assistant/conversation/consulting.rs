//! What happens to the questions for the user and to the plan, as the assistant and the user go on.

use std::time::{Duration, Instant};

use super::{Item, Plan, Questions, State, Talk, What};

impl Talk {
    /// The questions the user has to answer now.
    pub(in crate::assistant) fn open_questions(&self) -> Option<&Questions> {
        let open = self.items.iter().rev().find_map(|item| match &item.what {
            What::Questions(questions) if item.state == State::Running => Some(questions),
            _ => None,
        });
        open.filter(|_| !self.is_stopping())
    }

    /// Since when it waits for the user.
    pub(super) fn waits_since(&self) -> Option<Instant> {
        self.waits
    }

    /// A tool begins to wait for a datasheet from the user, or no longer does.
    pub(in crate::assistant) fn want_document(&mut self, is_wanted: bool, now: Instant) {
        self.wants_document = is_wanted && self.run.is_some();
        self.leave_waiting_out(now);
    }

    /// Stops the clock while the user is waited for, and lets it go on after that.
    fn leave_waiting_out(&mut self, now: Instant) {
        let waits = self.wants_document || self.questions_mut().is_some();
        match self.waits {
            None if waits => self.waits = Some(now),
            Some(since) if !waits => {
                self.waits = None;
                self.leave_out(now.duration_since(since));
            }
            _ => {}
        }
    }

    /// The assistant asks the user something. Nobody answers it once the work is over, which it learns by that.
    pub(in crate::assistant) fn ask(&mut self, questions: Questions, now: Instant) {
        if self.run.is_some() && !self.is_stopping() {
            self.settle();
            self.add(State::Running, What::Questions(questions));
            self.leave_waiting_out(now);
        }
    }

    /// Answers the question that is open. The work goes on after the last of them.
    pub(in crate::assistant) fn answer_question(&mut self, words: String, now: Instant) {
        let Some((item, questions)) = self.questions_mut() else {
            return;
        };
        if !questions.answer(words) {
            return;
        }
        *item = State::Done;
        self.count += 1;
        self.leave_waiting_out(now);
    }

    /// Goes back to the question before.
    pub(in crate::assistant) fn take_answer_back(&mut self) {
        if let Some((_, questions)) = self.questions_mut() {
            questions.answers.pop();
        }
    }

    fn questions_mut(&mut self) -> Option<(&mut State, &mut Questions)> {
        self.items.iter_mut().rev().find_map(|item| match &mut item.what {
            What::Questions(questions) if item.state == State::Running => Some((&mut item.state, questions)),
            _ => None,
        })
    }

    /// So long the user has taken to answer, which was no work.
    fn leave_out(&mut self, waited: Duration) {
        for item in &mut self.items {
            match &mut item.what {
                What::Message(message) if item.state == State::Running => {
                    message.began = message.began.map(|began| began + waited);
                }
                What::Plan(plan) => plan.leave_out(waited),
                _ => {}
            }
        }
    }

    /// The last plan there was.
    pub(in crate::assistant) fn plan(&self) -> Option<&Plan> {
        self.items.iter().rev().find_map(|item| match &item.what {
            What::Plan(plan) => Some(plan),
            _ => None,
        })
    }

    /// The same to change it, if it isn't over.
    pub(in crate::assistant) fn plan_mut(&mut self) -> Option<&mut Plan> {
        // What was changed has to be kept.
        self.count += 1;
        let plans = self.items.iter_mut().rev().find_map(|item| match &mut item.what {
            What::Plan(plan) => Some(plan),
            _ => None,
        });
        plans.filter(|plan| !plan.is_over())
    }

    /// Begins a plan, with the clock running for its first stage.
    pub(in crate::assistant) fn begin_plan(&mut self, mut plan: Plan, now: Instant) {
        plan.work(now);
        self.settle();
        self.add(State::Done, What::Plan(plan));
    }

    /// A plan that isn't over goes along to the message that is worked on now, and its clock runs.
    pub(super) fn bring_plan(&mut self, to: usize, now: Instant) {
        let is_open = |item: &Item| matches!(&item.what, What::Plan(plan) if !plan.is_over());
        let Some(at) = self.items.iter().rposition(is_open) else {
            return;
        };
        let mut item = self.items.remove(at);
        if let What::Plan(plan) = &mut item.what {
            plan.work(now);
        }
        self.items.insert(if at < to { to - 1 } else { to }, item);
    }
}

//! What the assistant means to do, stage by stage, and how far it has come.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

/// How a stage stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::assistant) enum Stands {
    Open,
    /// It is done in the draft, which the user hasn't accepted yet.
    Drafted,
    /// It is part of the design.
    Accepted,
}

#[derive(Clone, Debug, PartialEq)]
pub(in crate::assistant) struct Stage {
    pub title: String,
    /// What was settled for it: parts, currents, sizes, assumptions.
    pub settled: Vec<String>,
    pub stands: Stands,
    /// How long it was worked on, up to when the clock was last started.
    pub took: Duration,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(in crate::assistant) struct Plan {
    pub stages: Vec<Stage>,
    /// Since when the current stage is worked on.
    began: Option<Instant>,
    /// The last stage in the draft is before the user. Until they have decided on it, it is the one at hand.
    is_shown: bool,
}

impl Stage {
    pub fn new(title: String, settled: Vec<String>) -> Self {
        Self {
            title,
            settled,
            stands: Stands::Open,
            took: Duration::ZERO,
        }
    }

    fn is_called(&self, title: &str) -> bool {
        self.title.eq_ignore_ascii_case(title.trim())
    }
}

impl Plan {
    /// One that was kept.
    pub fn of(stages: Vec<Stage>) -> Self {
        Self {
            stages,
            ..Self::default()
        }
    }

    /// The stage that is worked on, or that comes next. `None` when there is none left.
    pub fn current(&self) -> Option<usize> {
        let drafted = self.stages.iter().rposition(|stage| stage.stands == Stands::Drafted);
        drafted.filter(|_| self.is_shown).or_else(|| self.next_open())
    }

    fn next_open(&self) -> Option<usize> {
        self.stages.iter().position(|stage| stage.stands == Stands::Open)
    }

    /// What comes after the stages that are done.
    pub fn next(&self) -> Option<&Stage> {
        self.next_open().map(|at| &self.stages[at])
    }

    /// Everything is part of the design.
    pub fn is_over(&self) -> bool {
        self.stages.iter().all(|stage| stage.stands == Stands::Accepted)
    }

    /// Whether the work has come to this stage.
    pub fn is_begun(&self, at: usize) -> bool {
        self.stages[at].took > Duration::ZERO || self.began.is_some() && self.current() == Some(at)
    }

    /// How long a stage was worked on.
    pub fn time_of(&self, at: usize, now: Instant) -> Duration {
        let running = self.began.filter(|_| self.current() == Some(at));
        self.stages[at].took + running.map_or(Duration::ZERO, |began| now.duration_since(began))
    }

    /// Puts other stages in place of those that are still open. One of the same name keeps its time, and one that is
    /// done already isn't done again.
    pub fn change(&mut self, stages: Vec<Stage>, now: Instant) {
        self.book(now);
        let (open, mut kept): (Vec<_>, Vec<_>) = self.stages.drain(..).partition(|stage| stage.stands == Stands::Open);
        for mut stage in stages {
            if kept.iter().any(|kept| kept.is_called(&stage.title)) {
                continue;
            }
            let before = open.iter().find(|before| before.is_called(&stage.title));
            stage.took = before.map_or(Duration::ZERO, |before| before.took);
            kept.push(stage);
        }
        self.stages = kept;
    }

    /// The stage of this name is done in the draft, and with it all before it. Without a name it is the current one. If
    /// the work `stops`, it is before the user now.
    pub fn finish(
        &mut self,
        title: Option<&str>,
        settled: Vec<String>,
        stops: bool,
        now: Instant,
    ) -> Result<(), String> {
        let at = match title {
            Some(title) => self.stages.iter().position(|stage| stage.is_called(title)),
            None => self.current(),
        };
        let at = at.ok_or_else(|| format!("The plan has no such stage. It has: {}.", self.titles()))?;
        self.book(now);
        for stage in self.stages[..=at]
            .iter_mut()
            .filter(|stage| stage.stands == Stands::Open)
        {
            stage.stands = Stands::Drafted;
        }
        let known = &mut self.stages[at].settled;
        let new: Vec<_> = settled.into_iter().filter(|line| !known.contains(line)).collect();
        known.extend(new);
        self.is_shown = stops;
        Ok(())
    }

    /// The clock runs from here on.
    pub fn work(&mut self, now: Instant) {
        self.book(now);
        self.began = Some(now);
    }

    /// Nothing is worked on any more.
    pub fn rest(&mut self, now: Instant) {
        self.book(now);
        self.began = None;
    }

    /// The user has waited for so long with an answer, which is no work.
    pub fn leave_out(&mut self, time: Duration) {
        self.began = self.began.map(|began| began + time);
    }

    /// What was in the draft is part of the design, or is gone.
    pub fn decide(&mut self, is_accepted: bool) {
        let stands = if is_accepted { Stands::Accepted } else { Stands::Open };
        for stage in self.stages.iter_mut().filter(|stage| stage.stands == Stands::Drafted) {
            stage.stands = stands;
        }
        self.is_shown = false;
    }

    pub fn titles(&self) -> String {
        let titles: Vec<&str> = self.stages.iter().map(|stage| stage.title.as_str()).collect();
        titles.join(", ")
    }

    /// How it stands, for an agent that wasn't there: "Plan: Circuit (accepted), Placement, Routing."
    pub fn in_words(&self) -> String {
        let stages = self.stages.iter().map(|stage| match stage.stands {
            Stands::Accepted => format!("{} (accepted)", stage.title),
            Stands::Drafted => format!("{} (done, not accepted yet)", stage.title),
            Stands::Open => stage.title.clone(),
        });
        format!("Plan: {}.", stages.collect::<Vec<_>>().join(", "))
    }

    /// Adds the time so far to the stage it was spent on.
    fn book(&mut self, now: Instant) {
        if let (Some(began), Some(at)) = (self.began, self.current()) {
            self.stages[at].took += now.duration_since(began);
        }
        self.began = self.began.map(|_| now);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stage(title: &str) -> Stage {
        Stage::new(title.to_owned(), vec![])
    }

    fn stands(plan: &Plan) -> Vec<(&str, Stands, u64)> {
        let stages = plan.stages.iter();
        stages
            .map(|stage| (stage.title.as_str(), stage.stands, stage.took.as_secs()))
            .collect()
    }

    #[test]
    fn each_stage_has_its_own_time() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut plan = Plan::of(vec![stage("Circuit"), stage("Placement"), stage("Routing")]);
        plan.work(at(0));
        assert!(plan.is_begun(0) && !plan.is_begun(1));
        assert_eq!(plan.time_of(0, at(7)).as_secs(), 7);
        plan.finish(None, vec!["12 V".to_owned()], false, at(10)).unwrap();
        // Straight on with the next.
        assert_eq!(plan.time_of(1, at(12)).as_secs(), 2);
        plan.leave_out(Duration::from_secs(2));
        plan.rest(at(15));
        assert_eq!(plan.time_of(1, at(99)).as_secs(), 3);
        assert_eq!(
            stands(&plan),
            [
                ("Circuit", Stands::Drafted, 10),
                ("Placement", Stands::Open, 3),
                ("Routing", Stands::Open, 0)
            ]
        );
        assert_eq!(plan.stages[0].settled, ["12 V"]);
    }

    #[test]
    fn a_stage_is_at_hand_until_the_user_has_decided_on_it() {
        let now = Instant::now();
        let mut plan = Plan::of(vec![stage("Circuit"), stage("Placement")]);
        plan.finish(None, vec![], true, now).unwrap();
        assert_eq!(plan.current(), Some(0));
        // It was mended.
        plan.finish(None, vec![], true, now).unwrap();
        assert_eq!((plan.current(), plan.stages[1].stands), (Some(0), Stands::Open));
        // The user may also just say to go on.
        plan.finish(Some("placement"), vec![], false, now).unwrap();
        assert!(plan.current().is_none() && !plan.is_over());
        plan.decide(true);
        assert!(plan.is_over());
        assert!(
            plan.finish(Some("Files"), vec![], true, now)
                .unwrap_err()
                .contains("Circuit, Placement")
        );
    }

    #[test]
    fn a_change_leaves_what_is_done() {
        let start = Instant::now();
        let mut plan = Plan::of(vec![stage("Circuit"), stage("Placement"), stage("Routing")]);
        plan.finish(None, vec![], true, start).unwrap();
        plan.decide(true);
        plan.work(start);
        let later = start + Duration::from_secs(5);
        plan.change(vec![stage("Circuit"), stage("Placement"), stage("Checks")], later);
        assert_eq!(
            stands(&plan),
            [
                ("Circuit", Stands::Accepted, 0),
                ("Placement", Stands::Open, 5),
                ("Checks", Stands::Open, 0)
            ]
        );
        plan.finish(None, vec![], true, later).unwrap();
        plan.decide(false);
        assert_eq!(plan.current(), Some(1), "what was rejected is to be done again");
    }
}

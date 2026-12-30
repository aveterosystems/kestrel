//! What tuning aims at, by the rules, and how near the net is to it: a length, or the time its signal takes, which
//! the delay of the layer turns into a length to add.

use ecad_model::{NetId, Track};
use ecad_rules::{Answer, Constraint, Item, Reason};

use super::Tuned;
use crate::world::World;

/// A net as it is: how long, and how long its signal takes in attoseconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    pub length: ecad_model::Nm,
    pub delay: f64,
}

/// What a net is to measure: nanometres, or attoseconds for a limit in time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Target {
    pub least: Option<f64>,
    pub aim: f64,
    pub most: Option<f64>,
}

/// How near the net is to its target, with the bends that are shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gauge {
    /// In the unit of the target.
    pub now: f64,
    /// `None` when no rule asks for anything.
    pub target: Option<Target>,
    /// The numbers are attoseconds.
    pub in_time: bool,
}

impl Gauge {
    /// What is still to add. Less than nothing when it is too long.
    pub fn left(&self) -> Option<f64> {
        self.target.map(|target| target.aim - self.now)
    }

    /// Whether it is within the limits, or exactly on the aim when there are none.
    pub fn is_met(&self) -> bool {
        let Some(target) = self.target else { return false };
        let above = target.least.is_none_or(|least| self.now >= least - HAIR);
        let below = target.most.is_none_or(|most| self.now <= most + HAIR);
        let has_limits = target.least.is_some() || target.most.is_some();
        above && below && (has_limits || (self.now - target.aim).abs() <= HAIR)
    }
}

/// What rounding to whole nanometres may lose.
const HAIR: f64 = 2.0;

/// The target of one tuning, and the net before it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Goal {
    pub target: Option<Target>,
    pub in_time: bool,
    /// Of the unit of the target, for each nanometre of track that is added.
    pub per_nanometre: f64,
    pub before: f64,
}

impl Goal {
    /// How much track to add to reach the aim. `None` when there is none.
    pub fn wanted(&self) -> Option<f64> {
        self.target
            .map(|target| (target.aim - self.before) / self.per_nanometre)
    }

    /// With `added` nanometres of track.
    pub fn gauge(&self, added: f64) -> Gauge {
        Gauge {
            now: self.before + added * self.per_nanometre,
            target: self.target,
            in_time: self.in_time,
        }
    }
}

/// What a track of `net` aims at when it is tuned this way: a length of its own, or what the rules ask for. `mate` is
/// the other half of its pair.
pub(crate) fn goal(
    world: &World,
    (what, own): (Tuned, Option<Target>),
    track: &Track,
    mate: Option<NetId>,
    measure: &dyn Fn(NetId) -> Measure,
) -> Goal {
    let constraint = match what {
        Tuned::Skew => Constraint::Skew,
        _ => Constraint::Length,
    };
    let asked = world
        .rules()
        .ask(constraint, Item::Track(track), None, Some(track.layer));
    let in_time = asked.in_time && own.is_none();
    let of = |net| {
        let measure = measure(net);
        if in_time { measure.delay } else { measure.length as f64 }
    };
    let before = match (what, mate) {
        (Tuned::Pair, Some(mate)) => (of(track.net) + of(mate)) / 2.0,
        _ => of(track.net),
    };
    let target = own.or_else(|| match (what, mate) {
        (Tuned::Skew, Some(mate)) => Some(skew_target(&asked, of(mate))),
        _ => length_target(&asked),
    });
    let per_nanometre = match in_time {
        true => world.rules().track_delay(track.net, track.layer, track.width),
        false => 1.0,
    };
    Goal {
        target,
        in_time,
        per_nanometre,
        before,
    }
}

/// The length that the rules ask of the net of a track, and whether it is a time.
pub(super) fn asked_of(world: &World, track: &Track) -> (Option<Target>, bool) {
    let rules = world.rules();
    let asked = rules.ask(Constraint::Length, Item::Track(track), None, Some(track.layer));
    (length_target(&asked), asked.in_time)
}

fn length_target(asked: &Answer) -> Option<Target> {
    if asked.reason == Reason::Nothing {
        return None;
    }
    let (least, most) = (asked.min.map(|v| v as f64), asked.max.map(|v| v as f64));
    let middle = least.zip(most).map(|(least, most)| (least + most) / 2.0);
    let aim = asked.opt.map(|v| v as f64).or(middle).or(least).or(most)?;
    Some(Target { least, aim, most })
}

/// Within the skew that is allowed of the other half, and on it when nothing is said.
fn skew_target(asked: &Answer, other: f64) -> Target {
    let most = asked.max.map(|max| max as f64);
    Target {
        least: most.map(|most| other - most),
        aim: other - asked.opt.unwrap_or(0) as f64,
        most: most.map(|most| other + most),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_target_aims_at_what_the_rule_prefers_or_the_middle() {
        let answer = |min, opt, max| Answer {
            min,
            opt,
            max,
            reason: Reason::Rule(0),
            ..Answer::default()
        };
        let aim = |a: Answer| length_target(&a).map(|t| t.aim);
        assert_eq!(aim(answer(Some(10), Some(12), Some(20))), Some(12.0));
        assert_eq!(aim(answer(Some(10), None, Some(20))), Some(15.0));
        assert_eq!(aim(answer(None, None, Some(20))), Some(20.0));
        assert_eq!(aim(Answer::default()), None);
        let skew = skew_target(&answer(None, None, Some(5)), 100.0);
        assert_eq!((skew.least, skew.aim, skew.most), (Some(95.0), 100.0, Some(105.0)));
    }

    #[test]
    fn the_gauge_counts_what_is_added_in_the_unit_of_the_target() {
        let goal = Goal {
            target: Some(Target {
                least: Some(29.83e6),
                aim: 29.84e6,
                most: Some(29.85e6),
            }),
            in_time: true,
            per_nanometre: 7.0,
            before: 20e6,
        };
        let wanted = goal.wanted().unwrap();
        assert!((wanted - 9.84e6 / 7.0).abs() < 1e-6);
        let gauge = goal.gauge(wanted);
        assert!(gauge.is_met() && gauge.left().unwrap().abs() < 1e-6);
        assert!(!goal.gauge(0.0).is_met());
    }
}

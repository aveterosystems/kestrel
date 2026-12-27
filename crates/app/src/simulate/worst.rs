//! The largest voltage drop of a board and its hottest place, worked out in one go away from the window.

use std::sync::atomic::AtomicBool;

use ecad_model::Point;
use ecad_sim::{Aim, Control, Failure, Results, Setup, Solver, Study};

use super::{Answer, MOST_LOST, figures::keeps_cool};
use crate::design::Design;

/// What a board comes to with its loads.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Worst {
    pub drop: Option<Loss>,
    pub hottest: Option<Hottest>,
    /// Why one of them isn't known although it was asked for.
    pub problem: Option<String>,
}

/// The part that loses the most of its net's voltage.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Loss {
    /// By its whole name.
    pub net: String,
    pub part: String,
    pub lost: f64,
    pub volts: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hottest {
    pub celsius: f64,
    /// How far it may be off either way.
    pub within: f64,
    /// The part closest to it.
    pub near: String,
}

impl Loss {
    pub(crate) fn share(&self) -> f64 {
        self.lost / self.volts.abs()
    }

    pub(crate) fn is_over(&self) -> bool {
        self.share() > MOST_LOST
    }
}

/// How a temperature stands to a limit that it doesn't surely keep to.
pub(crate) fn over_heat(celsius: f64, within: f64, limit: f64) -> Option<&'static str> {
    match keeps_cool(celsius, within, limit) {
        Some(true) => None,
        Some(false) => Some("over"),
        None if celsius > limit => Some("probably over"),
        None => Some("maybe over"),
    }
}

/// The part whose middle is closest to a place.
pub(crate) fn near(design: &Design, place: Point) -> String {
    let parts = design.facts.part_list.iter();
    let parts = parts.filter_map(|part| design.board.footprints.get(*part));
    let nearest = parts.min_by(|a, b| a.place.at.distance(place).total_cmp(&b.place.at.distance(place)));
    nearest.map_or("no part".to_owned(), |part| part.reference().to_owned())
}

/// Solves a board with these loads, for the drop on `net` alone if one is given. What nothing is set for stays empty.
/// This can take many seconds.
pub(crate) fn worst(design: &Design, setup: &Setup, net: Option<&str>, stop: &AtomicBool) -> Worst {
    let is_powered = !setup.sources.is_empty() && !setup.loads.is_empty();
    let is_warm = !setup.parts.is_empty();
    let study = match (is_powered, is_warm) {
        (true, true) => Study::Both,
        (true, false) => Study::Power,
        (false, true) => Study::Heat,
        (false, false) => return Worst::default(),
    };
    let control = Control {
        stop: Some(stop),
        progress: None,
    };
    let mut solver = Solver::new(&design.board);
    let mut solve = |study| solver.solve(setup, study, &Aim::default(), &control, |_| {});
    let (results, problem) = match solve(study) {
        Ok(results) => (Some(results), None),
        // A net that isn't routed yet says nothing against the heat of the parts.
        Err(why) if study == Study::Both => (solve(Study::Heat).ok(), Some(in_words(why))),
        Err(why) => (None, Some(in_words(why))),
    };
    let Some(results) = results else {
        return Worst {
            problem,
            ..Worst::default()
        };
    };
    Worst {
        hottest: hottest(design, &results).filter(|_| is_warm),
        drop: largest(results, setup, net),
        problem,
    }
}

fn hottest(design: &Design, results: &Results) -> Option<Hottest> {
    let place = results.heat.as_ref()?.hottest.first()?;
    Some(Hottest {
        celsius: place.celsius,
        within: place.within,
        near: near(design, place.at),
    })
}

/// By its share of the voltage, as that is what has a limit.
fn largest(results: Results, setup: &Setup, only: Option<&str>) -> Option<Loss> {
    let answer = Answer {
        results,
        setup: setup.clone(),
        is_trial: false,
    };
    let nets = setup.sources.iter().map(|source| &source.from.net);
    let nets = nets.filter(|net| only.is_none_or(|only| *net == only));
    let drops = nets.filter_map(|net| {
        let (lost, part, volts) = answer.worst(net)?;
        let net = net.clone();
        // What only passes a current on has no voltage of its own.
        (volts != 0.).then_some(Loss { net, part, lost, volts })
    });
    drops.max_by(|a, b| a.share().total_cmp(&b.share()))
}

/// Of many problems the first says enough.
fn in_words(why: Failure) -> String {
    match why {
        Failure::Problems(all) => all.into_iter().next().map_or(String::new(), |problem| problem.text),
        Failure::Stopped => "Stopped.".to_owned(),
        Failure::NotSolved => "The solver didn't converge.".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_sim::PartHeat;

    use super::*;
    use crate::{example, simulate::lost};

    #[test]
    fn the_worst_net_is_the_one_with_the_largest_share() {
        let mut design = example::design();
        design.setup.parts.clear();
        let go = AtomicBool::new(false);
        let cold = worst(&design, &design.setup, None, &go);
        assert_eq!(cold.hottest, None, "no part has its watts set");
        let drop = cold.drop.unwrap();
        let volts = |net: &str| design.setup.sources.iter().find(|s| s.from.net == net).unwrap().volts;
        let shares = lost(&design.board, design.setup.clone());
        let most = shares.iter().map(|(net, lost)| lost / volts(net)).fold(0., f64::max);
        assert!((drop.share() / most - 1.).abs() < 0.02, "{drop:?} {shares:?}");
        design.setup.parts.push(PartHeat {
            part: "U2".into(),
            watts: 0.5,
            ..Default::default()
        });
        let found = worst(&design, &design.setup, None, &go);
        assert!(found.drop.unwrap().lost > drop.lost, "warm copper loses more");
        let hottest = found.hottest.unwrap();
        assert!(hottest.celsius > design.setup.air.ambient_c + 5., "{hottest:?}");
        assert_eq!((found.problem, hottest.near.as_str()), (None, "U2"));
        // One net can be asked for.
        let other = shares.iter().find(|(net, _)| *net != drop.net).unwrap();
        let of_it = worst(&design, &design.setup, Some(&other.0), &go).drop.unwrap();
        assert_eq!(of_it.net, other.0);
        // Without copper no current flows, and the parts are warm all the same.
        design.board.tracks = Arc::default();
        design.board.zones = Arc::default();
        let bare = worst(&design, &design.setup, None, &go);
        assert!(bare.drop.is_none() && bare.problem.is_some(), "{bare:?}");
        assert!(bare.hottest.unwrap().celsius > hottest.celsius);
        // Nothing comes of it once nobody waits.
        let stopped = worst(&design, &design.setup, None, &AtomicBool::new(true));
        assert!(stopped.drop.is_none() && stopped.hottest.is_none());
        assert_eq!(
            worst(&design, &Setup::default(), None, &go),
            Worst::default(),
            "nothing is set"
        );
    }
}

//! What one track or via has to carry. The solver's answer says it for the very place. Without one, the setup says at
//! least what all the parts on its net draw together.

use ecad_model::{Nm, Point, Track, TrackShape, Via, to_mm};
use ecad_sim::{Demand, Power};

use super::{Answer, Simulation};
use crate::design::Design;

/// How many amps are needed, and of what.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Needs {
    /// What flows through this piece of copper.
    Here(f64),
    /// What the whole net gives out, of which this piece may carry only a part.
    Net(f64),
}

impl Simulation {
    /// `None` when neither an answer nor the setup says anything about the net.
    pub(crate) fn track_needs(&self, design: &Design, track: &Track) -> Option<Needs> {
        let here = self.power_now(design).and_then(|power| {
            let map = power
                .maps
                .iter()
                .find(|map| map.net == Some(track.net) && map.layer == track.layer)?;
            let across = to_mm(track.width) * to_mm(self.foil(design, track));
            let density = |cut: Vec<Point>| {
                let found: Vec<f64> = cut.into_iter().filter_map(|at| Some(map.at(at)?.1)).collect();
                (!found.is_empty()).then(|| found.iter().sum::<f64>() / found.len() as f64)
            };
            // Where others join it on the way it carries more on one side, and the most is what counts.
            let densities = cuts(track).into_iter().filter_map(density);
            Some(densities.reduce(f64::max)? * across)
        });
        here.map(Needs::Here).or_else(|| self.net_needs(design, track.net))
    }

    /// The same for a via.
    pub(crate) fn via_needs(&self, design: &Design, via: &Via) -> Option<Needs> {
        let here = self.power_now(design).and_then(|power| {
            let is_it = |hole: &&ecad_sim::HoleResult| hole.via && hole.at == via.at && hole.net == via.net;
            Some(power.holes.iter().find(is_it)?.amps)
        });
        here.map(Needs::Here).or_else(|| self.net_needs(design, via.net))
    }

    /// How thick the plating in holes is taken to be, in nanometres.
    pub(crate) fn plating(&self) -> f64 {
        self.setup.copper.plating_um * 1e3
    }

    fn power_now(&self, design: &Design) -> Option<&Power> {
        self.if_now(&self.power, design)?.results.power.as_deref()
    }

    /// An answer that was worked out to the end, while it is for the setup as it is now.
    pub(super) fn if_now<'a>(&self, answer: &'a Option<Answer>, design: &Design) -> Option<&'a Answer> {
        let is_now =
            |answer: &&Answer| answer.results.last && !answer.is_trial && answer.setup == self.completed(design);
        answer.as_ref().filter(is_now)
    }

    /// The thickness that the solver took for the copper of a track.
    fn foil(&self, design: &Design, track: &Track) -> Nm {
        let given = self.setup.copper.thickness_um.get(design.layer_name(track.layer));
        given.map_or_else(|| design.foil(track.layer), |um| (um * 1e3) as Nm)
    }

    /// The sum of what is drawn from a net. `None` when nothing is, or when it cannot be known: a power without a
    /// voltage, or a part that passes the net's current on to another one.
    fn net_needs(&self, design: &Design, net: ecad_model::NetId) -> Option<Needs> {
        let name = &*design.board.nets.get(net.0 as usize)?.name;
        let sources = &self.setup.sources;
        let is_passed_on = sources
            .iter()
            .any(|s| s.volts == 0. && (s.from.net == name || s.to.as_ref().is_some_and(|to| to.net == name)));
        if is_passed_on {
            return None;
        }
        let volts = sources.iter().find(|s| s.from.net == name).map(|s| s.volts.abs());
        let draws = self.setup.loads.iter().filter(|load| load.from.net == name);
        let amps = draws.map(|load| match load.draws {
            Demand::Amps(amps) => Some(amps),
            Demand::Watts(watts) => volts.filter(|volts| *volts > 0.).map(|volts| watts / volts),
        });
        let sum: f64 = amps.sum::<Option<f64>>()?;
        (sum > 0.).then_some(Needs::Net(sum))
    }
}

/// Places in rows straight across a track, clear of its ends, where the current is still turning. It crowds towards one
/// edge there and after a bend, so each row goes from edge to edge.
fn cuts(track: &Track) -> Vec<Vec<Point>> {
    let (start, end, middles) = match track.shape {
        TrackShape::Line { start, end } => (
            start,
            end,
            [0.25, 0.5, 0.75].map(|share| between(start, end, share)).to_vec(),
        ),
        // At its middle an arc runs the way its chord does.
        TrackShape::Arc(arc) => (arc.start, arc.end, vec![arc.mid]),
    };
    let long = start.distance(end).max(1.);
    let across = |share: f64| {
        let by = share * track.width as f64 / long;
        let (x, y) = ((end.x - start.x) as f64, (end.y - start.y) as f64);
        Point::new((-y * by).round() as Nm, (x * by).round() as Nm)
    };
    let row = |middle: Point| {
        let steps = [-0.4, -0.2, 0., 0.2, 0.4].map(across);
        steps
            .map(|step| Point::new(middle.x + step.x, middle.y + step.y))
            .to_vec()
    };
    middles.into_iter().map(row).collect()
}

fn between(from: Point, to: Point, share: f64) -> Point {
    let part = |a: Nm, b: Nm| a + ((b - a) as f64 * share).round() as Nm;
    Point::new(part(from.x, to.x), part(from.y, to.y))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use ecad_model::NetId;
    use ecad_sim::{Aim, Control, Solver, Study};

    use super::*;
    use crate::example;

    /// The example with its currents worked out.
    fn solved() -> (Design, Simulation) {
        let design = example::design();
        let mut simulation = Simulation::new(&design);
        let mut solver = Solver::new(&design.board);
        let results = solver.solve(
            &simulation.setup,
            Study::Power,
            &Aim::default(),
            &Control::default(),
            |_| (),
        );
        simulation.power = Some(Answer {
            results: results.unwrap(),
            setup: simulation.completed(&design),
            is_trial: false,
        });
        (design, simulation)
    }

    fn supply(design: &Design) -> NetId {
        design.board.net("USB.VBUS").unwrap()
    }

    #[test]
    fn a_track_carries_what_the_parts_behind_it_draw() {
        let (design, simulation) = solved();
        let net = supply(&design);
        let needs = |place: (f64, f64)| {
            let at = Point::mm(place.0, place.1);
            let starts = |track: &&Track| matches!(track.shape, TrackShape::Line { start, .. } if start == at);
            let mut on_net = design.board.tracks.iter().filter(|track| track.net == net);
            let track = on_net.find(starts).unwrap();
            let via = design.board.vias.iter().find(|via| via.at == at).unwrap();
            [
                simulation.track_needs(&design, track),
                simulation.via_needs(&design, via),
            ]
        };
        // The connector feeds U5 with 0.04 A, and U2 behind it with 0.5 A.
        for (place, wanted) in [((15.3, 5.5), 0.54), ((25.125, 5.3), 0.5)] {
            for needed in needs(place) {
                let Some(Needs::Here(amps)) = needed else { panic!() };
                assert!((amps - wanted).abs() < 0.01 * wanted, "{amps} {wanted}");
            }
        }
    }

    #[test]
    fn without_an_answer_the_setup_says_what_the_net_takes() {
        let design = example::design();
        let mut simulation = Simulation::new(&design);
        let net = supply(&design);
        assert_eq!(simulation.net_needs(&design, net), Some(Needs::Net(0.54)));
        let ground = design.board.net("GND").unwrap();
        assert_eq!(simulation.net_needs(&design, ground), None);
        // Half a watt at 5 V.
        let on_net = |name: &str| name == "USB.VBUS";
        let load = simulation.setup.loads.iter_mut().find(|l| on_net(&l.from.net)).unwrap();
        load.draws = Demand::Watts(0.5);
        let Some(Needs::Net(amps)) = simulation.net_needs(&design, net) else {
            panic!()
        };
        assert!((amps - 0.14).abs() < 1e-9, "{amps}");
        simulation.setup.sources.retain(|source| !on_net(&source.from.net));
        assert_eq!(simulation.net_needs(&design, net), None, "its voltage is not known");
    }

    #[test]
    fn an_answer_to_another_setup_is_not_used() {
        let (design, mut simulation) = solved();
        let net = supply(&design);
        let track = *design.board.tracks.iter().find(|track| track.net == net).unwrap();
        assert!(matches!(simulation.track_needs(&design, &track), Some(Needs::Here(_))));
        simulation.setup.loads[0].draws = Demand::Amps(0.7);
        assert!(matches!(simulation.track_needs(&design, &track), Some(Needs::Net(_))));
    }

    #[test]
    fn an_answer_with_a_size_filled_in_for_holes_is_used_and_a_trial_is_not() {
        let (mut design, mut simulation) = solved();
        let net = supply(&design);
        let track = *design.board.tracks.iter().find(|track| track.net == net).unwrap();
        Arc::make_mut(&mut design.board.vias)[0].drill = 0;
        Arc::make_mut(&mut design.board.limits).hole = Some(ecad_model::mm(0.3));
        let filled_in = simulation.completed(&design);
        assert_ne!(filled_in, simulation.setup);
        simulation.power.as_mut().unwrap().setup = filled_in;
        assert!(matches!(simulation.track_needs(&design, &track), Some(Needs::Here(_))));
        simulation.power.as_mut().unwrap().is_trial = true;
        assert!(matches!(simulation.track_needs(&design, &track), Some(Needs::Net(_))));
    }
}

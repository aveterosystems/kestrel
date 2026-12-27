//! How warm the board gets under one part, by the answer for the setup as it is now.

use super::{Simulation, figures::keeps_cool};
use crate::{design::Design, workspace::Workspace};

/// What is known of the heat of one part. Temperatures are in °C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PartWarmth {
    /// The hottest spot of the board under its pads.
    pub hottest: f64,
    /// Kelvin by which that may well be off either way.
    pub within: f64,
    /// What the board may reach.
    pub limit: f64,
    /// Whether it keeps to that. `None` when it cannot be told, as the limit lies inside the likely range.
    pub keeps_cool: Option<bool>,
    /// Inside the part, where its thermal figures are known.
    pub inside: Option<f64>,
    pub watts: f64,
    pub air: f64,
}

impl Workspace {
    /// How hot the board gets and where, such as "45 °C near U1".
    pub(crate) fn hottest(&self) -> Option<String> {
        let answer = self.simulation.if_now(&self.simulation.heat, &self.design)?;
        let place = answer.results.heat.as_ref()?.hottest.first()?;
        let near = self.near_part(place.at, Some(place.layer));
        Some(format!("{:.0}\u{a0}°C{near}", place.celsius))
    }
}

impl Simulation {
    /// `None` when the part is not given any heat, or there is no answer for the board as it is.
    pub(crate) fn part_warmth(&self, design: &Design, reference: &str) -> Option<PartWarmth> {
        let answer = self.if_now(&self.heat, design)?;
        let heat = answer.results.heat.as_ref()?;
        let found = heat.parts.iter().find(|result| result.part == reference)?;
        let given = answer.setup.parts.iter().find(|given| given.part == reference)?;
        let limit = self.board_limit();
        Some(PartWarmth {
            hottest: found.hottest,
            within: found.within,
            limit,
            keeps_cool: keeps_cool(found.hottest, found.within, limit),
            inside: found.junction,
            watts: given.watts,
            air: answer.setup.air.ambient_c,
        })
    }
}

#[cfg(test)]
mod tests {
    use ecad_sim::{Aim, Control, Solver, Study};

    use super::*;
    use crate::{example, simulate::Answer};

    #[test]
    fn a_part_is_as_warm_as_the_answer_says_until_its_heat_is_changed() {
        let design = example::design();
        let mut simulation = Simulation::new(&design);
        let part = simulation.setup.parts[0].part.clone();
        assert_eq!(
            simulation.part_warmth(&design, &part),
            None,
            "nothing is worked out yet"
        );
        let (aim, control) = (Aim::default(), Control::default());
        let results = Solver::new(&design.board).solve(&simulation.setup, Study::Heat, &aim, &control, |_| ());
        simulation.heat = Some(Answer {
            results: results.unwrap(),
            setup: simulation.completed(&design),
            is_trial: false,
        });
        let warmth = simulation.part_warmth(&design, &part).unwrap();
        assert_eq!(warmth.watts, simulation.setup.parts[0].watts);
        assert_eq!(warmth.air, simulation.setup.air.ambient_c);
        assert!(warmth.hottest > warmth.air && warmth.hottest < 200., "{warmth:?}");
        assert_eq!(simulation.part_warmth(&design, "R999"), None);
        simulation.setup.parts[0].watts *= 2.;
        assert_eq!(
            simulation.part_warmth(&design, &part),
            None,
            "the answer is for less heat"
        );
    }
}

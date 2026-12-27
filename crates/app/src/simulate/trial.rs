//! What to work out before the user has given any part a current: the net on show, with the same current into every part
//! on it. The loss grows in step with the current, so this already compares one way of laying a net with another. It is
//! never written into the user's setup, and neither is what stands in for hole sizes the file leaves out.

use ecad_actions::loads::Supplies;
use ecad_model::to_mm;
use ecad_sim::{Demand, Setup, Study, odd_hole};

use crate::{
    design::Design,
    simulate::{ResultKind, Simulation},
};

/// What every part takes, in amps.
const EACH: f64 = 0.1;

/// The same in words.
pub(super) const EACH_IN_WORDS: &str = "100\u{a0}mA";

/// Volts on a net that does not say. The loss does not depend on them, and they are not shown.
const ANY_VOLTS: f64 = 5.;

impl Simulation {
    /// What has to be worked out for a view, and with which setup, or `None` while there is nothing to work with.
    pub(super) fn question_about(&self, what: ResultKind, design: &Design) -> Option<(Setup, Study)> {
        if let Some(study) = self.study(what) {
            return Some((self.completed(design), study));
        }
        let is_power = matches!(what, ResultKind::Drop | ResultKind::Current);
        Some((self.trial(design).filter(|_| is_power)?, Study::Power))
    }

    /// The user's setup as the solver is asked about it: with a size for holes that have none, if the board setup
    /// suggests one, and without what changes no answer.
    pub(crate) fn completed(&self, design: &Design) -> Setup {
        let mut setup = self.setup.clone();
        (setup.ordered_thickness, setup.board_limit_c) = (None, None);
        setup.forget_bases();
        let hole = &mut setup.copper.unset_hole_mm;
        *hole = hole.or_else(|| smallest_hole(design));
        setup
    }

    fn trial(&self, design: &Design) -> Option<Setup> {
        let rail = self.rail().filter(|rail| !rail.loads.is_empty())?;
        let mut setup = self.completed(design);
        setup.sources.clear();
        setup.loads.clear();
        let mut supplies = Supplies {
            board: &design.board,
            schematic: &design.schematic,
            setup: &mut setup,
        };
        supplies.feed(rail.net, rail.source?, rail.volts.unwrap_or(ANY_VOLTS));
        for part in &rail.loads {
            supplies.draw(rail, *part, Some(Demand::Amps(EACH)));
        }
        Some(setup)
    }
}

/// The smallest hole the board setup allows, in millimetres, for a file with vias that have none. No real hole is
/// smaller, so the loss is not made out to be less than it is.
pub(super) fn smallest_hole(design: &Design) -> Option<f64> {
    let has_odd = design.board.vias.iter().any(odd_hole);
    design.board.limits.hole.filter(|_| has_odd).map(to_mm)
}

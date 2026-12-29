//! What is typed in the boxes of the supply area, teardrop, stitching, shielding and matching popovers.

use ecad_model::MM;

use crate::{
    editing::{amount, boxes::Figure},
    workspace::Workspace,
};

/// The bounds of a pitch between vias.
const PITCHES: std::ops::RangeInclusive<i64> = MM / 5..=50 * MM;
/// The bounds of what an area for a supply keeps from other copper.
const CLEARANCES: std::ops::RangeInclusive<i64> = MM / 20..=5 * MM;
/// The bounds of the longest or widest a teardrop may be.
const TEARDROP_SIZES: std::ops::RangeInclusive<i64> = 0..=100 * MM;

impl Workspace {
    /// Takes what was typed for a figure of these jobs. `None` when the figure is not one of theirs.
    pub(crate) fn set_copper_choice(&mut self, figure: Figure, words: &str) -> Result<Option<()>, &'static str> {
        let unit = self.unit();
        let length = |range: std::ops::RangeInclusive<i64>, why| match amount::length(words, unit) {
            Ok(n) if range.contains(&n) => Ok(n),
            Ok(_) => Err(why),
            Err(why) => Err(why),
        };
        let share = || match amount::plain(words) {
            Ok(n) if (1.0..=100.0).contains(&n) => Ok(n / 100.),
            _ => Err("Enter a percentage from 1 to 100."),
        };
        let sizes = "A teardrop can be at most 100 mm.";
        let mut setup = self.teardrop_setup();
        match figure {
            Figure::Pitch => {
                self.copper_jobs.pitch = length(PITCHES, "The pitch must be 0.2 to 50 mm.")?;
                return Ok(Some(()));
            }
            Figure::SupplyClearance => {
                self.copper_jobs.supplies.clearance = length(CLEARANCES, "The clearance must be 0.05 to 5 mm.")?;
                return Ok(Some(()));
            }
            Figure::MatchLength | Figure::MatchWithin => return self.set_matching(figure, words).map(Some),
            Figure::TeardropLength => setup.round.length_ratio = share()?,
            Figure::TeardropWidth => setup.round.width_ratio = share()?,
            Figure::TeardropLongest => setup.round.max_length = length(TEARDROP_SIZES, sizes)?,
            Figure::TeardropWidest => setup.round.max_width = length(TEARDROP_SIZES, sizes)?,
            _ => return Ok(None),
        }
        // Round and rectangular pads take the same shape, as one set of boxes shows both.
        setup.rect = ecad_model::Teardrop {
            enabled: setup.rect.enabled,
            ..setup.round
        };
        self.copper_jobs.teardrops = Some(setup);
        Ok(Some(()))
    }
}

//! What vias of each kind get and may be: the rules that KiCad's files have no place for.

use std::sync::Arc;

use ecad_model::{Board, ViaRules};

use super::Error;

/// The highest aspect ratio that can be asked for. Even back-drilled boards stay far below it.
const MOST_RATIO: f64 = 100.0;

pub(super) fn set(board: &mut Board, rules: &ViaRules) -> Result<(), Error> {
    let ratios = rules.kinds.iter().filter_map(|kind| kind.aspect_ratio);
    if ratios.clone().any(|ratio| !(ratio > 0.0 && ratio <= MOST_RATIO)) {
        return Err(Error::Unfit("An aspect ratio is more than 0 and at most 100."));
    }
    if rules.stacked_microvias == Some(0) {
        return Err(Error::Unfit(
            "At least one microvia stands on a layer, so the least to allow is 1.",
        ));
    }
    board.via_rules = Arc::new(rules.clone());
    Ok(())
}

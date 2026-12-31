//! Each source ringed on the board in the colour of its margin to the limit, and the worst one named so.

use ecad_model::LayerId;

use super::margin_text;
use crate::{simulate::signals::Ring, workspace::Workspace};

/// Closer to the limit than this, in dB, is too close to trust an estimate with.
const CLOSE: f64 = 6.;

impl Workspace {
    pub(in crate::simulate) fn emission_rings(&self, seen: &[LayerId]) -> Vec<Ring> {
        let emitters = &self.simulation.emitters;
        let worst = emitters
            .ranked()
            .first()
            .copied()
            .filter(|w| emitters.found.as_ref().and_then(|all| all.get(*w)?.worst()).is_some());
        let theme = &self.theme;
        let all = emitters.found.iter().flatten().enumerate();
        all.filter_map(|(i, emitter)| {
            let margin = emitter.worst()?.margin;
            let ink = match margin {
                m if m < 0. => theme.err,
                m if m < CLOSE => theme.warn,
                _ => theme.ok,
            };
            let label = match worst == Some(i) {
                true => format!("{} {}, worst", emitter.name, margin_text(margin)),
                false => format!("{} {}", emitter.name, margin_text(margin)),
            };
            self.ring_at(*emitter.parts.first()?, seen, label, ink)
        })
        .collect()
    }
}

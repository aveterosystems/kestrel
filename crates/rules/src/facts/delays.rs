//! How long a signal takes along a track or via of a net: what the tuning profile of its class says, or else what
//! the stackup gives.
//!
//! Without a profile, a track between two dielectrics is taken as a stripline, whose wave is slowed by the whole
//! permittivity, and an outer one as a microstrip, by the effective permittivity of Hammerstad and Jensen,
//! "Accurate Models for Microstrip Computer-Aided Design", IEEE MTT-S 1980, equation 3 for thin strips.

use ecad_model::{LayerId, NetId, Nm, StackKind, StackLayer};

use super::Facts;

/// Attoseconds that light takes for a nanometre in empty space: 1e9 / 299 792 458.
const IN_VACUUM: f64 = 3.335_640_951_981_52;

/// What KiCad gives the dielectric of a new stack, FR-4, when the stack says nothing.
const USUAL_PERMITTIVITY: f64 = 4.5;

impl Facts {
    /// Attoseconds for each nanometre of a track of a net on a layer.
    pub fn track_delay(&self, net: NetId, layer: LayerId, width: Nm) -> f64 {
        let profiled = self.profile_layer(net, layer).filter(|layer| layer.delay > 0);
        let profiled = profiled.map(|layer| layer.delay as f64 / 1e6);
        profiled.unwrap_or_else(|| IN_VACUUM * effective_permittivity(&self.board.stackup, layer, width).sqrt())
    }

    /// Attoseconds for each nanometre that a via of a net goes down. Zero when its profile does not say.
    pub fn via_delay(&self, net: NetId) -> f64 {
        self.profile_of(net)
            .map_or(0.0, |profile| profile.via_delay as f64 / 1e6)
    }

    /// What the tuning profile of the net says for a layer.
    pub fn profile_layer(&self, net: NetId, layer: LayerId) -> Option<&ecad_model::ProfileLayer> {
        let name = self.board.layers.get(layer.0 as usize).map(|l| &*l.name)?;
        self.profile_of(net)?.layers.iter().find(|on| &*on.name == name)
    }

    fn profile_of(&self, net: NetId) -> Option<&ecad_model::TuningProfile> {
        let parts = self.class_parts(self.class_of(net));
        let profiles = &self.settings.tuning_profiles;
        parts
            .iter()
            .find_map(|class| profiles.iter().find(|profile| profile.class == *class))
    }
}

/// What slows a wave along a track of this width on this layer.
fn effective_permittivity(stack: &[StackLayer], layer: LayerId, width: Nm) -> f64 {
    let Some(at) = stack.iter().position(|sheet| sheet.kind == StackKind::Copper(layer)) else {
        return USUAL_PERMITTIVITY;
    };
    let is_dielectric = |sheet: &&StackLayer| matches!(sheet.kind, StackKind::Core | StackKind::Prepreg);
    let above = at.checked_sub(1).and_then(|n| stack.get(n)).filter(is_dielectric);
    let below = stack.get(at + 1).filter(is_dielectric);
    let permittivity = |sheet: &StackLayer| sheet.permittivity.unwrap_or(USUAL_PERMITTIVITY);
    match (above, below) {
        (Some(a), Some(b)) => (permittivity(a) + permittivity(b)) / 2.0,
        (Some(one), None) | (None, Some(one)) => microstrip(permittivity(one), one.thickness, width),
        (None, None) => USUAL_PERMITTIVITY,
    }
}

/// Equation 3 of Hammerstad and Jensen, for a strip of no thickness.
fn microstrip(permittivity: f64, height: Nm, width: Nm) -> f64 {
    let ratio = height.max(1) as f64 / width.max(1) as f64;
    (permittivity + 1.0) / 2.0 + (permittivity - 1.0) / 2.0 / (1.0 + 12.0 * ratio).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(kind: StackKind, permittivity: Option<f64>) -> StackLayer {
        StackLayer {
            name: "".into(),
            kind,
            thickness: 100_000,
            material: None,
            colour: None,
            permittivity,
            loss_tangent: None,
            roughness: Default::default(),
            spec_frequency: None,
            dielectric_model: Default::default(),
        }
    }

    #[test]
    fn an_inner_track_is_slowed_by_the_whole_permittivity() {
        let stack = [
            sheet(StackKind::Copper(LayerId(0)), None),
            sheet(StackKind::Core, Some(4.0)),
            sheet(StackKind::Copper(LayerId(1)), None),
            sheet(StackKind::Prepreg, Some(4.0)),
        ];
        assert_eq!(effective_permittivity(&stack, LayerId(1), 100_000), 4.0);
        // A 100 µm wide strip 100 µm over εr 4: 2.5 + 1.5 / √13, as in the paper.
        let outer = effective_permittivity(&stack, LayerId(0), 100_000);
        assert!((outer - (2.5 + 1.5 / 13f64.sqrt())).abs() < 1e-12);
    }

    #[test]
    fn a_wave_takes_seven_picoseconds_a_millimetre_in_fr4() {
        // Attoseconds a nanometre are picoseconds a millimetre.
        let picoseconds = IN_VACUUM * USUAL_PERMITTIVITY.sqrt();
        assert!((picoseconds - 7.0759).abs() < 1e-3, "{picoseconds}");
    }
}

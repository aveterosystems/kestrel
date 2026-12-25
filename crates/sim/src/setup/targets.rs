//! What the user asks of the lines on a board.

use ecad_model::Nm;
use serde::{Deserialize, Serialize};

/// The impedance each line should have, and the frequency its loss is shown at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Signals {
    pub hertz: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Target>,
    #[serde(skip_serializing_if = "Profile::are_usual")]
    pub profiles: Vec<Profile>,
}

/// An impedance that tracks on this board are made for, whatever net they belong to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    /// Differential for a pair.
    pub ohms: f64,
    pub pair: bool,
    /// Between the tracks of a pair, in nanometres. Without it, the smallest that the rules allow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<Nm>,
}

impl Profile {
    /// Ordinary single tracks, USB pairs, and the pairs of most other fast links.
    fn usual() -> Vec<Self> {
        let profile = |ohms, pair| Self { ohms, pair, gap: None };
        vec![profile(50.0, false), profile(90.0, true), profile(100.0, true)]
    }

    fn are_usual(all: &[Self]) -> bool {
        *all == Self::usual()
    }
}

/// The impedance one line should have.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Target {
    /// The net, or the positive one of a differential pair.
    pub net: String,
    /// Differential for a pair.
    pub ohms: f64,
    /// How far off is still good, as a share of the ohms.
    pub tolerance: f64,
    /// Seconds in which its signal rises from 10 to 90 %. A stretch that is short beside it hardly matters.
    #[serde(default = "usual_edge")]
    pub edge: f64,
}

/// The fastest edge of PCI Express at 2.5 GT/s, an eighth of a bit from 20 to 80 %. An edge that is taken to be too
/// fast can fail a good line, but never passes a bad one.
pub const USUAL_EDGE: f64 = 50e-12;

fn usual_edge() -> f64 {
    USUAL_EDGE
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            hertz: 1e9,
            targets: vec![],
            profiles: Profile::usual(),
        }
    }
}

impl Signals {
    pub(crate) fn is_usual(&self) -> bool {
        *self == Self::default()
    }

    /// What was asked of a net, if its figures can be real.
    pub fn target(&self, net: &str) -> Option<&Target> {
        let found = self.targets.iter().find(|t| t.net == net)?;
        let real = (1.0..=1000.0).contains(&found.ohms)
            && (0.001..=1.0).contains(&found.tolerance)
            && (1e-12..=1e-6).contains(&found.edge);
        real.then_some(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Setup;

    #[test]
    fn targets_are_saved_and_only_when_there_are_some() {
        let mut setup = Setup::default();
        assert!(!setup.to_json().contains("signals"));
        let target = |ohms| Target {
            net: "D+".into(),
            ohms,
            tolerance: 0.1,
            edge: 300e-12,
        };
        setup.signals.targets = vec![target(90.0)];
        let read = Setup::from_json(&setup.to_json()).unwrap();
        assert_eq!(read, setup);
        assert_eq!(read.signals.target("D+"), Some(&target(90.0)));
        // A setup from before the edge could be typed gets the usual one.
        let mut old: serde_json::Value = serde_json::from_str(&setup.to_json()).unwrap();
        let first = old["signals"]["targets"][0].as_object_mut().unwrap();
        assert!(first.remove("edge").is_some());
        let old = Setup::from_json(&old.to_string()).unwrap();
        assert_eq!(old.signals.targets[0].edge, USUAL_EDGE);
        // The usual profiles are not written, and changed ones are.
        assert!(!setup.to_json().contains("profiles"));
        setup.signals.profiles[1].gap = Some(150_000);
        assert_eq!(Setup::from_json(&setup.to_json()).unwrap(), setup);
        // A figure written by hand that cannot be real asks for nothing.
        setup.signals.targets = vec![target(-5.0)];
        assert_eq!(setup.signals.target("D+"), None);
    }
}

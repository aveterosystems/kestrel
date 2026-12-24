//! What the user asks of the lines on a board.

use serde::{Deserialize, Serialize};

/// The impedance each line should have, and the frequency its loss is shown at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Signals {
    pub hertz: f64,
    /// Of a line's length, how much may be outside its tolerance. The rest is pins, vias and places where it has to
    /// squeeze through.
    pub most_outside: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Target>,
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
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            hertz: 1e9,
            most_outside: 0.1,
            targets: vec![],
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
        let real = (1.0..=1000.0).contains(&found.ohms) && (0.001..=1.0).contains(&found.tolerance);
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
        };
        setup.signals.targets = vec![target(90.0)];
        let read = Setup::from_json(&setup.to_json()).unwrap();
        assert_eq!(read, setup);
        assert_eq!(read.signals.target("D+"), Some(&target(90.0)));
        // A setup from before the limit could be chosen keeps the usual one.
        let old = setup.to_json().replace("\"most_outside\": 0.1,", "");
        assert!(!old.contains("most_outside"));
        assert_eq!(Setup::from_json(&old).unwrap().signals.most_outside, 0.1);
        // A figure written by hand that cannot be real asks for nothing.
        setup.signals.targets = vec![target(-5.0)];
        assert_eq!(setup.signals.target("D+"), None);
    }
}

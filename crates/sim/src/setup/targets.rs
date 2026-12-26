//! What the user asks of the lines on a board.

use ecad_model::Nm;
use serde::{Deserialize, Serialize};

use super::drives::Drive;
use super::protocols::{Carried, Protocol, can_be};

/// The impedance each line should have, and the frequency its loss is shown at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Signals {
    pub hertz: f64,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<Target>,
    /// How fast signals are where the user knows better than their names say.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<Rise>,
    /// The user's own protocols, beside those that are built in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub protocols: Vec<Protocol>,
    /// Which protocol was set on which nets and net classes.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub carried: Vec<Carried>,
    /// What drives a net and what hangs on its pins.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub drives: Vec<Drive>,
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
}

/// How fast the signal of a net is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rise {
    /// The net, or the positive one of a differential pair.
    pub net: String,
    /// From 10 to 90 % of its height.
    pub seconds: f64,
}

/// What every target had as its edge while it was kept there, unless the user said something else.
const OLD_EDGE: f64 = 50e-12;

/// An edge was once a part of a target. Now it stands by itself, as signals without a target have one too.
pub(super) fn move_edges(setup: &mut serde_json::Value) {
    let Some(signals) = setup.get_mut("signals") else {
        return;
    };
    let Some(targets) = signals.get_mut("targets").and_then(|t| t.as_array_mut()) else {
        return;
    };
    let edge = |target: &mut serde_json::Value| {
        let seconds = target.as_object_mut()?.remove("edge")?;
        let said = seconds.as_f64() != Some(OLD_EDGE);
        said.then(|| serde_json::json!({ "net": target.get("net"), "seconds": seconds }))
    };
    let moved: Vec<serde_json::Value> = targets.iter_mut().filter_map(edge).collect();
    if !moved.is_empty() {
        signals["edges"] = moved.into();
    }
}

impl Default for Signals {
    fn default() -> Self {
        Self {
            hertz: 1e9,
            targets: vec![],
            edges: vec![],
            protocols: vec![],
            carried: vec![],
            drives: vec![],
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
        let real = (1.0..=1000.0).contains(&found.ohms) && (0.001..=1.0).contains(&found.tolerance);
        real.then_some(found)
    }

    /// The seconds the user gave the signal of a net, if they can be real.
    pub fn edge(&self, net: &str) -> Option<f64> {
        let found = self.edges.iter().find(|e| e.net == net)?;
        can_be(found.seconds).then_some(found.seconds)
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
        // The usual profiles are not written, and changed ones are.
        assert!(!setup.to_json().contains("profiles"));
        setup.signals.profiles[1].gap = Some(150_000);
        assert_eq!(Setup::from_json(&setup.to_json()).unwrap(), setup);
        // A figure written by hand that cannot be real asks for nothing.
        setup.signals.targets = vec![target(-5.0)];
        assert_eq!(setup.signals.target("D+"), None);
    }

    #[test]
    fn an_edge_that_was_kept_with_its_target_is_found() {
        let old = |edge: &str| {
            let target = format!(r#"{{ "net": "D+", "ohms": 90.0, "tolerance": 0.1{edge} }}"#);
            let text = format!(r#"{{ "version": 1, "signals": {{ "targets": [{target}] }} }}"#);
            Setup::from_json(&text).unwrap().signals
        };
        assert_eq!(old(r#", "edge": 3e-10"#).edge("D+"), Some(3e-10));
        // Nobody had typed the usual one, so it is not what the user says.
        for same in [r#", "edge": 5e-11"#, ""] {
            assert_eq!((old(same).edge("D+"), old(same).targets.len()), (None, 1));
        }
        let mut signals = old(r#", "edge": 3e-10"#);
        signals.edges[0].seconds = -1.0;
        assert_eq!(signals.edge("D+"), None);
    }
}

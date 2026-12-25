//! Which protocol each net carries, as the user says, and the user's own protocols.

use serde::{Deserialize, Serialize};

use super::Signals;

/// A protocol of the user's own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Protocol {
    pub name: String,
    /// The quickest its signals rise, from 10 to 90 % of their height.
    pub seconds: f64,
}

/// What a protocol was set on, by its name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Carrier {
    /// A net, or the positive one of a differential pair.
    Net(String),
    /// Every net of a net class that has none of its own.
    Class(String),
}

/// A protocol that the user set.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Carried {
    pub on: Carrier,
    /// The name of a [`Protocol`] or of a [`Link`](crate::signals::Link), or
    /// [`Kind::SLOW`](crate::signals::Kind::SLOW).
    pub protocol: String,
}

/// The seconds a signal can rise in. Others are taken for mistakes.
pub(super) fn can_be(seconds: f64) -> bool {
    (1e-12..=1e-6).contains(&seconds)
}

impl Signals {
    /// The name of the protocol that was set on a net or a class itself.
    pub fn protocol_on(&self, carrier: &Carrier) -> Option<&str> {
        let found = self.carried.iter().find(|c| c.on == *carrier)?;
        Some(&found.protocol)
    }

    /// Sets a protocol on a net or a class, or takes it away.
    pub fn carry(&mut self, on: Carrier, protocol: Option<String>) {
        self.carried.retain(|c| c.on != on);
        self.carried.extend(protocol.map(|protocol| Carried { on, protocol }));
    }

    /// One of the user's own protocols with its place in the list, if its figure can be real.
    pub fn own_protocol(&self, name: &str) -> Option<(usize, &Protocol)> {
        let mut all = self.protocols.iter().enumerate();
        all.find(|(_, p)| p.name == name && can_be(p.seconds))
    }

    /// Takes away one of the user's own protocols, wherever it was set too.
    pub fn remove_protocol(&mut self, name: &str) {
        self.protocols.retain(|p| p.name != name);
        self.carried.retain(|c| c.protocol != name);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Setup;

    #[test]
    fn protocols_are_saved_and_go_with_what_they_were_set_on() {
        let mut setup = Setup::default();
        let signals = &mut setup.signals;
        let [net, class] = [Carrier::Net("D+".into()), Carrier::Class("Fast".into())];
        signals.protocols = vec![Protocol {
            name: "Backplane".into(),
            seconds: 6e-11,
        }];
        signals.carry(net.clone(), Some("USB 3".into()));
        signals.carry(net.clone(), Some("Backplane".into()));
        signals.carry(class.clone(), Some("USB 3".into()));
        assert_eq!(signals.carried.len(), 2, "the second takes the place of the first");
        assert!(setup.to_json().contains(r#""net": "D+""#), "{}", setup.to_json());
        assert_eq!(Setup::from_json(&setup.to_json()).unwrap(), setup);

        let signals = &mut setup.signals;
        assert_eq!(signals.own_protocol("Backplane").unwrap().0, 0);
        signals.remove_protocol("Backplane");
        assert_eq!(
            (signals.protocol_on(&net), signals.protocol_on(&class)),
            (None, Some("USB 3"))
        );
        signals.carry(class, None);
        assert!(!setup.to_json().contains("signals"));
    }

    #[test]
    fn a_figure_that_cannot_be_real_makes_no_protocol() {
        let mut signals = Signals::default();
        for (seconds, good) in [
            (0.0, false),
            (-1.0, false),
            (f64::NAN, false),
            (1e-12, true),
            (2e-6, false),
        ] {
            signals.protocols = vec![Protocol {
                name: "Own".into(),
                seconds,
            }];
            assert_eq!(signals.own_protocol("Own").is_some(), good, "{seconds}");
        }
    }
}

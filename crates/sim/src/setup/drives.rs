//! What drives a net and what hangs on its other pins, for the edge that is sent down its tracks.

use std::ops::RangeInclusive;

use serde::{Deserialize, Serialize};

use super::Signals;

/// The user's side of an edge: whatever is not said is assumed where it is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Drive {
    pub net: String,
    /// The pin that drives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<Pin>,
    /// Resistance inside the driver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ohms: Option<f64>,
    /// Of a resistor right at the driver.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub series: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ends: Vec<End>,
}

/// A pad of a part, by its reference and its number.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pin {
    pub part: String,
    pub pad: String,
}

/// What hangs on a pin, to ground. An end without either is open.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct End {
    pub pin: Pin,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ohms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub farads: Option<f64>,
}

impl Drive {
    /// The ohms that a driver, or a resistor in series with it, can have. With more the edge would be no edge.
    pub const OHMS: RangeInclusive<f64> = 0.1..=1000.0;
    /// The ohms that can hang on another pin, and the farads. With more of those it would take microseconds to settle.
    pub const END_OHMS: RangeInclusive<f64> = 1.0..=1e6;
    pub const END_FARADS: RangeInclusive<f64> = 1e-15..=1e-9;

    /// What hangs on a pin, if anything was said of it.
    pub fn end(&self, pin: &Pin) -> Option<&End> {
        self.ends.iter().find(|end| end.pin == *pin)
    }

    /// Changes what hangs on a pin. An end that is open again is no longer kept.
    pub fn change_end(&mut self, pin: &Pin, change: impl FnOnce(&mut End)) {
        let mut end = self.end(pin).cloned().unwrap_or_else(|| End {
            pin: pin.clone(),
            ..End::default()
        });
        change(&mut end);
        self.ends.retain(|other| other.pin != *pin);
        if end.ohms.is_some() || end.farads.is_some() {
            self.ends.push(end);
        }
    }
}

impl Signals {
    /// What the user said of a net, without the figures that can't be real.
    pub fn drive(&self, net: &str) -> Drive {
        let Some(mut found) = self.drives.iter().find(|drive| drive.net == net).cloned() else {
            return Drive::default();
        };
        found.ohms = found.ohms.filter(|ohms| Drive::OHMS.contains(ohms));
        found.series = found.series.filter(|ohms| Drive::OHMS.contains(ohms));
        for end in &mut found.ends {
            end.ohms = end.ohms.filter(|ohms| Drive::END_OHMS.contains(ohms));
            end.farads = end.farads.filter(|farads| Drive::END_FARADS.contains(farads));
        }
        found
    }

    /// Changes what is said of a net. Nothing is kept once nothing is said.
    pub fn change_drive(&mut self, net: &str, change: impl FnOnce(&mut Drive)) {
        let mut drive = self.drive(net);
        change(&mut drive);
        drive.net.clear();
        self.drives.retain(|other| other.net != net);
        if drive != Drive::default() {
            drive.net = net.to_owned();
            self.drives.push(drive);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Setup;

    fn pin(part: &str) -> Pin {
        Pin {
            part: part.into(),
            pad: "1".into(),
        }
    }

    #[test]
    fn what_drives_a_net_is_saved_until_nothing_is_said() {
        let mut setup = Setup::default();
        setup.signals.change_drive("SCK", |drive| {
            drive.from = Some(pin("U1"));
            drive.series = Some(33.0);
            drive.change_end(&pin("J1"), |end| end.farads = Some(5e-12));
        });
        let read = Setup::from_json(&setup.to_json()).unwrap();
        assert_eq!(read, setup);
        assert_eq!(read.signals.drive("SCK").end(&pin("J1")).unwrap().farads, Some(5e-12));
        assert_eq!(read.signals.drive("SDA"), Drive::default());

        setup.signals.change_drive("SCK", |drive| {
            (drive.from, drive.series) = (None, None);
            drive.change_end(&pin("J1"), |end| end.farads = None);
        });
        assert_eq!(setup, Setup::default());
    }

    #[test]
    fn figures_that_cannot_be_real_are_not_used() {
        let mut signals = Signals::default();
        let end = End {
            pin: pin("J1"),
            ohms: Some(0.0),
            farads: Some(1.0),
        };
        signals.drives = vec![Drive {
            net: "SCK".into(),
            ohms: Some(-5.0),
            series: Some(f64::NAN),
            ends: vec![end],
            from: None,
        }];
        let drive = signals.drive("SCK");
        assert_eq!((drive.ohms, drive.series), (None, None));
        assert_eq!((drive.ends[0].ohms, drive.ends[0].farads), (None, None));
    }
}
